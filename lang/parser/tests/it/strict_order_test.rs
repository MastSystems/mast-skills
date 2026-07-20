//! mast/3 Prep 2: configurable preamble phase ordering.
//!
//! The parser enforces a fixed preamble block order (`PARSE_ORDER`) and emits
//! `ParseError::BlockOutOfOrder` for out-of-order blocks. mast/3 relaxes this
//! ordering, so the parser grows a `strict_order` flag:
//!
//!  * Default / `parse(&str)` stays strict — out-of-order preamble blocks still
//!    emit `BlockOutOfOrder` (existing public behavior is unchanged).
//!  * With `strict_order = false`, the parser SKIPS emitting `BlockOutOfOrder`
//!    for out-of-order preamble blocks while still dispatching each block, so
//!    the partial AST is populated with the blocks that appeared.
//!
//! Duplicate-block detection (`DuplicateEntry`) is unaffected by the flag.
use mast_lang_ast::{AsciiBuffer, Ast, FileKind};
use mast_lang_parser::{parse, parse_str_with_options, ParseError};

fn ascii(s: &str) -> AsciiBuffer {
    AsciiBuffer::parse(s.to_string()).expect("test fixture is ASCII")
}

/// A spec whose preamble blocks are OUT OF ORDER: `Targets` (phase 2) appears
/// before `References` (phase 1). With strict ordering this is a
/// `BlockOutOfOrder` error.
const OUT_OF_ORDER: &str = "lang: mast/2
spec: foo
status: pending
version: 1

Targets
  $bar @file=src/bar.rs

References
  $baz @file=src/baz.rs

Rule R1
  Given x
  Then y
";

fn count_out_of_order(errors: &[ParseError]) -> usize {
    errors
        .iter()
        .filter(|e| matches!(e, ParseError::BlockOutOfOrder { .. }))
        .count()
}

// ── Strict (default) path: existing behavior must be preserved ─────────────

#[test]
fn strict_default_emits_block_out_of_order() {
    let buf = ascii(OUT_OF_ORDER);
    let (_sf, errors) = parse(&buf);
    assert!(
        count_out_of_order(&errors) >= 1,
        "strict parse should emit BlockOutOfOrder, got: {:?}",
        errors
    );
}

// ── Relaxed path: no BlockOutOfOrder, but blocks still parse ───────────────

#[test]
fn relaxed_order_suppresses_block_out_of_order_and_populates_ast() {
    let buf = ascii(OUT_OF_ORDER);
    let (ast, errors) =
        parse_str_with_options(&buf, FileKind::Mspec, /* strict_order */ false);

    assert_eq!(
        count_out_of_order(&errors),
        0,
        "relaxed parse must NOT emit BlockOutOfOrder, got: {:?}",
        errors
    );

    let sf = match ast {
        Ast::Mspec(sf) => sf,
        other => panic!("expected Ast::Mspec, got {:?}", other),
    };

    // Both out-of-order blocks must still have been dispatched and populated.
    assert_eq!(
        sf.references.len(),
        1,
        "References block should have parsed despite being out of order: {:?}",
        sf.references
    );
    assert_eq!(
        sf.targets.len(),
        1,
        "Targets block should have parsed despite being out of order: {:?}",
        sf.targets
    );
    // And the rule body after the preamble must still parse.
    assert_eq!(sf.rules.len(), 1, "rule should have parsed: {:?}", sf.rules);
}

// ── Duplicate detection is independent of the ordering flag ────────────────

#[test]
fn relaxed_order_still_reports_duplicate_blocks() {
    let dup = "lang: mast/2
spec: foo
status: pending
version: 1

References
  $a @file=src/a.rs

References
  $b @file=src/b.rs
";
    let buf = ascii(dup);
    let (_ast, errors) = parse_str_with_options(&buf, FileKind::Mspec, false);
    let has_dup = errors
        .iter()
        .any(|e| matches!(e, ParseError::DuplicateEntry { .. }));
    assert!(
        has_dup,
        "duplicate-block detection must survive relaxed ordering, got: {:?}",
        errors
    );
}
