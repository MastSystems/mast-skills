//! Integration tests for the manager crate.
//!
//! Tests cover: apply() pipeline success and failure, evolution constraints
//! (ratchet, version monotonicity, status transitions), Repository access
//! control, and downgrade semantics.

// ── Submodules ────────────────────────────────────────────────────────────────

mod barrier_gate;
mod create_spec;
mod march_write;
mod patch_batch;

// ── Compile-fail tests ────────────────────────────────────────────────────────

#[test]
fn compile_fail_readonly_cannot_call_persist() {
    // manager-layer R4 `not_on_read_only`: Repository<ReadOnly> must not
    // expose `persist_mutation`. The trybuild harness verifies this at the
    // type-check level without running the code.
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/compile_fail/readonly_apply.rs");
}

use mast_lang_ast::Lifecycle;
use mast_lang_testutil::{write_file, TempProject};
use mast_lint_export::{FindingCode, Result as Finding, Severity};
use mast_manager::{
    apply, Manager, ManagerError, Mutation, MutationOutcome, OrgPolicy, ReadOnly, ReadWrite,
    Repository,
};
use mast_store::{Corpus, Indexed};
use std::sync::Arc;

// ── Test helpers ──────────────────────────────────────────────────────────────

fn load_corpus(proj: &TempProject) -> Corpus<Indexed> {
    let (graph, _issues, root_str, specs_dir_str) =
        mast_lint::load_corpus_inputs(&proj.path).expect("load corpus inputs");
    Corpus::from_specs(&graph, &root_str, &specs_dir_str)
}

fn make_repo(corpus: Corpus<Indexed>, root: &str) -> Repository<ReadWrite> {
    Repository::new(Arc::new(corpus), root)
}

/// A no-op manager that returns no findings.
struct NoOpManager;

impl Manager for NoOpManager {
    type Entity = ();

    fn business_rules(&self, _mutation: &Mutation<()>, _corpus: &Corpus<Indexed>) -> Vec<Finding> {
        vec![]
    }
}

/// A manager that always emits one error finding.
struct AlwaysErrorManager;

impl Manager for AlwaysErrorManager {
    type Entity = ();

    fn business_rules(&self, _mutation: &Mutation<()>, _corpus: &Corpus<Indexed>) -> Vec<Finding> {
        vec![Finding {
            severity: Severity::Error,
            message: "business rule violation".to_string(),
            ..Finding::default()
        }]
    }
}

/// A manager that always emits one warning finding.
///
/// Uses `FindingCode::TargetConflict` (`Barrier::Report`) so that the warning
/// surfaces in the outcome without blocking the write gate.  After P4-T2 the
/// gate is `∃ finding barrier==Write`; a `(Warning, Report)` finding is
/// pass-through, which is exactly what this manager is meant to test.
struct AlwaysWarnManager;

impl Manager for AlwaysWarnManager {
    type Entity = ();

    fn business_rules(&self, _mutation: &Mutation<()>, _corpus: &Corpus<Indexed>) -> Vec<Finding> {
        vec![Finding {
            severity: Severity::Warning,
            code: FindingCode::TargetConflict,
            message: "business rule warning".to_string(),
            ..Finding::default()
        }]
    }
}

/// An org policy that always fails.
struct AlwaysFailPolicy;

impl OrgPolicy for AlwaysFailPolicy {
    fn name(&self) -> &str {
        "always-fail"
    }

    fn check(&self, _mutation: &Mutation<()>, _corpus: &Corpus<Indexed>) -> Vec<Finding> {
        vec![Finding {
            severity: Severity::Error,
            message: "policy always fails".to_string(),
            ..Finding::default()
        }]
    }
}

/// An org policy that always passes.
struct AlwaysPassPolicy;

impl OrgPolicy for AlwaysPassPolicy {
    fn name(&self) -> &str {
        "always-pass"
    }

    fn check(&self, _mutation: &Mutation<()>, _corpus: &Corpus<Indexed>) -> Vec<Finding> {
        vec![]
    }
}

// ── Test 1: apply() with valid mutation + passing org policy → Applied ────────

#[tokio::test]
async fn apply_with_valid_mutation_returns_applied() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: draft\nversion: 1\n",
    );

    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    let mutation: Mutation<()> = Mutation::new("alpha");
    let policies: Vec<Box<dyn OrgPolicy>> = vec![Box::new(AlwaysPassPolicy)];

    let result = apply(&repo, mutation, &NoOpManager, &policies).await;
    let outcome = result.expect("apply should succeed");

    match outcome {
        MutationOutcome::Applied { findings } => {
            assert!(findings.is_empty(), "no findings expected");
        }
        MutationOutcome::DryRun { .. } => panic!("unexpected DryRun outcome"),
    }
}

// ── Test 2: apply() with failing org policy → ValidationFailed ───────────────

#[tokio::test]
async fn apply_with_failing_policy_returns_validation_failed() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "beta.mspec",
        "lang: mast/2\nspec: beta\ntitle: Beta\nstatus: draft\nversion: 1\n",
    );

    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    let mutation: Mutation<()> = Mutation::new("beta");
    let policies: Vec<Box<dyn OrgPolicy>> = vec![Box::new(AlwaysFailPolicy)];

    let result = apply(&repo, mutation, &NoOpManager, &policies).await;
    match result {
        Err(ManagerError::ValidationFailed { message, .. }) => {
            assert!(
                message.contains("policy always fails"),
                "expected policy failure message, got: {message}"
            );
        }
        Err(other) => panic!("expected ValidationFailed, got: {other}"),
        Ok(_) => panic!("expected Err(ValidationFailed), got Ok"),
    }
}

// ── Test 3: Evolution ratchet — active→new transition rejected ────────────────

#[tokio::test]
async fn evolution_status_ratchet_rejects_illegal_transition() {
    let proj = TempProject::new();
    // Create a spec that is currently `active`.
    write_file(
        &proj.path,
        "gamma.mspec",
        "lang: mast/2\nspec: gamma\ntitle: Gamma\nstatus: active\nversion: 1\n\n\
         Rule R1 [active $gamma_impl]\n  Given something\n  Then it holds\n    MUST do: something\n\n\
         Targets\n  $gamma_impl @file=src/gamma.rs\n",
    );

    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    // Propose an illegal status regression: active → pending
    let mut mutation: Mutation<()> = Mutation::new("gamma");
    mutation.status = Some(Lifecycle::Pending);

    let policies: Vec<Box<dyn OrgPolicy>> = vec![];
    let result = apply(&repo, mutation, &NoOpManager, &policies).await;
    match result {
        Err(ManagerError::ValidationFailed { message, .. }) => {
            assert!(
                message.contains("status transition"),
                "expected a status-transition error message, got: {message}"
            );
        }
        Err(other) => panic!("expected ValidationFailed, got: {other}"),
        Ok(_) => panic!("expected Err(ValidationFailed) for illegal active->new transition"),
    }
}

// ── Test 4: Evolution version monotonicity — version ≤ current rejected ───────

#[tokio::test]
async fn evolution_version_monotonicity_rejects_downgrade() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "delta.mspec",
        "lang: mast/2\nspec: delta\ntitle: Delta\nstatus: pending\nversion: 5\n",
    );

    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    // Propose a version downgrade: current is 5, propose 3
    let mut mutation: Mutation<()> = Mutation::new("delta");
    mutation.version = Some(3);

    let policies: Vec<Box<dyn OrgPolicy>> = vec![];
    let result = apply(&repo, mutation, &NoOpManager, &policies).await;
    match result {
        Err(ManagerError::ValidationFailed { message, .. }) => {
            assert!(
                message.contains("version monotonicity"),
                "expected a version monotonicity error message, got: {message}"
            );
        }
        Err(other) => panic!("expected ValidationFailed, got: {other}"),
        Ok(_) => panic!("expected Err(ValidationFailed) for version downgrade"),
    }
}

// ── Test 5: Downgrade Repository<ReadWrite> to Repository<ReadOnly> compiles ─

#[test]
fn downgrade_to_read_only_compiles() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "epsilon.mspec",
        "lang: mast/2\nspec: epsilon\ntitle: Epsilon\nstatus: draft\nversion: 1\n",
    );

    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let rw_repo: Repository<ReadWrite> = make_repo(corpus, &root);

    // Downgrade: this MUST compile (R5 `reader_method`).
    let ro_repo: Repository<ReadOnly> = rw_repo.reader();

    // ReadOnly handle can still read specs.
    let specs = ro_repo.list_specs();
    assert_eq!(specs.len(), 1, "should see one spec via read-only handle");
    assert_eq!(specs[0].spec_id.as_str(), "epsilon");
}

// ── Test 6: Warnings pass through on successful apply ─────────────────────────

#[tokio::test]
async fn apply_passes_warnings_through_on_success() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "zeta.mspec",
        "lang: mast/2\nspec: zeta\ntitle: Zeta\nstatus: draft\nversion: 1\n",
    );

    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    let mutation: Mutation<()> = Mutation::new("zeta");
    let policies: Vec<Box<dyn OrgPolicy>> = vec![];

    let result = apply(&repo, mutation, &AlwaysWarnManager, &policies).await;
    let outcome = result.expect("apply should succeed");

    match outcome {
        MutationOutcome::Applied { findings } => {
            assert_eq!(findings.len(), 1, "expected one warning finding");
            assert_eq!(findings[0].severity, Severity::Warning);
        }
        MutationOutcome::DryRun { .. } => panic!("unexpected DryRun outcome"),
    }
}

// ── Test 7: business_rules error blocks persistence ───────────────────────────

#[tokio::test]
async fn business_rules_error_causes_validation_failed() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "eta.mspec",
        "lang: mast/2\nspec: eta\ntitle: Eta\nstatus: draft\nversion: 1\n",
    );

    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    let mutation: Mutation<()> = Mutation::new("eta");
    let policies: Vec<Box<dyn OrgPolicy>> = vec![];

    let result = apply(&repo, mutation, &AlwaysErrorManager, &policies).await;
    match result {
        Err(ManagerError::ValidationFailed { message, .. }) => {
            assert!(
                message.contains("business rule violation"),
                "expected business rule violation message, got: {message}"
            );
        }
        Err(other) => panic!("expected ValidationFailed, got: {other}"),
        Ok(_) => panic!("expected Err(ValidationFailed) from AlwaysErrorManager"),
    }
}

// ── Test 8: Equal version is allowed (R18 `equal_allowed`) ───────────────────

#[tokio::test]
async fn evolution_equal_version_is_allowed() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "theta.mspec",
        "lang: mast/2\nspec: theta\ntitle: Theta\nstatus: pending\nversion: 3\n",
    );

    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    // Propose the same version — should be allowed.
    let mut mutation: Mutation<()> = Mutation::new("theta");
    mutation.version = Some(3);

    let policies: Vec<Box<dyn OrgPolicy>> = vec![];
    let result = apply(&repo, mutation, &NoOpManager, &policies).await;
    let outcome = result.expect("apply should return Ok");

    match outcome {
        MutationOutcome::Applied { .. } => {} // expected
        MutationOutcome::DryRun { .. } => panic!("unexpected DryRun outcome"),
    }
}

// ── R11 `wraps_spec_access`: content runs through parse → lint → format ───────

/// A content mutation whose text fails to parse (here a `Targets` block
/// misplaced after the rules section, which strands the trailing rule) MUST be
/// rejected by the gate — not persisted verbatim. Regression for the daemon
/// write path silently landing a parse-broken, rule-dropped spec with success.
#[tokio::test]
async fn apply_rejects_content_with_parse_error() {
    let proj = TempProject::new();
    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    let mut mutation: Mutation<()> = Mutation::new("stranded");
    mutation.content = Some(
        "spec: stranded\ntitle: Stranded\nstatus: active\nversion: 1\n\n\
         Invariant I1\n  the system MUST stay consistent\n\n\
         Targets\n  $foo @file=src/foo.rs\n\n\
         Rule R1 [active $foo]\n  Given a request arrives\n  Then the system MUST respond\n"
            .to_string(),
    );

    let policies: Vec<Box<dyn OrgPolicy>> = vec![];
    let result = apply(&repo, mutation, &NoOpManager, &policies).await;
    match result {
        Err(ManagerError::ValidationFailed { message, .. }) => {
            assert!(
                message.contains("after last production"),
                "expected a parse-error message, got: {message}"
            );
        }
        Err(other) => panic!("expected ValidationFailed, got: {other}"),
        Ok(_) => panic!("expected Err(ValidationFailed) for unparseable content"),
    }

    assert!(
        !std::path::PathBuf::from(&root)
            .join("stranded.mspec")
            .exists(),
        "no file may be persisted when the content fails to parse"
    );
}

/// A content mutation that parses cleanly but fails a per-file lint check
/// (an `active` spec with zero rules) MUST be rejected. Proves `apply` now runs
/// the same per-file lint as the in-process `write_spec` pipeline, closing the
/// "spec write != lint check" gap (manager-layer R11 `wraps_spec_access`).
#[tokio::test]
async fn apply_rejects_rule_less_active_content() {
    let proj = TempProject::new();
    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    let mut mutation: Mutation<()> = Mutation::new("empty-active");
    mutation.content =
        Some("spec: empty-active\ntitle: Empty\nstatus: active\nversion: 1\n".to_string());

    let policies: Vec<Box<dyn OrgPolicy>> = vec![];
    let result = apply(&repo, mutation, &NoOpManager, &policies).await;
    match result {
        Err(ManagerError::ValidationFailed { message, .. }) => {
            assert!(
                message.contains("at least 1 rule"),
                "expected the per-file completeness error, got: {message}"
            );
        }
        Err(other) => panic!("expected ValidationFailed, got: {other}"),
        Ok(_) => panic!("expected Err(ValidationFailed) for a rule-less active spec"),
    }
}

/// Valid but non-canonical content MUST be reformatted before it lands on disk
/// (manager-layer R11 `wraps_spec_access` + lang-format `invariant.idempotent`).
#[tokio::test]
async fn apply_persists_canonical_content() {
    let proj = TempProject::new();
    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    // Extra blank lines and trailing whitespace are non-canonical; the
    // formatter normalizes them away.  Use `draft` status (no rules required,
    // no `NewSpecMissingOpenMarkers` warning) so the content is lint-clean under
    // the P4-T2 gate (`∃ barrier==Write` blocks).
    let mut mutation: Mutation<()> = Mutation::new("formatme");
    mutation.content =
        Some("spec: formatme\ntitle: Format Me\nstatus: draft\nversion: 1\n\n\n\n".to_string());

    let policies: Vec<Box<dyn OrgPolicy>> = vec![];
    let result = apply(&repo, mutation, &NoOpManager, &policies).await;
    result.expect("apply should succeed for valid content");

    let on_disk = std::fs::read_to_string(std::path::PathBuf::from(&root).join("formatme.mspec"))
        .expect("file should be written");
    let expected = {
        let buf = mast_lang_ast::AsciiBuffer::parse(on_disk.clone()).expect("ascii");
        let (sf, errs) = mast_lang_parser::parse(&buf);
        assert!(errs.is_empty(), "persisted file must parse clean: {errs:?}");
        mast_lang_format::format_spec(&sf)
    };
    assert_eq!(
        on_disk, expected,
        "persisted content must be canonically formatted"
    );
}

/// With `run_link` set, a content mutation that introduces a cross-spec link
/// error (here a `Depends on` a spec that does not exist) MUST be rolled back —
/// matching the in-process `spec write --lint` write-then-check-then-rollback
/// path (manager-layer R11 `wraps_spec_access`, link half).
#[tokio::test]
async fn apply_run_link_rolls_back_on_cross_spec_error() {
    let proj = TempProject::new();
    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    // Parses clean and is per-file lint clean (a `new` spec needs no rules), but
    // imports a spec that does not exist → linker missing-dependency error.
    let mut mutation: Mutation<()> = Mutation::new("needs-ghost");
    mutation.content = Some(
        "spec: needs-ghost\ntitle: Needs Ghost\nstatus: pending\nversion: 1\n\nDepends on\n  ghost >= 1\n"
            .to_string(),
    );
    mutation.run_link = true;

    let policies: Vec<Box<dyn OrgPolicy>> = vec![];
    let result = apply(&repo, mutation, &NoOpManager, &policies).await;
    assert!(
        result.is_err(),
        "expected the write to be rejected on a cross-spec link error"
    );
    assert!(
        !std::path::PathBuf::from(&root)
            .join("needs-ghost.mspec")
            .exists(),
        "the write must be rolled back when the post-write link check fails"
    );
}

/// Without `run_link`, the same cross-spec link error does not block the write
/// (last-writer-wins) — the post-write link check is strictly opt-in, matching
/// `spec write` defaulting to no `--lint`.
#[tokio::test]
async fn apply_without_run_link_persists_despite_cross_spec_error() {
    let proj = TempProject::new();
    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    let mut mutation: Mutation<()> = Mutation::new("needs-ghost");
    mutation.content = Some(
        "spec: needs-ghost\ntitle: Needs Ghost\nstatus: pending\nversion: 1\n\nDepends on\n  ghost >= 1\n"
            .to_string(),
    );
    // run_link defaults to false.

    let policies: Vec<Box<dyn OrgPolicy>> = vec![];
    let result = apply(&repo, mutation, &NoOpManager, &policies).await;
    result.expect("apply should persist when run_link is off");
    assert!(
        std::path::PathBuf::from(&root)
            .join("needs-ghost.mspec")
            .exists(),
        "the spec must be persisted when the post-write link check is not requested"
    );
}

// ── DryRun seam (manager-layer R26 `dry_run_seam`) ───────────────────────────

/// A dry-run `apply` MUST run the full pipeline up to the gate and return the
/// would-be result (canonical bytes, findings, on-disk fingerprint) WITHOUT
/// persisting anything — the file on disk stays byte-identical.
#[tokio::test]
async fn apply_dry_run_returns_preview_and_leaves_disk_unchanged() {
    let proj = TempProject::new();
    let original = "lang: mast/2\nspec: drytest\ntitle: Dry Test\nstatus: draft\nversion: 1\n";
    write_file(&proj.path, "drytest.mspec", original);

    let on_disk_before =
        std::fs::read(std::path::Path::new(&proj.path).join("drytest.mspec")).expect("read before");
    let fp_before = mast_internal_utils::content_fingerprint(&on_disk_before);

    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    // A meaningfully different (and non-canonical) content payload so that an
    // accidental write would be observable on disk.  Use `draft` status with no
    // rules to avoid Warning-tier Write-barrier per-file findings that now block
    // under the P4-T2 gate (`∃ barrier==Write`).
    // Specifically: `pending` + rules-without-open-markers triggers
    // `NewSpecMissingOpenMarkers` (Warning, Write), and `open:` markers trigger
    // `OpenMarker` (Warning, Write) — both block under P4-T2.  `draft` has no
    // completeness requirements and keeps the test focused on the DryRun seam.
    let mut mutation: Mutation<()> = Mutation::new("drytest");
    mutation.content =
        Some("spec: drytest\ntitle: Dry Test Updated\nstatus: draft\nversion: 2\n\n\n".to_string());
    mutation.dry_run = true;

    let policies: Vec<Box<dyn OrgPolicy>> = vec![];
    let outcome = apply(&repo, mutation, &NoOpManager, &policies)
        .await
        .expect("dry-run apply should succeed for valid content");

    match outcome {
        MutationOutcome::DryRun {
            canonical,
            findings: _,
            base_fingerprint,
        } => {
            // The canonical preview is the formatter's output for the new
            // content — not the raw payload (idempotency law).
            let canonical = canonical.expect("dry-run must return canonical bytes for content");
            let expected = {
                let buf = mast_lang_ast::AsciiBuffer::parse(canonical.clone()).expect("ascii");
                let (sf, errs) = mast_lang_parser::parse(&buf);
                assert!(
                    errs.is_empty(),
                    "canonical preview must parse clean: {errs:?}"
                );
                mast_lang_format::format_spec(&sf)
            };
            assert_eq!(canonical, expected, "preview must be canonically formatted");
            assert!(
                canonical.contains("Dry Test Updated"),
                "preview must reflect the proposed change, got: {canonical}"
            );
            // The returned fingerprint is the CAS token for the follow-up real
            // write: the CURRENT on-disk fingerprint, not the preview's.
            assert_eq!(
                base_fingerprint,
                Some(fp_before),
                "base_fingerprint must be the current on-disk fingerprint"
            );
        }
        MutationOutcome::Applied { .. } => panic!("expected DryRun, got Applied"),
    }

    // The file on disk MUST be byte-identical — nothing was persisted.
    let on_disk_after =
        std::fs::read(std::path::Path::new(&proj.path).join("drytest.mspec")).expect("read after");
    assert_eq!(
        on_disk_after, on_disk_before,
        "a dry run must not modify the file on disk"
    );
}

/// The in-process `pipeline_tail` MUST honor the dry-run contract:
/// lint + format run, the canonical bytes come back, no bytes land on disk,
/// and `base_fingerprint` is the POST-patch fingerprint for chaining (DRYRUNFP).
///
/// DRYRUNFP: `base_fingerprint` must equal the fp of the would-be written
/// canonical bytes — NOT the pre-patch on-disk fp.  This makes the
/// preview→commit chaining contract work: use the dry-run fp as
/// `--base-fingerprint` for the follow-up commit.
#[test]
fn pipeline_tail_dry_run_leaves_disk_unchanged() {
    let proj = TempProject::new();
    let original = "lang: mast/2\nspec: pt-dry\ntitle: PT Dry\nstatus: draft\nversion: 1\n";
    write_file(&proj.path, "pt-dry.mspec", original);

    let on_disk_before =
        std::fs::read(std::path::Path::new(&proj.path).join("pt-dry.mspec")).expect("read before");

    let new_content =
        "spec: pt-dry\ntitle: PT Dry Updated\nstatus: pending\nversion: 2\n\n\nRule R1 [pending]\n  Given input\n  Then output\n";
    let buf = mast_lang_ast::AsciiBuffer::parse(new_content.to_string()).expect("ascii");
    let (sf, errs) = mast_lang_parser::parse(&buf);
    assert!(errs.is_empty(), "test content must parse clean: {errs:?}");

    let ast = mast_lang_ast::Ast::Mspec(sf.clone());
    let result = mast_manager::pipeline::pipeline_tail(
        &proj.path, "pt-dry", &ast, false, // run_link
        false, // strict
        None,  // base_fingerprint
        true,  // dry_run
    )
    .expect("dry-run pipeline_tail should succeed");

    let canonical = result
        .canonical
        .clone()
        .expect("dry-run pipeline_tail must return canonical bytes");
    assert_eq!(
        canonical,
        mast_lang_format::format_spec(&sf),
        "preview must equal the formatter output"
    );

    // DRYRUNFP: the returned fingerprint is the POST-patch fp (fp of the
    // canonical bytes that would land on disk), NOT the pre-patch on-disk fp.
    let expected_post_patch_fp = mast_internal_utils::content_fingerprint(canonical.as_bytes());
    assert_eq!(
        result.base_fingerprint,
        Some(expected_post_patch_fp),
        "base_fingerprint must be the POST-patch fingerprint (canonical bytes fp) for chaining"
    );

    let on_disk_after =
        std::fs::read(std::path::Path::new(&proj.path).join("pt-dry.mspec")).expect("read after");
    assert_eq!(
        on_disk_after, on_disk_before,
        "a dry run must not modify the file on disk"
    );
}

// ── Test 9: read methods available on ReadOnly (R3) ───────────────────────────

#[test]
fn read_only_repo_can_read_specs() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "iota.mspec",
        "lang: mast/2\nspec: iota\ntitle: Iota\nstatus: draft\nversion: 1\n",
    );

    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let rw = make_repo(corpus, &root);
    let ro: Repository<ReadOnly> = rw.reader();

    assert!(ro.get_spec("iota").is_some());
    assert_eq!(ro.list_specs().len(), 1);
}

// ── Test 10: Legal status transitions succeed ─────────────────────────────────

#[tokio::test]
async fn legal_transition_draft_to_new_passes() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "kappa.mspec",
        "lang: mast/2\nspec: kappa\ntitle: Kappa\nstatus: draft\nversion: 1\n",
    );

    let corpus = load_corpus(&proj);
    let root = proj.path.clone();
    let repo = make_repo(corpus, &root);

    let mut mutation: Mutation<()> = Mutation::new("kappa");
    mutation.status = Some(Lifecycle::Pending);

    let policies: Vec<Box<dyn OrgPolicy>> = vec![];
    let result = apply(&repo, mutation, &NoOpManager, &policies).await;
    let outcome = result.expect("apply should succeed");

    match outcome {
        MutationOutcome::Applied { .. } => {} // expected
        MutationOutcome::DryRun { .. } => panic!("unexpected DryRun outcome"),
    }
}

// ── R21: ChannelDispatcher context capture and re-scoping ───────────────────

use mast_internal_op_core::{Caller, Context, OpDispatcher, OpKind, OpResult};
use mast_manager::dispatch::{ChannelDispatcher, DirectDispatcher};

fn test_ctx(caller: Caller) -> Context {
    Context {
        caller,
        request_id: "test-req-1".to_string(),
        trace_id: Some("trace-abc-123".to_string()),
    }
}

#[tokio::test]
async fn channel_dispatcher_captures_and_rescopes_context() {
    let (dispatcher, consumer) = ChannelDispatcher::new(16);

    let consumer_handle = tokio::spawn(async move {
        consumer
            .run(|_op| async {
                let ctx = mast_internal_op_core::current();
                assert_eq!(ctx.caller, Caller::Http);
                assert_eq!(ctx.request_id, "test-req-1");
                Ok(OpResult { warnings: vec![] })
            })
            .await;
    });

    let result = mast_internal_op_core::scope(test_ctx(Caller::Http), async {
        dispatcher
            .submit(OpKind::Write {
                spec_id: "test-spec".to_string(),
                content: "content".to_string(),
                origin_hint: None,
            })
            .await
    })
    .await;

    drop(dispatcher);
    consumer_handle.await.unwrap();

    result.expect("submit must succeed");
}

#[tokio::test]
async fn direct_dispatcher_preserves_ambient_context() {
    let dispatcher = DirectDispatcher::new(|_op| async {
        let ctx = mast_internal_op_core::current();
        assert_eq!(ctx.caller, Caller::Machine);
        Ok(OpResult { warnings: vec![] })
    });

    let result = mast_internal_op_core::scope(test_ctx(Caller::Machine), async {
        dispatcher
            .submit(OpKind::Delete {
                spec_id: "another-spec".to_string(),
            })
            .await
    })
    .await;

    result.expect("submit must succeed");
}

// ── Test T1.C-1: write_spec on a .march spec writes through — no UnsupportedKind ─────

/// Corpus probe result: `corpus.spec_by_id("demo-arch")` returns `None` for a
/// staged `.march` file.  `.march` files are indexed as domain nodes under
/// `NodeId::domain(...)`, not `NodeId::spec(...)`, so `spec_by_id` (which
/// queries the spec index) does NOT match them.  `domain_by_id` is the correct
/// API for `.march` records.
///
/// Because the corpus does NOT index `.march` records via `spec_by_id`, the
/// path resolution falls through to the filesystem probe
/// (`resolve_existing_spec_path`), which finds the existing `.march` file.
/// P5-T2: the write pipeline now dispatches on the extension (`FileKind::March`)
/// and routes through `pipeline_tail(&Ast::March(...))` — no `UnsupportedKind`,
/// no phantom `.mspec` is ever created.
#[test]
fn write_resolves_existing_march_path() {
    let proj = TempProject::new();
    // Stage a .march file — this is the "existing file on disk" scenario.
    // Use fully valid march content (lang: march/1 required by the march linter).
    write_file(
        &proj.path,
        "demo-arch.march",
        "lang: march/1\nspec: demo-arch\ntitle: Demo\nstatus: pending\nversion: 1\n\nEdges\n",
    );

    // Corpus probe: spec_by_id does NOT return .march records (they live under
    // NodeId::domain, not NodeId::spec).  Document this as a measured fact.
    let corpus = load_corpus(&proj);
    let record = corpus.spec_by_id("demo-arch");
    assert!(
        record.is_none(),
        "corpus probe: expected spec_by_id('demo-arch') = None for a .march file, got: {record:?}"
    );

    // P5-T2: write_spec now succeeds for .march — no UnsupportedKind.
    // The filesystem probe finds the .march file; the pipeline parses it as
    // Ast::March, lints, formats, and writes canonical bytes.
    let result = mast_manager::write::write_spec(
        &proj.path,
        "demo-arch",
        "lang: march/1\nspec: demo-arch\ntitle: Demo Updated\nstatus: pending\nversion: 1\n\nEdges\n",
        Some("demo-arch"),
        false,
        false,
        None,
    );
    match result {
        Ok(pr) => {
            assert!(
                pr.canonical.is_none(),
                "committed write must return canonical=None"
            );
        }
        Err(e) => panic!("write_spec on .march spec must succeed (P5-T2), got: {e:?}"),
    }

    // Critical: NO phantom .mspec must have been created.
    let phantom = std::path::Path::new(&proj.path).join("demo-arch.mspec");
    assert!(
        !phantom.exists(),
        "phantom .mspec was created at {phantom:?} — phantom creation regressed"
    );

    // The .march file itself must still exist.
    let march_path = std::path::Path::new(&proj.path).join("demo-arch.march");
    assert!(
        march_path.exists(),
        "demo-arch.march was unexpectedly removed or not found"
    );
}

// ── Test T1.C-2: unknown id falls back to .mspec (back-compat) ──────────────────

/// An ID with no corpus record and no file on disk must still resolve to
/// `<id>.mspec` — preserving the existing behavior for `spec write` creating
/// a new mspec.
#[test]
fn unknown_id_still_falls_back_to_mspec() {
    let proj = TempProject::new();
    // No file staged — corpus is empty.

    // write_spec on a brand-new ID should succeed and create a .mspec file.
    let result = mast_manager::write::write_spec(
        &proj.path,
        "brand-new",
        "spec: brand-new\ntitle: Brand New\nstatus: draft\nversion: 1\n",
        Some("brand-new"),
        false,
        false,
        None,
    );
    let pr = result.expect("write_spec for unknown id should create a new .mspec");
    assert!(
        pr.path.ends_with("brand-new.mspec"),
        "expected path ending in brand-new.mspec, got: {}",
        pr.path
    );
    let mspec_path = std::path::Path::new(&proj.path).join("brand-new.mspec");
    assert!(
        mspec_path.exists(),
        "expected brand-new.mspec to be created, but it does not exist"
    );
}

// ── Test T3.A: baseline_mismatch_blocks_write ────────────────────────────────

/// Compare-and-swap regression test (manager-transact A3).
///
/// Encodes the observed lost-update incident: caller reads a spec, modifies
/// the file out-of-band (simulating a concurrent writer), then tries to write
/// the stale round-trip back with the original fingerprint.  With CAS, the
/// write MUST be rejected WITHOUT touching the on-disk content.
///
/// The test also verifies:
///  - A matching fingerprint allows the write.
///  - `None` (no fingerprint) gives last-writer-wins (no mismatch).
///  - A `--base-fingerprint` write against a MISSING file fails with mismatch.
#[test]
fn baseline_mismatch_blocks_write() {
    let proj = TempProject::new();

    // Stage a valid spec on disk.
    let original = concat!(
        "lang: mast/2\n",
        "spec: cas-target\n",
        "title: CAS Target\n",
        "status: draft\n",
        "version: 1\n",
    );
    write_file(&proj.path, "cas-target.mspec", original);

    // Read the on-disk bytes to compute the current fingerprint (as a real
    // `spec read` would).
    let on_disk = std::fs::read(std::path::Path::new(&proj.path).join("cas-target.mspec"))
        .expect("read staged file");
    let fp_before = mast_internal_utils::content_fingerprint(&on_disk);

    // Modify the file out-of-band (simulating a concurrent writer).
    let concurrent_write = concat!(
        "lang: mast/2\n",
        "spec: cas-target\n",
        "title: CAS Target\n",
        "status: draft\n",
        "version: 2\n",
    );
    std::fs::write(
        std::path::Path::new(&proj.path).join("cas-target.mspec"),
        concurrent_write,
    )
    .expect("out-of-band write");

    // Try to write back with the stale fingerprint — must be rejected.
    let stale_write_content = concat!(
        "spec: cas-target\n",
        "title: CAS Target\n",
        "status: draft\n",
        "version: 1\n",
    );
    let result = mast_manager::write::write_spec(
        &proj.path,
        "cas-target",
        stale_write_content,
        Some("cas-target"),
        false,
        false,
        Some(&fp_before), // stale fingerprint from the original read
    );
    match result {
        Err(mast_manager::pipeline::PipelineError::BaselineMismatch { expected, found }) => {
            assert_eq!(
                expected, fp_before,
                "expected field must match the stale fingerprint we supplied"
            );
            assert_ne!(
                found, fp_before,
                "found field must differ (out-of-band write changed the file)"
            );
        }
        Err(other) => panic!("expected BaselineMismatch, got: {other:?}"),
        Ok(_) => panic!("expected Err(BaselineMismatch) for stale fingerprint, got Ok"),
    }

    // The file must be UNCHANGED from the concurrent write (no bytes from the
    // rejected stale write landed on disk).
    let after = std::fs::read_to_string(std::path::Path::new(&proj.path).join("cas-target.mspec"))
        .expect("read after rejected write");
    assert!(
        after.contains("version: 2"),
        "concurrent write must be preserved; stale write must not have landed: {}",
        after
    );

    // Now compute the correct fingerprint and retry — must succeed.
    let current_on_disk = std::fs::read(std::path::Path::new(&proj.path).join("cas-target.mspec"))
        .expect("read current on-disk");
    let fp_current = mast_internal_utils::content_fingerprint(&current_on_disk);

    let result2 = mast_manager::write::write_spec(
        &proj.path,
        "cas-target",
        concat!(
            "spec: cas-target\n",
            "title: CAS Target\n",
            "status: draft\n",
            "version: 2\n",
        ),
        Some("cas-target"),
        false,
        false,
        Some(&fp_current),
    );
    assert!(
        result2.is_ok(),
        "write with correct fingerprint must succeed"
    );

    // Verify None fingerprint gives last-writer-wins (no mismatch even with a
    // garbage fingerprint absent from the call).
    let result3 = mast_manager::write::write_spec(
        &proj.path,
        "cas-target",
        concat!(
            "spec: cas-target\n",
            "title: CAS Target\n",
            "status: draft\n",
            "version: 2\n",
        ),
        Some("cas-target"),
        false,
        false,
        None, // no fingerprint → last-writer-wins
    );
    assert!(
        result3.is_ok(),
        "write without fingerprint must succeed regardless"
    );

    // A --base-fingerprint write against a MISSING file must fail with mismatch
    // (not panic or treat empty-file fingerprint as matching).
    let result4 = mast_manager::write::write_spec(
        &proj.path,
        "nonexistent-spec",
        "spec: nonexistent-spec\ntitle: X\nstatus: draft\nversion: 1\n",
        Some("nonexistent-spec"),
        false,
        false,
        Some("0000000000000000"), // any fingerprint
    );
    match result4 {
        Err(mast_manager::pipeline::PipelineError::BaselineMismatch { .. }) => {
            // correct — missing file is always a mismatch when a fingerprint is given
        }
        Ok(_) => panic!("expected Err(BaselineMismatch) for write against missing file, got Ok"),
        Err(other) => {
            panic!("expected BaselineMismatch for write against missing file, got: {other}")
        }
    }
}

#[tokio::test]
async fn channel_dispatcher_preserves_trace_id() {
    let (dispatcher, consumer) = ChannelDispatcher::new(16);

    let consumer_handle = tokio::spawn(async move {
        consumer
            .run(|_op| async {
                let ctx = mast_internal_op_core::current();
                assert_eq!(ctx.trace_id.as_deref(), Some("trace-abc-123"));
                Ok(OpResult { warnings: vec![] })
            })
            .await;
    });

    let result = mast_internal_op_core::scope(test_ctx(Caller::System), async {
        dispatcher
            .submit(OpKind::Write {
                spec_id: "traced-spec".to_string(),
                content: "c".to_string(),
                origin_hint: None,
            })
            .await
    })
    .await;

    drop(dispatcher);
    consumer_handle.await.unwrap();

    result.expect("submit must succeed");
}
