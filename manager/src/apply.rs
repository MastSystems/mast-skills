//! The `apply` free function and evolution constraints.
//!
//! This is the sole entry point for persisting a mutation. It runs the
//! three validation phases in fixed order and gates persistence on
//! `∃ finding barrier == Barrier::Write` (P4-T2). Prior to P4-T2 the gate
//! was `∃ finding severity == Severity::Error`; the flip is behavior-preserving
//! because all Error-severity per-file findings carry `Barrier::Write` by
//! origin default (Phase P), and the four Warning-tier findings reclassified
//! in P4-T1 already carried `Barrier::Report` or `Barrier::Link`.
//!
//! Implements manager-layer R6 (Manager trait), R7 (business_rules),
//! R8 (shared vocabulary), R9 (free function apply), R10 (persist visibility),
//! R11 (fixed pipeline), R12 (error gate), R13 (persist after gate),
//! R15-R20 (evolution constraints).
//!
//! manager-transact integration (R1-R19): the persist step calls
//! `CorpusRepo::transact` so that validation runs inside the Mutex critical
//! section (no TOCTOU gap), prior bytes are captured for rollback, and the
//! version counter increments only on success.

use crate::policy::OrgPolicy;
use crate::{ManagerError, Mutation, MutationOutcome, Repository};
use mast_internal_utils::content_fingerprint;
use mast_lang_ast::Lifecycle;
use mast_lint_export::{Barrier, Result as Finding, Severity};
use mast_manager_core::pipeline::resolve_existing_spec_path;
use mast_persist::{PersistError, TransactError};
use mast_store::{Corpus, Indexed};
use std::sync::Arc;

// ── Manager trait (R6-R8) ─────────────────────────────────────────────────────

/// Per-entity-kind validation hook.
///
/// Each concrete manager supplies only `business_rules`. The fixed
/// `apply` envelope composes org policies, evolution constraints, and
/// `business_rules` around it.
///
/// Satisfies manager-layer R6 (`associated_type`, `business_rules_signature`,
/// `single_method`), R7 (`template_method`), and R8 (`shared_vocabulary`).
pub trait Manager: Send + Sync {
    /// The entity type this manager operates on.
    type Entity;

    /// Per-entity-kind validation against the proposed mutation and the
    /// current corpus state.
    ///
    /// Returns zero or more findings at any severity level. Errors block
    /// persistence; non-error findings pass through to `MutationOutcome`.
    ///
    /// Satisfies R6 `business_rules_signature`, R7 `findings_return`,
    /// R8 `shared_vocabulary` (uses `mast_lint_export::Result` and
    /// `mast_lint_schema::Severity`).
    fn business_rules(
        &self,
        mutation: &Mutation<Self::Entity>,
        corpus: &Corpus<Indexed>,
    ) -> Vec<Finding>;
}

// ── apply free function (R9, R11, R12, R13) ─────────────────────────────────

/// Apply a mutation through the validation pipeline and persist it.
///
/// This is the **sole** mutation entry point. It is a free function, not a
/// trait method, so callers cannot override the validation envelope
/// (`invariant.apply_not_overridable`).
///
/// Pipeline order (R11 `fixed_order`):
/// 1. Org policies — checked for all registered policies.
/// 2. Evolution constraints — ratchet, version monotonicity, status
///    transitions, constitutional amendment.
/// 3. `manager.business_rules()` — per-entity-kind hook.
/// 4. Write-barrier gate — aborts if any finding has `barrier() == Write`
///    (P4-T2; replaces the earlier `severity == Error` predicate).
/// 5. Persist via `CorpusRepo::transact` — writes to disk only after the
///    gate passes.  The validate callback re-runs evolution constraints inside
///    the Mutex critical section so that ratchet/version/status checks cannot
///    be violated by a concurrent mutation (manager-transact R7 `no_toctou`).
///    The rebuild callback reloads the corpus from disk after the write
///    (manager-transact R4, R13, R15).
///
/// Satisfies R9 (`free_function`, `not_overridable`, `signature`),
/// R10 (`sole_caller`), R11 (`phase_one`–`fixed_order`),
/// R12 (`gate_check`, `abort_on_error`, `no_partial`), and
/// R13 (`persist_after_gate`, `warnings_preserved`, `persist_error_propagation`).
/// manager-transact R1, R3, R4, R6-R16.
pub async fn apply<M>(
    repo: &Repository<crate::ReadWrite>,
    mutation: Mutation<M::Entity>,
    manager: &M,
    policies: &[Box<dyn OrgPolicy>],
) -> std::result::Result<MutationOutcome, ManagerError>
where
    M: Manager,
{
    let corpus = repo.corpus();

    // ── Phase 1: Org policy checks (R11 `phase_one`, R15 `iteration`) ────────
    let mut all_findings: Vec<Finding> = Vec::new();

    for policy in policies {
        let erased = mutation.as_erased();
        let found = policy.check(&erased, &corpus);
        all_findings.extend(found);
    }

    // ── Phase 2: Evolution constraints (R11 `phase_two`) ──────────────────────
    let evolution = run_evolution_constraints(&mutation, &corpus);
    all_findings.extend(evolution);

    // ── Phase 3: business_rules (R11 `phase_three`) ────────────────────────────
    let biz = manager.business_rules(&mutation, &corpus);
    all_findings.extend(biz);

    // ── R11 `wraps_spec_access`: spec-access write pipeline (parse → lint →
    // format) on the proposed content, before the gate ───────────────────────
    //
    // manager-layer R11 requires apply to invoke parse then lint then format
    // then write as part of its persist step, ensuring canonical formatting
    // before bytes land on disk. Running it here means the daemon write path
    // (which delegates to apply per serve-daemon R6 `manager_delegates`) gets
    // the same per-file validation and formatting as the in-process
    // `write_spec` pipeline. Without it, raw content was persisted verbatim:
    // an out-of-order block or other parse failure would land on disk while
    // the corpus silently dropped every rule stranded after the failure.
    //
    // Parse and lint findings join `all_findings` so the gate below aborts on
    // any error; the formatted text is stashed in `canonical_content` and
    // Run the spec-access pipeline for all three kinds: parse → lint → format.
    // P5-T2: `.march`/`.mtypes` now flow through the same kind-dispatched path
    // as `.mspec` — `path_is_mspec` is gone; all three extensions are handled.
    let content_path = mutation
        .content
        .as_ref()
        .map(|_| resolve_mutation_path(repo, mutation.spec_id.as_str()));
    let mut canonical_content: Option<String> = None;
    if let (Some(content), Some(path)) = (&mutation.content, &content_path) {
        let kind = file_kind_from_path(path);
        match mast_lang_ast::AsciiBuffer::parse(content.clone()) {
            Err(e) => all_findings.push(error_finding(format!("non-ascii content: {e}"))),
            Ok(buf) => {
                let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, kind);
                if parse_errs.is_empty() {
                    all_findings.extend(mast_lint::lint_ast(&ast));
                    canonical_content = Some(mast_lang_format::format(&ast));
                } else {
                    for pe in &parse_errs {
                        all_findings.push(error_finding(pe.to_string()));
                    }
                }
            }
        }
    }

    // ── Write-barrier gate (R12, P4-T2) ──────────────────────────────────────
    //
    // P4-T2 flips the predicate from `severity == Error` to
    // `barrier() == Barrier::Write`.  The change is behavior-preserving for
    // all existing inputs:
    //   - Per-file/parse/schema/evolution findings carry `Barrier::Write`
    //     by origin default (Phase P); they still block exactly as before.
    //   - The four P4-T1 Warning-tier linker codes now carry `Barrier::Report`
    //     and never trigger this gate (they were previously Warning so also
    //     didn't trigger the `severity == Error` gate).
    //   - Linker error findings (`Barrier::Link`, e.g. `UnresolvedReference`,
    //     `MissingDependency`) no longer block the write — they gate only the
    //     cross-spec CI corpus check.  Writing a spec with a dangling ref is
    //     valid: text is the source of truth (ADR-013), and the linker can
    //     reject the corpus without rejecting the individual file write.
    //
    // `describe_first_write_barrier_finding` uses the same predicate so that
    // the `ValidationFailed.message` is always from a Write-barrier finding.
    let blocks_write = all_findings
        .iter()
        .any(|f| f.code.barrier() == Barrier::Write);

    if blocks_write {
        return Err(ManagerError::ValidationFailed {
            message: describe_first_write_barrier_finding(&all_findings),
            findings: all_findings,
        });
    }

    // ── DryRun seam (manager-layer R26 `dry_run_seam`) ────────────────────────
    //
    // When `dry_run` is set, return the would-be result WITHOUT calling
    // transact: the canonical bytes that would land, the accumulated findings,
    // and the current on-disk fingerprint (the CAS token for the follow-up real
    // write). Placed AFTER the error-severity gate so a dry run surfaces the
    // same gate behavior (errors → `ValidationFailed`) as a real write; only
    // the persist step is skipped. The served corpus is never mutated.
    if mutation.dry_run {
        let base_fingerprint = content_path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .map(|bytes| content_fingerprint(&bytes));
        // Prefer the canonically-formatted bytes the spec-access pipeline
        // produced (R11 `wraps_spec_access`); fall back to the raw content for
        // kinds it does not yet format; `None` for metadata-only mutations.
        let canonical = canonical_content
            .clone()
            .or_else(|| mutation.content.clone());
        return Ok(MutationOutcome::DryRun {
            canonical,
            findings: all_findings,
            base_fingerprint,
        });
    }

    // ── Persist via transact() (manager-transact R1, R3, R4, R6-R16) ─────────
    //
    // Only mutations that carry file content trigger a transact(); metadata-only
    // mutations have already passed all checks above and have nothing to write.
    if let Some(content) = &mutation.content {
        let corpus_repo = repo.corpus_repo();
        let root = repo.root_str().to_string();
        let spec_id_str = mutation.spec_id.as_str().to_string();
        // Persist the canonically-formatted bytes when the spec-access
        // pipeline produced them (R11 `wraps_spec_access`); fall back to the
        // raw content for kinds the pipeline does not yet format.
        let content_bytes = canonical_content
            .as_deref()
            .unwrap_or(content.as_str())
            .as_bytes()
            .to_vec();
        let mutation_meta = mutation.as_erased();
        // Capture base_fingerprint for the CAS check inside the validate
        // callback (manager-transact A3 `validate_inside_lock`).
        let base_fp = mutation.base_fingerprint.clone();
        let run_link = mutation.run_link;
        let root_for_rebuild = root.clone();

        // Reuse the spec path resolved above for the content pipeline. It
        // consults the corpus record (preferred) or probes the filesystem for
        // an existing file of any supported extension (.mspec, .march,
        // .mtypes), falling back to a new .mspec path when no file exists yet
        // (back-compat for spec write creating a brand-new mspec).
        let spec_path = content_path.expect("content implies a resolved spec path");

        // `spawn_blocking` keeps filesystem I/O (corpus rebuild) off the async
        // executor thread while the Mutex is held.
        //
        // manager-transact R15: both callbacks are provided here (manager
        // layer); the persist layer never calls lint directly.
        let transact_result = tokio::task::spawn_blocking(move || {
            corpus_repo.transact(
                &spec_path,
                &spec_id_str,
                // ── validate callback (manager-transact R3, R7, R11) ─────────
                //
                // Runs inside the Mutex.  Re-runs evolution constraints against
                // the locked corpus snapshot to eliminate TOCTOU gaps.  Org
                // policies and business_rules already ran above; only the
                // evolution constraints can be affected by a concurrent mutation
                // committed between the outer check and this lock acquisition.
                //
                // Also performs the compare-and-swap check when
                // `base_fingerprint` is supplied (manager-transact A3
                // `validate_inside_lock`).  A missing file is always a
                // mismatch — the fingerprint of empty input does NOT match
                // a non-existent file.
                move |prior_bytes, locked_corpus| {
                    // ── CAS check ─────────────────────────────────────────────
                    if let Some(ref expected_fp) = base_fp {
                        if prior_bytes.is_empty() {
                            // File did not exist (transact passes &[] for a
                            // missing file).  Always a mismatch; `missing`
                            // matches the in-process pipeline's token.
                            return Err(TransactError::Rejected(format!(
                                "baseline mismatch -- spec changed since read (expected {expected_fp}, found missing)"
                            )));
                        }
                        let found_fp = content_fingerprint(prior_bytes);
                        if found_fp != *expected_fp {
                            return Err(TransactError::Rejected(format!(
                                "baseline mismatch -- spec changed since read (expected {expected_fp}, found {found_fp})"
                            )));
                        }
                    }
                    // ── Evolution constraints ──────────────────────────────────
                    //
                    // Inside-lock re-run of evolution constraints (TOCTOU guard).
                    // Evolution findings use `error_finding()` which emits
                    // `FindingCode::Unknown("")` — `Barrier::Write` by the
                    // fail-safe default (Phase P). The inner gate stays on
                    // `severity == Error` (rather than `barrier == Write`) because
                    // these findings are produced inline here without a
                    // `FindingCode` variant; they always have Write barrier by
                    // construction and the severity check is unambiguous.
                    let findings = run_evolution_constraints(&mutation_meta, locked_corpus);
                    let has_errors = findings.iter().any(|f| f.severity == Severity::Error);
                    if has_errors {
                        let msg = describe_first_write_barrier_finding(&findings);
                        return Err(TransactError::Rejected(msg));
                    }
                    Ok(content_bytes)
                },
                // ── rebuild callback (manager-transact R4, R13, R15) ─────────
                //
                // Runs inside the Mutex after a successful disk write.
                // Invokes `lint::load_corpus_inputs` + `Corpus::from_specs` —
                // the persistence layer is unaware of these functions; it only
                // calls this opaque closure (R15 `callback_indirection`).
                move |_path| {
                    let (graph, issues, root_str, specs_dir_str) =
                        mast_lint::load_corpus_inputs(&root_for_rebuild)
                            .map_err(|e| TransactError::Rebuild(e.to_string()))?;
                    // R11 `wraps_spec_access` (link half): when requested, run
                    // the cross-spec linker over the freshly-written corpus and
                    // roll back if it introduced any error-severity finding.
                    // `issues` already carries both per-file and linker findings
                    // (it is the same `Vec` `mast_lint::check` returns), so this
                    // mirrors the in-process `spec write --lint` write-then-
                    // check-then-rollback path without a second load. Returning
                    // `Rebuild` makes `transact` restore the prior bytes.
                    if run_link {
                        if let Some(err) = issues.iter().find(|f| f.severity == Severity::Error) {
                            return Err(TransactError::Rebuild(format!(
                                "cross-spec link error after write: {}",
                                err.message
                            )));
                        }
                    }
                    let corpus = Arc::new(mast_store::Corpus::from_specs(
                        &graph,
                        &root_str,
                        &specs_dir_str,
                    ));
                    Ok(corpus)
                },
            )
        })
        .await
        .map_err(|e| ManagerError::Persist(PersistError::Task(e.to_string())))?;

        match transact_result {
            Ok(_new_corpus) => {}
            Err(TransactError::Rejected(msg)) => {
                // Distinguish compare-and-swap rejections from evolution-constraint
                // rejections so the daemon surfaces the same message shape as the
                // in-process CLI (A3 exact-match convention).  The CAS message is
                // produced in this file (the closure above) with the stable prefix
                // "baseline mismatch"; checking it here is safe because the string
                // is fully owned by this module.
                if msg.starts_with("baseline mismatch") {
                    // Parse "expected <X>, found <Y>" from the message to populate
                    // the structured variant.  Fall back to the raw string if the
                    // parse fails (shouldn't happen for our own output).
                    let (expected, found) = parse_baseline_mismatch_msg(&msg);
                    return Err(ManagerError::BaselineMismatch { expected, found });
                }
                return Err(ManagerError::ValidationFailed {
                    message: msg.clone(),
                    findings: vec![error_finding(msg)],
                });
            }
            Err(TransactError::Io(io_err)) => {
                return Err(ManagerError::Persist(PersistError::Io(io_err)));
            }
            Err(TransactError::Rebuild(msg)) => {
                return Err(ManagerError::Persist(PersistError::Rebuild(msg)));
            }
        }
    }

    // Non-error findings pass through (R13 `warnings_preserved`).
    Ok(MutationOutcome::Applied {
        findings: all_findings,
    })
}

// ── Evolution constraints (R15-R20) ──────────────────────────────────────────

/// Run all hardcoded evolution constraints against a mutation.
///
/// Returns an accumulated list of findings. The constraints are:
/// - Rule status ratchet (R17)
/// - Version monotonicity (R18)
/// - Status transitions (R19)
/// - Constitutional amendment restrictions (R20)
fn run_evolution_constraints<E>(mutation: &Mutation<E>, corpus: &Corpus<Indexed>) -> Vec<Finding> {
    let mut findings = Vec::new();

    let spec_id = mutation.spec_id.as_str();

    // ── R17: Rule status ratchet ──────────────────────────────────────────────
    //
    // Certified rules (chip_status == "active") in the current corpus cannot
    // be removed by a mutation. Compare mutation's rule set against corpus.
    let current_rules = corpus.rules_by_spec(spec_id);
    for rule in &current_rules {
        // A rule is "certified" when its chip status is active or amended.
        if matches!(rule.status, Lifecycle::Active | Lifecycle::Amended) {
            let rule_id = rule.rule_id.get();
            // Check if this rule is missing from the proposed mutation.
            if mutation_removes_rule(mutation, rule_id) {
                findings.push(error_finding(format!(
                    "evolution ratchet: rule R{} in '{}' is certified ({}) and cannot be removed",
                    rule_id,
                    spec_id,
                    rule.status.as_str(),
                )));
            }
        }
    }

    // ── R18: Version monotonicity ─────────────────────────────────────────────
    //
    // The proposed version must be >= current version.
    if let Some(current_spec) = corpus.spec_by_id(spec_id) {
        if let Some(proposed_version) = mutation.version {
            if proposed_version < current_spec.version {
                findings.push(error_finding(format!(
                    "evolution version monotonicity: proposed version {} is less than current version {} for '{}'",
                    proposed_version, current_spec.version, spec_id,
                )));
            }
        }

        // ── R19: Status transitions ───────────────────────────────────────────
        //
        // Permitted: draft→pending, pending→active, active→retired.
        // Identity transitions (same status) are also allowed.
        if let Some(ref proposed_status) = mutation.status {
            let current_status = &current_spec.status;
            if !is_legal_transition(current_status, proposed_status) {
                findings.push(error_finding(format!(
                    "evolution status transition: '{}' → '{}' is not a legal lifecycle path for '{}'",
                    current_status.as_str(),
                    proposed_status.as_str(),
                    spec_id,
                )));
            }
        }

        // ── R20: Constitutional amendment restrictions ────────────────────────
        //
        // Active constitutions may not have rules deleted.
        if is_active_constitution(&current_spec) {
            for rule in &current_rules {
                let rule_id = rule.rule_id.get();
                if mutation_removes_rule(mutation, rule_id) {
                    findings.push(error_finding(format!(
                        "evolution constitutional amendment: rule R{} cannot be deleted from active constitution '{}'",
                        rule_id, spec_id,
                    )));
                }
            }
        }
    }

    findings
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Checks if `mutation` removes a rule with the given numeric ID.
///
/// A mutation removes a rule when it explicitly declares a `retained_rules`
/// set that does not include the rule, or when its content is a full
/// replacement that omits the rule.
///
/// For v1 this is a best-effort check: if `retained_rules` is `Some`,
/// we test membership; if `None`, we assume no rules are removed.
fn mutation_removes_rule<E>(mutation: &Mutation<E>, rule_id: u32) -> bool {
    match &mutation.retained_rule_ids {
        Some(ids) => !ids.contains(&rule_id),
        None => false,
    }
}

/// Returns `true` for the four legal lifecycle transition paths, plus identity.
///
/// Legal directed paths (R19 `legal_paths`): draft→pending, pending→active, active→retired.
/// Identity transitions are always allowed (R19 `identity_allowed`).
fn is_legal_transition(current: &Lifecycle, proposed: &Lifecycle) -> bool {
    use Lifecycle::*;
    // Identity: no change is always fine.
    if current == proposed {
        return true;
    }
    matches!(
        (current, proposed),
        (Draft, Pending) | (Pending, Active) | (Active, Retired)
    )
}

/// Returns `true` when a spec record is an active constitution.
///
/// A constitution is identified by the spec ID ending in `-constitution`
/// or by `kind == "constitution"` header field. For v1 we use the
/// `custom_fields` bag if available, falling back to the spec ID convention.
fn is_active_constitution(spec: &mast_store::SpecRecord) -> bool {
    // An active constitution is a spec whose status is Active and whose
    // `kind` custom field (if present) is "constitution", or whose spec ID
    // ends with "-constitution" by naming convention.
    if spec.status != Lifecycle::Active {
        return false;
    }
    // Check custom_fields for `kind: constitution`.
    if let Some(kind_val) = spec.custom_fields.get("kind") {
        return kind_val == "constitution";
    }
    // Naming convention fallback.
    spec.spec_id.as_str().ends_with("-constitution")
}

/// Resolve the on-disk path a content mutation targets.
///
/// Consults the corpus spec index first (covers existing `.mspec` records),
/// then probes the filesystem for an existing file of any supported extension,
/// and finally falls back to a new `.mspec` path so `spec write` can still
/// create a brand-new mspec. Mirrors `pipeline::resolve_spec_path` but operates
/// directly on the repository's live corpus snapshot.
fn resolve_mutation_path(repo: &Repository<crate::ReadWrite>, spec_id: &str) -> std::path::PathBuf {
    let corpus_snapshot = repo.corpus();
    if let Some(sr) = corpus_snapshot.spec_by_id(spec_id) {
        return std::path::PathBuf::from(&sr.file_path);
    }
    let specs_dir = corpus_snapshot.specs_dir().to_string();
    resolve_existing_spec_path(&specs_dir, spec_id)
        .unwrap_or_else(|| std::path::Path::new(&specs_dir).join(format!("{}.mspec", spec_id)))
}

/// Derive the `FileKind` from a file extension.
///
/// Returns `FileKind::March` for `.march`, `FileKind::MarchTypes` for
/// `.mtypes`, and `FileKind::Mspec` for anything else (including `.mspec`).
///
/// P5-T2: replaces the former `path_is_mspec` predicate; all three kinds now
/// flow through the spec-access pipeline (`parse_str` + `lint_ast` + `format`).
fn file_kind_from_path(path: &std::path::Path) -> mast_lang_ast::FileKind {
    match path.extension().and_then(|e| e.to_str()) {
        Some("march") => mast_lang_ast::FileKind::March,
        Some("mtypes") => mast_lang_ast::FileKind::MarchTypes,
        _ => mast_lang_ast::FileKind::Mspec,
    }
}

/// Constructs an error-severity finding with no source position.
fn error_finding(message: String) -> Finding {
    Finding {
        severity: Severity::Error,
        message,
        ..Finding::default()
    }
}

/// Returns a short human-readable label for the first Write-barrier finding
/// in `findings`, used as the message for `ManagerError::ValidationFailed`.
///
/// P4-T2: the gate is `barrier() == Barrier::Write`, so the first message
/// from a Write-barrier finding is always meaningful. Falls back to a generic
/// string only when called with an empty slice (should not happen in practice).
fn describe_first_write_barrier_finding(findings: &[Finding]) -> String {
    findings
        .iter()
        .find(|f| f.code.barrier() == Barrier::Write)
        .map(|f| f.message.clone())
        .unwrap_or_else(|| "validation failed".to_string())
}

/// Extract `(expected, found)` from a baseline-mismatch rejection message.
///
/// Expected format (produced by the validate closure in `apply`):
/// `"baseline mismatch -- spec changed since read (expected <X>, found <Y>)"`
///
/// Falls back to `(msg.to_string(), String::new())` if the format is
/// unexpected (shouldn't happen for our own output, but must not panic).
fn parse_baseline_mismatch_msg(msg: &str) -> (String, String) {
    // Find "(expected " and ", found " and ")" delimiters.
    if let Some(start) = msg.find("(expected ") {
        let rest = &msg[start + "(expected ".len()..];
        if let Some(sep) = rest.find(", found ") {
            let expected = &rest[..sep];
            let after_sep = &rest[sep + ", found ".len()..];
            if let Some(end) = after_sep.rfind(')') {
                let found = &after_sep[..end];
                return (expected.to_string(), found.to_string());
            }
        }
    }
    (msg.to_string(), String::new())
}
