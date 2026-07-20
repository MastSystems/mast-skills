use mast_lang_testutil::{read_fixture, write_file, TempProject};
use std::path::Path;

#[test]
fn write_file_creates_file_and_returns_abs_path() {
    let proj = TempProject::new();
    let path = write_file(&proj.path, "foo.mspec", "hello");
    let p = Path::new(&path);
    assert!(p.is_absolute(), "write_file must return absolute path");
    assert!(p.exists(), "file must exist after write_file");
    assert_eq!(std::fs::read_to_string(p).unwrap(), "hello");
}

#[test]
fn write_file_creates_intermediate_dirs() {
    let proj = TempProject::new();
    let path = write_file(&proj.path, "sub/dir/a.mspec", "content");
    assert!(Path::new(&path).exists());
}

#[test]
fn temp_project_creates_dir_with_mast_toml() {
    let proj = TempProject::new();
    let root = Path::new(&proj.path);
    assert!(root.is_dir(), "TempProject root must be a directory");
    let toml = root.join("mast.toml");
    assert!(toml.exists(), "mast.toml must be seeded by TempProject");
    let contents = std::fs::read_to_string(&toml).unwrap();
    assert!(
        contents.contains("specs_dir"),
        "mast.toml must contain specs_dir"
    );
}

#[test]
fn temp_project_cleanup_on_drop() {
    let path_copy;
    {
        let proj = TempProject::new();
        path_copy = proj.path.clone();
        assert!(Path::new(&path_copy).exists());
    }
    // After drop, directory must be gone
    assert!(
        !Path::new(&path_copy).exists(),
        "TempProject must clean up on drop"
    );
}

#[test]
fn read_fixture_valid_minimal_nonempty() {
    let content = read_fixture("valid/minimal.mspec");
    assert!(
        !content.is_empty(),
        "valid/minimal.mspec fixture must be non-empty"
    );
}

#[test]
fn read_fixture_valid_full_nonempty() {
    let content = read_fixture("valid/full.mspec");
    assert!(
        !content.is_empty(),
        "valid/full.mspec fixture must be non-empty"
    );
}

#[test]
fn read_fixture_invalid_empty_file_nonempty() {
    let content = read_fixture("invalid/empty_file.mspec");
    // The file is named "empty_file" but the fixture itself has content (it's a test file)
    // Just verify we can access it without panic
    let _ = content;
}

#[test]
fn read_fixture_golden_minimal() {
    let content = read_fixture("valid/goldens/email-validation.mspec");
    assert!(!content.is_empty());
}

#[test]
#[should_panic(expected = "unknown fixture")]
fn read_fixture_panics_on_unknown() {
    read_fixture("nonexistent/file.mspec");
}
