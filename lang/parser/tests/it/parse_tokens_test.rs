//! `lang-march` Task 2.2: regression tests for the unified parser entry
//! `parse_tokens(tokens: &mut TokenStream, kind: FileKind)`.
//!
//! Coverage:
//!
//! * `parse_tokens(_, FileKind::Mspec)` produces the same `SpecFile` shape
//!   as the legacy `parse(input)` wrapper — confirming the front-end factor
//!   is byte-equivalent.
//! * `parse_tokens(_, FileKind::March)` returns `Ast::March(MarchFile { … })`
//!   with the shared front-end populated and an empty body (body parsers
//!   are stubbed in this task; Task 2.4 wires them up).
//! * `parse_tokens(_, FileKind::MarchTypes)` returns
//!   `Ast::MarchTypes(MtypesFile { … })` with empty body for the same
//!   reason.
//!
//! These tests cement the entry-signature contract before Task 2.4 (which
//! lands the L6/L5 body productions) starts filling in the stubs.

use mast_lang_ast::{AsciiBuffer, Ast, FileKind};
use mast_lang_lexer::Lexer;
use mast_lang_parser::{parse, parse_tokens};

/// Test-only helper that wraps a string literal in `AsciiBuffer`. A
/// non-ASCII byte in a test fixture is a test bug, not a production
/// failure, so the `.expect()` panic is appropriate.
fn ascii(s: &str) -> AsciiBuffer {
    AsciiBuffer::parse(s.to_string()).expect("test fixture is ASCII")
}

/// A minimal valid `.mspec` fixture exercising the shared front-end (header
/// plus the two simplest preamble blocks). Used by both the legacy
/// `parse()` path and the new `parse_tokens()` path to confirm byte-shape
/// parity.
const MSPEC_MINIMAL: &str = "lang: mast/2
spec: foo
title: x
status: pending
version: 1

References
  $r1 @file=lang/parser/src/lib.rs

Targets
  $t1 @file=lang/parser/src/lib.rs
";

#[test]
fn parse_tokens_mspec_matches_parse() {
    let buf = ascii(MSPEC_MINIMAL);
    let (legacy_sf, legacy_errs) = parse(&buf);

    let mut tokens = Lexer::new(&buf);
    let (ast, errs) = parse_tokens(&mut tokens, FileKind::Mspec);

    assert_eq!(legacy_errs.len(), errs.len(), "error count drift");
    assert_eq!(ast.kind(), FileKind::Mspec);

    let new_sf = match ast {
        Ast::Mspec(sf) => sf,
        other => panic!("expected Ast::Mspec, got kind {:?}", other.kind()),
    };

    // The two parses MUST produce identical SpecFile content. We compare the
    // load-bearing fields rather than `Debug`-eq (the `Pos` fields are set
    // by the lexer identically in both paths, so this is a tight check).
    assert_eq!(new_sf.lang, legacy_sf.lang);
    assert_eq!(new_sf.spec_id, legacy_sf.spec_id);
    assert_eq!(new_sf.spec_title, legacy_sf.spec_title);
    assert_eq!(new_sf.status.as_str(), legacy_sf.status.as_str());
    assert_eq!(new_sf.version, legacy_sf.version);
    assert_eq!(new_sf.references.len(), legacy_sf.references.len());
    assert_eq!(new_sf.targets.len(), legacy_sf.targets.len());
    assert_eq!(new_sf.references.len(), 1, "expected one reference entry");
    assert_eq!(new_sf.targets.len(), 1, "expected one target entry");
    assert_eq!(new_sf.references[0].symbol, "r1");
    assert_eq!(new_sf.targets[0].symbol, "t1");
}

#[test]
fn parse_tokens_march_returns_march_variant() {
    // The same shared-front-end shape is parsed; the body is empty because
    // Task 2.4 hasn't wired `parse_march_body` up yet. Fixture mirrors the
    // task's acceptance criterion (mast/1 + lang: march/1 still works
    // because the parser is permissive on `lang:`).
    let input = "lang: march/1
spec: foo
title: x
status: pending
version: 1
";

    let buf = ascii(input);
    let mut tokens = Lexer::new(&buf);
    let (ast, errs) = parse_tokens(&mut tokens, FileKind::March);
    assert!(
        errs.is_empty(),
        "expected zero parse errors, got: {:?}",
        errs
    );

    assert_eq!(ast.kind(), FileKind::March);
    let march = match ast {
        Ast::March(m) => m,
        other => panic!("expected Ast::March, got kind {:?}", other.kind()),
    };

    // Shared front-end populated:
    assert!(
        !march.header_fields.is_empty(),
        "header fields populated by shared front-end"
    );

    // Body stubs — Task 2.4 will fill these in:
    assert!(
        march.components.is_empty(),
        "components empty until Task 2.4"
    );
    assert!(march.edges.is_empty(), "edges empty until Task 2.4");
}

#[test]
fn parse_tokens_mtypes_returns_marchtypes_variant() {
    let input = "lang: march-types/1
spec: foo
title: x
status: pending
version: 1
";

    let buf = ascii(input);
    let mut tokens = Lexer::new(&buf);
    let (ast, errs) = parse_tokens(&mut tokens, FileKind::MarchTypes);
    assert!(
        errs.is_empty(),
        "expected zero parse errors, got: {:?}",
        errs
    );

    assert_eq!(ast.kind(), FileKind::MarchTypes);
    let mtypes = match ast {
        Ast::MarchTypes(m) => m,
        other => panic!("expected Ast::MarchTypes, got kind {:?}", other.kind()),
    };

    // Shared front-end populated; body stubs empty until Task 2.4 lands.
    assert!(!mtypes.header_fields.is_empty());
    assert!(
        mtypes.edge_types.is_empty(),
        "edge_types empty until Task 2.4"
    );
}

#[test]
fn legacy_parse_still_returns_spec_file() {
    // R4 `one_parser_entry` invariant + ~30-caller backwards-compatibility:
    // the `parse(input) -> (SpecFile, Vec<ParseError>)` return type MUST
    // NOT change. The input type tightens from `&str` to `&AsciiBuffer`
    // per the lsp-adapter ASCII-only refinement.
    let buf = ascii(MSPEC_MINIMAL);
    let (_sf, errs): (mast_lang_ast::SpecFile, Vec<mast_lang_parser::ParseError>) = parse(&buf);
    assert!(errs.is_empty(), "minimal fixture should parse cleanly");
}

#[test]
fn ast_kind_round_trip() {
    // Each parse output's `kind()` reports the same `FileKind` value the
    // entry was called with — i.e. the dispatch is total.
    for kind in [FileKind::Mspec, FileKind::March, FileKind::MarchTypes] {
        let buf = ascii("lang: mast/2\nspec: x\nstatus: pending\nversion: 1\n");
        let mut tokens = Lexer::new(&buf);
        let (ast, _) = parse_tokens(&mut tokens, kind);
        assert_eq!(ast.kind(), kind, "kind() round-trip for {:?}", kind);
    }
}
