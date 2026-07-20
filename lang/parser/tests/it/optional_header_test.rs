//! mast/3 PR6c: `lang:` and `version:` are OPTIONAL header fields.
//!
//! The parser already derives the `FileKind` from the caller (extension), so
//! `lang:` is not needed to determine kind. `version:` absence leaves
//! `SpecFile.version == None` (distinct from explicit `version: 0`). Both
//! omissions must parse cleanly. mast/2 files with both present are unchanged.

use mast_lang_ast::AsciiBuffer;

fn parse(input: &str) -> (mast_lang_ast::SpecFile, Vec<mast_lang_parser::ParseError>) {
    let buf = AsciiBuffer::parse(input.to_string()).expect("test fixture is ASCII");
    mast_lang_parser::parse(&buf)
}

#[test]
fn parses_without_lang_header() {
    // No `lang:` line. The FileKind is supplied by the caller (parse() == Mspec).
    let input = "spec: test\ntitle: T\nstatus: active\nversion: 1\n";
    let (sf, errors) = parse(input);
    assert!(
        errors.is_empty(),
        "expected no parse errors with lang absent, got {errors:?}"
    );
    assert_eq!(sf.spec_id, "test");
    assert_eq!(sf.version, Some(1));
    // No `lang:` line means the convenience projection stays empty — the parser
    // does NOT invent a value.
    assert!(sf.lang.is_empty(), "lang must stay empty when absent");
}

#[test]
fn parses_without_version_header() {
    // No `version:` line → version stays None (absent), not Some(0).
    let input = "lang: mast/2\nspec: test\ntitle: T\nstatus: active\n";
    let (sf, errors) = parse(input);
    assert!(
        errors.is_empty(),
        "expected no parse errors with version absent, got {errors:?}"
    );
    assert_eq!(sf.version, None, "absent version must be None");
}

#[test]
fn parses_without_lang_or_version() {
    let input = "spec: test\ntitle: T\nstatus: active\n";
    let (sf, errors) = parse(input);
    assert!(
        errors.is_empty(),
        "expected no parse errors with lang+version absent, got {errors:?}"
    );
    assert_eq!(sf.spec_id, "test");
    assert!(sf.lang.is_empty());
    assert_eq!(sf.version, None);
}

#[test]
fn mast2_header_unchanged() {
    // Regression: a normal mast/2 header with both present parses identically.
    let input = "lang: mast/2\nspec: test\ntitle: T\nstatus: active\nversion: 3\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "got {errors:?}");
    assert_eq!(sf.lang, "mast/2");
    assert_eq!(sf.version, Some(3));
}
