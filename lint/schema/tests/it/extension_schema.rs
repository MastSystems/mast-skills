/// R25: lint/schema — extension schema loader (load_extension).
///
/// Tests mirror Go's schema_test.go LoadExtension coverage to ensure
/// identical findings on valid and invalid mspec.schema inputs.
use mast_lint_schema::{load_extension, Severity};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static CTR: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let n = CTR.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("mast-schema-test-{pid}-{n}"));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_schema(dir: &Path, content: &str) -> String {
    let p = dir.join("mspec.schema");
    fs::write(&p, content).expect("write schema file");
    p.to_string_lossy().into_owned()
}

fn assert_has_code(results: &[mast_lint_schema::Result], code: &str) {
    // M10: SchemaCode is a typed enum; compare by wire string via Display.
    assert!(
        results.iter().any(|r| r.code.to_string() == code),
        "expected result with code {code:?}; got: {results:?}"
    );
}

// ── Happy paths ───────────────────────────────────────────────────────────────

#[test]
fn load_extension_empty_path_returns_core_info() {
    let (s, results, err) = load_extension("");
    assert!(err.is_none());
    let s = s.expect("schema must be Some");
    assert_eq!(s.core.len(), 6);
    // mast/3 Phase 4a: the built-in `attached_to` extension field is retired,
    // so an empty extension path yields no extension fields.
    assert_eq!(
        s.extension.len(),
        0,
        "expected no built-in extension fields after attached_to retirement"
    );
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].severity, Severity::Info);
    assert_eq!(results[0].code.to_string(), "schema/no-extension");
}

#[test]
fn load_extension_missing_file_returns_core_info() {
    let dir = temp_dir();
    let path = dir.join("does-not-exist.schema");
    let (s, results, err) = load_extension(&path.to_string_lossy());
    let _ = fs::remove_dir_all(&dir);
    assert!(err.is_none());
    let s = s.expect("schema must be Some");
    assert_eq!(s.core.len(), 6);
    // mast/3 Phase 4a: no built-in extension fields after attached_to retirement.
    assert_eq!(
        s.extension.len(),
        0,
        "expected no built-in extension fields after attached_to retirement"
    );
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].severity, Severity::Info);
    assert_eq!(results[0].code.to_string(), "schema/no-extension");
}

#[test]
fn load_extension_all_five_types() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "# sample schema covering every supported type
field layer
  type: enum
  required: true
  cardinality: single
  values: lang, lint, store, cli

field archetype
  type: spec-ref
  required: false

field teams
  type: text
  required: false
  cardinality: multiple

field priority
  type: integer
  required: false

field descends-from
  type: spec-constraint
  required: false
",
    );
    let (s, results, err) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(err.is_none());
    let s = s.expect("schema must be Some on clean input");
    for r in &results {
        assert_ne!(r.severity, Severity::Error, "unexpected Error: {r:?}");
    }
    assert_eq!(s.extension.len(), 5);
    let by_name: std::collections::HashMap<&str, &mast_lint_schema::FieldDef> =
        s.extension.iter().map(|f| (f.name.as_str(), f)).collect();
    let layer = by_name["layer"];
    assert_eq!(layer.field_type, mast_lint_schema::FieldType::Enum);
    assert!(layer.required);
    assert_eq!(layer.cardinality, mast_lint_schema::Cardinality::Single);
    assert_eq!(layer.enum_values, ["lang", "lint", "store", "cli"]);
    let arch = by_name["archetype"];
    assert_eq!(arch.field_type, mast_lint_schema::FieldType::SpecRef);
    assert!(!arch.required);
    let teams = by_name["teams"];
    assert_eq!(teams.field_type, mast_lint_schema::FieldType::Text);
    assert_eq!(teams.cardinality, mast_lint_schema::Cardinality::Multiple);
    assert_eq!(
        by_name["priority"].field_type,
        mast_lint_schema::FieldType::Integer
    );
    assert_eq!(
        by_name["descends-from"].field_type,
        mast_lint_schema::FieldType::SpecConstraint
    );
}

#[test]
fn load_extension_core_fields_always_present() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "field layer
  type: text
  required: true
",
    );
    let (s, _, err) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(err.is_none());
    let s = s.expect("schema must be Some");
    assert_eq!(s.core.len(), 6);
    let (def, is_core) = s.lookup("layer").expect("lookup(layer) must find it");
    assert!(!is_core);
    assert_eq!(def.field_type, mast_lint_schema::FieldType::Text);
}

#[test]
fn load_extension_comments_and_blank_lines() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "# top comment
# another comment

field layer
  # inline comment is allowed
  type: text
  required: true

",
    );
    let (s, _, err) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(err.is_none());
    let s = s.expect("schema must be Some");
    assert_eq!(s.extension.len(), 1);
}

// ── Error cases ───────────────────────────────────────────────────────────────

#[test]
fn load_extension_missing_type() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "field layer
  required: true
",
    );
    let (s, results, _) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(s.is_none(), "schema must be None on error");
    assert_has_code(&results, "schema/missing-type");
}

#[test]
fn load_extension_missing_required() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "field layer
  type: text
",
    );
    let (s, results, _) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(s.is_none(), "schema must be None on error");
    assert_has_code(&results, "schema/missing-required");
}

#[test]
fn load_extension_unknown_type() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "field layer
  type: float
  required: true
",
    );
    let (s, results, _) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(s.is_none(), "schema must be None on error");
    assert_has_code(&results, "schema/unknown-type");
}

#[test]
fn load_extension_duplicate_field() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "field layer
  type: text
  required: true

field layer
  type: text
  required: false
",
    );
    let (s, results, _) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(s.is_none(), "schema must be None on error");
    assert_has_code(&results, "schema/duplicate-field");
}

#[test]
fn load_extension_core_key_collision() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "field status
  type: text
  required: true
",
    );
    let (s, results, _) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(s.is_none(), "schema must be None on error");
    assert_has_code(&results, "schema/core-key-collision");
}

#[test]
fn load_extension_enum_missing_values() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "field layer
  type: enum
  required: true
",
    );
    let (s, results, _) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(s.is_none(), "schema must be None on error");
    assert_has_code(&results, "schema/missing-values");
}

#[test]
fn load_extension_orphan_attribute() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "  type: text
  required: true
",
    );
    let (s, results, _) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(s.is_none(), "schema must be None on error");
    assert_has_code(&results, "schema/orphan-attribute");
}

#[test]
fn load_extension_unknown_attribute() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "field layer
  type: text
  required: true
  weird: nope
",
    );
    let (s, results, _) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(s.is_none(), "schema must be None on error");
    assert_has_code(&results, "schema/unknown-attribute");
}

#[test]
fn load_extension_non_enum_with_values() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "field layer
  type: text
  required: true
  values: a, b
",
    );
    let (s, results, _) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(s.is_none(), "schema must be None on error");
    assert_has_code(&results, "schema/unexpected-values");
}

#[test]
fn load_extension_bad_cardinality() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "field layer
  type: text
  required: true
  cardinality: weird
",
    );
    let (s, results, _) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert!(s.is_none(), "schema must be None on error");
    assert_has_code(&results, "schema/invalid-cardinality");
}

#[test]
fn load_extension_multiple_errors_at_once() {
    let dir = temp_dir();
    let path = write_schema(
        &dir,
        "field one
  required: true

field two
  type: text
",
    );
    let (_, results, _) = load_extension(&path);
    let _ = fs::remove_dir_all(&dir);
    assert_has_code(&results, "schema/missing-type");
    assert_has_code(&results, "schema/missing-required");
}
