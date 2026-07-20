//! `lsp-adapter` R2 `lint_entry_in_memory_override`: verify that
//! `check_with_overrides` consults the override map before reading disk.
//!
//! The override map is what the LSP adapter uses to lint editor buffers
//! without writing them to disk. The contract is asymmetric: keys in the
//! map win over disk content; keys absent from the map fall through to
//! disk.

use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{check, check_with_overrides, FindingCode, Overrides, Severity};

const VALID_SPEC: &str = "\
lang: mast/2
spec: parity
title: parity
status: pending
version: 1

Rule R1 [pending]
  Given context
  Then outcome
    MUST con: text
";

/// Stage a project with one spec on disk; lint with an override that
/// rewrites that spec's content to a missing-`lang` form. The override
/// MUST win — the lint pass surfaces the missing-`lang` finding even
/// though disk content is valid.
#[test]
fn override_wins_over_disk_content() {
    let proj = TempProject::new();
    let canonical = write_file(&proj.path, "foo.mspec", VALID_SPEC);

    let baseline = check(&proj.path, None);
    let baseline_errors: Vec<_> = baseline
        .iter()
        .filter(|r| r.severity == Severity::Error)
        .collect();
    assert!(
        baseline_errors.is_empty(),
        "baseline disk content must lint clean; got {:?}",
        baseline_errors
    );

    // mast/3 PR6c: `lang:`/`version:` are optional, so the broken body omits a
    // still-required field (`title`) to drive the MissingRequiredField finding.
    let broken_body = "\
lang: mast/2
spec: foo
status: pending
version: 1
";
    let mut overrides = Overrides::new();
    overrides.insert(canonical, broken_body.into());

    let results = check_with_overrides(&proj.path, None, Some(&overrides));
    let missing_required: Vec<_> = results
        .iter()
        .filter(|r| {
            r.severity == Severity::Error && matches!(r.code, FindingCode::MissingRequiredField)
        })
        .collect();
    assert!(
        !missing_required.is_empty(),
        "override should have driven a MissingRequiredField finding; got {:?}",
        results
    );
}

/// Verify the disk fallback: a non-override path is read from disk. The
/// override map is partial — only listed paths get the in-memory content.
#[test]
fn unlisted_paths_fall_back_to_disk() {
    let proj = TempProject::new();
    let _ = write_file(&proj.path, "keep_disk.mspec", VALID_SPEC);

    // Override map names a different (non-existent) path. The on-disk
    // spec should still be linted from disk content.
    let mut overrides = Overrides::new();
    overrides.insert(
        "/does/not/exist.mspec".to_string(),
        "lang: mast/2\nspec: x\n".to_string(),
    );

    let results = check_with_overrides(&proj.path, None, Some(&overrides));
    let errors: Vec<_> = results
        .iter()
        .filter(|r| r.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "disk fallback produced errors: {:?}",
        errors
    );
}

/// `check` (the no-overrides entry) MUST produce identical results to
/// `check_with_overrides(.., None)` per the delegating contract.
#[test]
fn check_delegates_to_check_with_overrides_none() {
    let proj = TempProject::new();
    let _ = write_file(&proj.path, "parity.mspec", VALID_SPEC);

    let a = check(&proj.path, None);
    let b = check_with_overrides(&proj.path, None, None);
    assert_eq!(a.len(), b.len(), "result counts differ");
    for (ra, rb) in a.iter().zip(b.iter()) {
        assert_eq!(ra.severity, rb.severity);
        assert_eq!(ra.code, rb.code);
        assert_eq!(ra.message, rb.message);
        assert_eq!(ra.file, rb.file);
        assert_eq!(ra.spec_id, rb.spec_id);
    }
}
