/// R4: config — mast.toml ancestor-walk loader.
///
/// Test coverage mirrors Go's config_test.go so parity can be verified.
///
/// **M20 / synthesis-notes.md §5 dedup #8:** assertions migrated to compare
/// `PathBuf` fields; the empty-string sentinel for `schema_file` was replaced
/// by `Option::None`. R4 ancestor-walk semantics are preserved by these
/// tests (`discovery_from_nested_subdirectory` and `nearest_ancestor_wins`).
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn write_file(dir: &str, name: &str, content: &str) {
    let path = PathBuf::from(dir).join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, content).unwrap();
}

fn mkdir(dir: &str, rel: &str) -> String {
    let path = PathBuf::from(dir).join(rel);
    std::fs::create_dir_all(&path).unwrap();
    path.to_string_lossy().into_owned()
}

fn temp_dir() -> String {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("mast-config-test-{}-{}", std::process::id(), n));
    std::fs::create_dir_all(&dir).unwrap();
    // Resolve symlinks (macOS /tmp → /private/tmp).
    std::fs::canonicalize(&dir)
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

#[test]
fn happy_path_specs_dir_only() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(&dir, "mast.toml", "specs_dir = \"specs\"\n");

    let cfg = mast_config::load(&dir).expect("load should succeed");

    assert_eq!(cfg.path, PathBuf::from(format!("{}/mast.toml", dir)));
    assert_eq!(cfg.root, PathBuf::from(&dir));
    assert_eq!(cfg.specs_dir, PathBuf::from(format!("{}/specs", dir)));
    assert!(cfg.schema_file.is_none());

    // Cleanup
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn happy_path_with_schema_file() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(&dir, "mspec.schema", "field foo\n  type: text\n");
    write_file(
        &dir,
        "mast.toml",
        "specs_dir = \"specs\"\nschema_file = \"mspec.schema\"\n",
    );

    let cfg = mast_config::load(&dir).expect("load should succeed");
    assert_eq!(cfg.specs_dir, PathBuf::from(format!("{}/specs", dir)));
    assert_eq!(
        cfg.schema_file,
        Some(PathBuf::from(format!("{}/mspec.schema", dir)))
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discovery_from_nested_subdirectory() {
    let root = temp_dir();
    mkdir(&root, "specs");
    write_file(&root, "mast.toml", "specs_dir = \"specs\"\n");
    let nested = mkdir(&root, "a/b/c/deep");

    let cfg = mast_config::load(&nested).expect("load from nested dir");
    assert_eq!(cfg.root, PathBuf::from(&root));
    assert_eq!(cfg.path, PathBuf::from(format!("{}/mast.toml", root)));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn error_no_mast_toml() {
    let dir = temp_dir();
    let nested = mkdir(&dir, "empty/subtree");

    let err = mast_config::load(&nested).expect_err("should fail without mast.toml");
    assert!(
        err.to_string().contains("no mast.toml found"),
        "error must mention 'no mast.toml found': {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn error_missing_specs_dir() {
    let dir = temp_dir();
    write_file(&dir, "mast.toml", "\n");

    let err = mast_config::load(&dir).expect_err("should fail with missing specs_dir");
    assert!(
        err.to_string().contains("specs_dir is required"),
        "error must mention 'specs_dir is required': {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn error_empty_specs_dir() {
    let dir = temp_dir();
    write_file(&dir, "mast.toml", "specs_dir = \"\"\n");

    let err = mast_config::load(&dir).expect_err("should fail with empty specs_dir");
    assert!(
        err.to_string().contains("specs_dir is required"),
        "error must mention 'specs_dir is required': {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn error_unknown_top_level_key() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(
        &dir,
        "mast.toml",
        "specs_dir = \"specs\"\nspecs_directory = \"specs\"\n",
    );

    let err = mast_config::load(&dir).expect_err("should fail with unknown key");
    let msg = err.to_string();
    assert!(
        msg.contains("unknown top-level key"),
        "error must mention 'unknown top-level key': {msg}"
    );
    assert!(
        msg.contains("specs_directory"),
        "error must name the offending key: {msg}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn error_absolute_specs_dir() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(&dir, "mast.toml", "specs_dir = \"/abs/specs\"\n");

    let err = mast_config::load(&dir).expect_err("should fail with absolute specs_dir");
    assert!(
        err.to_string()
            .contains("specs_dir must be a relative path"),
        "error must mention 'specs_dir must be a relative path': {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn error_absolute_schema_file() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(
        &dir,
        "mast.toml",
        "specs_dir = \"specs\"\nschema_file = \"/abs/mspec.schema\"\n",
    );

    let err = mast_config::load(&dir).expect_err("should fail with absolute schema_file");
    assert!(
        err.to_string()
            .contains("schema_file must be a relative path"),
        "error must mention 'schema_file must be a relative path': {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn error_specs_dir_does_not_exist() {
    let dir = temp_dir();
    // No specs/ directory created.
    write_file(&dir, "mast.toml", "specs_dir = \"specs\"\n");

    let err = mast_config::load(&dir).expect_err("should fail with missing specs dir");
    assert!(
        err.to_string().contains("does not exist"),
        "error must mention 'does not exist': {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn error_specs_dir_is_file() {
    let dir = temp_dir();
    write_file(&dir, "specs", "not a directory\n");
    write_file(&dir, "mast.toml", "specs_dir = \"specs\"\n");

    let err = mast_config::load(&dir).expect_err("should fail when specs_dir is a file");
    assert!(
        err.to_string().contains("not a directory"),
        "error must mention 'not a directory': {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn error_schema_file_does_not_exist() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(
        &dir,
        "mast.toml",
        "specs_dir = \"specs\"\nschema_file = \"mspec.schema\"\n",
    );

    let err = mast_config::load(&dir).expect_err("should fail with missing schema_file");
    assert!(
        err.to_string().contains("does not exist"),
        "error must mention 'does not exist': {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn error_path_escape_via_dotdot() {
    let root = temp_dir();
    let project = mkdir(&root, "project");
    mkdir(&root, "outside");
    write_file(&project, "mast.toml", "specs_dir = \"../outside\"\n");

    let err = mast_config::load(&project).expect_err("should fail on path escape");
    assert!(
        err.to_string().contains("escapes project root"),
        "error must mention 'escapes project root': {err}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn error_malformed_toml() {
    let dir = temp_dir();
    write_file(&dir, "mast.toml", "this is = = not valid toml\n");

    let err = mast_config::load(&dir).expect_err("should fail with parse error");
    assert!(
        err.to_string().contains("parse"),
        "error must mention 'parse': {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nearest_ancestor_wins() {
    // Two mast.toml files: one in the project root, one in a subdirectory.
    // load() should stop at the nearest (innermost) one per ancestor-walk order.
    let outer = temp_dir();
    mkdir(&outer, "specs-outer");
    write_file(&outer, "mast.toml", "specs_dir = \"specs-outer\"\n");

    let inner = mkdir(&outer, "inner");
    mkdir(&outer, "inner/specs-inner");
    write_file(&inner, "mast.toml", "specs_dir = \"specs-inner\"\n");

    let cfg = mast_config::load(&inner).expect("should load inner mast.toml");
    assert_eq!(
        cfg.root,
        PathBuf::from(&inner),
        "root must be the inner project, not the outer"
    );
    assert_eq!(
        cfg.specs_dir,
        PathBuf::from(format!("{}/specs-inner", inner)),
        "specs_dir must come from the nearer mast.toml"
    );

    let _ = std::fs::remove_dir_all(&outer);
}

#[test]
fn error_schema_file_is_directory() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    mkdir(&dir, "schema-dir");
    write_file(
        &dir,
        "mast.toml",
        "specs_dir = \"specs\"\nschema_file = \"schema-dir\"\n",
    );

    let err = mast_config::load(&dir).expect_err("should fail when schema_file is a directory");
    assert!(
        err.to_string().contains("must be a file, not a directory"),
        "error must mention 'must be a file, not a directory': {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// ── M20 / synthesis-notes.md §5 dedup #8 ───────────────────────────────────────
//
// New tests for the `String` paths → `PathBuf` + `Option<PathBuf>` migration.
// These pin the contract that the four fields are typed as `PathBuf` (not
// `String`), and that the empty-string sentinel for `schema_file` is gone:
// absent → `None`, empty string in mast.toml → `None`, present → `Some(path)`.

#[test]
fn config_paths_are_pathbuf() {
    // Type-pinning test: assigning a `PathBuf` to each field must compile
    // and round-trip equality. Were any of the four fields a `String`, this
    // test would fail to type-check.
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(&dir, "mast.toml", "specs_dir = \"specs\"\n");
    let cfg = mast_config::load(&dir).expect("load should succeed");

    let _: &PathBuf = &cfg.path;
    let _: &PathBuf = &cfg.root;
    let _: &PathBuf = &cfg.specs_dir;
    let _: &Option<PathBuf> = &cfg.schema_file;

    // Sanity: the path components survived the migration.
    assert!(cfg.path.ends_with("mast.toml"));
    assert!(cfg.specs_dir.ends_with("specs"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn config_schema_file_absent_is_none() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    // No schema_file key in mast.toml.
    write_file(&dir, "mast.toml", "specs_dir = \"specs\"\n");

    let cfg = mast_config::load(&dir).expect("load should succeed");
    assert_eq!(
        cfg.schema_file, None,
        "missing schema_file in mast.toml must collapse to Option::None (M20 sentinel removal)"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn config_schema_file_empty_string_is_none() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    // Explicit empty string — pre-M20 this was the absent sentinel; M20
    // collapses it to `Option::None`.
    write_file(
        &dir,
        "mast.toml",
        "specs_dir = \"specs\"\nschema_file = \"\"\n",
    );

    let cfg = mast_config::load(&dir).expect("load should succeed");
    assert_eq!(
        cfg.schema_file, None,
        "empty-string schema_file must collapse to Option::None (M20 sentinel removal)"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn config_schema_file_present_is_some() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(&dir, "mspec.schema", "field foo\n  type: text\n");
    write_file(
        &dir,
        "mast.toml",
        "specs_dir = \"specs\"\nschema_file = \"mspec.schema\"\n",
    );

    let cfg = mast_config::load(&dir).expect("load should succeed");
    let expected = PathBuf::from(format!("{}/mspec.schema", dir));
    assert_eq!(
        cfg.schema_file,
        Some(expected),
        "present schema_file must be Some(canonicalized PathBuf)"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn config_r4_ancestor_walk_preserved() {
    // R4 acceptance gate: nested-subdirectory discovery still walks up to
    // the project root and the resolved fields stay anchored to the outer
    // root. Mirrors `discovery_from_nested_subdirectory` but asserts on
    // `PathBuf` equality post-M20.
    let root = temp_dir();
    mkdir(&root, "specs");
    write_file(&root, "mast.toml", "specs_dir = \"specs\"\n");
    let nested = mkdir(&root, "deeply/nested/sub/dir");

    let cfg = mast_config::load(&nested).expect("load from nested dir");
    assert_eq!(
        cfg.root,
        PathBuf::from(&root),
        "ancestor walk must terminate at the outer root, not at the nested subdir"
    );
    assert_eq!(cfg.path, PathBuf::from(format!("{}/mast.toml", root)));
    assert_eq!(cfg.specs_dir, PathBuf::from(format!("{}/specs", root)));

    let _ = std::fs::remove_dir_all(&root);
}

// ── line_width (prose-width policy) ────────────────────────────────────────

#[test]
fn line_width_defaults_when_absent() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(&dir, "mast.toml", "specs_dir = \"specs\"\n");

    let cfg = mast_config::load(&dir).expect("load should succeed");
    assert_eq!(cfg.line_width, mast_config::DEFAULT_LINE_WIDTH);
    assert_eq!(cfg.line_width, 180);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn line_width_explicit_value_is_honored() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(
        &dir,
        "mast.toml",
        "specs_dir = \"specs\"\nline_width = 100\n",
    );

    let cfg = mast_config::load(&dir).expect("load should succeed");
    assert_eq!(cfg.line_width, 100);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn line_width_below_minimum_is_rejected() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(
        &dir,
        "mast.toml",
        "specs_dir = \"specs\"\nline_width = 10\n",
    );

    let err = mast_config::load(&dir).expect_err("sub-minimum line_width must error");
    assert!(
        err.to_string().contains("line_width must be at least"),
        "unexpected error: {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn line_width_wrong_type_is_rejected() {
    let dir = temp_dir();
    mkdir(&dir, "specs");
    write_file(
        &dir,
        "mast.toml",
        "specs_dir = \"specs\"\nline_width = \"wide\"\n",
    );

    let err = mast_config::load(&dir).expect_err("string line_width must error");
    assert!(
        err.to_string()
            .contains("line_width must be a positive integer"),
        "unexpected error: {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
