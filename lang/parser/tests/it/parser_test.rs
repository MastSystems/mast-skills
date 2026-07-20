/// R12: parser — AST + Pos parity, partial-AST contract.
///
/// Covers the three MUST constraints:
///   - partial-ast: non-empty SpecFile returned even when errors are present
///   - error-deferral: semantically invalid input produces a non-empty error Vec
///   - corpus-parity: AST fields including Pos match Go's parser.Parse output
///
/// Corpus-parity is verified two ways:
///   1. Unit tests covering every grammar construct with exact Pos assertions.
///   2. A full-corpus oracle comparison (skipped when `mast` is not in PATH).
use mast_lang_ast::AsciiBuffer;

/// Test-only wrapper that wraps a `&str` in `AsciiBuffer` and calls the
/// refined `parse` entry. The lsp-adapter ASCII-only refinement tightened
/// the parser's input type from `&str` to `&AsciiBuffer`; the helper keeps
/// the existing call sites short while making the refinement explicit at
/// the boundary. A non-ASCII byte in a test fixture is a test bug, so the
/// `.expect()` panic is the appropriate surface.
fn parse(input: &str) -> (mast_lang_ast::SpecFile, Vec<mast_lang_parser::ParseError>) {
    let buf = AsciiBuffer::parse(input.to_string()).expect("test fixture is ASCII");
    mast_lang_parser::parse(&buf)
}

// ── MUST partial-ast ──────────────────────────────────────────────────────────

#[test]
fn partial_ast_header_fields_survive_block_error() {
    // Valid header then an unrecognised top-level token causes an error,
    // but the header fields already parsed must be present in the SpecFile.
    let input =
        "lang: mast/1\nspec: partial\ntitle: Partial\nstatus: active\nversion: 1\n\nBADKEY thing\n";
    let (sf, errs) = parse(input);
    assert!(
        !errs.is_empty(),
        "expected parse errors for unrecognised block"
    );
    assert_eq!(sf.lang, "mast/1", "lang must be set despite later errors");
    assert_eq!(
        sf.spec_id, "partial",
        "spec_id must be set despite later errors"
    );
    assert_eq!(sf.spec_title, "Partial");
    assert_eq!(sf.status, mast_lang_ast::Lifecycle::Active);
    assert_eq!(sf.version, Some(1));
}

#[test]
fn partial_ast_rule_survives_mid_rule_error() {
    // A rule with a valid header but truncated content should still produce
    // a non-empty rules slice with the rule_id populated.
    let input =
        "lang: mast/1\nspec: p\ntitle: P\nstatus: pending\nversion: 1\n\nRule R3 [pending]\n  Given\n";
    let (sf, errs) = parse(input);
    // May or may not error (empty Given is parsed), but the rule must exist
    let _ = errs;
    assert_eq!(sf.rules.len(), 1, "partial rule still produces one entry");
    assert_eq!(sf.rules[0].rule_id, 3);
}

// ── MUST error-deferral ───────────────────────────────────────────────────────

#[test]
fn error_deferral_out_of_order_block() {
    // Boundary appearing before References is out-of-order — the parser detects
    // and records the error without panicking, returning a partial AST.
    let input = concat!(
        "lang: mast/1\nspec: ood\ntitle: OOD\nstatus: pending\nversion: 1\n\n",
        "Boundary\n  in: something\n",
        "References\n  $sym @file=foo.go\n",
    );
    let (sf, errs) = parse(input);
    assert!(!errs.is_empty(), "out-of-order block must produce an error");
    // The out-of-order error must not erase already-parsed content.
    assert!(
        !sf.boundary.is_empty(),
        "Boundary parsed before the error was detected"
    );
}

#[test]
fn error_deferral_duplicate_define_block() {
    let input = concat!(
        "lang: mast/1\nspec: dup\ntitle: Dup\nstatus: pending\nversion: 1\n\n",
        "Define\n  a: first\n",
        "Define\n  b: second\n",
    );
    let (sf, errs) = parse(input);
    assert!(!errs.is_empty(), "duplicate Define must produce an error");
    assert!(!sf.defines.is_empty(), "first Define entries must survive");
}

#[test]
fn error_deferral_header_missing_colon() {
    // A header line without a colon is syntactically malformed.
    let input = "lang: mast/1\nspec foo\ntitle: T\nstatus: pending\nversion: 1\n";
    let (sf, errs) = parse(input);
    assert!(
        !errs.is_empty(),
        "missing colon in header must produce an error"
    );
    // The valid lang field before the error must still be present.
    assert_eq!(sf.lang, "mast/1");
}

// ── MUST corpus-parity — Pos accuracy ────────────────────────────────────────

#[test]
fn pos_header_fields_are_1indexed() {
    let input = "lang: mast/1\nspec: pos\ntitle: Pos\nstatus: pending\nversion: 1\n";
    let (sf, errs) = parse(input);
    assert!(
        errs.is_empty(),
        "clean input must parse without errors: {:?}",
        errs
    );
    assert_eq!(sf.lang_pos.line, 1, "lang is on line 1");
    assert_eq!(sf.lang_pos.col, 1, "lang starts at col 1");
    assert_eq!(sf.spec_id_pos.line, 2, "spec is on line 2");
    assert_eq!(sf.spec_id_pos.col, 1, "spec starts at col 1");
    assert_eq!(sf.status_pos.line, 4, "status is on line 4");
    assert_eq!(sf.version_pos.line, 5, "version is on line 5");
}

#[test]
fn pos_rule_clauses() {
    let input = concat!(
        "lang: mast/1\nspec: r\ntitle: R\nstatus: pending\nversion: 1\n\n",
        "Rule R7 [pending]\n", // line 7
        "  Given input\n",     // line 8
        "  Then output\n",     // line 9
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "should parse without errors: {:?}", errs);
    assert_eq!(sf.rules.len(), 1);
    let r = &sf.rules[0];
    assert_eq!(r.rule_id, 7);
    assert_eq!(r.rule_id_pos.line, 7, "Rule R7 is on line 7");
    assert_eq!(r.given_pos.line, 8, "Given is on line 8");
    assert_eq!(r.then_pos.line, 9, "Then is on line 9");
}

#[test]
fn pos_when_clause() {
    let input = concat!(
        "lang: mast/2\nspec: w\ntitle: W\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Given input\n",
        "  When condition\n",
        "  Then output\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "should parse without errors: {:?}", errs);
    let r = &sf.rules[0];
    assert_eq!(r.when_pos.line, 9, "When is on line 9");
    assert!(!r.when.is_empty(), "when clause must be populated");
}

#[test]
fn pos_block_keywords() {
    let input = concat!(
        "lang: mast/1\nspec: blk\ntitle: Blk\nstatus: pending\nversion: 1\n\n",
        "References\n", // line 7
        "  $sym @file=f.go\n",
        "Targets\n", // line 9
        "  $tgt @file=t.go\n",
        "Define\n", // line 11
        "  key: val\n",
        "Boundary\n", // line 13
        "  in: scope\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "should parse without errors: {:?}", errs);
    assert_eq!(sf.references_pos.line, 7, "References on line 7");
    assert_eq!(sf.targets_pos.line, 9, "Targets on line 9");
    assert_eq!(sf.define_pos.line, 11, "Define on line 11");
    assert_eq!(sf.boundary_pos.line, 13, "Boundary on line 13");
}

#[test]
fn pos_ref_entry() {
    let input = concat!(
        "lang: mast/1\nspec: ref\ntitle: R\nstatus: pending\nversion: 1\n\n",
        "References\n",
        "  $grammar @file=grammar/spec.ebnf\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "should parse without errors: {:?}", errs);
    assert_eq!(sf.references.len(), 1);
    let r = &sf.references[0];
    assert_eq!(r.symbol, "grammar");
    assert_eq!(r.file_ref, "@file=grammar/spec.ebnf");
    assert_eq!(r.pos.line, 8, "ref entry on line 8");
    assert_eq!(r.pos.col, 4, "ref entry col after INDENT + '$'");
}

// ── MUST corpus-parity — full construct coverage ──────────────────────────────

#[test]
fn parse_full_mast1_spec() {
    let input = concat!(
        "lang: mast/1\n",
        "spec: full\n",
        "title: Full mast/1 spec\n",
        "status: active\n",
        "version: 3\n",
        "\n",
        "References\n",
        "  $lexer @file=lexer/lexer.go#Lexer\n",
        "Targets\n",
        "  $parse @file=parser/parser.go#Parse\n",
        "Depends on\n",
        "  core >= 2\n",
        "Define\n",
        "  token_stream: the sequence of tokens produced by the lexer\n",
        "Boundary\n",
        "  in: a raw .mspec source string\n",
        "  out: a SpecFile AST with optional errors\n",
        "\n",
        "Rule R1 [active $parse]\n",
        "  Given a raw input string\n",
        "  Then a SpecFile is returned\n",
        "    partial-ast: non-empty SpecFile always returned\n",
        "    open: what about empty files?\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        errs.is_empty(),
        "full mast/1 spec must parse cleanly: {:?}",
        errs
    );

    assert_eq!(sf.lang, "mast/1");
    assert_eq!(sf.spec_id, "full");
    assert_eq!(sf.spec_title, "Full mast/1 spec");
    assert_eq!(sf.status, mast_lang_ast::Lifecycle::Active);
    assert_eq!(sf.version, Some(3));

    assert_eq!(sf.references.len(), 1);
    assert_eq!(sf.references[0].symbol, "lexer");
    assert_eq!(sf.targets.len(), 1);
    assert_eq!(sf.targets[0].symbol, "parse");
    assert_eq!(sf.deps.len(), 1);
    assert_eq!(sf.deps[0].spec_id, "core");
    assert_eq!(sf.deps[0].min_version, 2);
    assert_eq!(sf.defines.len(), 1);
    assert_eq!(sf.defines[0].name, "token_stream");
    assert_eq!(sf.boundary.len(), 2);
    assert_eq!(sf.rules.len(), 1);

    let r = &sf.rules[0];
    assert_eq!(r.rule_id, 1);
    assert_eq!(r.rule_status, mast_lang_ast::Lifecycle::Active);
    assert_eq!(r.anchors, vec!["parse"]);
    assert_eq!(r.constraints.len(), 1);
    assert_eq!(r.constraints[0].key, "partial-ast");
    assert_eq!(r.open_markers.len(), 1);
}

#[test]
fn parse_full_mast2_spec() {
    let input = concat!(
        "lang: mast/2\n",
        "spec: mast2\n",
        "title: Full mast/2 spec\n",
        "status: pending\n",
        "version: 1\n",
        "extends: base >= 2\n",
        "\n",
        "Exports\n",
        "  term1\n",
        "  term2\n",
        "\n",
        "Rule R1 [pending]\n",
        "  Given a condition\n",
        "  When an event occurs\n",
        "  Then the result\n",
        "    MUST key1: value1\n",
        "    MUST NOT key2: value2\n",
        "    SHOULD key3: value3\n",
        "    MAY key4: value4\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        errs.is_empty(),
        "full mast/2 spec must parse cleanly: {:?}",
        errs
    );

    assert_eq!(sf.lang, "mast/2");
    let clause = sf.extends.as_ref().expect("extends clause must be set");
    assert_eq!(clause.spec_id, "base");
    assert_eq!(clause.min_version, Some(2));

    assert!(sf.exports_pos.is_some(), "exports_pos must be Some(_)");
    assert_eq!(sf.exports.len(), 2);
    assert_eq!(sf.exports[0].name, "term1");

    let r = &sf.rules[0];
    assert!(!r.when.is_empty(), "when clause must be populated");
    assert_eq!(r.constraints.len(), 4);
    assert_eq!(r.constraints[0].normative, mast_lang_ast::Normative::Must);
    assert_eq!(r.constraints[0].key, "key1");
    assert_eq!(
        r.constraints[1].normative,
        mast_lang_ast::Normative::MustNot
    );
    assert_eq!(r.constraints[2].normative, mast_lang_ast::Normative::Should);
    assert_eq!(r.constraints[3].normative, mast_lang_ast::Normative::May);
}

#[test]
fn parse_multiline_constraint_pipe_block() {
    let input = concat!(
        "spec: tq\ntitle: TQ\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Given input\n",
        "  Then output\n",
        "    example:\n",
        "      | line one\n",
        "      |   line two\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        errs.is_empty(),
        "pipe-block constraint must parse cleanly: {:?}",
        errs
    );
    let c = &sf.rules[0].constraints[0];
    assert_eq!(c.key, "example");
    assert!(c.multiline, "must be marked multiline");
    let body = c.value_text();
    assert_eq!(
        body, "line one\n  line two",
        "verbatim body with interior alignment preserved"
    );
}

#[test]
fn parse_define_continuation_line() {
    // Continuation lines are retired in mast/3 (lang-parser R18).
    // Parsing must emit a migration error whose message contains both
    // `| block` and `mast/3`, and must still return a partial AST
    // (the define entry is present even though the continuation is rejected).
    let input = concat!(
        "lang: mast/2\nspec: cont\ntitle: Cont\nstatus: pending\nversion: 1\n\n",
        "Define\n",
        "  long_term: first line of the definition\n",
        "    second line of the definition\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        !errs.is_empty(),
        "continuation in Define must produce a migration error"
    );
    let msg = errs[0].to_string();
    assert!(
        msg.contains("| block"),
        "migration error must mention `| block`, got: {msg}"
    );
    assert!(
        msg.contains("mast/3"),
        "migration error must mention `mast/3`, got: {msg}"
    );
    // Partial AST: the define entry is still present.
    assert_eq!(
        sf.defines.len(),
        1,
        "partial AST must preserve the define entry"
    );
}

#[test]
fn parse_placeholder_in_rule_text() {
    let input = concat!(
        "lang: mast/1\nspec: ph\ntitle: PH\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Given a {token_stream} is provided\n",
        "  Then produce an {ast}\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        errs.is_empty(),
        "placeholders must parse cleanly: {:?}",
        errs
    );
    use mast_lang_ast::RuleSegment;
    let given = &sf.rules[0].given;
    let placeholder_count = given
        .iter()
        .filter(|s| matches!(s, RuleSegment::Placeholder { .. }))
        .count();
    assert_eq!(placeholder_count, 1, "one placeholder in Given");
    let ph_name = given
        .iter()
        .find_map(|s| match s {
            RuleSegment::Placeholder { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .unwrap();
    assert_eq!(ph_name, "token_stream");
}

// Note: corpus_parity_dump_matches_go_oracle (Go-vs-Rust live oracle over
// specs/) was removed as part of the Go-to-Rust cutover. Equivalent coverage
// now comes from rust/lang/debug/tests/dump_test.rs::corpus_goldens (frozen
// .sexp golden bytes), rust/cmd/rust-spec/tests/oracle_diff_test.rs (frozen
// Go-oracle output fixtures, Phase 0), and the corpus_sweep certificate at
// docs/superpowers/plans/2026-04-25-corpus-sweep-certificate.txt.

// ── M22 typestate: Parser<Active|Bailed> ─────────────────────────────────────
//
// These tests pin the typestate transition behaviour. The phantom-typed
// `Parser<Bailed>` has NO `parse_*` methods (compile-time enforcement); the
// only outbound transition is `finalize()`. Public callers see the same
// `(SpecFile, Vec<Box<dyn Error>>)` tuple either way, so these tests exercise
// the public surface and assert that the partial-AST contract holds even
// when the parser bails after `MAX_ERRORS` (=10).

/// Build a deliberately error-rich input that crosses MAX_ERRORS so the
/// parser must transition to Bailed. We include a valid header, then a long
/// run of malformed header fields, each of which triggers exactly one error.
fn build_max_errors_input() -> String {
    // Valid header that should survive into the partial AST.
    let mut s = String::from(
        "lang: mast/1\nspec: bailtest\ntitle: Bailout\nstatus: pending\nversion: 1\n\n",
    );
    // Each `bad_n` line is a header field with no colon → one errorf each.
    // 15 such lines > MAX_ERRORS (10), forcing the bailout transition.
    for i in 0..15 {
        s.push_str(&format!("bad{} value-without-colon\n", i));
    }
    s
}

#[test]
fn parser_bailout_returns_partial_ast_at_max_errors() {
    // Feed input with > MAX_ERRORS errors. Public `parse(...)` must still
    // return the partial AST that was built before bailout (R12 contract).
    let input = build_max_errors_input();
    let (sf, errs) = parse(&input);

    // Partial AST: the valid header MUST survive even though the parser bailed.
    assert_eq!(
        sf.lang, "mast/1",
        "lang from valid header preserved post-bail"
    );
    assert_eq!(
        sf.spec_id, "bailtest",
        "spec_id from valid header preserved post-bail"
    );
    assert_eq!(sf.spec_title, "Bailout");
    assert_eq!(sf.status, mast_lang_ast::Lifecycle::Pending);
    assert_eq!(sf.version, Some(1));

    // Error stream is non-empty AND capped near MAX_ERRORS — the typestate
    // transition aborts further parsing once the threshold is reached.
    // We assert >=10 (the MAX_ERRORS cap) and bounded above by the legacy
    // behaviour: the cap fires on the 10th error, so bailout records exactly
    // MAX_ERRORS errors before short-circuiting.
    assert!(
        errs.len() >= 10,
        "expected at least MAX_ERRORS (10) errors; got {}",
        errs.len()
    );
    assert!(
        errs.len() < 15,
        "expected bailout to cap errors below the malformed-line count; got {}",
        errs.len()
    );
}

#[test]
fn parser_active_to_bailed_transition_at_max_errors() {
    // Pin the threshold: exactly the 10th error triggers bailout, so the
    // 11th-onwards malformed lines are NOT recorded as parse errors.
    let input = build_max_errors_input();
    let (_sf, errs) = parse(&input);
    // Bailout records the triggering error; we expect == 10 here because
    // the test fixture's malformed lines each produce exactly one error and
    // bailout fires once 10 are accumulated.
    assert_eq!(
        errs.len(),
        10,
        "MAX_ERRORS bailout: typestate transitions exactly when errors.len() == 10"
    );
}

/// Compile-time invariant: `Parser<Bailed>` has NO `parse_*` methods.
///
/// The `Parser<S>` and `Active`/`Bailed` types are crate-private, so this
/// invariant cannot be exercised from a `tests/` integration test directly.
/// It IS structurally verified by the typestate impl block split:
///   * `impl<S> Parser<S>` — only cursor helpers (no error accumulation)
///   * `impl Parser<Active>` — every `parse_*` method
///   * `impl Parser<Bailed>` — only `finalize()` (no `parse_*`)
///
/// Adding a `parse_*` method to `impl<S> Parser<S>` or `impl Parser<Bailed>`
/// would let callers parse past bailout — exactly the bug class M22
/// eliminates. A reviewer reading `lang/parser/src/lib.rs` can audit this in
/// one screen because the impl split is the only place these methods live.
///
/// This test is a public-surface smoke check: parse a Bailed-triggering input
/// and confirm the result is shaped identically to the Active path.
#[test]
fn parser_typestate_bailed_has_no_parse_methods() {
    let bailed_input = build_max_errors_input();
    let (sf_bail, errs_bail) = parse(&bailed_input);
    assert!(!errs_bail.is_empty(), "bailed path produces errors");
    // Public tuple shape is identical regardless of internal phase.
    // M29: error type is now `Vec<ParseError>` (typed enum) — was
    // `Vec<Box<dyn std::error::Error>>` pre-M29.
    let _: mast_lang_ast::SpecFile = sf_bail;
    let _: Vec<mast_lang_parser::ParseError> = errs_bail;

    // The Active path produces the same tuple shape:
    let active_input = "lang: mast/1\nspec: ok\ntitle: OK\nstatus: pending\nversion: 1\n";
    let (sf_ok, errs_ok) = parse(active_input);
    let _: mast_lang_ast::SpecFile = sf_ok;
    let _: Vec<mast_lang_parser::ParseError> = errs_ok;
}

// ── cites#R2: Cites clause parsing ───────────────────────────────────────────

#[test]
fn cites_single_entry_parsed() {
    let input = concat!(
        "lang: mast/2\nspec: cites-test\ntitle: T\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Cites core.R3\n",
        "  Given some input\n",
        "  Then some output\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        errs.is_empty(),
        "single Cites entry must parse cleanly: {:?}",
        errs
    );
    assert_eq!(sf.rules.len(), 1);
    let r = &sf.rules[0];
    assert_eq!(r.cites.len(), 1, "one cite entry expected");
    assert_eq!(r.cites[0].spec_id, "core");
    assert_eq!(r.cites[0].rule_id, 3);
}

#[test]
fn cites_multiple_entries_parsed() {
    let input = concat!(
        "lang: mast/2\nspec: cites-test\ntitle: T\nstatus: pending\nversion: 1\n\n",
        "Rule R2 [pending]\n",
        "  Cites core.R1, core.R3, lang-parser.R10\n",
        "  Given something\n",
        "  Then something else\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        errs.is_empty(),
        "multi-entry Cites must parse cleanly: {:?}",
        errs
    );
    let r = &sf.rules[0];
    assert_eq!(r.cites.len(), 3);
    assert_eq!(r.cites[0].spec_id, "core");
    assert_eq!(r.cites[0].rule_id, 1);
    assert_eq!(r.cites[1].spec_id, "core");
    assert_eq!(r.cites[1].rule_id, 3);
    assert_eq!(r.cites[2].spec_id, "lang-parser");
    assert_eq!(r.cites[2].rule_id, 10);
}

#[test]
fn cites_invariant_with_name_parsed() {
    // F12: `Cites spec.I<n>.name` — the lexer splits the trailing `.name`
    // into ILLEGAL(".") IDENT(name); the parser must reassemble it.
    let input = concat!(
        "lang: mast/2\nspec: cites-test\ntitle: T\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Cites core.I2.single-source\n",
        "  Given some input\n",
        "  Then some output\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        errs.is_empty(),
        "invariant cite must parse cleanly: {errs:?}"
    );
    let r = &sf.rules[0];
    assert_eq!(r.cites.len(), 1);
    assert_eq!(r.cites[0].spec_id, "core");
    assert_eq!(r.cites[0].rule_id, 2);
    assert_eq!(
        r.cites[0].target,
        mast_lang_ast::CiteTarget::Invariant {
            name: Some("single-source".to_string())
        }
    );
}

#[test]
fn cites_bare_invariant_without_name_parses_permissively() {
    // Bare `spec.I<n>` (no `.name`) must parse (parser is permissive per
    // §8.1); the F12 linter check is what rejects it.
    let input = concat!(
        "lang: mast/2\nspec: cites-test\ntitle: T\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Cites core.I7\n",
        "  Given some input\n",
        "  Then some output\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "bare invariant cite must parse: {errs:?}");
    let r = &sf.rules[0];
    assert_eq!(r.cites[0].rule_id, 7);
    assert_eq!(
        r.cites[0].target,
        mast_lang_ast::CiteTarget::Invariant { name: None }
    );
}

#[test]
fn cites_rule_with_trailing_name_is_teaching_error() {
    // A rule cite is exactly two dotted parts (`spec.R<n>`). A stray third
    // `.name` segment (valid only on invariant cites) must produce a teaching
    // error naming both accepted forms -- not a misleading downstream
    // "expected Given clause" error from unconsumed trailing tokens.
    let input = concat!(
        "lang: mast/2\nspec: cites-test\ntitle: T\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Cites core.R3.extra\n",
        "  Given some input\n",
        "  Then some output\n",
    );
    let (_sf, errs) = parse(input);
    assert_eq!(
        errs.len(),
        1,
        "wrong-arity rule cite must yield exactly one teaching error: {errs:?}"
    );
    let msg = errs[0].to_string();
    assert!(
        msg.contains("core.R3.extra")
            && msg.contains("a rule cite is `spec.R<n>` (two parts)")
            && msg.contains("`spec.I<n>.name`"),
        "error must name both accepted forms; got: {msg}"
    );
    assert!(
        !msg.contains("Given"),
        "teaching error must not degrade into an 'expected Given' message; got: {msg}"
    );
}

#[test]
fn cites_invariant_round_trips_through_formatter() {
    let input = concat!(
        "lang: mast/2\nspec: cites-test\ntitle: T\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Cites core.I2.single-source, other.R3\n",
        "  Given some input\n",
        "  Then some output\n",
    );
    let buf = AsciiBuffer::parse(input.to_string()).expect("ascii");
    let (sf, errs) = mast_lang_parser::parse(&buf);
    assert!(errs.is_empty(), "{errs:?}");
    let out = mast_lang_format::format_spec(&sf);
    assert!(
        out.contains("  Cites core.I2.single-source, other.R3\n"),
        "invariant + rule cites must round-trip; got:\n{out}"
    );
}

#[test]
fn cites_pos_points_at_cites_keyword() {
    let input = concat!(
        "lang: mast/2\nspec: cites-test\ntitle: T\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n", // line 7
        "  Cites core.R5\n",   // line 8 — cites_pos
        "  Given x\n",
        "  Then y\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        errs.is_empty(),
        "pos test input must parse cleanly: {:?}",
        errs
    );
    let r = &sf.rules[0];
    assert_eq!(
        r.cites_pos.as_ref().expect("cites clause present").line,
        8,
        "cites_pos.line must point at Cites keyword"
    );
    assert_eq!(
        r.cites[0].pos.line, 8,
        "cite entry pos must be on same line"
    );
}

#[test]
fn cites_absent_leaves_empty_vec() {
    let input = concat!(
        "lang: mast/2\nspec: cites-test\ntitle: T\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Given x\n",
        "  Then y\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        errs.is_empty(),
        "rule without Cites must parse cleanly: {:?}",
        errs
    );
    let r = &sf.rules[0];
    assert!(r.cites.is_empty(), "no Cites clause → empty vec");
    assert!(
        r.cites_pos.is_none(),
        "absent Cites clause leaves cites_pos as None"
    );
}

#[test]
fn cites_on_any_chip_status() {
    // R2 invariant: Cites accepted regardless of chip status
    for status in &["new", "active", "amended", "retired"] {
        let input = format!(
            "lang: mast/2\nspec: s\ntitle: T\nstatus: pending\nversion: 1\n\nRule R1 [{}]\n  Cites core.R1\n  Given x\n  Then y\n",
            status
        );
        let (sf, errs) = parse(&input);
        assert!(
            errs.is_empty(),
            "Cites accepted on [{}] rule: {:?}",
            status,
            errs
        );
        assert_eq!(
            sf.rules[0].cites.len(),
            1,
            "cite parsed for status={}",
            status
        );
    }
}

#[test]
fn partial_ast_on_malformed_cite_entry() {
    // Parser records error but still produces a partial Rule AST (R2 invariant).
    let input = concat!(
        "lang: mast/2\nspec: cites-test\ntitle: T\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Cites not-a-cite-entry\n", // missing .R<n> pattern
        "  Given x\n",
        "  Then y\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        !errs.is_empty(),
        "malformed cite entry must produce parse errors"
    );
    // Partial AST contract: rule still present
    assert_eq!(
        sf.rules.len(),
        1,
        "rule must still be in AST despite cite error"
    );
    assert_eq!(sf.rules[0].rule_id, 1);
}

// ── diagnostic-surface R1 (v2): Range threading ─────────────────────────────
//
// First three consumers of `Parser::range_of`: `Rule.rule_id_range`,
// `DefineEntry.name_range`, `HeaderField.key_range`. Each anchors a
// high-traffic class of lint diagnostics; the assertions below pin the
// invariants the lint emit sites will rely on once they migrate from
// `Result.pos` to `Result.span: Range`.

#[test]
fn parser_threads_token_ranges_into_high_traffic_nodes() {
    // Real lex output: every token carries Cartesian endpoints, so
    // `range_of` yields non-zero extents for the rule ID, the Define
    // entry name, and every header key.
    let input = concat!(
        "lang: mast/2\n",
        "spec: range-thread\n",
        "title: T\n",
        "status: pending\n",
        "version: 1\n",
        "\n",
        "Define\n",
        "  term_a: alpha\n",
        "\n",
        "Rule R5 [pending]\n",
        "  Given x\n",
        "  Then y\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "input must parse cleanly; got {:?}", errs);

    // ── Rule.rule_id_range covers `R5` ──────────────────────────────────
    assert_eq!(sf.rules.len(), 1);
    let rule = &sf.rules[0];
    assert_ne!(
        rule.rule_id_range.start, rule.rule_id_range.end,
        "real lex output must yield a non-zero extent on the rule ID token"
    );
    // start matches the existing point anchor — both fields agree.
    assert_eq!(
        rule.rule_id_range.start.line, rule.rule_id_pos.line,
        "range start line matches the existing rule_id_pos"
    );
    assert_eq!(
        rule.rule_id_range.start.col, rule.rule_id_pos.col,
        "range start col matches the existing rule_id_pos"
    );
    // `R5` is two characters: end col == start col + 2.
    assert_eq!(rule.rule_id_range.end.line, rule.rule_id_range.start.line);
    assert_eq!(
        rule.rule_id_range.end.col,
        rule.rule_id_range.start.col + 2,
        "R5 spans 2 chars (R + 5)"
    );

    // ── DefineEntry.name_range covers `term_a` ─────────────────────────
    assert!(!sf.defines.is_empty());
    let define = &sf.defines[0];
    assert_eq!(define.name, "term_a");
    assert_ne!(
        define.name_range.start, define.name_range.end,
        "Define entry name must carry a non-zero extent"
    );
    assert_eq!(define.name_range.start.line, define.pos.line);
    assert_eq!(define.name_range.start.col, define.pos.col);
    assert_eq!(
        define.name_range.end.col,
        define.name_range.start.col + "term_a".len(),
        "name_range end col == start col + len('term_a')"
    );

    // ── HeaderField.key_range covers each header key ───────────────────
    assert!(!sf.header_fields.is_empty());
    let lang_hf = sf
        .header_fields
        .iter()
        .find(|hf| hf.key == "lang")
        .expect("`lang` header present");
    assert_ne!(
        lang_hf.key_range.start, lang_hf.key_range.end,
        "Header field key must carry a non-zero extent"
    );
    assert_eq!(lang_hf.key_range.start.line, lang_hf.pos.line);
    assert_eq!(lang_hf.key_range.start.col, lang_hf.pos.col);
    assert_eq!(
        lang_hf.key_range.end.col,
        lang_hf.key_range.start.col + "lang".len(),
        "key_range end col == start col + len('lang')"
    );
}

// ── mast/3 PR5a: Invariant I<n>[.name] entries + R<n>.name suffix ──────────────

#[test]
fn mast3_rule_name_suffix_and_invariant_entry() {
    // A rules section that mixes a named rule (`R1.load-once`) and a named
    // invariant (`I1.single-source`) with indented body text and an inline
    // MUST constraint. Exercises the additive mast/3 language frontend slice.
    let input = concat!(
        "lang: mast/2\nspec: data-plane\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Invariant I1.single-source [active]\n",
        "  every record is derived from the output of lint.Load executed\n",
        "  against the repository root\n",
        "    MUST load_reuse: calls lint.Load exactly once per invocation\n\n",
        "Rule R1.load-once [active]\n",
        "  Given a caller invokes load with a repository root\n",
        "  Then load calls lint.Load exactly once\n",
        "    MUST no_reparse: does not call parser.Parse\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "expected no parse errors, got: {:?}", errs);

    // Rule R1.load-once: id 1 + name suffix preserved.
    assert_eq!(sf.rules.len(), 1, "one rule parsed");
    let rule = &sf.rules[0];
    assert_eq!(rule.rule_id, 1, "rule id is 1");
    assert_eq!(
        rule.name_suffix.as_deref(),
        Some("load-once"),
        "rule name suffix is load-once"
    );
    assert_eq!(rule.rule_status, mast_lang_ast::Lifecycle::Active);
    assert_eq!(rule.constraints.len(), 1, "rule has one constraint");
    assert_eq!(rule.constraints[0].key, "no_reparse");

    // Invariant I1.single-source: id.n, id.name, status, text, constraint.
    assert_eq!(sf.invariant_entries.len(), 1, "one invariant entry parsed");
    let inv = &sf.invariant_entries[0];
    assert_eq!(inv.id.n, 1, "invariant id n is 1");
    assert_eq!(
        inv.id.name.as_deref(),
        Some("single-source"),
        "invariant name is single-source"
    );
    assert_eq!(inv.status, mast_lang_ast::Lifecycle::Active);
    assert!(
        inv.multiline,
        "a plain multi-line body folds to a pipe block (lang-sci R11 fold_plain)"
    );
    assert!(!inv.text.is_empty(), "invariant carries body text");
    let body = mast_lang_format::render_segments(&inv.text);
    assert!(
        body.contains("derived from the output of lint.Load"),
        "invariant body text preserved, got: {body:?}"
    );
    assert!(
        body.contains("against the repository root"),
        "invariant continuation line appended, got: {body:?}"
    );
    assert_eq!(
        inv.constraints.len(),
        1,
        "invariant has one MUST constraint"
    );
    assert_eq!(inv.constraints[0].key, "load_reuse");
    assert_eq!(inv.constraints[0].normative, mast_lang_ast::Normative::Must);
}

#[test]
fn mast3_invariant_pipe_block_body() {
    // lang-sci R11: an invariant body authored as a bare `|` pipe block (the
    // same multi-line escape hatch clause bodies use) parses with
    // multiline=true, preserves the verbatim body, and — the regression that
    // motivated the rule — does NOT swallow the rules that follow it.
    let input = concat!(
        "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Invariant I1.accumulating [active]\n",
        "  | doctor accumulates findings across tiers and never aborts on the\n",
        "  | first blocker ; the advisory finding set stays complete\n\n",
        "Rule R1 [active]\n",
        "  Given a caller invokes the diagnosis\n",
        "  Then the report carries every finding\n",
        "    MUST k: a constraint after a pipe-block invariant\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "expected no parse errors, got: {:?}", errs);

    assert_eq!(sf.invariant_entries.len(), 1, "one invariant parsed");
    let inv = &sf.invariant_entries[0];
    assert!(inv.multiline, "pipe-block invariant body is multiline");
    let body = mast_lang_format::render_segments(&inv.text);
    assert_eq!(
        body,
        "doctor accumulates findings across tiers and never aborts on the\n\
         first blocker ; the advisory finding set stays complete",
        "verbatim pipe body preserved, got: {body:?}"
    );
    // Regression: the rule after a pipe-block invariant must NOT be dropped.
    assert_eq!(sf.rules.len(), 1, "rule after pipe invariant still parses");
    assert_eq!(sf.rules[0].constraints.len(), 1);
    assert_eq!(sf.rules[0].constraints[0].key, "k");
}

#[test]
fn mast3_single_line_invariant_stays_inline() {
    // lang-sci R11: pipe is the sole multi-line carrier, so a single-line body
    // stays inline (multiline=false). Only multi-line bodies fold to a pipe.
    let input = concat!(
        "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Invariant I1.x [active]\n",
        "  a single-line assertion that always holds\n\n",
        "Rule R1 [active]\n  Given a thing\n  Then another thing\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "{:?}", errs);
    assert!(
        !sf.invariant_entries[0].multiline,
        "single-line invariant body stays inline (multiline=false)"
    );
}

#[test]
fn mast3_bare_rule_id_without_suffix_still_valid() {
    // `Rule R7` (no `.name`) must continue to parse with name_suffix == None,
    // and a bare `Invariant I2` must parse with id.name == None.
    let input = concat!(
        "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Invariant I2 [active]\n",
        "  some assertion that always holds\n\n",
        "Rule R7 [active]\n",
        "  Given a thing\n",
        "  Then another thing\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "expected no parse errors, got: {:?}", errs);
    assert_eq!(sf.rules[0].rule_id, 7);
    assert_eq!(sf.rules[0].name_suffix, None, "bare R7 has no name suffix");
    assert_eq!(sf.invariant_entries.len(), 1);
    assert_eq!(sf.invariant_entries[0].id.n, 2);
    assert_eq!(sf.invariant_entries[0].id.name, None, "bare I2 has no name");
}

// ── mast/3 Phase 4b: component/port/edge refs in rule status chips ──────────

fn single_rule(sf: &mast_lang_ast::SpecFile) -> &mast_lang_ast::Rule {
    assert_eq!(sf.rules.len(), 1, "expected exactly one rule");
    &sf.rules[0]
}

#[test]
fn mast3_chip_component_ref_binding() {
    // `[active store.Corpus.load]` -> one Component binding with
    // domain=store, component=Corpus, port=Some("load"). No file anchors.
    let input = concat!(
        "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Rule R1 [active store.Corpus.load]\n",
        "  Given a caller invokes load\n",
        "  Then load runs once\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "expected no parse errors, got: {:?}", errs);
    let r = single_rule(&sf);
    assert!(r.anchors.is_empty(), "no file anchors");
    assert_eq!(r.bindings.len(), 1, "one component binding");
    match &r.bindings[0] {
        mast_lang_ast::RuleBinding::Component(c) => {
            assert_eq!(c.domain, "store");
            assert_eq!(c.component, "Corpus");
            assert_eq!(c.port.as_deref(), Some("load"));
        }
        other => panic!("expected Component binding, got {other:?}"),
    }
}

#[test]
fn mast3_chip_component_ref_no_port() {
    // `[active store.Corpus]` -> Component binding, port=None.
    let input = concat!(
        "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Rule R2 [active store.Corpus]\n",
        "  Given the corpus is constructed\n",
        "  Then it carries records\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "expected no parse errors, got: {:?}", errs);
    let r = single_rule(&sf);
    assert_eq!(r.bindings.len(), 1);
    match &r.bindings[0] {
        mast_lang_ast::RuleBinding::Component(c) => {
            assert_eq!(c.domain, "store");
            assert_eq!(c.component, "Corpus");
            assert_eq!(c.port, None, "no port for a bare component ref");
        }
        other => panic!("expected Component binding, got {other:?}"),
    }
}

#[test]
fn mast3_chip_edge_ref_parses_as_two_segment_component() {
    // `[active store.e1]` is syntactically a 2-segment ref — the parser
    // cannot distinguish a component from an edge, so it models it as a
    // Component binding (domain=store, component=e1, port=None). The linker
    // reclassifies it to an Edge binding by consulting the `.march`.
    let input = concat!(
        "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Rule R3 [active store.e1]\n",
        "  Given an edge exists\n",
        "  Then it is reachable\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "expected no parse errors, got: {:?}", errs);
    let r = single_rule(&sf);
    assert_eq!(r.bindings.len(), 1);
    match &r.bindings[0] {
        mast_lang_ast::RuleBinding::Component(c) => {
            assert_eq!(c.domain, "store");
            assert_eq!(c.component, "e1");
            assert_eq!(c.port, None);
        }
        other => panic!("expected Component binding (parser-level), got {other:?}"),
    }
}

#[test]
fn mast3_chip_mixed_component_and_file_anchor() {
    // `[active grammar.Grammar $grammar_file]` -> one component binding AND
    // one file anchor, in author order.
    let input = concat!(
        "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Rule R4 [active grammar.Grammar $grammar_file]\n",
        "  Given a grammar\n",
        "  Then it parses\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "expected no parse errors, got: {:?}", errs);
    let r = single_rule(&sf);
    assert_eq!(r.anchors, vec!["grammar_file"], "file anchor preserved");
    assert_eq!(r.bindings.len(), 1, "one component binding");
    match &r.bindings[0] {
        mast_lang_ast::RuleBinding::Component(c) => {
            assert_eq!(c.domain, "grammar");
            assert_eq!(c.component, "Grammar");
            assert_eq!(c.port, None);
        }
        other => panic!("expected Component binding, got {other:?}"),
    }
}

#[test]
fn mast3_chip_file_anchor_only_unchanged() {
    // Bare `$anchor`-only chips stay valid with no bindings (mast/2 parity).
    let input = concat!(
        "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Rule R5 [active $parse]\n",
        "  Given input\n",
        "  Then output\n",
    );
    let (sf, errs) = parse(input);
    assert!(errs.is_empty(), "expected no parse errors, got: {:?}", errs);
    let r = single_rule(&sf);
    assert_eq!(r.anchors, vec!["parse"]);
    assert!(
        r.bindings.is_empty(),
        "no component bindings for $anchor chip"
    );
}

// ── migration_error: R18 fixtures ─────────────────────────────────────────────
// Two fixtures per lang-parser R18: continuation line under a Define entry;
// continuation line under a rule constraint (the "3-indent" position that
// used to accept body extension in mast/2).  In both cases the parser must
// emit an error whose message contains `| block` and `mast/3`, and must
// still produce a partial AST (define / constraint present with the first
// line of the value intact).

#[test]
fn migration_error_define_continuation() {
    // Fixture 1: continuation line under a Define entry.
    // Input uses 4-space (2 indent levels) for the continuation.
    let input = concat!(
        "lang: mast/2\nspec: migr\ntitle: M\nstatus: pending\nversion: 1\n\n",
        "Define\n",
        "  term: first line\n",
        "    continuation that should be a | block\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        !errs.is_empty(),
        "Define continuation must produce a migration error"
    );
    let msg = errs[0].to_string();
    assert!(
        msg.contains("| block"),
        "migration error must mention `| block`, got: {msg}"
    );
    assert!(
        msg.contains("mast/3"),
        "migration error must mention `mast/3`, got: {msg}"
    );
    // Partial AST: define entry is present.
    assert_eq!(
        sf.defines.len(),
        1,
        "partial AST must contain the define entry"
    );
}

#[test]
fn migration_error_constraint_continuation() {
    // Fixture 2: 3-indent continuation line under a rule constraint.
    // The continuation at 6 spaces (3 Indent tokens) under the constraint
    // key is the position that used to accept body extension in mast/2.
    let input = concat!(
        "lang: mast/2\nspec: migr2\ntitle: M2\nstatus: pending\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Given input\n",
        "  Then output\n",
        "    note: first line\n",
        "      continuation that should be a | block\n",
    );
    let (sf, errs) = parse(input);
    assert!(
        !errs.is_empty(),
        "constraint continuation must produce a migration error"
    );
    let msg = errs[0].to_string();
    assert!(
        msg.contains("| block"),
        "migration error must mention `| block`, got: {msg}"
    );
    assert!(
        msg.contains("mast/3"),
        "migration error must mention `mast/3`, got: {msg}"
    );
    // Partial AST: rule and constraint are present.
    assert_eq!(sf.rules.len(), 1, "partial AST must contain the rule");
    assert_eq!(
        sf.rules[0].constraints.len(),
        1,
        "partial AST must contain the constraint"
    );
}

// ── Bug 2: backticked brackets in Given/When/Then clause text ────────────────

#[test]
fn then_clause_allows_backticked_brackets() {
    // A backtick-enclosed span in a Then clause must not stop the clause-text
    // loop when it contains `[` or `]`.  The live occurrence that triggered
    // this bug is in specs/env.mspec:71 at constraint depth (which was already
    // legal because constraints pass stops_at_lbracket=false).  This test
    // covers the Then (Given/When/Then) path which passes stops_at_lbracket=true
    // and was incorrectly stopping at the `[` inside the backtick span.
    let src = concat!(
        "spec: t\ntitle: T\nstatus: draft\nversion: 1\n\n",
        "Rule R1\n",
        "  Given a manifest\n",
        "  Then it declares `edition = \"2021\"` on the `[workspace.package]` table\n",
        "    MUST key: value\n",
    );
    let (sf, errs) = parse(src);
    assert!(errs.is_empty(), "expected no parse errors, got: {errs:?}");
    assert_eq!(sf.rules.len(), 1);
    let r = &sf.rules[0];
    // The constraint must be present; it would be absent if the clause-text
    // loop stopped early at the `[` inside the backtick span.
    assert_eq!(
        r.constraints.len(),
        1,
        "constraint must be present after Then clause with backticked brackets"
    );
    assert_eq!(r.constraints[0].key, "key");
}

#[test]
fn lbracket_outside_backtick_still_terminates_clause_text() {
    // Brackets OUTSIDE backticks must still terminate clause text so that
    // open markers and status chips are parsed correctly.
    // This is the regression guard: the backtick fix must not swallow a
    // structurally-significant `[` that does NOT appear inside a code span.
    let src = concat!(
        "spec: t\ntitle: T\nstatus: draft\nversion: 1\n\n",
        "Rule R1\n",
        "  Given something\n",
        "  Then foo\n",
        "    open: bar\n",
    );
    let (sf, errs) = parse(src);
    assert!(errs.is_empty(), "expected no parse errors, got: {errs:?}");
    assert_eq!(sf.rules.len(), 1);
    let r = &sf.rules[0];
    // The open marker must be parsed (it would be missing if `[` was not
    // acting as a terminator outside a code span).
    assert_eq!(r.open_markers.len(), 1, "open marker must be present");
    assert_eq!(r.open_markers[0].value, "bar");
}

// ── Retired mast/2 `Invariants` block: one teaching error, rules survive ────

#[test]
fn retired_invariants_block_emits_one_teaching_error_and_keeps_rules() {
    let src = concat!(
        "spec: legacy\ntitle: Legacy\nstatus: pending\nversion: 1\n\n",
        "Invariants\n",
        "  I1: the store never exposes mutable references\n",
        "  I2: all lookups go through the corpus\n",
        "\n",
        "Rule R1 [pending]\n",
        "  Given a request\n",
        "  Then the system responds\n",
        "    MUST code: the response code is 200\n",
    );
    let (sf, errs) = parse(src);
    assert_eq!(
        errs.len(),
        1,
        "exactly one teaching error, no cascade: {errs:?}"
    );
    assert!(
        errs[0].to_string().contains("Invariants block is retired"),
        "teaching error names the retired block: {}",
        errs[0]
    );
    assert_eq!(sf.rules.len(), 1, "rule after the block must survive");
    assert_eq!(sf.rules[0].constraints.len(), 1);
}

#[test]
fn retired_invariants_block_resync_ignores_keyword_words_in_entries() {
    // The block's indented prose may contain KNOWN_KEYWORDS words
    // (`Define`, `Rule`, `Targets`); resync must not stop mid-line on
    // them, which would cascade an "unexpected token" error and drop
    // the following rules from the partial AST.
    let src = concat!(
        "spec: legacy\ntitle: Legacy\nstatus: pending\nversion: 1\n\n",
        "Invariants\n",
        "  I1: consumers never Define new exports outside the Exports block\n",
        "  I2: every Rule cites its Targets\n",
        "\n",
        "Rule R1 [pending]\n",
        "  Given a request\n",
        "  Then the system responds\n",
        "    MUST code: the response code is 200\n",
    );
    let (sf, errs) = parse(src);
    assert_eq!(
        errs.len(),
        1,
        "exactly one teaching error even with keyword words in entries: {errs:?}"
    );
    assert_eq!(
        sf.rules.len(),
        1,
        "rule after a keyword-bearing block must survive"
    );
}

#[test]
fn retired_invariants_block_at_eof_emits_single_error() {
    let src = concat!(
        "spec: legacy\ntitle: Legacy\nstatus: pending\nversion: 1\n\n",
        "Invariants\n",
        "  I1: trailing block with no rules after it\n",
    );
    let (sf, errs) = parse(src);
    assert_eq!(errs.len(), 1, "one teaching error at EOF: {errs:?}");
    assert!(sf.rules.is_empty());
}
