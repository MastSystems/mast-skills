//! Integration tests for the layer-dispatch shim per `lang-march` R3.
//!
//! Each `.mspec` / `.march` / `.mtypes` file extension MUST route to the
//! matching `Ast` variant; unknown extensions MUST surface
//! `ParseError::UnknownExtension`; missing files MUST surface
//! `ParseError::Io`.

use std::fs;

use mast_lang_ast::{Ast, FileKind};
use mast_lang_layer_dispatch::parse_file;
use mast_lang_parser::ParseError;
use tempfile::tempdir;

const MINIMAL_MSPEC: &str =
    "lang: mast/2\nspec: layer-dispatch-fixture\nstatus: pending\nversion: 1\n";
const MINIMAL_MARCH: &str =
    "lang: march/1\nspec: layer-dispatch-march\nstatus: pending\nversion: 1\n";
const MINIMAL_MTYPES: &str =
    "lang: march-types/1\nspec: layer-dispatch-mtypes\nstatus: pending\nversion: 1\n";

#[test]
fn parse_file_dispatches_mspec_extension_to_ast_mspec() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("foo.mspec");
    fs::write(&path, MINIMAL_MSPEC).expect("write fixture");

    let (ast, errs) = parse_file(&path).expect("dispatch succeeds");
    assert!(errs.is_empty(), "unexpected parse errors: {errs:?}");
    assert_eq!(ast.kind(), FileKind::Mspec);
    assert!(matches!(ast, Ast::Mspec(_)));
    assert_eq!(
        ast.as_mspec().expect("mspec branch").spec_id.as_str(),
        "layer-dispatch-fixture"
    );
}

#[test]
fn parse_file_dispatches_march_extension_to_ast_march() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("bar.march");
    fs::write(&path, MINIMAL_MARCH).expect("write fixture");

    let (ast, errs) = parse_file(&path).expect("dispatch succeeds");
    assert!(errs.is_empty(), "unexpected parse errors: {errs:?}");
    assert_eq!(ast.kind(), FileKind::March);
    assert!(matches!(ast, Ast::March(_)));
}

#[test]
fn parse_file_dispatches_mtypes_extension_to_ast_march_types() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("arch.mtypes");
    fs::write(&path, MINIMAL_MTYPES).expect("write fixture");

    let (ast, errs) = parse_file(&path).expect("dispatch succeeds");
    assert!(errs.is_empty(), "unexpected parse errors: {errs:?}");
    assert_eq!(ast.kind(), FileKind::MarchTypes);
    assert!(matches!(ast, Ast::MarchTypes(_)));
}

#[test]
fn parse_file_rejects_unknown_extension() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("notes.txt");
    fs::write(&path, "irrelevant").expect("write fixture");

    let err = parse_file(&path).expect_err("unknown extension must error");
    match err {
        ParseError::UnknownExtension { extension } => assert_eq!(extension, ".txt"),
        other => panic!("expected UnknownExtension, got {other:?}"),
    }
}

#[test]
fn parse_file_rejects_extensionless_path() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("README");
    fs::write(&path, "irrelevant").expect("write fixture");

    let err = parse_file(&path).expect_err("extensionless path must error");
    match err {
        ParseError::UnknownExtension { extension } => assert_eq!(extension, ""),
        other => panic!("expected UnknownExtension, got {other:?}"),
    }
}

#[test]
fn parse_file_surfaces_io_error_for_missing_file() {
    let path = std::path::PathBuf::from("/nonexistent/layer-dispatch/missing.mspec");
    let err = parse_file(&path).expect_err("missing file must error");
    match err {
        ParseError::Io {
            path: reported,
            message,
        } => {
            assert_eq!(reported, path.display().to_string());
            assert!(!message.is_empty(), "io message should be populated");
        }
        other => panic!("expected Io, got {other:?}"),
    }
}
