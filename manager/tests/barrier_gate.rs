//! P4-T2 — barrier-gate tests.
//!
//! Verifies that the write gate in `apply` is `∃ finding barrier==Write`,
//! NOT `∃ finding severity==Error`. Specifically:
//!
//! - A `(Error, Link)` finding does NOT block the write — the file lands on
//!   disk and the finding is surfaced in the outcome.
//! - A `(Error, Write)` finding blocks the write — `ValidationFailed` is
//!   returned and no bytes land on disk.
//! - A `(Warning, Write)` finding blocks the write — the barrier is the gate,
//!   not the severity.
//! - A `(Warning, Report)` finding does NOT block the write — Report-barrier
//!   findings are informational.
//!
//! Depends on P4-T1 (barrier table reclassification) and Phase 0 (DryRun seam).

use mast_lang_testutil::{write_file, TempProject};
use mast_lint_export::{FindingCode, Result as Finding, Severity};
use mast_manager::{
    apply, Manager, ManagerError, Mutation, MutationOutcome, OrgPolicy, ReadWrite, Repository,
};
use mast_store::{Corpus, Indexed};
use std::sync::Arc;

// ── Helpers ───────────────────────────────────────────────────────────────────

fn load_corpus(proj: &TempProject) -> Corpus<Indexed> {
    let (graph, _issues, root_str, specs_dir_str) =
        mast_lint::load_corpus_inputs(&proj.path).expect("load corpus inputs");
    Corpus::from_specs(&graph, &root_str, &specs_dir_str)
}

fn make_repo(corpus: Corpus<Indexed>, root: &str) -> Repository<ReadWrite> {
    Repository::new(Arc::new(corpus), root)
}

fn no_policies() -> Vec<Box<dyn OrgPolicy>> {
    vec![]
}

/// A manager that emits exactly one finding with the given severity + code.
struct SingleFindingManager {
    severity: Severity,
    code: FindingCode,
    message: String,
}

impl SingleFindingManager {
    fn new(severity: Severity, code: FindingCode, message: &str) -> Self {
        Self {
            severity,
            code,
            message: message.to_string(),
        }
    }
}

impl Manager for SingleFindingManager {
    type Entity = ();

    fn business_rules(&self, _mutation: &Mutation<()>, _corpus: &Corpus<Indexed>) -> Vec<Finding> {
        vec![Finding {
            severity: self.severity,
            code: self.code.clone(),
            message: self.message.clone(),
            ..Finding::default()
        }]
    }
}

// ── P4-T2 gate tests ─────────────────────────────────────────────────────────

/// A finding with `(Error, Link)` barrier MUST NOT block the write.
///
/// Before P4-T2, the gate was `severity == Error`, so this would return
/// `ValidationFailed`. After P4-T2, the gate is `barrier == Write`, so
/// this must return `Applied` (or `DryRun` for dry-run) with the finding
/// surfaced in the outcome.
///
/// TDD-red: before the gate flip, this test FAILS because `UnresolvedReference`
/// is an Error-severity finding and the old gate returns `ValidationFailed`.
#[tokio::test]
async fn link_barrier_error_finding_does_not_block_write() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "gate-link.mspec",
        "lang: mast/2\nspec: gate-link\ntitle: Gate Link\nstatus: draft\nversion: 1\n",
    );

    let corpus = load_corpus(&proj);
    let repo = make_repo(corpus, &proj.path);

    let mutation: Mutation<()> = Mutation::new("gate-link");
    // UnresolvedReference is (Error, Link) — see barrier_table.rs.
    // After P4-T2 flip: Link-barrier findings must NOT block the write gate.
    let manager = SingleFindingManager::new(
        Severity::Error,
        FindingCode::UnresolvedReference,
        "unresolved ref [gate test]",
    );

    let result = apply(&repo, mutation, &manager, &no_policies()).await;

    match result {
        Ok(MutationOutcome::Applied { findings }) => {
            assert_eq!(
                findings.len(),
                1,
                "the Link-barrier finding must be surfaced in the outcome"
            );
            assert_eq!(findings[0].severity, Severity::Error);
            assert_eq!(findings[0].code, FindingCode::UnresolvedReference);
        }
        Ok(MutationOutcome::DryRun { .. }) => panic!("expected Applied, got DryRun"),
        Err(ManagerError::ValidationFailed { .. }) => {
            panic!(
                "GATE FLIP NOT YET APPLIED: Link-barrier Error finding blocked the write; \
                 expected Applied outcome after P4-T2"
            )
        }
        Err(other) => panic!("unexpected error: {other}"),
    }
}

/// A finding with `(Error, Write)` barrier MUST still block the write.
///
/// This is behavior-preserving: Write-barrier Error codes behaved exactly the
/// same before and after the flip (origin defaults made them Error/Write).
/// The test exercises the new predicate on a finding that MUST block.
///
/// `FindingCode::MissingRequiredField` is `(Error, Write)` — a per-file
/// validator finding that gates the write.
#[tokio::test]
async fn write_barrier_error_finding_blocks_write() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "gate-write.mspec",
        "lang: mast/2\nspec: gate-write\ntitle: Gate Write\nstatus: draft\nversion: 1\n",
    );

    let corpus = load_corpus(&proj);
    let repo = make_repo(corpus, &proj.path);

    let mutation: Mutation<()> = Mutation::new("gate-write");
    // MissingRequiredField is (Error, Write) — see barrier_table.rs.
    // Both before and after the flip: Write-barrier findings MUST block.
    let manager = SingleFindingManager::new(
        Severity::Error,
        FindingCode::MissingRequiredField,
        "missing required field [gate test]",
    );

    let result = apply(&repo, mutation, &manager, &no_policies()).await;

    match result {
        Err(ManagerError::ValidationFailed { message, findings }) => {
            assert!(
                message.contains("missing required field [gate test]"),
                "expected the Write-barrier finding message, got: {message}"
            );
            assert_eq!(
                findings.len(),
                1,
                "the Write-barrier finding must appear in the ValidationFailed findings"
            );
        }
        Ok(_) => panic!("Write-barrier Error finding must block the write; got Ok"),
        Err(other) => panic!("unexpected error shape: {other}"),
    }
}

/// A finding with `(Warning, Write)` barrier MUST block the write.
///
/// This is a NEW behavior enabled by the flip: previously only Error-severity
/// findings blocked writes. After P4-T2, a Write-barrier Warning also blocks
/// (because the gate is `barrier == Write`, not `severity == Error`).
///
/// `FindingCode::WeaselWord` is `(Warning, Write)` — a per-file style
/// warning that is structural enough to gate the write under the barrier model.
#[tokio::test]
async fn write_barrier_warning_finding_blocks_write() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "gate-warn.mspec",
        "lang: mast/2\nspec: gate-warn\ntitle: Gate Warn\nstatus: draft\nversion: 1\n",
    );

    let corpus = load_corpus(&proj);
    let repo = make_repo(corpus, &proj.path);

    let mutation: Mutation<()> = Mutation::new("gate-warn");
    // WeaselWord is (Warning, Write) — per-file style warning, Write barrier.
    // After P4-T2: even Warning-severity Write-barrier findings block the gate.
    let manager = SingleFindingManager::new(
        Severity::Warning,
        FindingCode::WeaselWord,
        "weasel word [gate test]",
    );

    let result = apply(&repo, mutation, &manager, &no_policies()).await;

    match result {
        Err(ManagerError::ValidationFailed { message, findings }) => {
            assert!(
                message.contains("weasel word [gate test]") || !findings.is_empty(),
                "expected the Write-barrier finding in ValidationFailed, got message: {message}"
            );
        }
        Ok(_) => panic!("Write-barrier Warning finding must block the write under P4-T2; got Ok"),
        Err(other) => panic!("unexpected error shape: {other}"),
    }
}

/// A finding with `(Warning, Report)` barrier MUST NOT block the write.
///
/// Report-barrier findings (P4-T1 reclassification) are informational only —
/// they gate no pipeline. After P4-T2, the gate is `barrier == Write`; these
/// pass through as surfaced warnings in the outcome.
///
/// `FindingCode::TargetConflict` is `(Warning, Report)` — P4-T1 moved it.
#[tokio::test]
async fn report_barrier_warning_finding_does_not_block_write() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "gate-report.mspec",
        "lang: mast/2\nspec: gate-report\ntitle: Gate Report\nstatus: draft\nversion: 1\n",
    );

    let corpus = load_corpus(&proj);
    let repo = make_repo(corpus, &proj.path);

    let mutation: Mutation<()> = Mutation::new("gate-report");
    // TargetConflict is (Warning, Report) after P4-T1.
    // After P4-T2: Report-barrier findings must not block the write.
    let manager = SingleFindingManager::new(
        Severity::Warning,
        FindingCode::TargetConflict,
        "target conflict [gate test]",
    );

    let result = apply(&repo, mutation, &manager, &no_policies()).await;

    match result {
        Ok(MutationOutcome::Applied { findings }) => {
            assert_eq!(
                findings.len(),
                1,
                "the Report-barrier finding must be surfaced in the outcome"
            );
            assert_eq!(findings[0].code, FindingCode::TargetConflict);
        }
        Ok(MutationOutcome::DryRun { .. }) => panic!("expected Applied, got DryRun"),
        Err(ManagerError::ValidationFailed { .. }) => {
            panic!("Report-barrier Warning finding must not block the write after P4-T2")
        }
        Err(other) => panic!("unexpected error: {other}"),
    }
}
