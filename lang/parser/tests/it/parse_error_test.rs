//! M29 — Per-variant `ParseError` Display tests.
//!
//! These tests verify that every typed `ParseError` variant renders the
//! exact byte string Go's parser previously emitted via the unit
//! `ParseError(String)` shape. The Display impl is the wire-bytes contract;
//! structural pattern-match access is additive.
//!
//! Each test constructs one variant directly (no parsing) and asserts the
//! byte string matches the legacy `line {N} col {M}: {body}` format Go
//! produces.

use mast_lang_ast::{AsciiBuffer, BlockKind, Pos};
use mast_lang_parser::ParseError;

/// Test-only helper that wraps a string literal in `AsciiBuffer`.
fn ascii(s: &str) -> AsciiBuffer {
    AsciiBuffer::parse(s.to_string()).expect("test fixture is ASCII")
}

#[test]
fn parse_error_each_variant_displays_correctly() {
    let pos = Pos { line: 42, col: 7 };

    // ExpectedKeyword — matches Go's `expected %q, got %q` body.
    let e = ParseError::ExpectedKeyword {
        kw: "spec",
        got: "spect".to_string(),
        pos: pos.clone(),
    };
    assert_eq!(
        e.to_string(),
        "line 42 col 7: expected \"spec\", got \"spect\""
    );

    // BlockOutOfOrder — Go: `block %q is out of order`.
    let e = ParseError::BlockOutOfOrder {
        block: BlockKind::Targets,
        block_lit: "Targets".to_string(),
        prev_phase: BlockKind::Defines,
        pos: pos.clone(),
    };
    assert_eq!(
        e.to_string(),
        "line 42 col 7: block \"Targets\" is out of order"
    );

    // MalformedHeader — Display body is `reason`.
    let e = ParseError::MalformedHeader {
        line: "spec: bad-id!".to_string(),
        pos: pos.clone(),
        reason: "spec ID has invalid character".to_string(),
    };
    assert_eq!(
        e.to_string(),
        "line 42 col 7: spec ID has invalid character"
    );

    // UnexpectedEof.
    let e = ParseError::UnexpectedEof {
        expected: "Then".to_string(),
        pos: pos.clone(),
    };
    assert_eq!(
        e.to_string(),
        "line 42 col 7: unexpected EOF, expected Then"
    );

    // InvalidIndentation.
    let e = ParseError::InvalidIndentation {
        expected: 2,
        got: 4,
        pos: pos.clone(),
    };
    assert_eq!(
        e.to_string(),
        "line 42 col 7: invalid indentation (expected 2, got 4)"
    );

    // DuplicateEntry — body matches Go's `duplicate <key>` format.
    let e = ParseError::DuplicateEntry {
        key: "block \"Targets\"".to_string(),
        pos: pos.clone(),
    };
    assert_eq!(e.to_string(), "line 42 col 7: duplicate block \"Targets\"");

    // Other — §8.1 escape hatch.
    let e = ParseError::Other {
        message: "syntax: bad token".to_string(),
        pos,
    };
    assert_eq!(e.to_string(), "line 42 col 7: syntax: bad token");
}

#[test]
fn parse_error_other_escape_hatch_works() {
    // The §8.1 escape hatch must accept any body string (even one that
    // contains characters Go would have emitted unescaped) and reproduce
    // the exact `line N col M: {message}` form.
    let e = ParseError::Other {
        message: "expected \"spec\", got \"spect\"".to_string(),
        pos: Pos { line: 1, col: 1 },
    };
    assert_eq!(
        e.to_string(),
        "line 1 col 1: expected \"spec\", got \"spect\""
    );
}

#[test]
fn parse_error_pos_accessor_returns_carried_pos() {
    let pos = Pos { line: 7, col: 3 };

    let cases = vec![
        ParseError::ExpectedKeyword {
            kw: "kw",
            got: "got".to_string(),
            pos: pos.clone(),
        },
        ParseError::BlockOutOfOrder {
            block: BlockKind::References,
            block_lit: "References".to_string(),
            prev_phase: BlockKind::Defines,
            pos: pos.clone(),
        },
        ParseError::MalformedHeader {
            line: "x".to_string(),
            pos: pos.clone(),
            reason: "y".to_string(),
        },
        ParseError::UnexpectedEof {
            expected: "Then".to_string(),
            pos: pos.clone(),
        },
        ParseError::InvalidIndentation {
            expected: 2,
            got: 0,
            pos: pos.clone(),
        },
        ParseError::DuplicateEntry {
            key: "k".to_string(),
            pos: pos.clone(),
        },
        ParseError::Other {
            message: "m".to_string(),
            pos: pos.clone(),
        },
    ];

    for e in &cases {
        assert_eq!(e.pos(), &pos, "pos accessor disagrees for {e:?}");
    }
}

#[test]
fn parse_returns_typed_parse_error_vec() {
    // End-to-end: parsing a broken input produces a `Vec<ParseError>`,
    // structurally accessible without substring-matching.
    let input = "lang: mast/2\nspec: foo\nbogus: line\n";
    let buf = ascii(input);
    let (_sf, errs) = mast_lang_parser::parse(&buf);
    // We don't require any specific count here — the structural fact is that
    // the type is now `Vec<ParseError>`, not `Vec<Box<dyn Error>>`. Nothing
    // about `errs` would compile under the pre-M29 boxed-trait shape.
    let _: Vec<ParseError> = errs;
}

#[test]
fn parse_error_real_parser_emits_typed_variants() {
    // Feed a deliberately broken header with a missing-keyword to confirm the
    // ExpectedKeyword variant is reachable from the real parser.
    // Drives parser past the early-bail path so the canonical wire bytes are
    // observable.
    let input = "lang: mast/2\nspec: ok\ntitle: T\nstatus: draft\nversion: 1\n\
                 Depends bogus\n";
    let buf = ascii(input);
    let (_sf, errs) = mast_lang_parser::parse(&buf);
    // At least one error containing `expected "on"` somewhere — body bytes
    // match Go's `expected "on", got "bogus"`. Either a typed
    // `ExpectedKeyword(on)` variant OR an `Other` whose message contains the
    // body satisfies the contract; both render the same wire bytes.
    let any_expected = errs.iter().any(|e| match e {
        ParseError::ExpectedKeyword { kw: "on", .. } => true,
        ParseError::Other { message, .. } => message.contains("expected \"on\""),
        _ => false,
    });
    assert!(
        any_expected,
        "expected at least one ExpectedKeyword(on) or Other with that body, got: {:?}",
        errs
    );
}
