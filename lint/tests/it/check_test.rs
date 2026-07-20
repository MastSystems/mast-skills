/// R16: lint Check aggregate parity.
///
/// Tests verify that mast_lint::check produces the same combined results
/// (severity + message) as Go's lint.Check on the full specs/ corpus, and
/// that path filtering correctly limits per-file results to requested files
/// while linker results always pass through.
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{check, FindingCode, Severity};
use std::sync::atomic::{AtomicU64, Ordering};

static CHECK_CTR: AtomicU64 = AtomicU64::new(0);

// ── helpers ───────────────────────────────────────────────────────────────────

/// Creates an isolated tmpdir outside the repo (no ancestor mast.toml).
fn isolated_tmpdir() -> String {
    let n = CHECK_CTR.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("mast-check-no-config-{}-{}", pid, n));
    std::fs::create_dir_all(&dir).expect("create tmpdir");
    dir.to_string_lossy().into_owned()
}

// Note: check_corpus_parity_with_go (Go-vs-Rust live oracle) was removed as
// part of the Go-to-Rust cutover. Equivalent coverage now comes from
// rust/cmd/rust-spec/tests/oracle_diff_test.rs (frozen Go-oracle output
// fixtures, captured in Phase 0) plus the corpus_sweep certificate at
// docs/superpowers/plans/2026-04-25-corpus-sweep-certificate.txt.

// ── MUST config-error: no mast.toml → single Error result ────────────────────

/// A directory with no mast.toml (ancestor walk finds nothing) must produce
/// exactly one Error result mirroring Go's hard-fail contract (mast-config R2).
#[test]
fn check_missing_config_returns_error() {
    let dir = isolated_tmpdir();
    let results = check(&dir, None);
    // Clean up.
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        results.len(),
        1,
        "expected exactly one error; got: {results:?}"
    );
    assert_eq!(
        results[0].severity,
        Severity::Error,
        "expected Error severity for missing config"
    );
}

// ── MUST path-filter: paths restricts per-file results ───────────────────────

/// check() with paths=Some([file_a]) must include results from file_a and
/// exclude results from file_b. Linker results (spec_id non-empty) always
/// pass through.
#[test]
fn check_path_filter_restricts_per_file_results() {
    let proj = TempProject::new();

    // alpha: has a weasel word → per-file Warning
    let alpha_path = write_file(
        &proj.path,
        "alpha.mspec",
        "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: active\nversion: 1\n\nRule R1\n  Given input arrives\n  Then it should be processed\n",
    );
    // beta: clean spec
    write_file(
        &proj.path,
        "beta.mspec",
        "lang: mast/2\nspec: beta\ntitle: Beta\nstatus: active\nversion: 1\n\nRule R1\n  Given input arrives\n  Then produce output\n",
    );

    // Filter to alpha only.
    let results = check(&proj.path, Some(std::slice::from_ref(&alpha_path)));

    // Weasel word from alpha should appear.
    let has_alpha_weasel = results.iter().any(|r| {
        r.file == alpha_path
            && (r.message.to_lowercase().contains("should")
                || r.message.to_lowercase().contains("weasel"))
    });
    assert!(
        has_alpha_weasel,
        "expected weasel word result from alpha; got: {results:?}"
    );

    // No results with beta's path should appear.
    let has_beta = results.iter().any(|r| r.file.contains("beta.mspec"));
    assert!(
        !has_beta,
        "expected no results from beta when alpha-only filter applied; got: {results:?}"
    );
}

// ── MUST all-pass: paths=None returns results from all files ─────────────────

/// check() with paths=None must return results from all discovered specs,
/// including per-file findings from every file with issues.
#[test]
fn check_no_filter_returns_all_results() {
    let proj = TempProject::new();

    // Both specs have a weasel word → each should produce a per-file finding.
    let alpha_path = write_file(
        &proj.path,
        "alpha.mspec",
        "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: active\nversion: 1\n\nRule R1\n  Given input\n  Then it should be processed\n",
    );
    let beta_path = write_file(
        &proj.path,
        "beta.mspec",
        "lang: mast/2\nspec: beta\ntitle: Beta\nstatus: active\nversion: 1\n\nRule R1\n  Given input\n  Then it should be verified\n",
    );

    let results = check(&proj.path, None);

    let has_alpha = results.iter().any(|r| r.file == alpha_path);
    let has_beta = results.iter().any(|r| r.file == beta_path);

    assert!(has_alpha, "expected results from alpha; got: {results:?}");
    assert!(has_beta, "expected results from beta; got: {results:?}");
}

// ── R25: extension schema wired through check() ───────────────────────────────

/// check() with a schema_file in mast.toml must enforce required extension
/// fields (mirrors Go's Check which calls schema.LoadExtension from config).
#[test]
fn check_extension_schema_required_field_enforced() {
    let proj = TempProject::new();

    // Overwrite mast.toml to declare a schema_file.
    write_file(
        &proj.path,
        "mast.toml",
        "specs_dir = \".\"\nschema_file = \"mspec.schema\"\n",
    );

    // Write mspec.schema declaring `owner` as a required text field.
    write_file(
        &proj.path,
        "mspec.schema",
        "field owner\n  type: text\n  required: true\n",
    );

    // Spec that is missing the required `owner` header field.
    write_file(
        &proj.path,
        "foo.mspec",
        "lang: mast/2\nspec: foo\ntitle: Foo\nstatus: active\nversion: 1\n\nRule R1\n  Given input\n  Then produce output\n",
    );

    let results = check(&proj.path, None);

    let has_missing_owner = results.iter().any(|r| {
        r.message.contains("missing required extension field") && r.message.contains("owner")
    });
    assert!(
        has_missing_owner,
        "expected missing-required-extension-field for 'owner'; got: {results:?}"
    );
}

// ── H7: spec-ref / spec-constraint extension validators run end-to-end ──────
//
// Pins that the linker-side verifiers (`verify_spec_ref_resolution`,
// `verify_spec_constraint_resolution`) actually fire when a `mspec.schema`
// declares spec-ref / spec-constraint typed extension fields and a spec
// references a missing target.
#[test]
fn h7_check_spec_ref_extension_field_validated_against_corpus() {
    let proj = TempProject::new();

    write_file(
        &proj.path,
        "mast.toml",
        "specs_dir = \".\"\nschema_file = \"mspec.schema\"\n",
    );

    write_file(
        &proj.path,
        "mspec.schema",
        "field epic\n  type: spec-ref\n  required: false\n  cardinality: single\nfield supersedes\n  type: spec-ref\n  required: false\n  cardinality: multiple\n",
    );

    write_file(
        &proj.path,
        "x.mspec",
        "lang: mast/2\nspec: x\ntitle: X\nstatus: active\nversion: 1\nepic: nonexistent-parent\nsupersedes: missing-one, also-missing\n\nRule R1\n  Given input\n  Then output\n",
    );

    let results = check(&proj.path, None);
    let unresolved_epic = results
        .iter()
        .any(|r| r.message.contains("epic") && r.message.contains("nonexistent-parent"));
    let unresolved_super = results.iter().any(|r| {
        r.message.contains("supersedes")
            && (r.message.contains("missing-one") || r.message.contains("also-missing"))
    });
    assert!(
        unresolved_epic,
        "spec-ref extension field 'epic' must be validated; got: {results:?}"
    );
    assert!(
        unresolved_super,
        "spec-ref multi-cardinality 'supersedes' must be validated; got: {results:?}"
    );
}

#[test]
fn h7_check_spec_constraint_version_satisfaction() {
    let proj = TempProject::new();

    write_file(
        &proj.path,
        "mast.toml",
        "specs_dir = \".\"\nschema_file = \"mspec.schema\"\n",
    );

    write_file(
        &proj.path,
        "mspec.schema",
        "field descends-from\n  type: spec-constraint\n  required: false\n  cardinality: single\n",
    );

    write_file(
        &proj.path,
        "base.mspec",
        "lang: mast/2\nspec: base\ntitle: B\nstatus: active\nversion: 1\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "x.mspec",
        "lang: mast/2\nspec: x\ntitle: X\nstatus: active\nversion: 1\ndescends-from: base >= 5\n\nRule R1\n  Given input\n  Then output\n",
    );

    let results = check(&proj.path, None);
    let version_fail = results.iter().any(|r| {
        r.message.contains("descends-from")
            && r.message.contains(">= 5")
            && r.message.contains("got 1")
    });
    assert!(
        version_fail,
        "spec-constraint version must be enforced; got: {results:?}"
    );
}

/// check() with a schema_file must warn on unknown extension fields when a
/// schema is present (mirrors Go's LintWithSchema unknown-extension-field path).
#[test]
fn check_extension_schema_unknown_field_warned() {
    let proj = TempProject::new();

    write_file(
        &proj.path,
        "mast.toml",
        "specs_dir = \".\"\nschema_file = \"mspec.schema\"\n",
    );

    // Schema only declares `layer`; spec will use `widget` which is not in schema.
    write_file(
        &proj.path,
        "mspec.schema",
        "field layer\n  type: text\n  required: false\n",
    );

    write_file(
        &proj.path,
        "foo.mspec",
        "lang: mast/2\nspec: foo\ntitle: Foo\nstatus: active\nversion: 1\nwidget: gadget\n\nRule R1\n  Given input\n  Then produce output\n",
    );

    let results = check(&proj.path, None);

    let has_unknown = results
        .iter()
        .any(|r| r.message.contains("unknown extension field") && r.message.contains("widget"));
    assert!(
        has_unknown,
        "expected unknown-extension-field warning for 'widget'; got: {results:?}"
    );
}

// ── lang-march Task 3.4: per-extension lang validator wired through check() ─

/// A `.mspec` file with `lang: march/1` flows through `check()` and emits
/// the `LangExtensionMismatch` finding (Task 3.4 end-to-end).
#[test]
fn check_mspec_with_wrong_lang_value_emits_extension_mismatch() {
    let proj = TempProject::new();
    // Note: index::discover filters out .mspec files whose first line is not
    // `lang: mast/N`, but the H6 fallback in load_from_config re-runs lint on
    // every .mspec under the specs dir so the per-extension lang validator
    // can surface this case.
    let path = write_file(
        &proj.path,
        "wrong-lang.mspec",
        "lang: march/1\nspec: wrong\ntitle: Wrong\nstatus: pending\nversion: 1\n",
    );
    let results = check(&proj.path, None);
    let mismatches: Vec<_> = results
        .iter()
        .filter(|r| {
            matches!(r.code, FindingCode::LangExtensionMismatch)
                && r.file.ends_with("wrong-lang.mspec")
        })
        .collect();
    assert_eq!(
        mismatches.len(),
        1,
        ".mspec with lang: march/1 must emit exactly one mismatch via check(); \
         expected file {}; got: {:?}",
        path,
        results
    );
    assert_eq!(mismatches[0].severity, Severity::Error);
}
