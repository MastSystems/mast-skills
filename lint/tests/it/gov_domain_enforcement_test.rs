//! Per-file validator tests for gov-domain-enforcement R1–R8.
//!
//! Tests for `check_march_roots_trailing_slash` and
//! `check_march_enforces_syntax`. These validators run inline on `.march`
//! files during the `load_from_config` pipeline. The functions are also
//! exported as `pub` so we can unit-test them directly over
//! `&[HeaderField]` without staging temp files.
//!
//! Integration tests that exercise the full `check()` pipeline (staging
//! real `.march` files) are also included to verify the validators are
//! wired into the load path.

use mast_lang_ast::{HeaderField, Pos};
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{
    check, check_march_enforces_syntax, check_march_roots_trailing_slash, FindingCode, Severity,
};

// ── helpers ──────────────────────────────────────────────────────────────────

fn hf(key: &str, value: &str) -> HeaderField {
    HeaderField {
        key: key.to_string(),
        value: value.to_string(),
        pos: Pos { line: 3, col: 1 },
        multiline: false,
        key_range: Default::default(),
    }
}

// ── check_march_roots_trailing_slash unit tests ───────────────────────────────

/// R1 / R5: `roots: lang/` (valid — ends with `/`) must produce no finding.
#[test]
fn roots_with_trailing_slash_is_valid() {
    let fields = vec![hf("roots", "lang/")];
    let results = check_march_roots_trailing_slash(&fields);
    assert!(
        results.is_empty(),
        "valid roots value should not produce a finding; got: {results:?}"
    );
}

/// R5: `roots: lang` (missing slash) must produce one `roots/trailing-slash` Error.
#[test]
fn roots_missing_trailing_slash_emits_error() {
    let fields = vec![hf("roots", "lang")];
    let results = check_march_roots_trailing_slash(&fields);
    assert_eq!(
        results.len(),
        1,
        "expected exactly one finding for missing trailing slash; got: {results:?}"
    );
    assert_eq!(results[0].severity, Severity::Error);
    assert_eq!(
        results[0].code,
        FindingCode::RootsTrailingSlash,
        "code must be roots/trailing-slash"
    );
    assert!(
        results[0].message.contains("lang"),
        "message must name the offending value"
    );
    assert!(
        results[0].message.contains('/'),
        "message must mention the required trailing slash"
    );
}

/// R5 per_value: two non-conforming `roots:` lines must produce two findings.
#[test]
fn roots_multi_value_each_gets_own_finding() {
    let fields = vec![hf("roots", "lang"), hf("roots", "store")];
    let results = check_march_roots_trailing_slash(&fields);
    assert_eq!(
        results.len(),
        2,
        "one finding per non-conforming roots line; got: {results:?}"
    );
}

/// R3 MUST multiple_roots: a `.march` file with two valid `roots:` lines
/// produces no findings.
#[test]
fn roots_multi_value_valid_no_finding() {
    let fields = vec![hf("roots", "lang/"), hf("roots", "store/")];
    let results = check_march_roots_trailing_slash(&fields);
    assert!(
        results.is_empty(),
        "two valid roots should produce no finding; got: {results:?}"
    );
}

/// Non-`roots:` fields are ignored.
#[test]
fn non_roots_fields_are_not_checked() {
    let fields = vec![
        hf("lang", "march/1"),
        hf("spec", "my-domain"),
        hf("enforces", "gov[tier]"),
    ];
    let results = check_march_roots_trailing_slash(&fields);
    assert!(
        results.is_empty(),
        "non-roots fields must not be checked; got: {results:?}"
    );
}

// ── check_march_enforces_syntax unit tests ────────────────────────────────────

/// R6 / R7: `enforces: gov-constitution[baseline]` (valid) must produce no finding.
#[test]
fn enforces_valid_bracket_syntax_no_finding() {
    let fields = vec![hf("enforces", "gov-constitution[baseline]")];
    let results = check_march_enforces_syntax(&fields);
    assert!(
        results.is_empty(),
        "valid enforces value should not produce a finding; got: {results:?}"
    );
}

/// R7 bracket_presence: `enforces: ci-gates` (no brackets) must produce
/// one `enforces/target-valid` Error.
#[test]
fn enforces_missing_brackets_emits_error() {
    let fields = vec![hf("enforces", "ci-gates")];
    let results = check_march_enforces_syntax(&fields);
    assert_eq!(
        results.len(),
        1,
        "missing brackets should produce exactly one finding; got: {results:?}"
    );
    assert_eq!(results[0].severity, Severity::Error);
    assert_eq!(
        results[0].code,
        FindingCode::EnforcesTargetValid,
        "code must be enforces/target-valid"
    );
    assert!(
        results[0].message.contains("bracket"),
        "message must mention brackets; got: {:?}",
        results[0].message
    );
}

/// R7 bracket_closure: `enforces: gov-constitution[baseline` (no `]`) must
/// emit `enforces/target-valid`.
#[test]
fn enforces_missing_close_bracket_emits_error() {
    let fields = vec![hf("enforces", "gov-constitution[baseline")];
    let results = check_march_enforces_syntax(&fields);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].code, FindingCode::EnforcesTargetValid);
    assert!(
        results[0].message.contains(']'),
        "message must mention missing `]`"
    );
}

/// R7 empty_tier: `enforces: gov-constitution[]` (empty brackets) must emit error.
#[test]
fn enforces_empty_brackets_emits_error() {
    let fields = vec![hf("enforces", "gov-constitution[]")];
    let results = check_march_enforces_syntax(&fields);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].code, FindingCode::EnforcesTargetValid);
    assert!(
        results[0].message.contains("empty"),
        "message must mention empty tier; got: {:?}",
        results[0].message
    );
}

/// R6 bracket_required (missing spec-id): `enforces: [tier]` (no id before `[`)
/// must emit `enforces/target-valid`.
#[test]
fn enforces_missing_spec_id_emits_error() {
    let fields = vec![hf("enforces", "[tier]")];
    let results = check_march_enforces_syntax(&fields);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].code, FindingCode::EnforcesTargetValid);
    assert!(
        results[0].message.contains("identifier") || results[0].message.contains("missing"),
        "message must mention missing spec-id; got: {:?}",
        results[0].message
    );
}

/// R6 no_space_before_bracket: `enforces: gov-constitution [baseline]`
/// (space before `[`) must emit `enforces/target-valid`.
#[test]
fn enforces_space_before_bracket_emits_error() {
    let fields = vec![hf("enforces", "gov-constitution [baseline]")];
    let results = check_march_enforces_syntax(&fields);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].code, FindingCode::EnforcesTargetValid);
    assert!(
        results[0].message.contains("whitespace") || results[0].message.contains("space"),
        "message must mention whitespace; got: {:?}",
        results[0].message
    );
}

/// R8 MUST multiple_enforces: two valid `enforces:` lines produce no findings.
#[test]
fn enforces_multi_value_valid_no_finding() {
    let fields = vec![
        hf("enforces", "gov-constitution[baseline]"),
        hf("enforces", "another-constitution[strict]"),
    ];
    let results = check_march_enforces_syntax(&fields);
    assert!(
        results.is_empty(),
        "two valid enforces should produce no finding; got: {results:?}"
    );
}

/// Non-`enforces:` fields are ignored.
#[test]
fn non_enforces_fields_are_not_checked() {
    let fields = vec![hf("roots", "lang/"), hf("lang", "march/1")];
    let results = check_march_enforces_syntax(&fields);
    assert!(
        results.is_empty(),
        "non-enforces fields must not be checked; got: {results:?}"
    );
}

// ── integration: full check() pipeline via TempProject ───────────────────────

/// R5: A `.march` file with `roots: lang` (missing slash) produces a
/// `roots/trailing-slash` finding from the `check()` pipeline.
#[test]
fn integration_roots_missing_slash_via_check() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "my-domain.march",
        "lang: march/1\nspec: my-domain\ntitle: My Domain\nstatus: pending\nversion: 1\nroots: lang\n",
    );

    let results = check(&proj.path, None);
    let roots_findings: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::RootsTrailingSlash)
        .collect();
    assert_eq!(
        roots_findings.len(),
        1,
        "expected one roots/trailing-slash finding; full results: {results:?}"
    );
    assert_eq!(roots_findings[0].severity, Severity::Error);
}

/// R5: A `.march` file with `roots: lang/` (valid) produces no
/// `roots/trailing-slash` finding.
#[test]
fn integration_roots_valid_slash_no_finding() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "my-domain.march",
        "lang: march/1\nspec: my-domain\ntitle: My Domain\nstatus: pending\nversion: 1\nroots: lang/\n",
    );

    let results = check(&proj.path, None);
    let roots_findings: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::RootsTrailingSlash)
        .collect();
    assert!(
        roots_findings.is_empty(),
        "valid roots value should not produce finding; got: {roots_findings:?}"
    );
}

/// R7: A `.march` file with `enforces: gov-spec` (missing brackets) produces
/// an `enforces/target-valid` finding.
#[test]
fn integration_enforces_missing_brackets_via_check() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "my-domain.march",
        "lang: march/1\nspec: my-domain\ntitle: My Domain\nstatus: pending\nversion: 1\nenforces: gov-spec\n",
    );

    let results = check(&proj.path, None);
    let findings: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::EnforcesTargetValid)
        .collect();
    assert_eq!(
        findings.len(),
        1,
        "expected one enforces/target-valid finding; full results: {results:?}"
    );
    assert_eq!(findings[0].severity, Severity::Error);
}

/// R6: A `.march` file with `enforces: gov-spec[baseline]` (valid) produces
/// no `enforces/target-valid` finding.
#[test]
fn integration_enforces_valid_no_finding() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "my-domain.march",
        "lang: march/1\nspec: my-domain\ntitle: My Domain\nstatus: pending\nversion: 1\nenforces: gov-spec[baseline]\n",
    );

    let results = check(&proj.path, None);
    let findings: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::EnforcesTargetValid)
        .collect();
    assert!(
        findings.is_empty(),
        "valid enforces should not produce finding; got: {findings:?}"
    );
}

/// R3 / R8: A `.march` file with multi-valued `roots:` and `enforces:` (all
/// valid) produces no gov-domain findings.
#[test]
fn integration_multi_valued_roots_and_enforces_valid() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "my-domain.march",
        concat!(
            "lang: march/1\nspec: my-domain\ntitle: My Domain\nstatus: pending\nversion: 1\n",
            "roots: lang/\nroots: store/\n",
            "enforces: gov-spec[baseline]\nenforces: another-spec[strict]\n",
        ),
    );

    let results = check(&proj.path, None);
    let gov_findings: Vec<_> = results
        .iter()
        .filter(|r| {
            r.code == FindingCode::RootsTrailingSlash || r.code == FindingCode::EnforcesTargetValid
        })
        .collect();
    assert!(
        gov_findings.is_empty(),
        "all valid headers should produce no gov findings; got: {gov_findings:?}"
    );
}
