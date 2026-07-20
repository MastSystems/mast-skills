//! File-based `WritePersist` backend for the in-process `mast` binary.
//!
//! `FilePersistBackend` is the `cmd/mast` implementation of the
//! [`mast_schema::WritePersist`] seam (S7).  It mirrors the path taken by
//! `mast_manager_core::write::patch_spec`:
//!
//! 1. Load the corpus from disk to resolve the spec's file path and canonical
//!    text.
//! 2. Parse the spec text into a `SpecFile` (via `parse_spec_from_text`).
//! 3. Move the freshly-parsed `SpecFile` into a mutable local — this is the
//!    per-write transient.  On `Err` it is dropped before `pipeline_tail` is
//!    called, so nothing persists.
//! 4. Call `mutate(&mut sf)` — the `WritePersist` contract.
//! 5. On `Ok`: call `pipeline_tail` to format + lint + write canonical bytes
//!    (or return a dry-run preview).
//!
//! ## Atomicity (ATOMICITY DECISION — P2-T12)
//!
//! Atomicity comes from two levels:
//! - The manager Write-barrier gate: `mutate` returns `Err(GateError)` and
//!   `pipeline_tail` is never called, so the disk state is unchanged.
//! - `pipeline_tail`'s compare-and-swap + atomic write (manager-transact A3).
//!
//! ## Batch atomicity (P6-T1)
//!
//! `persist_batch` applies N masks to N fresh transients (one per op), then
//! delegates to `mast_manager_core::pipeline::batch_pipeline` which evaluates
//! the end-state barrier ONCE and writes all files atomically (one write lock,
//! temp-rename per file, full rollback on any failure).

use std::sync::Arc;

use mast_lang_ast::Ast;
use mast_manager_core::{
    patch::SpecFile,
    pipeline::{batch_pipeline, pipeline_tail, BatchItem, PipelineError},
    write::{
        create_spec as mc_create_spec, delete_spec as mc_delete_spec, parse_march_from_text,
        parse_mtypes_from_text, parse_spec_from_text, write_spec as mc_write_spec, SpecCreateKind,
    },
};
use mast_schema::{
    BatchPersistOp, BatchPersistOutcome, Finding, GateError, MarchMutateFn, MaskApply,
    MtypesMutateFn, PersistError, PersistOutcome, Severity, WritePersist,
};

/// File-based `WritePersist` implementation for the in-process `mast` binary.
///
/// Wraps the `mast-manager-core` `pipeline_tail` function.  Every `persist`
/// call is a self-contained load → parse → clone → mutate → pipeline_tail
/// cycle.
pub struct FilePersistBackend {
    /// Workspace root directory (the `--root` / current directory).
    root: String,
}

impl FilePersistBackend {
    pub fn new(root: impl Into<String>) -> Self {
        FilePersistBackend { root: root.into() }
    }

    /// Wrap in an `Arc<dyn WritePersist>` ready for injection into the
    /// GraphQL context via `request.data(persist)`.
    pub fn arc(root: impl Into<String>) -> Arc<dyn WritePersist> {
        Arc::new(FilePersistBackend::new(root))
    }
}

impl WritePersist for FilePersistBackend {
    fn persist(
        &self,
        spec_id: &str,
        base_fingerprint: Option<&str>,
        dry_run: bool,
        mutate: &dyn Fn(&mut SpecFile) -> Result<(), GateError>,
    ) -> Result<PersistOutcome, PersistError> {
        // ── Step 1: Load corpus + get spec's canonical text ──────────────────
        let (graph, _issues, root_str, specs_dir_str) =
            mast_lint::load_corpus_inputs(&self.root)
                .map_err(|e| PersistError::Other(format!("corpus load: {e}")))?;
        let corpus = mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str);

        let spec_record = corpus
            .spec_by_id(spec_id)
            .ok_or_else(|| PersistError::Other(format!("spec {spec_id:?} not found in corpus")))?;

        // Prefer the corpus's in-memory `formatted` text (avoids a second disk
        // read when load already slurped the bytes); fall back to disk if empty.
        let raw = if !spec_record.formatted.is_empty() {
            spec_record.formatted.clone()
        } else {
            std::fs::read_to_string(&spec_record.file_path)
                .map_err(|e| PersistError::Other(format!("read spec file: {e}")))?
        };

        // ── Step 2: Parse → Step 3: Move the parsed transient ───────────────
        // `pipeline_tail` is only called on Ok, so a GateError from `mutate`
        // discards `sf` here and leaves the disk state unchanged.
        let mut sf: SpecFile =
            parse_spec_from_text(&raw).map_err(|e| PersistError::Other(format!("parse: {e}")))?;

        // ── Step 4: Apply the mask mutation ──────────────────────────────────
        // Map GateError to PersistError::Gate so the typed variant code and
        // entry context survive to MutationRoot (HARD-2: code preservation).
        mutate(&mut sf).map_err(PersistError::Gate)?;

        // ── Step 5: pipeline_tail — lint + format + write (or dry-run) ──────
        match pipeline_tail(
            &self.root,
            spec_id,
            &Ast::Mspec(sf),
            false,
            false,
            base_fingerprint,
            dry_run,
        ) {
            Ok(result) => {
                let findings: Vec<Finding> = result
                    .warnings
                    .into_iter()
                    .map(lint_finding_to_wire)
                    .collect();
                Ok(PersistOutcome {
                    findings,
                    base_fingerprint: result.base_fingerprint,
                    canonical: result.canonical,
                })
            }
            Err(PipelineError::BaselineMismatch { expected, found }) => {
                Err(PersistError::BaselineMismatch { expected, found })
            }
            // POLISH-1: carry the real lint findings instead of collapsing to
            // `PersistError::Other(e.to_string())` which would lose the message.
            Err(PipelineError::Lint(lints)) => Err(PersistError::Lint(
                lints.into_iter().map(lint_finding_to_wire).collect(),
            )),
            Err(e) => Err(PersistError::Other(e.to_string())),
        }
    }

    fn write_spec(
        &self,
        spec_id: &str,
        content: &str,
        base_fingerprint: Option<&str>,
        run_link: bool,
    ) -> Result<Vec<Finding>, PersistError> {
        match mc_write_spec(
            &self.root,
            spec_id,
            content,
            Some(spec_id),
            run_link,
            false,
            base_fingerprint,
        ) {
            Ok(result) => {
                let warnings: Vec<Finding> = result
                    .warnings
                    .into_iter()
                    .filter(|f| f.severity != mast_lint::Severity::Error)
                    .map(lint_finding_to_wire)
                    .collect();
                Ok(warnings)
            }
            // CARD FIX-2: return the STRUCTURED variant (like the `persist*`
            // methods) so the resolver routes it through `MutationResult::mismatch`
            // and the CLI emits the R25 message via `render_cas_mismatch`. An
            // absent file carries `found = "missing"`, preserving the R25
            // `missing` token inside the compliant wording.
            Err(PipelineError::BaselineMismatch { expected, found }) => {
                Err(PersistError::BaselineMismatch { expected, found })
            }
            Err(PipelineError::Lint(lints)) => Err(PersistError::Lint(
                lints.into_iter().map(lint_finding_to_wire).collect(),
            )),
            // P3 (foreign-blind eval): a `--lint` write that rolls back on
            // post-write link errors used to collapse to the bare
            // `PipelineError::Display` string ("cross-spec link errors after
            // write; rolled back"), hiding the actual linker diagnostics —
            // recovering them required a plain write plus `lint check`.
            // Surface the blocking (error-severity) linker findings first,
            // then a trailing rollback notice, so the CLI renders the
            // diagnostics before the "rolled back" line.
            Err(PipelineError::LinkAfterWrite(link_results)) => {
                let mut wire: Vec<Finding> = link_results
                    .into_iter()
                    .filter(|f| f.severity == mast_lint::Severity::Error)
                    .map(|mut f| {
                        // Linker findings are attributed to a spec ID (or a
                        // source file for parse-level failures); prefix it so
                        // the rendered line names WHERE the error lives, the
                        // way `mast lint check` output does.
                        if !f.spec_id.is_empty() {
                            f.message = format!("{}: {}", f.spec_id, f.message);
                        } else if !f.file.is_empty() {
                            f.message = format!("{}: {}", f.file, f.message);
                        }
                        lint_finding_to_wire(f)
                    })
                    .collect();
                wire.push(Finding::gate_error(
                    "gate/link-after-write",
                    "cross-spec link errors after write; rolled back",
                ));
                Err(PersistError::Lint(wire))
            }
            Err(e) => Err(PersistError::Other(e.to_string())),
        }
    }

    fn create_spec(
        &self,
        spec_id: &str,
        title: &str,
        status: Option<&str>,
        kind: Option<&str>,
    ) -> Result<(), String> {
        let kind = parse_kind(kind).ok_or_else(|| {
            format!(
                "unknown kind {:?} — expected one of: mspec, march, mtypes",
                kind.unwrap_or("")
            )
        })?;
        let status_str = status.unwrap_or("pending");
        mc_create_spec(&self.root, spec_id, title, status_str, kind).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn delete_spec(&self, spec_id: &str) -> Result<(), String> {
        mc_delete_spec(&self.root, spec_id, true).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn persist_march(
        &self,
        spec_id: &str,
        base_fingerprint: Option<&str>,
        dry_run: bool,
        mutate: &MarchMutateFn<'_>,
    ) -> Result<PersistOutcome, PersistError> {
        // ── Step 1: Load corpus + get march's canonical text ─────────────────
        // `.march` files ingest as Domain nodes (NodeId::domain), NOT as
        // NodeId::spec — so `spec_by_id` always returns None for them.
        // Use `domain_by_id` which resolves via the L6 Domain node (BUGFIX-1).
        let (graph, _issues, root_str, specs_dir_str) =
            mast_lint::load_corpus_inputs(&self.root)
                .map_err(|e| PersistError::Other(format!("corpus load: {e}")))?;
        let corpus = mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str);

        let domain_data = corpus
            .domain_by_id(spec_id)
            .ok_or_else(|| PersistError::Other(format!("march {spec_id:?} not found in corpus")))?;

        let raw = if !domain_data.formatted.is_empty() {
            domain_data.formatted.clone()
        } else {
            std::fs::read_to_string(&domain_data.file_path)
                .map_err(|e| PersistError::Other(format!("read march file: {e}")))?
        };

        // ── Step 2: Parse into MarchFile transient ───────────────────────────
        let mut mf =
            parse_march_from_text(&raw).map_err(|e| PersistError::Other(format!("parse: {e}")))?;

        // ── Step 3: Apply the march mask mutation ─────────────────────────────
        mutate(&mut mf).map_err(PersistError::Gate)?;

        // ── Step 4: pipeline_tail — lint + format + write (or dry-run) ──────
        match pipeline_tail(
            &self.root,
            spec_id,
            &Ast::March(mf),
            false,
            false,
            base_fingerprint,
            dry_run,
        ) {
            Ok(result) => {
                let findings: Vec<Finding> = result
                    .warnings
                    .into_iter()
                    .map(lint_finding_to_wire)
                    .collect();
                Ok(PersistOutcome {
                    findings,
                    base_fingerprint: result.base_fingerprint,
                    canonical: result.canonical,
                })
            }
            Err(PipelineError::BaselineMismatch { expected, found }) => {
                Err(PersistError::BaselineMismatch { expected, found })
            }
            // POLISH-1: carry the real lint findings (march path).
            Err(PipelineError::Lint(lints)) => Err(PersistError::Lint(
                lints.into_iter().map(lint_finding_to_wire).collect(),
            )),
            Err(e) => Err(PersistError::Other(e.to_string())),
        }
    }

    fn persist_mtypes(
        &self,
        spec_id: &str,
        base_fingerprint: Option<&str>,
        dry_run: bool,
        mutate: &MtypesMutateFn<'_>,
    ) -> Result<PersistOutcome, PersistError> {
        // ── Step 1: Load corpus + get mtypes's canonical text ────────────────
        // `.mtypes` files ingest as EdgeType/ComponentType nodes (project-global,
        // no Domain root node) — so `spec_by_id` always returns None for them.
        // Use `vocab_file_by_id` which resolves via the vocab_file_index populated
        // by `ingest_vocab` at corpus-build time (BUGFIX-1).
        let (graph, _issues, root_str, specs_dir_str) =
            mast_lint::load_corpus_inputs(&self.root)
                .map_err(|e| PersistError::Other(format!("corpus load: {e}")))?;
        let corpus = mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str);

        let (file_path, formatted) = corpus.vocab_file_by_id(spec_id).ok_or_else(|| {
            PersistError::Other(format!("mtypes {spec_id:?} not found in corpus"))
        })?;

        let raw = if !formatted.is_empty() {
            formatted
        } else {
            std::fs::read_to_string(&file_path)
                .map_err(|e| PersistError::Other(format!("read mtypes file: {e}")))?
        };

        // ── Step 2: Parse into MtypesFile transient ──────────────────────────
        let mut mf =
            parse_mtypes_from_text(&raw).map_err(|e| PersistError::Other(format!("parse: {e}")))?;

        // ── Step 3: Apply the mtypes mask mutation ────────────────────────────
        mutate(&mut mf).map_err(PersistError::Gate)?;

        // ── Step 4: pipeline_tail — lint + format + write (or dry-run) ──────
        match pipeline_tail(
            &self.root,
            spec_id,
            &Ast::MarchTypes(mf),
            false,
            false,
            base_fingerprint,
            dry_run,
        ) {
            Ok(result) => {
                let findings: Vec<Finding> = result
                    .warnings
                    .into_iter()
                    .map(lint_finding_to_wire)
                    .collect();
                Ok(PersistOutcome {
                    findings,
                    base_fingerprint: result.base_fingerprint,
                    canonical: result.canonical,
                })
            }
            Err(PipelineError::BaselineMismatch { expected, found }) => {
                Err(PersistError::BaselineMismatch { expected, found })
            }
            // POLISH-1: carry the real lint findings (mtypes path).
            Err(PipelineError::Lint(lints)) => Err(PersistError::Lint(
                lints.into_iter().map(lint_finding_to_wire).collect(),
            )),
            Err(e) => Err(PersistError::Other(e.to_string())),
        }
    }

    fn persist_batch(
        &self,
        ops: Vec<BatchPersistOp>,
        dry_run: bool,
        allow_breaking: bool,
    ) -> Result<BatchPersistOutcome, PersistError> {
        // ── Step 1: Load corpus (shared for all ops) ──────────────────────────
        let (graph, _issues, root_str, specs_dir_str) =
            mast_lint::load_corpus_inputs(&self.root)
                .map_err(|e| PersistError::Other(format!("corpus load: {e}")))?;
        let corpus = mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str);

        // ── Step 2: Parse + apply mask for each op ────────────────────────────
        // Collect BatchItems (spec_id + post-mask SpecFile). Gate errors from
        // mask application reject the whole batch immediately (atomicity: no
        // items are written if any mask fails).
        let mut batch_items: Vec<BatchItem> = Vec::with_capacity(ops.len());

        for op in ops {
            let spec_id = op.selector.spec_id.clone();

            let spec_record = corpus.spec_by_id(&spec_id).ok_or_else(|| {
                PersistError::Other(format!("spec {spec_id:?} not found in corpus"))
            })?;

            let raw = if !spec_record.formatted.is_empty() {
                spec_record.formatted.clone()
            } else {
                std::fs::read_to_string(&spec_record.file_path)
                    .map_err(|e| PersistError::Other(format!("read spec {spec_id:?}: {e}")))?
            };

            let mut sf: SpecFile = parse_spec_from_text(&raw)
                .map_err(|e| PersistError::Other(format!("parse {spec_id:?}: {e}")))?;

            // Apply the mask. Gate error → reject whole batch (atomicity).
            op.mask.apply_all(&mut sf).map_err(PersistError::Gate)?;

            batch_items.push(BatchItem { spec_id, sf });
        }

        // ── Step 3+: Delegate to batch_pipeline ──────────────────────────────
        //
        // batch_pipeline handles: per-file lint, end-state barrier gate ONCE,
        // dry-run previews, and atomic multi-file write with rollback (P6-T1).
        match batch_pipeline(&self.root, batch_items, dry_run, allow_breaking) {
            Ok(result) => {
                let findings: Vec<Finding> = result
                    .warnings
                    .into_iter()
                    .map(lint_finding_to_wire)
                    .collect();
                if dry_run {
                    Ok(BatchPersistOutcome::DryRun {
                        previews: result.previews,
                        findings,
                    })
                } else {
                    Ok(BatchPersistOutcome::Committed { findings })
                }
            }
            Err(PipelineError::Lint(lints)) => {
                // POLISH-1: carry the real lint findings instead of collapsing
                // to the generic "batch rejected: <first message>" string.
                Err(PersistError::Lint(
                    lints.into_iter().map(lint_finding_to_wire).collect(),
                ))
            }
            Err(e) => Err(PersistError::Other(e.to_string())),
        }
    }
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn lint_finding_to_wire(f: mast_lint::Result) -> Finding {
    let severity = match f.severity {
        mast_lint::Severity::Error => Severity::Error,
        mast_lint::Severity::Warning => Severity::Warning,
        mast_lint::Severity::Info => Severity::Info,
    };
    Finding {
        code: f.code.to_string(),
        severity,
        line: f.pos.line as i32,
        col: f.pos.col as i32,
        message: f.message,
        entry: None,
    }
}

/// Parse a kind string to [`SpecCreateKind`].
fn parse_kind(kind: Option<&str>) -> Option<SpecCreateKind> {
    match kind.unwrap_or("mspec") {
        "mspec" => Some(SpecCreateKind::Mspec),
        "march" => Some(SpecCreateKind::March),
        "mtypes" => Some(SpecCreateKind::Mtypes),
        _ => None,
    }
}

// ─── POLISH-1 lint-gate finding surface test ─────────────────────────────────
//
// When `pipeline_tail` rejects a spec with a per-file lint error (e.g. a rule
// that is missing a status chip), the `FilePersistBackend::persist` method
// MUST surface the real lint finding message — not the collapsed `"lint error"`
// string that `PipelineError::Lint.to_string()` previously produced.
//
// The test mutates a staged spec via the `persist` closure, injecting a rule
// with `Lifecycle::Unset` (= no chip).  `pipeline_tail` runs the per-file
// linter on the resulting AST and returns `PipelineError::Lint(findings)`;
// the backend MUST propagate the findings so the message contains
// "rule is missing a status chip".
#[cfg(test)]
mod lint_gate_finding_surface {
    use super::FilePersistBackend;
    use mast_lang_ast::{Lifecycle, Pos, Range, Rule, RuleId};
    use mast_lang_testutil::{write_file, TempProject};
    use mast_schema::{PersistError, WritePersist};

    fn spec_content(spec_id: &str) -> String {
        format!(
            concat!(
                "lang: mast/2\n",
                "spec: {}\n",
                "title: Test Spec\n",
                "status: active\n",
                "version: 1\n",
                "\n",
                "Rule R1 [active]\n",
                "  Given something exists\n",
                "  Then it works\n",
                "    open: tbd\n",
            ),
            spec_id
        )
    }

    /// A lint-gate rejection MUST surface the real lint finding message, not
    /// the collapsed `"lint error"` string.  The finding message MUST contain
    /// "rule is missing a status chip" (emitted by `check_rule_status` for
    /// `Lifecycle::Unset`).  The spec file on disk MUST be unchanged.
    #[test]
    fn persist_lint_gate_rejection_surfaces_real_finding() {
        let proj = TempProject::new();
        let spec_id = "lint-gate-test";
        write_file(&proj.path, "lint-gate-test.mspec", &spec_content(spec_id));
        let before =
            std::fs::read_to_string(std::path::Path::new(&proj.path).join("lint-gate-test.mspec"))
                .expect("spec file must exist");

        let backend = FilePersistBackend::new(&proj.path);

        // The mutate fn appends a new rule with no chip (Lifecycle::Unset),
        // which will pass the GateError check (the closure returns Ok) but
        // will cause `pipeline_tail` to return PipelineError::Lint.
        let result = backend.persist(spec_id, None, false, &|sf| {
            sf.rules.push(Rule {
                rule_id: RuleId::new(2),
                name_suffix: None,
                rule_id_pos: Pos::default(),
                rule_id_range: Range::default(),
                rule_status: Lifecycle::Unset, // no chip — triggers MissingRuleStatusChip
                anchors: vec![],
                bindings: vec![],
                rule_stat_pos: Pos::default(),
                cites: vec![],
                cites_pos: None,
                given: vec![],
                when: vec![],
                then: vec![],
                given_pos: Pos::default(),
                when_pos: Pos::default(),
                then_pos: Pos::default(),
                constraints: vec![],
                open_markers: vec![],
            });
            Ok(())
        });

        // MUST fail (lint gate rejection)
        assert!(
            result.is_err(),
            "persist MUST return Err when lint rejects the mutated spec"
        );

        // MUST carry the real finding message, not the collapsed "lint error"
        match result.unwrap_err() {
            PersistError::Lint(findings) => {
                let messages: Vec<&str> = findings.iter().map(|f| f.message.as_str()).collect();
                let any_real_message = messages
                    .iter()
                    .any(|m| m.contains("rule is missing a status chip"));
                assert!(
                    any_real_message,
                    "PersistError::Lint MUST carry the real finding message; got: {:?}",
                    messages
                );
            }
            PersistError::Other(msg) => {
                panic!(
                    "lint-gate rejection MUST NOT collapse to PersistError::Other; got: {:?}",
                    msg
                );
            }
            other => {
                panic!(
                    "unexpected PersistError variant for lint-gate rejection: {:?}",
                    other
                );
            }
        }

        // MUST leave the file unchanged (no bytes written on lint failure)
        let after =
            std::fs::read_to_string(std::path::Path::new(&proj.path).join("lint-gate-test.mspec"))
                .expect("spec file must still exist");
        assert_eq!(
            before, after,
            "spec file MUST be byte-identical to pre-patch content after lint-gate rejection"
        );
    }
}

// ─── BUGFIX-1 e2e tests ───────────────────────────────────────────────────────
//
// These tests drive `FilePersistBackend::persist_march` and `persist_mtypes`
// with a real temp corpus (file on disk → load → corpus → resolve → pipeline_tail
// → bytes land).  Before the fix both paths returned
// "spec not found in corpus" because `spec_by_id` indexes only `.mspec` nodes.
#[cfg(test)]
mod march_write_e2e {
    use super::FilePersistBackend;
    use mast_lang_testutil::{write_file, TempProject};
    use mast_schema::WritePersist;

    fn valid_march(spec_id: &str) -> String {
        format!(
            "lang: march/1\nspec: {spec_id}\ntitle: Demo Arch\nstatus: pending\nversion: 1\n\nEdges\n"
        )
    }

    fn valid_mtypes(spec_id: &str) -> String {
        format!(
            "lang: mtypes/1\nspec: {spec_id}\ntitle: Demo Types\nstatus: pending\nversion: 1\n\nEdgeTypes\n"
        )
    }

    /// `persist_march` resolves the `.march` file via `domain_by_id` (not
    /// `spec_by_id`) and writes canonical bytes to disk (BUGFIX-1).
    #[test]
    fn persist_march_writes_bytes_to_disk() {
        let proj = TempProject::new();
        let spec_id = "demo-arch";
        let content = valid_march(spec_id);
        write_file(&proj.path, "demo-arch.march", &content);

        let backend = FilePersistBackend::new(&proj.path);
        let result = backend.persist_march(spec_id, None, false, &|_mf| Ok(()));

        match result {
            Ok(outcome) => {
                assert!(
                    outcome.canonical.is_none(),
                    "committed march write must return canonical=None"
                );
                assert!(
                    std::path::Path::new(&proj.path)
                        .join("demo-arch.march")
                        .exists(),
                    "demo-arch.march must exist after persist_march"
                );
            }
            Err(e) => panic!("persist_march must succeed for a valid .march file; got: {e:?}"),
        }
    }

    /// `persist_mtypes` resolves the `.mtypes` file via `vocab_file_by_id`
    /// (not `spec_by_id`) and writes canonical bytes to disk (BUGFIX-1).
    #[test]
    fn persist_mtypes_writes_bytes_to_disk() {
        let proj = TempProject::new();
        let spec_id = "demo-types";
        let content = valid_mtypes(spec_id);
        write_file(&proj.path, "demo-types.mtypes", &content);

        let backend = FilePersistBackend::new(&proj.path);
        let result = backend.persist_mtypes(spec_id, None, false, &|_mf| Ok(()));

        match result {
            Ok(outcome) => {
                assert!(
                    outcome.canonical.is_none(),
                    "committed mtypes write must return canonical=None"
                );
                assert!(
                    std::path::Path::new(&proj.path)
                        .join("demo-types.mtypes")
                        .exists(),
                    "demo-types.mtypes must exist after persist_mtypes"
                );
            }
            Err(e) => panic!("persist_mtypes must succeed for a valid .mtypes file; got: {e:?}"),
        }
    }
}
