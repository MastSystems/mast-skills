//! BUGFIX-3: `spec create --kind march|mtypes` scaffold must be parseable + lint-clean.
//!
//! TDD-RED: these tests currently FAIL because `create_template` raw-writes a
//! non-canonical scaffold (`Components\n`, `Edges\n`, `EdgeTypes\n`,
//! `ComponentTypes\n` headers) that does NOT parse — the canonical formatter
//! emits NO `Components` header and emits `Edges`/`EdgeTypes` only when
//! entries exist.  After the fix, all tests here must be GREEN.

#![forbid(unsafe_code)]

use mast_lang_testutil::TempProject;
use mast_manager_core::write::{create_spec, SpecCreateKind};

// ── Case 1: create_spec --kind march produces parseable + lint-clean bytes ───

/// `create_spec` with `SpecCreateKind::March` MUST produce a file that:
/// 1. Exists on disk after the call.
/// 2. Parses without errors under `FileKind::March`.
/// 3. Passes `lint_ast` with zero errors (lint-clean).
/// 4. Round-trips: `format(parse(bytes)) == bytes` (canonical).
#[test]
fn create_spec_march_produces_parseable_canonical_file() {
    use mast_lang_ast::{AsciiBuffer, FileKind};

    let proj = TempProject::new();

    let result = create_spec(
        &proj.path,
        "test-arch",
        "Test Arch",
        "draft",
        SpecCreateKind::March,
    );

    match result {
        Ok(pr) => {
            // File must exist.
            let path = std::path::Path::new(&pr.path);
            assert!(path.exists(), "march file must exist after create_spec");
            assert!(
                pr.path.ends_with(".march"),
                "created file must have .march extension, got: {}",
                pr.path
            );

            let on_disk = std::fs::read_to_string(path).expect("read .march file");

            // Must parse without errors.
            let buf = AsciiBuffer::parse(on_disk.clone()).expect("ascii");
            let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, FileKind::March);
            assert!(
                parse_errs.is_empty(),
                "created .march file must parse clean; errors: {parse_errs:#?}\ncontent:\n{on_disk}"
            );

            // Must be lint-clean (zero Error-severity findings).
            let findings = mast_lint::lint_ast(&ast);
            let errors: Vec<_> = findings
                .iter()
                .filter(|f| f.severity == mast_lint::Severity::Error)
                .collect();
            assert!(
                errors.is_empty(),
                "created .march file must be lint-clean; errors: {errors:#?}\ncontent:\n{on_disk}"
            );

            // Must round-trip (canonical).
            let canonical = mast_lang_format::format(&ast);
            assert_eq!(
                on_disk, canonical,
                "created .march file must be canonical (format(parse(bytes)) == bytes)"
            );
        }
        Err(e) => panic!("create_spec for .march must succeed, got: {e:?}"),
    }
}

// ── Case 2: create_spec --kind mtypes produces parseable + lint-clean bytes ──

/// `create_spec` with `SpecCreateKind::Mtypes` MUST produce a file that:
/// 1. Exists on disk after the call.
/// 2. Parses without errors under `FileKind::MarchTypes`.
/// 3. Passes `lint_ast` with zero errors (lint-clean).
/// 4. Round-trips: `format(parse(bytes)) == bytes` (canonical).
#[test]
fn create_spec_mtypes_produces_parseable_canonical_file() {
    use mast_lang_ast::{AsciiBuffer, FileKind};

    let proj = TempProject::new();

    let result = create_spec(
        &proj.path,
        "test-types",
        "Test Types",
        "draft",
        SpecCreateKind::Mtypes,
    );

    match result {
        Ok(pr) => {
            let path = std::path::Path::new(&pr.path);
            assert!(path.exists(), "mtypes file must exist after create_spec");
            assert!(
                pr.path.ends_with(".mtypes"),
                "created file must have .mtypes extension, got: {}",
                pr.path
            );

            let on_disk = std::fs::read_to_string(path).expect("read .mtypes file");

            // Must parse without errors.
            let buf = AsciiBuffer::parse(on_disk.clone()).expect("ascii");
            let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, FileKind::MarchTypes);
            assert!(
                parse_errs.is_empty(),
                "created .mtypes file must parse clean; errors: {parse_errs:#?}\ncontent:\n{on_disk}"
            );

            // Must be lint-clean.
            let findings = mast_lint::lint_ast(&ast);
            let errors: Vec<_> = findings
                .iter()
                .filter(|f| f.severity == mast_lint::Severity::Error)
                .collect();
            assert!(
                errors.is_empty(),
                "created .mtypes file must be lint-clean; errors: {errors:#?}\ncontent:\n{on_disk}"
            );

            // Must round-trip (canonical).
            let canonical = mast_lang_format::format(&ast);
            assert_eq!(
                on_disk, canonical,
                "created .mtypes file must be canonical (format(parse(bytes)) == bytes)"
            );
        }
        Err(e) => panic!("create_spec for .mtypes must succeed, got: {e:?}"),
    }
}

// ── Case 3: create_spec --kind march does NOT create a phantom .mspec ────────

#[test]
fn create_spec_march_does_not_create_phantom_mspec() {
    let proj = TempProject::new();

    let result = create_spec(
        &proj.path,
        "arch-no-phantom",
        "Arch",
        "draft",
        SpecCreateKind::March,
    );
    match result {
        Ok(_) => {}
        Err(e) => panic!("create_spec march must succeed, got: {e:?}"),
    }

    let phantom = std::path::Path::new(&proj.path).join("arch-no-phantom.mspec");
    assert!(
        !phantom.exists(),
        "phantom .mspec must NOT be created for a .march spec"
    );
}

// ── Case 4: create_spec --kind march returns AlreadyExists on duplicate ───────

#[test]
fn create_spec_march_already_exists_returns_error() {
    use mast_manager_core::pipeline::PipelineError;
    let proj = TempProject::new();

    // Create once.
    create_spec(
        &proj.path,
        "dup-arch",
        "Dup Arch",
        "draft",
        SpecCreateKind::March,
    )
    .expect("first create must succeed");

    // Second create must fail with AlreadyExists.
    let result = create_spec(
        &proj.path,
        "dup-arch",
        "Dup Arch",
        "draft",
        SpecCreateKind::March,
    );
    match result {
        Err(PipelineError::AlreadyExists(_)) => {}
        Err(e) => panic!("second create must return AlreadyExists, got Err: {e:?}"),
        Ok(_) => panic!("second create must return AlreadyExists, got Ok"),
    }
}
