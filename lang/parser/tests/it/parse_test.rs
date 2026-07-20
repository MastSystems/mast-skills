/// R12: parser — AST + Pos parity, partial-AST contract.
///
/// Tests cover all three MUSTs: partial-ast, error-deferral, corpus-parity.
/// The field-for-field dump parity is handled by corpus_dump_parity in
/// rust/lang/debug/tests/dump_test.rs (which uses this parser).
use mast_lang_ast::AsciiBuffer;
use std::path::PathBuf;

/// Test-only wrapper that wraps a `&str` in `AsciiBuffer` and calls the
/// refined `parse` entry. See the matching helper in `parser_test.rs`.
fn parse(input: &str) -> (mast_lang_ast::SpecFile, Vec<mast_lang_parser::ParseError>) {
    let buf = AsciiBuffer::parse(input.to_string()).expect("test fixture is ASCII");
    mast_lang_parser::parse(&buf)
}

fn spec_files() -> Vec<PathBuf> {
    let specs_dir = mast_lang_testutil::corpus_dir();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&specs_dir)
        .unwrap_or_else(|e| panic!("failed to read {:?}: {}", specs_dir, e))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "mspec").unwrap_or(false))
        .collect();
    files.sort();
    files
}

// ── MUST partial-ast ──────────────────────────────────────────────────────────

#[test]
fn partial_ast_on_error() {
    // ASCII-only refinement: pre-refinement this test fed `"\x00\x01\x02"`
    // through the parser to verify a partial AST on malformed input.
    // `\x00` is no longer reachable — it's rejected at the AsciiBuffer
    // boundary — so we substitute ASCII garbage that the parser will
    // structurally reject while still producing a non-empty partial AST.
    let inputs = ["!!! not valid mspec\n>>> garbage\n", "@@@\n%%%\n^^^\n"];
    for input in inputs {
        let (sf, errors) = parse(input);
        assert!(
            !errors.is_empty(),
            "expected parse errors for input {input:?}"
        );
        // SpecFile is always returned (partial-AST contract): non-panicking access.
        drop(sf);
    }
}

#[test]
fn partial_ast_captures_valid_prefix() {
    // Valid header before garbage — parser captures what it could.
    let input = "lang: mast/1\nspec: test\n!!! garbage\n";
    let (sf, _errors) = parse(input);
    assert_eq!(sf.lang, "mast/1");
    assert_eq!(sf.spec_id, "test");
}

// ── MUST error-deferral ───────────────────────────────────────────────────────

#[test]
fn error_deferral_duplicate_block() {
    let input = concat!(
        "lang: mast/1\nspec: dup\ntitle: Dup\nstatus: active\nversion: 1\n\n",
        "References\n  $a @file=a.go\n\n",
        "References\n  $b @file=b.go\n"
    );
    let (sf, errors) = parse(input);
    assert!(
        !errors.is_empty(),
        "expected error for duplicate References block"
    );
    assert!(
        errors[0].to_string().contains("duplicate"),
        "expected 'duplicate' in error message, got: {}",
        errors[0]
    );
    // Partial AST: first block captured, second skipped.
    assert_eq!(sf.references.len(), 1, "expected 1 ref from first block");
}

#[test]
fn error_deferral_out_of_order_block() {
    // Targets before References is an ordering error.
    let input = concat!(
        "lang: mast/1\nspec: oo\ntitle: OO\nstatus: active\nversion: 1\n\n",
        "Targets\n  $a @file=a.go\n\n",
        "References\n  $b @file=b.go\n"
    );
    let (_sf, errors) = parse(input);
    assert!(!errors.is_empty(), "expected error for out-of-order block");
    assert!(
        errors[0].to_string().contains("out of order"),
        "expected 'out of order' in error, got: {}",
        errors[0]
    );
}

#[test]
fn semantically_invalid_accepted_by_parser() {
    // Unknown status value is accepted by parser; the linter rejects it.
    let input = "lang: mast/1\nspec: si\ntitle: SI\nstatus: shipped\nversion: 1\n";
    let (sf, errors) = parse(input);
    assert!(
        errors.is_empty(),
        "parser must accept unknown status (deferred to linter): {:?}",
        errors
    );
    // §8.1: invalid status is preserved in `Lifecycle::Unknown(literal)` so
    // the linter can flag it. Mirrors `Direction::Unknown` from M1.
    assert_eq!(
        sf.status,
        mast_lang_ast::Lifecycle::Unknown("shipped".to_string())
    );
}

// ── structural parse ──────────────────────────────────────────────────────────

#[test]
fn parse_minimal() {
    let input = "lang: mast/1\nspec: min\ntitle: Minimal\nstatus: active\nversion: 1\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    assert_eq!(sf.lang, "mast/1");
    assert_eq!(sf.spec_id, "min");
    assert_eq!(sf.spec_title, "Minimal");
    assert_eq!(sf.status, mast_lang_ast::Lifecycle::Active);
    assert_eq!(sf.version, Some(1));
}

#[test]
fn parse_extends() {
    let input =
        "lang: mast/2\nspec: ex\ntitle: Ex\nstatus: active\nversion: 2\nextends: base >= 1\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    let clause = sf.extends.as_ref().expect("extends clause set");
    assert_eq!(clause.spec_id, "base");
    assert_eq!(clause.min_version, Some(1));
}

#[test]
fn parse_rule_with_chip_and_constraints() {
    let input = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Given input arrives\n",
        "  Then output is produced\n",
        "    MUST constraint: value\n",
        "    open: TBD\n"
    );
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    assert_eq!(sf.rules.len(), 1);
    let rule = &sf.rules[0];
    assert_eq!(rule.rule_id, 1);
    assert_eq!(rule.rule_status, mast_lang_ast::Lifecycle::Pending);
    assert_eq!(rule.constraints.len(), 1);
    assert_eq!(
        rule.constraints[0].normative,
        mast_lang_ast::Normative::Must
    );
    assert_eq!(rule.constraints[0].key, "constraint");
    assert_eq!(rule.constraints[0].value_text(), "value");
    assert_eq!(rule.open_markers.len(), 1);
    assert_eq!(rule.open_markers[0].value, "TBD");
}

#[test]
fn parse_rule_with_anchors() {
    let input = concat!(
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active $sym1 $sym2]\n",
        "  Given x\n",
        "  Then y\n"
    );
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    let rule = &sf.rules[0];
    assert_eq!(rule.rule_status, mast_lang_ast::Lifecycle::Active);
    assert_eq!(rule.anchors, vec!["sym1", "sym2"]);
}

#[test]
fn parse_when_clause() {
    let input = concat!(
        "lang: mast/2\nspec: w\ntitle: W\nstatus: active\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Given condition exists\n",
        "  When guard is true\n",
        "  Then result follows\n"
    );
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    assert_eq!(sf.rules.len(), 1);
    let rule = &sf.rules[0];
    assert!(!rule.when.is_empty(), "expected non-empty when clause");
}

#[test]
fn parse_all_blocks() {
    let input = concat!(
        "lang: mast/2\nspec: all\ntitle: All blocks\nstatus: active\nversion: 1\nextends: base\n\n",
        "References\n  $sym @file=foo.go#Bar\n\n",
        "Targets\n  $tgt @file=tgt.go\n\n",
        "Depends on\n  dep >= 2\n\n",
        "Exports\n  sym\n\n",
        "Define\n  foo: bar\n\n",
        "Boundary\n  in: incoming\n  out: outgoing\n\n",
        "Rule R1 [pending]\n  Given x\n  Then y\n"
    );
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    assert_eq!(sf.references.len(), 1);
    assert_eq!(sf.targets.len(), 1);
    assert_eq!(sf.deps.len(), 1);
    assert!(sf.exports_pos.is_some());
    assert_eq!(sf.exports.len(), 1);
    assert_eq!(sf.defines.len(), 1);
    assert_eq!(sf.boundary.len(), 2);
    assert_eq!(sf.rules.len(), 1);
}

// ── MUST corpus-parity: positions ─────────────────────────────────────────────

#[test]
fn position_tracking() {
    // Line numbers (1-based):
    //  1: lang: mast/1
    //  2: spec: pos
    //  3: title: Position test
    //  4: status: active
    //  5: version: 1
    //  6: (blank)
    //  7: Define
    //  8:   foo: bar
    //  9: (blank)
    // 10: Rule R1 [pending]
    // 11:   Given something happens
    // 12:   Then something results
    // 13:     MUST count: 3
    let input = concat!(
        "lang: mast/1\nspec: pos\ntitle: Position test\nstatus: active\nversion: 1\n\n",
        "Define\n  foo: bar\n\n",
        "Rule R1 [pending]\n  Given something happens\n  Then something results\n    MUST count: 3\n"
    );
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);

    assert_eq!(sf.lang_pos.line, 1, "lang_pos.line");
    assert_eq!(sf.lang_pos.col, 1, "lang_pos.col");
    assert_eq!(sf.status_pos.line, 4, "status_pos.line");
    assert_eq!(sf.define_pos.line, 7, "define_pos.line");
    assert_eq!(sf.defines[0].pos.line, 8, "defines[0].pos.line");

    let rule = &sf.rules[0];
    assert_eq!(
        rule.rule_id_pos.line, 10,
        "rule_id_pos.line (position of R1 token)"
    );
    assert_eq!(rule.given_pos.line, 11, "given_pos.line");
    assert_eq!(rule.then_pos.line, 12, "then_pos.line");
    assert_eq!(rule.constraints[0].pos.line, 13, "constraints[0].pos.line");
}

#[test]
fn position_tracking_block_pos() {
    // Verify block positions are set when blocks appear.
    let input = concat!(
        "lang: mast/1\nspec: bp\ntitle: BP\nstatus: active\nversion: 1\n\n",
        "References\n  $sym @file=f.go\n\n",
        "Targets\n  $t @file=g.go\n\n",
        "Depends on\n  dep >= 1\n"
    );
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);

    assert!(sf.references_pos.line > 0, "references_pos should be set");
    assert!(sf.targets_pos.line > 0, "targets_pos should be set");
    assert!(sf.depends_pos.line > 0, "depends_pos should be set");
    // Each block is on a later line than the previous.
    assert!(sf.targets_pos.line > sf.references_pos.line);
    assert!(sf.depends_pos.line > sf.targets_pos.line);
}

// ── MUST corpus-parity: all corpus specs parse without errors ──────────────────

#[test]
fn corpus_no_parse_errors() {
    let failures: Vec<String> = spec_files()
        .into_iter()
        .filter_map(|path| {
            let content =
                std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {:?}: {}", path, e));
            let (_, errors) = parse(&content);
            if errors.is_empty() {
                None
            } else {
                Some(format!(
                    "{}: {} error(s); first: {}",
                    path.display(),
                    errors.len(),
                    errors[0]
                ))
            }
        })
        .collect();
    assert!(
        failures.is_empty(),
        "corpus parse errors:\n{}",
        failures.join("\n")
    );
}
