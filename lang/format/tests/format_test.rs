/// R10: format — canonical text output.
///
/// Tests mirror Go's lang/format/format_test.go. Corpus parity and
/// idempotency tests (previously deferred pending R12) are now wired via
/// the corpus_format_parity and corpus_format_idempotency tests below.
use mast_lang_ast::{
    AsciiBuffer, BoundaryEntry, CiteEntry, Constraint, DefineEntry, Dependency, Direction,
    ExportEntry, OpenMarker, RefEntry, Rule, RuleSegment, SpecFile,
};
use mast_lang_format::{format_spec as format, render_segments};

/// Test-only helper: wrap a `&str` in `AsciiBuffer`. The format crate's
/// fixtures are hand-built ASCII; a non-ASCII byte in one of them is a
/// test bug, so the panic is the right surface.
fn ascii(s: &str) -> AsciiBuffer {
    AsciiBuffer::parse(s.to_string()).expect("test fixture is ASCII")
}
use rstest::rstest;

fn text(s: &str) -> RuleSegment {
    RuleSegment::text(s, 0)
}

fn text_gap(s: &str, gap: usize) -> RuleSegment {
    RuleSegment::text(s, gap)
}

fn placeholder_gap(name: &str, gap: usize) -> RuleSegment {
    RuleSegment::placeholder(name, gap)
}

fn minimal() -> SpecFile {
    SpecFile {
        lang: "mast/2".to_string(),
        spec_id: mast_lang_ast::SpecId::from("min"),
        spec_title: "Minimal spec".to_string(),
        status: mast_lang_ast::Lifecycle::Active,
        version: Some(1),
        ..Default::default()
    }
}

// ── header only ───────────────────────────────────────────────────────────────

#[test]
fn absent_optional_blocks_produce_no_output() {
    let sf = minimal();
    let got = format(&sf);
    let want = "lang: mast/2\nspec: min\ntitle: Minimal spec\nstatus: active\nversion: 1\n";
    assert_eq!(got, want);
}

// ── mast/3 PR6c: optional lang:/version: defaults ─────────────────────────────

#[test]
fn absent_version_emits_explicit_version_one() {
    // version == None (absent). Formatter defaults to an explicit `version: 1`.
    let mut sf = minimal();
    sf.version = None;
    let got = format(&sf);
    let want = "lang: mast/2\nspec: min\ntitle: Minimal spec\nstatus: active\nversion: 1\n";
    assert_eq!(
        got, want,
        "absent version must format as explicit version: 1"
    );
}

#[test]
fn present_lang_is_not_stripped() {
    // mast/2 corpus invariant: `lang:` present must be preserved exactly, not
    // dropped by the default formatter (stripping is a Wave-7 --migrate-v3 job).
    let sf = minimal();
    let got = format(&sf);
    assert!(
        got.contains("lang: mast/2\n"),
        "lang: must be preserved when present, got: {got:?}"
    );
}

#[test]
fn explicit_version_preserved() {
    // A present version is emitted unchanged, no spurious rewrite to 1.
    let mut sf = minimal();
    sf.version = Some(7);
    let got = format(&sf);
    assert!(got.contains("version: 7\n"), "got: {got:?}");
}

#[test]
fn absent_lang_not_invented() {
    // With lang absent (None projection empty), the formatter must NOT invent a
    // `lang:` line — it only fills the version default.
    let mut sf = minimal();
    sf.lang = String::new();
    sf.version = None;
    let got = format(&sf);
    assert!(
        !got.contains("lang:"),
        "lang: must not be invented, got: {got:?}"
    );
    assert!(got.contains("version: 1\n"), "got: {got:?}");
}

// ── minimal spec with a rule ──────────────────────────────────────────────────

#[test]
fn spec_minimal_with_rule() {
    let mut sf = minimal();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(1),
        given: vec![text("a request arrives")],
        then: vec![text("return a response")],
        ..Default::default()
    }];

    let got = format(&sf);
    let want =
        "lang: mast/2\nspec: min\ntitle: Minimal spec\nstatus: active\nversion: 1\n\nRule R1\n  Given a request arrives\n  Then return a response\n";
    assert_eq!(got, want);
}

// ── extends field ─────────────────────────────────────────────────────────────

#[test]
fn extends_after_version() {
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: mast_lang_ast::SpecId::from("ext"),
        spec_title: "Extends test".to_string(),
        status: mast_lang_ast::Lifecycle::Active,
        version: Some(1),
        extends: Some(mast_lang_ast::ExtendsClause {
            spec_id: mast_lang_ast::SpecId::from("base"),
            ..Default::default()
        }),
        ..Default::default()
    };

    let got = format(&sf);
    let want =
        "lang: mast/2\nspec: ext\ntitle: Extends test\nstatus: active\nversion: 1\nextends: base\n";
    assert_eq!(got, want);
}

#[test]
fn extends_with_version_constraint() {
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: mast_lang_ast::SpecId::from("ext"),
        spec_title: "Extends version".to_string(),
        status: mast_lang_ast::Lifecycle::Active,
        version: Some(1),
        extends: Some(mast_lang_ast::ExtendsClause {
            spec_id: mast_lang_ast::SpecId::from("base"),
            min_version: Some(3),
            ..Default::default()
        }),
        ..Default::default()
    };

    let got = format(&sf);
    assert!(
        got.contains("extends: base >= 3\n"),
        "expected 'extends: base >= 3'"
    );
}

#[test]
fn extends_with_version_zero() {
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: mast_lang_ast::SpecId::from("ext-zero"),
        spec_title: "Extends version zero".to_string(),
        status: mast_lang_ast::Lifecycle::Active,
        version: Some(1),
        extends: Some(mast_lang_ast::ExtendsClause {
            spec_id: mast_lang_ast::SpecId::from("base"),
            min_version: Some(0),
            ..Default::default()
        }),
        ..Default::default()
    };

    let got = format(&sf);
    assert!(
        got.contains("extends: base >= 0\n"),
        "expected 'extends: base >= 0'"
    );
}

#[test]
fn extends_without_version_constraint() {
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: mast_lang_ast::SpecId::from("ext"),
        spec_title: "Extends no version".to_string(),
        status: mast_lang_ast::Lifecycle::Active,
        version: Some(1),
        extends: Some(mast_lang_ast::ExtendsClause {
            spec_id: mast_lang_ast::SpecId::from("parent"),
            ..Default::default()
        }),
        ..Default::default()
    };

    let got = format(&sf);
    assert!(
        got.contains("extends: parent\n"),
        "expected 'extends: parent'"
    );
    assert!(
        !got.contains(">="),
        "extends without version must not contain '>='"
    );
}

// ── references and targets ────────────────────────────────────────────────────

#[test]
fn symbol_ref_entry() {
    let mut sf = minimal();
    sf.spec_id = mast_lang_ast::SpecId::from("sym");
    sf.spec_title = "Symbol test".to_string();
    sf.references = vec![RefEntry {
        symbol: "grammar".to_string(),
        file_ref: "@file=grammar/spec.ebnf".to_string(),
        ..Default::default()
    }];
    sf.targets = vec![RefEntry {
        symbol: "parser".to_string(),
        file_ref: "@file=parser/parser.go#Parse".to_string(),
        ..Default::default()
    }];
    sf.rules = vec![Rule {
        given: vec![text("input arrives")],
        then: vec![text("parse it")],
        rule_status: mast_lang_ast::Lifecycle::Active,
        anchors: vec!["parser".to_string()],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("$grammar @file=grammar/spec.ebnf"),
        "missing $grammar ref"
    );
    assert!(
        got.contains("$parser @file=parser/parser.go#Parse"),
        "missing $parser target"
    );
    assert!(
        got.contains("Rule R0 [active $parser]"),
        "missing Rule header with $parser anchor"
    );
}

// ── exports block ─────────────────────────────────────────────────────────────

#[test]
fn exports_block() {
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: mast_lang_ast::SpecId::from("exp"),
        spec_title: "Exports test".to_string(),
        status: mast_lang_ast::Lifecycle::Active,
        version: Some(1),
        exports: vec![
            ExportEntry {
                name: "ident1".to_string(),
                ..Default::default()
            },
            ExportEntry {
                name: "ident2".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let got = format(&sf);
    assert!(
        got.contains("\nExports\n  ident1\n  ident2\n"),
        "expected Exports block"
    );
}

#[test]
fn empty_exports_omitted() {
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: mast_lang_ast::SpecId::from("exp"),
        spec_title: "No exports".to_string(),
        status: mast_lang_ast::Lifecycle::Active,
        version: Some(1),
        exports: vec![],
        ..Default::default()
    };

    let got = format(&sf);
    assert!(!got.contains("Exports"), "empty Exports should be omitted");
}

// ── rule status chips ─────────────────────────────────────────────────────────

#[test]
fn rule_status_chip_active_with_anchor() {
    let mut sf = minimal();
    sf.rules = vec![Rule {
        given: vec![text("a request arrives")],
        then: vec![text("return 200")],
        rule_status: mast_lang_ast::Lifecycle::Active,
        anchors: vec!["handler".to_string()],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("Rule R0 [active $handler]\n"),
        "expected active status chip with anchor"
    );
}

#[test]
fn rule_status_chip_new() {
    let mut sf = minimal();
    sf.rules = vec![Rule {
        given: vec![text("a new feature")],
        then: vec![text("is implemented")],
        rule_status: mast_lang_ast::Lifecycle::Pending,
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("Rule R0 [pending]\n"),
        "expected new status chip"
    );
}

#[test]
fn rule_plain_no_chip() {
    let mut sf = minimal();
    sf.rules = vec![Rule {
        given: vec![text("no status chip")],
        then: vec![text("plain rule")],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("Rule R0\n  Given"),
        "plain rule must not have brackets"
    );
    assert!(!got.contains("["), "plain rule must not have status chip");
}

// ── block ordering ────────────────────────────────────────────────────────────

#[test]
fn preamble_block_order() {
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: mast_lang_ast::SpecId::from("order"),
        spec_title: "Block order".to_string(),
        status: mast_lang_ast::Lifecycle::Active,
        version: Some(2),
        extends: Some(mast_lang_ast::ExtendsClause {
            spec_id: mast_lang_ast::SpecId::from("base"),
            ..Default::default()
        }),
        references: vec![RefEntry {
            symbol: "ref1".to_string(),
            file_ref: "@file=ref.go".to_string(),
            ..Default::default()
        }],
        targets: vec![RefEntry {
            symbol: "tgt1".to_string(),
            file_ref: "@file=tgt.go".to_string(),
            ..Default::default()
        }],
        deps: vec![Dependency {
            spec_id: mast_lang_ast::SpecId::from("dep"),
            min_version: 1,
            ..Default::default()
        }],
        exports: vec![ExportEntry {
            name: "exp1".to_string(),
            ..Default::default()
        }],
        defines: vec![DefineEntry {
            name: "term".to_string(),
            value: "definition".to_string(),
            ..Default::default()
        }],
        boundary: vec![BoundaryEntry {
            direction: Direction::In,
            text: "input".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };

    let got = format(&sf);

    let find = |needle: &str| {
        got.find(needle)
            .unwrap_or_else(|| panic!("'{}' not found in output", needle))
    };

    let extends_idx = find("extends:");
    let refs_idx = find("References");
    let targets_idx = find("Targets");
    let depends_idx = find("Depends on");
    let exports_idx = find("Exports");
    let define_idx = find("Define");
    let boundary_idx = find("Boundary");

    assert!(
        extends_idx < refs_idx,
        "extends should come before References"
    );
    assert!(
        refs_idx < targets_idx,
        "References should come before Targets"
    );
    assert!(
        targets_idx < depends_idx,
        "Targets should come before Depends on"
    );
    assert!(
        depends_idx < exports_idx,
        "Depends on should come before Exports"
    );
    assert!(
        exports_idx < define_idx,
        "Exports should come before Define"
    );
    assert!(
        define_idx < boundary_idx,
        "Define should come before Boundary"
    );
}

// ── rule indentation ──────────────────────────────────────────────────────────

#[test]
fn rule_header_at_col1() {
    let mut sf = minimal();
    sf.lang = "mast/2".to_string();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(1),
        given: vec![text("something")],
        then: vec![text("result")],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("\nRule R1\n"),
        "Rule header should start at col 1 (no leading indent)"
    );
}

#[test]
fn rule_header_without_status_chip() {
    let mut sf = minimal();
    sf.lang = "mast/2".to_string();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(5),
        given: vec![text("condition")],
        then: vec![text("action")],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("Rule R5\n"),
        "Rule R5 without status chip should not have brackets"
    );
}

#[test]
fn given_when_then_at_col3() {
    let mut sf = minimal();
    sf.lang = "mast/2".to_string();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(1),
        given: vec![text("a condition")],
        when: vec![text("an event occurs")],
        then: vec![text("the result")],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("\n  Given a condition\n"),
        "Given should be at 2-space indent"
    );
    assert!(
        got.contains("\n  When an event occurs\n"),
        "When should be at 2-space indent"
    );
    assert!(
        got.contains("\n  Then the result\n"),
        "Then should be at 2-space indent"
    );
}

#[test]
fn constraint_at_col5() {
    let mut sf = minimal();
    sf.lang = "mast/2".to_string();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(1),
        given: vec![text("request")],
        then: vec![text("response")],
        constraints: vec![Constraint {
            key: "timing".to_string(),
            value: vec![RuleSegment::text("5ms", 0)],
            ..Default::default()
        }],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("\n    timing: 5ms\n"),
        "Constraint should be at 4-space indent"
    );
}

#[test]
fn open_marker_at_col5() {
    let mut sf = minimal();
    sf.lang = "mast/2".to_string();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(1),
        given: vec![text("request")],
        then: vec![text("response")],
        open_markers: vec![OpenMarker {
            value: "TBD error handling".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("\n    open: TBD error handling\n"),
        "Open marker should be at 4-space indent"
    );
}

// ── normative prefixes ────────────────────────────────────────────────────────

#[test]
fn normative_prefix_must() {
    let mut sf = minimal();
    sf.lang = "mast/2".to_string();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(1),
        given: vec![text("request")],
        then: vec![text("response")],
        constraints: vec![Constraint {
            key: "timing".to_string(),
            value: vec![RuleSegment::text("5ms", 0)],
            normative: mast_lang_ast::Normative::Must,
            ..Default::default()
        }],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("\n    MUST timing: 5ms\n"),
        "expected 'MUST timing: 5ms'"
    );
}

#[test]
fn normative_prefix_must_not() {
    let mut sf = minimal();
    sf.lang = "mast/2".to_string();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(1),
        given: vec![text("request")],
        then: vec![text("response")],
        constraints: vec![Constraint {
            key: "panic".to_string(),
            value: vec![RuleSegment::text("on error", 0)],
            normative: mast_lang_ast::Normative::MustNot,
            ..Default::default()
        }],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("\n    MUST NOT panic: on error\n"),
        "expected 'MUST NOT panic: on error'"
    );
}

/// Longest physical line in `s` (in bytes/ASCII chars).
fn max_line_width(s: &str) -> usize {
    s.lines().map(str::len).max().unwrap_or(0)
}

/// A prose value of many short words, long enough to exceed 180 chars.
fn long_prose() -> String {
    (0..40).map(|_| "word").collect::<Vec<_>>().join(" ")
}

// ── render_segments ───────────────────────────────────────────────────────────

#[test]
fn render_segments_basic() {
    let segs = vec![
        text_gap("a", 0),
        placeholder_gap("token_stream", 1),
        text_gap("is provided", 1),
    ];
    let got = render_segments(&segs);
    assert_eq!(got, "a {token_stream} is provided");
}

#[test]
fn render_segments_no_gap() {
    let segs = vec![text("hello"), text("world")];
    let got = render_segments(&segs);
    assert_eq!(got, "helloworld");
}

// ── pipe multi-line round-trip idempotency ───────────────────────────────────
//
// The `|`-prefixed verbatim multi-line block (replacing the old triple-quote
// form) must round-trip in every position that carries a `multiline` flag:
// Boundary entries, Define entries, and constraint values. Each case parses +
// formats twice, asserting the second-pass output equals the first AND that
// the second pass re-parses with zero errors. The formatter emits one
// `<indent>| line` per body line; the lexer strips the `<indent>| ` framing on
// re-parse, so interior alignment is preserved verbatim and the transform is
// idempotent.

fn parse_and_format_twice(input: &str) -> (String, String) {
    let buf = ascii(input);
    let (sf1, errs1) = mast_lang_parser::parse(&buf);
    assert!(
        errs1.is_empty(),
        "pass-1 parse errors: {:?}\ninput:\n{}",
        errs1,
        input
    );
    let fmt1 = format(&sf1);
    let buf2 = ascii(&fmt1);
    let (sf2, errs2) = mast_lang_parser::parse(&buf2);
    assert!(
        errs2.is_empty(),
        "pass-2 parse errors after format: {:?}\nformatted output:\n{}",
        errs2,
        fmt1
    );
    let fmt2 = format(&sf2);
    (fmt1, fmt2)
}

// Each case parses + formats `input` twice and asserts the two format
// outputs are byte-equal (R10 idempotency). Only the input literal and the
// diagnostic label vary across cases.
#[rstest]
#[case(
    "boundary",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nBoundary\n  in:\n    | multi\n    | line\n"
)]
#[case(
    "define",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nDefine\n  k:\n    | line 1\n    | line 2\n"
)]
#[case(
    "define_interior_alignment",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nDefine\n  k:\n    | header:\n    |   indented child\n    | footer\n"
)]
#[case(
    "define_empty_body_line",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nDefine\n  k:\n    | one\n    |\n    | three\n"
)]
#[case(
    "constraint_value",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nRule R1 [pending]\n  Given a thing\n  Then it holds\n    MUST body:\n      | grammar = foo , bar ;\n      |   nested = baz ;\n"
)]
// Phase 1 L1 tracer: header extension field (design:) with a pipe block body.
// Validates the one unprobed seam — parse_header_fields() outside the block
// phase map. A `design:` key followed by `  | line1` / `  | line2` must
// round-trip byte-identically through lex → parse → format → re-parse → format.
#[case(
    "header_pipe",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\ndesign:\n  | first line of design\n  | second line of design\n"
)]
fn pipe_multiline_roundtrip_idempotent(#[case] label: &str, #[case] input: &str) {
    let (fmt1, fmt2) = parse_and_format_twice(input);
    assert_eq!(
        fmt1, fmt2,
        "{} pipe-multiline idempotency violated\nfmt1:\n{}\nfmt2:\n{}",
        label, fmt1, fmt2
    );
}

// ── Phase 1 L1 tracer: header pipe round-trip ────────────────────────────────
//
// Validates the one unprobed seam: `parse_header_fields()` sits outside the
// block phase map. A `design:` header field followed by a `  | ` pipe block
// body must lex → parse → AST → format → re-parse → format with byte-identical
// output (R10 idempotency). This test freezes the ADT shape all later phases
// will use: prose header values are either inline (single line after `:`) XOR
// a pipe block (one or more `  | body` lines). No continuation representation.
#[test]
fn header_pipe_round_trip() {
    // Input: extension header `design:` with a 2-line pipe block body at
    // header depth (2-space indent per `  | body`).
    let input = "spec: pipe-hdr\ntitle: Header pipe tracer\nstatus: pending\nversion: 1\ndesign:\n  | first line of design\n  | second line of design\n";
    let (fmt1, fmt2) = parse_and_format_twice(input);
    // Byte-identical round-trip: the pipe block must survive two format passes.
    assert_eq!(
        fmt1, fmt2,
        "header_pipe idempotency violated\nfmt1:\n{}\nfmt2:\n{}",
        fmt1, fmt2
    );
    // The formatter must re-emit the pipe block (not an inline value).
    assert!(
        fmt1.contains("design:\n  | first line of design\n  | second line of design\n"),
        "expected pipe block in formatted output, got:\n{}",
        fmt1
    );
}

// ── R4: cites clause emission ─────────────────────────────────────────────────

#[test]
fn cites_clause_emitted_before_given() {
    let mut sf = minimal();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(4),
        cites: vec![CiteEntry {
            spec_id: "core".to_string(),
            rule_id: 3,
            ..Default::default()
        }],
        given: vec![text("something happens")],
        then: vec![text("result follows")],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("\nRule R4\n  Cites core.R3\n  Given something happens\n"),
        "Cites line must appear immediately after rule header and before Given\ngot:\n{got}"
    );
}

#[test]
fn cites_multiple_entries_comma_separator() {
    let mut sf = minimal();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(4),
        cites: vec![
            CiteEntry {
                spec_id: "core".to_string(),
                rule_id: 3,
                ..Default::default()
            },
            CiteEntry {
                spec_id: "other".to_string(),
                rule_id: 7,
                ..Default::default()
            },
        ],
        given: vec![text("something")],
        then: vec![text("result")],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        got.contains("  Cites core.R3, other.R7\n"),
        "Multiple cite entries must be joined by ', '\ngot:\n{got}"
    );
}

#[test]
fn cites_empty_produces_no_cites_line() {
    let mut sf = minimal();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(1),
        cites: vec![],
        given: vec![text("a request arrives")],
        then: vec![text("return a response")],
        ..Default::default()
    }];

    let got = format(&sf);
    assert!(
        !got.contains("Cites"),
        "Empty cites must not emit a Cites line"
    );
}

#[test]
fn cites_clause_parse_format_idempotent() {
    let input = concat!(
        "lang: mast/2\nspec: m\ntitle: t\nstatus: pending\nversion: 1\n\n",
        "Rule R4 [pending]\n  Cites core.R3, other.R7\n  Given something happens\n  Then result follows\n"
    );
    let (fmt1, fmt2) = parse_and_format_twice(input);
    assert_eq!(
        fmt1, fmt2,
        "Cites clause idempotency violated\nfmt1:\n{}\nfmt2:\n{}",
        fmt1, fmt2
    );
}

// ── uses statements: blank-line grouping (lang-march R24) ────────────────────

#[test]
fn consecutive_uses_statements_have_no_blank_line_between() {
    // A single blank line separates the `uses` group from the header, but
    // consecutive `uses` statements within the group are one-per-line with no
    // blank line between them. Reproduces the "too many newlines between
    // imports" report.
    let input = concat!(
        "lang: mast/2\nspec: m\ntitle: t\nstatus: pending\nversion: 1\n\n",
        "uses { component:A } from foo\n",
        "uses { component:B } from bar\n",
        "uses { component:C } from baz\n\n",
        "Rule R1\n  Given x\n  Then y\n",
    );
    let (sf, errs) = mast_lang_parser::parse(&ascii(input));
    assert!(errs.is_empty(), "parse errors: {errs:?}");
    let got = format(&sf);

    // One blank line after the header, then the group with no interior gaps.
    assert!(
        got.contains(
            "version: 1\n\nuses { component:A } from foo\nuses { component:B } from bar\nuses { component:C } from baz\n"
        ),
        "uses group must be one-per-line with a single leading blank line, got:\n{got}"
    );
    // No double blank line anywhere inside the uses group.
    assert!(
        !got.contains("from foo\n\nuses"),
        "consecutive uses statements must not be blank-separated, got:\n{got}"
    );
}

#[test]
fn uses_statements_format_idempotent() {
    let input = concat!(
        "lang: mast/2\nspec: m\ntitle: t\nstatus: pending\nversion: 1\n\n",
        "uses { component:A } from foo\n",
        "uses { component:B, define:D } from bar\n\n",
        "Rule R1\n  Given x\n  Then y\n",
    );
    let (fmt1, fmt2) = parse_and_format_twice(input);
    assert_eq!(
        fmt1, fmt2,
        "uses statement idempotency violated\nfmt1:\n{fmt1}\nfmt2:\n{fmt2}"
    );
}

// ── mast/3 PR5a: Invariant I<n>[.name] + R<n>.name formatting round-trip ─────

#[test]
fn mast3_invariant_and_rule_name_suffix_round_trip() {
    let input = concat!(
        "lang: mast/2\nspec: data-plane\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Invariant I1.single-source [active]\n",
        "  every record is derived from the output of lint.Load\n",
        "    MUST load_reuse: calls lint.Load exactly once per invocation\n\n",
        "Rule R1.load-once [active]\n",
        "  Given a caller invokes load with a repository root\n",
        "  Then load calls lint.Load exactly once\n",
    );
    let (sf, errs) = mast_lang_parser::parse(&ascii(input));
    assert!(errs.is_empty(), "parse errors: {:?}", errs);

    let out = format(&sf);
    assert!(
        out.contains("Invariant I1.single-source [active]"),
        "formatted output keeps the named invariant header, got:\n{out}"
    );
    assert!(
        out.contains("Rule R1.load-once [active]"),
        "formatted output keeps the named rule header, got:\n{out}"
    );
    assert!(
        out.contains("    MUST load_reuse: calls lint.Load exactly once per invocation"),
        "formatted output keeps the invariant's inline MUST constraint, got:\n{out}"
    );

    // Idempotency: format(parse(format(parse(x)))) == format(parse(x)).
    let (sf2, errs2) = mast_lang_parser::parse(&ascii(&out));
    assert!(errs2.is_empty(), "re-parse errors: {:?}", errs2);
    let out2 = format(&sf2);
    assert_eq!(out, out2, "formatter is not idempotent for mast/3 entries");
}

#[test]
fn invariant_pipe_block_body_round_trips() {
    // lang-sci R11: a `|` pipe-block invariant body re-emits as `| `-framed
    // 2-space lines (anchor+1) and round-trips byte-identically, the same way
    // a Given/When/Then clause body does.
    let input = concat!(
        "spec: dp\ntitle: DP\nstatus: active\nversion: 1\n\n",
        "Invariant I1.acc [active]\n",
        "  | line one of the assertion that is intentionally split so it\n",
        "  | wraps across two pipe-framed body lines\n\n",
        "Rule R1 [active]\n",
        "  Given a thing\n",
        "  Then another thing\n",
        "    MUST k: a value\n",
    );
    let (sf, errs) = mast_lang_parser::parse(&ascii(input));
    assert!(errs.is_empty(), "parse errors: {:?}", errs);

    let out = format(&sf);
    assert!(
        out.contains("\n  | line one of the assertion that is intentionally split so it\n"),
        "invariant body re-emitted as 2-space pipe lines, got:\n{out}"
    );
    assert!(
        out.contains("Rule R1 [active]"),
        "rule after the pipe invariant survives formatting, got:\n{out}"
    );

    // Idempotency.
    let (sf2, errs2) = mast_lang_parser::parse(&ascii(&out));
    assert!(errs2.is_empty(), "re-parse errors: {:?}", errs2);
    assert_eq!(
        out,
        format(&sf2),
        "pipe-block invariant body is not idempotent"
    );
}

// ── prose-width: `|` block rule clauses round-trip verbatim ──────────────────

#[test]
fn pipe_block_needs_no_escaping_and_does_not_duplicate_pipes() {
    // A `|` block body whose lines contain literal pipes -- including lines that
    // *start* with `|` (EBNF-style alternation) -- needs no escaping: the lexer
    // strips exactly one `| ` of framing per line, symmetric with the formatter,
    // so the pipes survive verbatim and re-formatting never accumulates a second
    // pipe. Guards the round-trip the user asked about.
    let input = concat!(
        "lang: mast/2\nspec: pw\ntitle: Pipe width\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active $a]\n",
        "  Given a grammar fragment\n",
        "  Then it preserves the alternation\n",
        "    MUST grammar.body:\n",
        "      | rule = a\n",
        "      | | b\n",
        "      | | c\n",
    );
    let (sf, errs) = mast_lang_parser::parse(&ascii(input));
    assert!(errs.is_empty(), "parse errors: {:?}", errs);

    // The verbatim body keeps the leading-pipe lines intact (no escaping added).
    let body = sf.rules[0].constraints[0].value_text();
    assert_eq!(
        body, "rule = a\n| b\n| c",
        "pipe body survives verbatim, got {body:?}"
    );

    // Two format passes are byte-identical: no duplicate `|`, no extra space.
    let out1 = format(&sf);
    let (sf2, errs2) = mast_lang_parser::parse(&ascii(&out1));
    assert!(errs2.is_empty(), "re-parse errors: {:?}", errs2);
    let out2 = format(&sf2);
    assert_eq!(
        out1, out2,
        "pipe block must be idempotent (no pipe duplication)"
    );
    assert!(
        out1.contains("      | rule = a\n      | | b\n      | | c"),
        "framing re-emits one `| ` per line, got:\n{out1}"
    );
    assert!(
        !out1.contains("| | | "),
        "no triple-pipe accumulation, got:\n{out1}"
    );
}

// ── prose-width: steady-state vs migration wrapping ──────────────────────────

#[test]
fn steady_state_leaves_overbudget_one_liner_unwrapped() {
    // A one-line value over the budget is emitted unchanged by the default
    // formatter -- one-liners are never auto-wrapped; the linter polices them.
    let mut sf = minimal();
    sf.defines = vec![DefineEntry {
        name: "term".to_string(),
        value: long_prose(),
        ..Default::default()
    }];
    let got = mast_lang_format::format_spec(&sf);
    assert!(
        max_line_width(&got) > 180,
        "steady-state format must not wrap the over-budget one-liner.\ngot:\n{got}"
    );
    assert!(
        !got.contains("\n    word"),
        "no continuation should be introduced in steady state.\ngot:\n{got}"
    );
}

#[test]
fn pipe_block_reflows_to_width() {
    // format_spec_with_width rewraps an over-budget pipe block to fit.
    let long = long_prose(); // 40 "word" tokens joined by spaces — ~199 chars
    let mut sf = minimal();
    sf.defines = vec![DefineEntry {
        name: "term".to_string(),
        value: long.clone(),
        multiline: true,
        ..Default::default()
    }];
    // Default format — verbatim, no reflow.
    let verbatim = mast_lang_format::format_spec(&sf);
    assert!(
        max_line_width(&verbatim) > 180,
        "verbatim must not wrap, got:\n{verbatim}"
    );

    // Width-aware format — should reflow to ≤ 180 chars per line.
    let reflowed = mast_lang_format::format_spec_with_width(&sf, 180);
    assert!(
        max_line_width(&reflowed) <= 180,
        "reflowed lines must fit budget, widest={}, got:\n{reflowed}",
        max_line_width(&reflowed)
    );
    // All the same words must be present.
    let word_count_in = long.split_whitespace().count();
    let word_count_out = reflowed
        .lines()
        .filter(|l| l.trim_start().starts_with("| "))
        .flat_map(|l| l.trim_start().trim_start_matches("| ").split_whitespace())
        .count();
    assert_eq!(
        word_count_in, word_count_out,
        "reflow must not lose words: in={word_count_in} out={word_count_out}"
    );
    // Idempotent: formatting the reflowed output a second time is unchanged.
    let (sf2, errs2) = mast_lang_parser::parse(&ascii(&reflowed));
    assert!(errs2.is_empty(), "re-parse errors: {:?}", errs2);
    let reflowed2 = mast_lang_format::format_spec_with_width(&sf2, 180);
    assert_eq!(reflowed, reflowed2, "format_with_width must be idempotent");
}

// ── split-only reflow: write-path / check-path agreement ─────────────────────
//
// The `mast spec write` pipeline formats through the bare (verbatim) entry
// points while `lint fmt` / `lint fmt --check` / `lint ci` format through the
// width-aware entry points. These tests pin the single-canonical-form
// property that unifies them: for any pipe body whose lines all fit the
// budget, `format_spec_with_width(sf, w) == format_spec(sf)` byte-for-byte,
// and reflow only ever splits over-budget lines (never joins short ones).

/// Round-trip `input` through parse → format_spec_with_width(w) and assert
/// the output is (a) byte-identical to the bare verbatim `format_spec` when
/// `expect_verbatim`, and (b) a fixed point of another width pass.
fn assert_width_canonical(input: &str, width: usize, expect_verbatim: bool) -> String {
    let (sf, errs) = mast_lang_parser::parse(&ascii(input));
    assert!(errs.is_empty(), "parse errors: {:?}\ninput:\n{input}", errs);
    let widthed = mast_lang_format::format_spec_with_width(&sf, width);
    if expect_verbatim {
        assert_eq!(
            widthed,
            mast_lang_format::format_spec(&sf),
            "width-aware and bare formats must agree when every line fits"
        );
    }
    let (sf2, errs2) = mast_lang_parser::parse(&ascii(&widthed));
    assert!(errs2.is_empty(), "re-parse errors: {:?}\n{widthed}", errs2);
    let widthed2 = mast_lang_format::format_spec_with_width(&sf2, width);
    assert_eq!(widthed, widthed2, "width pass must be a fixed point");
    widthed
}

#[test]
fn short_pipe_lines_survive_width_check_verbatim() {
    // The empirically-confirmed Bug 1 shape: a multi-line pipe block whose
    // lines are far under the budget. `spec write` (bare format) preserves
    // the breaks; the check path (width format) must agree — pre-fix it
    // joined them, so the file was non-canonical forever.
    let input = concat!(
        "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\n",
        "Define\n  thing:\n",
        "    | this is a short line\n",
        "    | and another short line\n",
        "    | and a third short line\n",
        "\nRule R1 [pending]\n",
        "  Given a probe\n",
        "  Then it holds\n",
        "    MUST body:\n",
        "      | short constraint line one\n",
        "      | short constraint line two\n",
    );
    let out = assert_width_canonical(input, 180, true);
    assert!(
        out.contains("    | this is a short line\n    | and another short line\n"),
        "short authored lines must not be joined, got:\n{out}"
    );
    assert!(
        out.contains("      | short constraint line one\n      | short constraint line two\n"),
        "short constraint pipe lines must not be joined, got:\n{out}"
    );
}

#[test]
fn single_pipe_line_within_budget_is_verbatim() {
    let input = concat!(
        "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\n",
        "Define\n  thing:\n    | just one modest line\n",
    );
    let out = assert_width_canonical(input, 180, true);
    assert!(out.contains("    | just one modest line\n"), "got:\n{out}");
}

#[test]
fn pipe_line_exactly_at_width_is_kept_and_one_over_is_split() {
    // Define pipe framing: CONT_INDENT_BLOCK (4) + "| " (2) = 6 prefix chars,
    // so at width 80 the content budget is 74.
    let width = 80usize;
    let avail = width - 6;
    // Exactly at width: `aa… ` words summing to exactly `avail` chars.
    let exact = {
        let mut s = "x".repeat(avail - 8);
        s.push_str(" endword"); // + 8 = avail
        s
    };
    assert_eq!(exact.len(), avail);
    let input_exact = format!(
        "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nDefine\n  thing:\n    | {exact}\n"
    );
    let out = assert_width_canonical(&input_exact, width, true);
    assert!(
        out.contains(&format!("    | {exact}\n")),
        "an exactly-at-width line must be kept verbatim, got:\n{out}"
    );

    // One char over: must be split, and every emitted line fits the budget.
    let over = {
        let mut s = "x".repeat(avail - 8);
        s.push_str(" endwordy"); // + 9 = avail + 1
        s
    };
    assert_eq!(over.len(), avail + 1);
    let input_over = format!(
        "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nDefine\n  thing:\n    | {over}\n"
    );
    let out = assert_width_canonical(&input_over, width, false);
    assert!(
        max_line_width(&out) <= width,
        "split output must fit the budget, widest={}, got:\n{out}",
        max_line_width(&out)
    );
    assert!(
        out.contains("\n    | endwordy\n"),
        "the overflowing word must wrap to its own pipe line, got:\n{out}"
    );
}

#[test]
fn ledger_style_long_lines_reflow_and_converge() {
    // Ledger-style: lines authored near the budget. Whether or not they need
    // splitting, one width pass must be a fixed point and a subsequent
    // check-style pass must be clean.
    let long_a = long_prose(); // ~199 chars of short words
    let input = format!(
        "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nDefine\n  thing:\n    | {long_a}\n    | tail line under budget\n"
    );
    let out = assert_width_canonical(&input, 180, false);
    assert!(
        max_line_width(&out) <= 180,
        "reflowed output must fit the budget, widest={}, got:\n{out}",
        max_line_width(&out)
    );
    // The within-budget tail line is preserved verbatim (not merged into the
    // wrapped remainder of the over-budget line).
    assert!(
        out.contains("\n    | tail line under budget\n"),
        "within-budget tail line must survive verbatim, got:\n{out}"
    );
    // check-path property: the width output is bare-format canonical too
    // (all lines now fit, so the two entry points agree on it).
    let (sf2, errs2) = mast_lang_parser::parse(&ascii(&out));
    assert!(errs2.is_empty(), "re-parse errors: {:?}", errs2);
    assert_eq!(
        out,
        mast_lang_format::format_spec(&sf2),
        "width output must be a bare-format fixed point once lines fit"
    );
}

// ── R23: proptest formatter idempotency on generated mast/2 inputs ───────────
//
// Satisfies the MUST proptest constraint: a property-based test using proptest
// generates valid mast/2 SpecFile inputs and asserts format(parse(format(sf)))
// equals format(sf) for each generated input.

#[cfg(test)]
mod proptest_idempotency {
    use mast_lang_ast::{AsciiBuffer, SpecFile};
    use mast_lang_format::format_spec as format;
    use mast_lang_testutil::arb_spec_file;
    use proptest::prelude::*;

    fn parse(s: &str) -> (SpecFile, Vec<mast_lang_parser::ParseError>) {
        let buf = AsciiBuffer::parse(s.to_string()).expect("test fixture is ASCII");
        mast_lang_parser::parse(&buf)
    }

    proptest! {
        #[test]
        fn format_idempotency_proptest(sf in arb_spec_file()) {
            let text1 = format(&sf);
            let (sf2, errors) = parse(&text1);
            prop_assume!(errors.is_empty());
            let text2 = format(&sf2);
            prop_assert_eq!(
                text1,
                text2,
                "idempotency violated for spec '{}'",
                sf.spec_id
            );
        }

        /// Single-canonical-form law (Bug-1 regression): whenever the bare
        /// (verbatim, `spec write` path) output already fits the width
        /// budget on every physical line, the width-aware (`lint fmt` /
        /// `lint ci --check` path) output MUST be byte-identical — so a file
        /// accepted by `spec write` can never fail the format check. Also
        /// asserts the width pass is idempotent through a re-parse.
        #[test]
        fn width_path_agrees_with_write_path_proptest(sf in arb_spec_file()) {
            let bare = format(&sf);
            if bare.lines().all(|l| l.len() <= 180) {
                let widthed = mast_lang_format::format_spec_with_width(&sf, 180);
                prop_assert_eq!(
                    &bare,
                    &widthed,
                    "write-path and check-path canonical forms diverged for spec '{}'",
                    sf.spec_id
                );
            }
            let widthed1 = mast_lang_format::format_spec_with_width(&sf, 180);
            let (sf2, errors) = parse(&widthed1);
            prop_assume!(errors.is_empty());
            let widthed2 = mast_lang_format::format_spec_with_width(&sf2, 180);
            prop_assert_eq!(
                widthed1,
                widthed2,
                "width-aware idempotency violated for spec '{}'",
                sf.spec_id
            );
        }
    }
}

// ── R10 corpus-wide proptest fanout (Wave B4 / `lang-format` R10) ────────────
//
// The L7 baseline proptest above generates synthetic `SpecFile` values
// directly. The L6/L5 strategies below operate at the SOURCE-TEXT level:
// each proptest generates a small valid `.march` or `.mtypes` document
// string, parses it via `parse_str(_, kind)`, then runs the idempotency
// cycle. This satisfies `corpus_wide_proptest`: each `FileKind` variant
// (`Mspec`, `March`, `MarchTypes`) is exercised at least once per proptest
// invocation through the fanout strategy.

#[cfg(test)]
mod corpus_wide_proptest {
    use mast_lang_ast::{AsciiBuffer, Ast, FileKind};
    use mast_lang_format::format;
    use proptest::prelude::*;

    fn parse_str(s: &str, kind: FileKind) -> (Ast, Vec<mast_lang_parser::ParseError>) {
        let buf = AsciiBuffer::parse(s.to_string()).expect("test fixture is ASCII");
        mast_lang_parser::parse_str(&buf, kind)
    }

    fn arb_ident() -> impl Strategy<Value = String> {
        "[a-z][a-z0-9]{0,7}".prop_map(|s| s)
    }

    fn arb_component_decl() -> impl Strategy<Value = String> {
        (
            arb_ident(),
            proptest::option::of(arb_ident()),
            proptest::option::of(arb_ident()),
            prop::collection::vec(arb_ident(), 0usize..=2),
        )
            .prop_map(|(name, ty, ext, ports)| {
                let mut s = format!("component {name}");
                if let Some(t) = ty {
                    s.push_str(": ");
                    s.push_str(&t);
                }
                if let Some(e) = ext {
                    s.push_str(" extends ");
                    s.push_str(&e);
                }
                s.push('\n');
                for p in ports {
                    s.push_str("  port: ");
                    s.push_str(&p);
                    s.push('\n');
                }
                s
            })
    }

    fn arb_edge_line() -> impl Strategy<Value = String> {
        (
            arb_ident(),
            arb_ident(),
            arb_ident(),
            proptest::option::of(arb_ident()),
        )
            .prop_map(|(id, from, to, etype)| {
                let bracket = etype.unwrap_or_default();
                format!("  edge {id}: {from} -[{bracket}]-> {to}\n")
            })
    }

    fn arb_march_source() -> impl Strategy<Value = String> {
        (
            arb_ident(),
            prop::collection::vec(arb_component_decl(), 0usize..=3),
            prop::collection::vec(arb_edge_line(), 0usize..=3),
        )
            .prop_map(|(spec_id, components, edges)| {
                let mut s = String::new();
                s.push_str("lang: march/1\n");
                s.push_str(&format!("spec: {spec_id}\n"));
                s.push_str("title: Generated march fixture\n");
                s.push_str("status: pending\n");
                s.push_str("version: 1\n");
                for c in &components {
                    s.push('\n');
                    s.push_str(c);
                }
                if !edges.is_empty() {
                    s.push_str("\nEdges\n");
                    for e in &edges {
                        s.push_str(e);
                    }
                }
                s
            })
    }

    fn arb_edge_type_decl() -> impl Strategy<Value = String> {
        (
            arb_ident(),
            prop::collection::vec((arb_ident(), arb_ident()), 0usize..=2),
        )
            .prop_map(|(name, attrs)| {
                let mut s = format!("  edge-type {name}\n");
                for (k, v) in attrs {
                    s.push_str(&format!("    {k}: {v}\n"));
                }
                s
            })
    }

    fn arb_mtypes_source() -> impl Strategy<Value = String> {
        (
            arb_ident(),
            prop::collection::vec(arb_edge_type_decl(), 0usize..=3),
        )
            .prop_map(|(spec_id, decls)| {
                let mut s = String::new();
                s.push_str("lang: march-types/1\n");
                s.push_str(&format!("spec: {spec_id}\n"));
                s.push_str("title: Generated mtypes fixture\n");
                s.push_str("status: pending\n");
                s.push_str("version: 1\n");
                if !decls.is_empty() {
                    s.push_str("\nEdgeTypes\n");
                    for d in &decls {
                        s.push_str(d);
                    }
                }
                s
            })
    }

    fn arb_mspec_source() -> impl Strategy<Value = String> {
        arb_ident().prop_map(|spec_id| {
            format!(
                "lang: mast/2\nspec: {spec_id}\ntitle: Generated mspec fixture\nstatus: pending\nversion: 1\n\nRule R1\n  Given a request arrives\n  Then a response follows\n"
            )
        })
    }

    /// Per-kind source-text + matching FileKind for the fanout proptest. The
    /// strategy weights each variant equally so each proptest invocation
    /// stochastically exercises every kind across its default 256 cases.
    fn arb_corpus_text() -> impl Strategy<Value = (FileKind, String)> {
        prop_oneof![
            arb_mspec_source().prop_map(|s| (FileKind::Mspec, s)),
            arb_march_source().prop_map(|s| (FileKind::March, s)),
            arb_mtypes_source().prop_map(|s| (FileKind::MarchTypes, s)),
        ]
    }

    fn idempotency_check(source: &str, kind: FileKind) -> Result<(), TestCaseError> {
        let (ast1, errs1) = parse_str(source, kind);
        prop_assume!(errs1.is_empty());
        let text1 = format(&ast1);
        let (ast2, errs2) = parse_str(&text1, kind);
        prop_assume!(errs2.is_empty());
        let text2 = format(&ast2);
        prop_assert_eq!(text1, text2, "idempotency violated for {:?}", kind);
        Ok(())
    }

    proptest! {
        /// R10 `corpus_wide_proptest`: fan-out over all three `FileKind`
        /// variants. Strategy stochastically picks one per case; the closed
        /// `FileKind` set is exercised across the default proptest budget.
        #[test]
        fn idempotency_holds_for_every_file_kind((kind, src) in arb_corpus_text()) {
            idempotency_check(&src, kind)?;
        }

        /// Per-kind L7 proptest. Kept distinct so failures localise.
        #[test]
        fn idempotency_holds_for_mspec(src in arb_mspec_source()) {
            idempotency_check(&src, FileKind::Mspec)?;
        }

        /// Per-kind L6 proptest.
        #[test]
        fn idempotency_holds_for_march(src in arb_march_source()) {
            idempotency_check(&src, FileKind::March)?;
        }

        /// Per-kind L5 proptest.
        #[test]
        fn idempotency_holds_for_mtypes(src in arb_mtypes_source()) {
            idempotency_check(&src, FileKind::MarchTypes)?;
        }
    }
}

// ── R10 cross-file independence (Wave B4 / `lang-format` R10) ────────────────
//
// `cross_file_independence`: formatting a slice of the corpus is independent
// across files. The formatter takes a single `&Ast` value and consults no
// external state, so the property is a documentation invariant — this unit
// test asserts the implementation is total over one Ast value and produces
// identical bytes regardless of whether other files are in scope.

#[test]
fn cross_file_independence_holds() {
    use mast_lang_ast::FileKind;
    use mast_lang_format::format;

    let file_a = mast_lang_testutil::read_fixture("valid/full.march");
    let file_b = mast_lang_testutil::read_fixture("valid/minimal.march");

    let buf_a = ascii(file_a);
    let buf_b = ascii(file_b);
    let (ast_a, errs_a) = mast_lang_parser::parse_str(&buf_a, FileKind::March);
    let (ast_b, errs_b) = mast_lang_parser::parse_str(&buf_b, FileKind::March);
    assert!(errs_a.is_empty(), "parse errors in full.march: {errs_a:?}");
    assert!(
        errs_b.is_empty(),
        "parse errors in minimal.march: {errs_b:?}"
    );

    // Formatting `ast_a` in isolation MUST yield the same bytes whether or
    // not `ast_b` exists in the same process. The format API takes a single
    // `&Ast` argument, so independence holds by construction — the test
    // guards against any future regression that threads external state in.
    let solo_a = format(&ast_a);
    let _formatted_b = format(&ast_b);
    let solo_a_after_b = format(&ast_a);
    assert_eq!(
        solo_a, solo_a_after_b,
        "formatting ast_a depends on whether ast_b was formatted first"
    );
}

// ── R23 edge proofs (issue #53): round-trip ─────────────────────────────────

#[test]
fn edge_proof_and_note_round_trip() {
    use mast_lang_ast::FileKind;
    use mast_lang_format::format;

    let src = "lang: march/1\nspec: foo\ntitle: x\nstatus: pending\nversion: 1\n\ncomponent A\n\ncomponent B\n\nEdges\n  edge e1: A -[T]-> B @file=lang/parser/src/lib.rs#parse_march_edge_line\n  edge e2: A -[T]-> B note: justified by external workflow\n  edge e3: A -[T]-> B\n";

    let buf = ascii(src);
    let (ast, errs) = mast_lang_parser::parse_str(&buf, FileKind::March);
    assert!(errs.is_empty(), "parse errors: {errs:?}");
    let formatted = format(&ast);
    // Idempotency: format(parse(format(parse(x)))) == format(parse(x))
    let buf2 = ascii(&formatted);
    let (ast2, errs2) = mast_lang_parser::parse_str(&buf2, FileKind::March);
    assert!(errs2.is_empty(), "reparse errors: {errs2:?}");
    let formatted2 = format(&ast2);
    assert_eq!(formatted, formatted2, "format idempotency violated");
    assert!(
        formatted.contains("@file=lang/parser/src/lib.rs#parse_march_edge_line"),
        "proof missing from format output: {formatted}"
    );
    assert!(
        formatted.contains("note: justified by external workflow"),
        "note missing from format output: {formatted}"
    );
}

// ── mast/3 PR13: edge-debt annotations round-trip + idempotency ─────────────

#[test]
fn edge_debt_and_reason_round_trip() {
    use mast_lang_ast::FileKind;
    use mast_lang_format::format;

    let src = "lang: march/1\nspec: foo\ntitle: x\nstatus: pending\nversion: 1\n\ncomponent A\n\ncomponent B\n\nEdges\n  edge e5: A -[Imports]-> B @file=lang/format/src/lib.rs !dep-inversion(pending)\n  edge e6: A -[Reads]-> B note: fallback path !debt\n    reason: reads config directly during bootstrap\n";

    let buf = ascii(src);
    let (ast, errs) = mast_lang_parser::parse_str(&buf, FileKind::March);
    assert!(errs.is_empty(), "parse errors: {errs:?}");
    let formatted = format(&ast);

    // Idempotency: format(parse(format(parse(x)))) == format(parse(x))
    let buf2 = ascii(&formatted);
    let (ast2, errs2) = mast_lang_parser::parse_str(&buf2, FileKind::March);
    assert!(errs2.is_empty(), "reparse errors: {errs2:?}");
    let formatted2 = format(&ast2);
    assert_eq!(formatted, formatted2, "format idempotency violated");

    assert!(
        formatted.contains("!dep-inversion(pending)"),
        "debt token+status missing from format output: {formatted}"
    );
    assert!(
        formatted.contains("note: fallback path !debt"),
        "note+debt missing from format output: {formatted}"
    );
    assert!(
        formatted.contains("\n    reason: reads config directly during bootstrap\n"),
        "reason continuation missing from format output: {formatted}"
    );
}

#[test]
fn component_kind_and_composes_format_canonically() {
    use mast_lang_ast::FileKind;
    use mast_lang_format::format;

    let src = "lang: march/1\nspec: foo\ntitle: x\nstatus: pending\nversion: 1\n\nrepository Corpus\n  composes: Store, Adapter\n";
    let buf = ascii(src);
    let (ast, errs) = mast_lang_parser::parse_str(&buf, FileKind::March);
    assert!(errs.is_empty(), "parse errors: {errs:?}");
    let got = format(&ast);
    assert!(got.contains("\n\nrepository Corpus\n"));
    assert!(got.contains("\n  composes: Adapter, Store\n"));
}

#[test]
fn component_types_format_after_edge_types() {
    use mast_lang_ast::FileKind;
    use mast_lang_format::format;

    let src = "lang: march-types/1\nspec: vocab\ntitle: x\nstatus: pending\nversion: 1\n\nComponentTypes\n  component-type repository\n    description: owns durable data\n";
    let buf = ascii(src);
    let (ast, errs) = mast_lang_parser::parse_str(&buf, FileKind::MarchTypes);
    assert!(errs.is_empty(), "parse errors: {errs:?}");
    let got = format(&ast);
    assert!(got.contains(
        "\n\nComponentTypes\n  component-type repository\n    description: owns durable data\n"
    ));
}

// ── R10 arch-note gate: corpus parity and idempotency via R12 parser ──────────
//
// Required by the iter-25 inspector steering note: once R12 graduates, this
// iter MUST add tests that parse every specs/ file, format via format(),
// and byte-diff against `go run ./cmd/mast lint fmt <file>`.
// Idempotency: format(parse(format(parse(x)))) == format(parse(x)).

fn project_root() -> std::path::PathBuf {
    mast_lang_testutil::workspace_root()
}

fn spec_files(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let specs_dir = root.join("specs");
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&specs_dir)
        .unwrap_or_else(|e| panic!("read {:?}: {}", specs_dir, e))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "mspec").unwrap_or(false))
        .collect();
    files.sort();
    files
}

// Note: corpus_format_parity (Go-vs-Rust live oracle over specs/) was removed
// as part of the Go-to-Rust cutover. Equivalent coverage now comes from
// rust/cmd/rust-spec/tests/oracle_diff_test.rs (frozen Go-oracle output
// fixtures, captured in Phase 0) plus the corpus_sweep certificate at
// docs/superpowers/plans/2026-04-25-corpus-sweep-certificate.txt. The
// idempotency test below remains — it doesn't need a Go binary.

#[test]
fn corpus_format_idempotency() {
    let root = project_root();
    let mut failures: Vec<String> = Vec::new();

    for path in spec_files(&root) {
        let content =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {:?}: {}", path, e));
        let buf = match AsciiBuffer::parse(content) {
            Ok(b) => b,
            Err(e) => {
                failures.push(format!("{}: non-ASCII content: {}", path.display(), e));
                continue;
            }
        };
        let (sf1, errors) = mast_lang_parser::parse(&buf);
        if !errors.is_empty() {
            failures.push(format!("{}: parse error: {}", path.display(), errors[0]));
            continue;
        }
        let fmt1 = format(&sf1);

        let buf2 = ascii(&fmt1);
        let (sf2, errors2) = mast_lang_parser::parse(&buf2);
        if !errors2.is_empty() {
            failures.push(format!(
                "{}: re-parse error after format: {}",
                path.display(),
                errors2[0]
            ));
            continue;
        }
        let fmt2 = format(&sf2);

        if fmt1 != fmt2 {
            let first_diff = fmt1
                .lines()
                .zip(fmt2.lines())
                .enumerate()
                .find(|(_, (a, b))| a != b)
                .map(|(i, (a, b))| format!("line {}: first={a:?}  second={b:?}", i + 1))
                .unwrap_or_else(|| {
                    format!(
                        "length mismatch: first={} second={}",
                        fmt1.len(),
                        fmt2.len()
                    )
                });
            failures.push(format!("{}: {}", path.display(), first_diff));
        }
    }
    assert!(
        failures.is_empty(),
        "idempotency failures:\n{}",
        failures.join("\n")
    );
}

// ── mast/3 PR6: Compliance block emission + idempotency ──────────────────────

#[test]
fn compliance_mspec_certified_yes_roundtrip() {
    let input = "lang: mast/2\nspec: s\ntitle: t\nstatus: pending\nversion: 1\n\nCompliance mast-governance\n  certified: yes\n\nRule R1\n  Given x\n  Then y\n";
    let (fmt1, fmt2) = parse_and_format_twice(input);
    assert_eq!(
        fmt1, fmt2,
        "compliance idempotency violated\nfmt1:\n{}",
        fmt1
    );
    assert!(
        fmt1.contains("Compliance mast-governance"),
        "missing Compliance header:\n{}",
        fmt1
    );
    assert!(
        fmt1.contains("certified: yes"),
        "missing certified: yes:\n{}",
        fmt1
    );
}

#[test]
fn compliance_mspec_certified_list_roundtrip() {
    let input = "lang: mast/2\nspec: s\ntitle: t\nstatus: pending\nversion: 1\n\nCompliance mast-governance\n  certified: R1, R2\n\nRule R1\n  Given x\n  Then y\n";
    let (fmt1, fmt2) = parse_and_format_twice(input);
    assert_eq!(
        fmt1, fmt2,
        "compliance idempotency violated\nfmt1:\n{}",
        fmt1
    );
    assert!(
        fmt1.contains("certified: R1, R2"),
        "missing certified list:\n{}",
        fmt1
    );
}

#[test]
fn compliance_march_enforcement_roundtrip() {
    let input = concat!(
        "lang: mast/2\nspec: s\ntitle: t\nstatus: pending\nversion: 1\n\n",
        "Compliance mast-governance\n",
        "  enforces: baseline\n",
        "  certified: R1, R2\n",
        "  pending: R3\n",
        "  waive: R4 \"reason\"\n\n",
        "Rule R1\n  Given x\n  Then y\n",
    );
    let (fmt1, fmt2) = parse_and_format_twice(input);
    assert_eq!(
        fmt1, fmt2,
        "compliance idempotency violated\nfmt1:\n{}",
        fmt1
    );
    assert!(
        fmt1.contains("enforces: baseline"),
        "missing enforces:\n{}",
        fmt1
    );
    assert!(
        fmt1.contains("certified: R1, R2"),
        "missing certified:\n{}",
        fmt1
    );
    assert!(fmt1.contains("pending: R3"), "missing pending:\n{}", fmt1);
    assert!(
        fmt1.contains("waive: R4 \"reason\""),
        "missing waive with justification:\n{}",
        fmt1
    );
}

#[test]
fn mast3_component_binding_chip_roundtrips() {
    // mast/3 Phase 4b: a rule status chip carrying a component/port binding
    // and a file anchor must format idempotently and preserve the dotted
    // ref text (no `$` sigil on the component ref).
    let input = concat!(
        "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Rule R1 [active store.Corpus.load $grammar_file]\n",
        "  Given a caller invokes load\n",
        "  Then load runs once\n",
    );
    let (fmt1, fmt2) = parse_and_format_twice(input);
    assert_eq!(fmt1, fmt2, "component-binding chip idempotency violated");
    // Canonical chip order: file anchors first, then `.march` bindings —
    // independent of author order. The dotted component ref carries no `$`.
    assert!(
        fmt1.contains("[active $grammar_file store.Corpus.load]"),
        "binding + anchor not preserved in canonical chip:\n{}",
        fmt1
    );
}

// ── Bug 2 fix: backticked brackets in Then clause round-trip ──────────────────

#[test]
fn then_clause_backticked_brackets_idempotent() {
    // A Then clause containing `[` and `]` inside backtick code spans must
    // round-trip without loss: format(parse(format(parse(x)))) == format(parse(x)).
    // This guards the formatter's idempotency law for the backtick-bracket
    // construct introduced by Bug 2's parser fix.
    let input = concat!(
        "lang: mast/2\nspec: bt\ntitle: Backtick brackets\nstatus: draft\nversion: 1\n\n",
        "Rule R1 [pending]\n",
        "  Given a manifest\n",
        "  Then it declares `edition = \"2021\"` on the `[workspace.package]` table\n",
        "    MUST key: value\n",
    );
    let (fmt1, fmt2) = parse_and_format_twice(input);
    assert_eq!(
        fmt1, fmt2,
        "backtick-bracket Then clause idempotency violated\nfmt1:\n{}\nfmt2:\n{}",
        fmt1, fmt2
    );
    // The backtick spans must survive in the formatted output.
    assert!(
        fmt1.contains("`[workspace.package]`"),
        "backtick-enclosed brackets must survive formatting, got:\n{fmt1}"
    );
}

// ── FIX 1/2: empty pipe-block body is idempotent (no bare-key / trailing-space) ─
//
// A `key:` whose pipe body is entirely blank reflows to zero `| ` lines. The
// pre-fix formatter emitted a BARE `key:`; on re-parse that read as an INLINE
// empty value (`multiline = false`) which re-emitted as `key: ` WITH A TRAILING
// SPACE, so `format(format(x)) != format(x)`. The fix emits a single canonical
// empty pipe line (`{indent}|`) so the empty multiline state round-trips.
//
// These cases exercise the width-aware (reflow) path — the path that produced
// the zero-line body — across the three reflowable carriers: Define, Boundary,
// and constraint. Each asserts: (a) the first format passes a clean re-parse
// (FIX 2), (b) a second format is byte-identical to the first (FIX 1), and
// (c) no line ends in a trailing space.

/// Parse + width-format twice; assert both passes re-parse cleanly and return
/// the two formatted strings (`fmt1`, `fmt2`). Mirrors `parse_and_format_twice`
/// but drives the reflow path via `format_spec_with_width`.
fn parse_and_format_twice_width(input: &str, width: usize) -> (String, String) {
    let (sf1, errs1) = mast_lang_parser::parse(&ascii(input));
    assert!(
        errs1.is_empty(),
        "pass-1 parse errors: {:?}\ninput:\n{}",
        errs1,
        input
    );
    let fmt1 = mast_lang_format::format_spec_with_width(&sf1, width);
    let (sf2, errs2) = mast_lang_parser::parse(&ascii(&fmt1));
    assert!(
        errs2.is_empty(),
        "pass-2 (fmt --check equivalent) parse errors: {:?}\nformatted:\n{:?}",
        errs2,
        fmt1
    );
    let fmt2 = mast_lang_format::format_spec_with_width(&sf2, width);
    (fmt1, fmt2)
}

#[rstest]
#[case(
    "define_empty",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nDefine\n  x:\n    |\n"
)]
#[case(
    "boundary_empty",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nBoundary\n  in:\n    |\n"
)]
#[case(
    "constraint_empty",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nRule R1 [pending]\n  Given a thing\n  Then it holds\n    MUST k:\n      |\n"
)]
fn empty_pipe_body_reflow_idempotent(#[case] label: &str, #[case] input: &str) {
    let (fmt1, fmt2) = parse_and_format_twice_width(input, 180);
    // FIX 1: second format byte-identical to the first.
    assert_eq!(
        fmt1, fmt2,
        "{label} empty-pipe-body idempotency violated\nfmt1:\n{:?}\nfmt2:\n{:?}",
        fmt1, fmt2
    );
    // No bare-key collapse: the empty body must re-emit as a `|` pipe line, not
    // an inline `key: ` with a trailing space.
    for line in fmt1.lines() {
        assert!(
            !line.ends_with(' '),
            "{label}: line ends with trailing space (bare-key collapse):\n{:?}\nfull:\n{:?}",
            line,
            fmt1
        );
    }
    // The empty pipe line must be present (bare `|`, no trailing space).
    assert!(
        fmt1.lines().any(|l| l.trim_start() == "|"),
        "{label}: expected a canonical empty `|` pipe line, got:\n{:?}",
        fmt1
    );
}

// Same property under the bare (verbatim, no-width) entry points: empty pipe
// bodies must also be idempotent there. This guards that the shared emitter
// keeps both modes byte-identical on the empty-body shape.
#[rstest]
#[case(
    "define_empty_verbatim",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nDefine\n  x:\n    |\n"
)]
#[case(
    "boundary_empty_verbatim",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nBoundary\n  in:\n    |\n"
)]
#[case(
    "constraint_empty_verbatim",
    "spec: m\ntitle: t\nstatus: pending\nversion: 1\n\nRule R1 [pending]\n  Given a thing\n  Then it holds\n    MUST k:\n      |\n"
)]
fn empty_pipe_body_verbatim_idempotent(#[case] label: &str, #[case] input: &str) {
    let (fmt1, fmt2) = parse_and_format_twice(input);
    assert_eq!(
        fmt1, fmt2,
        "{label} verbatim empty-pipe-body idempotency violated\nfmt1:\n{:?}\nfmt2:\n{:?}",
        fmt1, fmt2
    );
    for line in fmt1.lines() {
        assert!(
            !line.ends_with(' '),
            "{label}: trailing space in verbatim output:\n{:?}",
            fmt1
        );
    }
}

// Direct in-memory reproduction of the original non-idempotency: build a
// Define with an empty multiline value, reflow-format it, re-parse, and
// reflow-format again. Pre-fix this produced `  x:\n` then `  x: \n`.
#[test]
fn empty_multiline_define_does_not_collapse_to_inline() {
    let mut sf = minimal();
    sf.defines = vec![DefineEntry {
        name: "x".to_string(),
        value: String::new(),
        multiline: true,
        ..Default::default()
    }];
    let fmt1 = mast_lang_format::format_spec_with_width(&sf, 180);
    assert!(
        fmt1.contains("\n  x:\n    |\n") || fmt1.ends_with("\n  x:\n    |\n"),
        "empty multiline Define must emit a bare `|` line, got:\n{:?}",
        fmt1
    );
    let (sf2, errs) = mast_lang_parser::parse(&ascii(&fmt1));
    assert!(errs.is_empty(), "re-parse errors: {:?}", errs);
    // Re-parse must keep it multiline (not inline-empty).
    assert!(
        sf2.defines[0].multiline,
        "empty pipe body must re-parse as multiline, got inline:\n{:?}",
        fmt1
    );
    let fmt2 = mast_lang_format::format_spec_with_width(&sf2, 180);
    assert_eq!(
        fmt1, fmt2,
        "second format must be byte-identical, no trailing space"
    );
}

// ── FIX 3 (SHIPPED): line/paragraph-break preservation under reflow ──────────
//
// `reflow_pipe_block` is split-only: authored line breaks (including blank
// `|` paragraph separators) are preserved verbatim when each line fits the
// width budget; only an over-budget line is greedily re-wrapped. The earlier
// joining reflow ("greedy_wrap" in `prose-width` R6, now stale) collapsed
// short authored lines into packed paragraphs, which created TWO canonical
// forms: the bare `format` entry (used by the `mast spec write` pipeline,
// `prose-width` R2 verbatim contract) preserved short pipe lines while the
// width-aware entry (used by `lint fmt` / `lint ci --check`) joined them —
// so a file written through `spec write` failed the format check forever.
// Split-only reflow makes the two entries byte-identical for any input whose
// pipe lines fit the budget, restoring `check(write(x)) == clean`. The
// `prose-width` R6 `greedy_wrap` constraint text needs a matching amendment
// (joins → split-only); its intent — every emitted line fits the budget,
// word sequence preserved, reflow is a fixed point — still holds and is
// asserted below and in `pipe_block_reflows_to_width`.
#[test]
fn reflow_preserves_authored_line_and_paragraph_breaks() {
    let mut sf = minimal();
    sf.defines = vec![DefineEntry {
        name: "x".to_string(),
        value: "para one alpha beta\n\npara two gamma delta".to_string(),
        multiline: true,
        ..Default::default()
    }];
    let reflowed = mast_lang_format::format_spec_with_width(&sf, 180);
    // Split-only: within-budget lines and the blank separator are verbatim.
    assert!(
        reflowed.contains("| para one alpha beta\n    |\n    | para two gamma delta"),
        "authored line + paragraph breaks must survive reflow, got:\n{:?}",
        reflowed
    );
    // Width-aware output equals the bare (verbatim) entry point for
    // within-budget bodies — the single-canonical-form property.
    assert_eq!(
        reflowed,
        mast_lang_format::format_spec(&sf),
        "format_spec_with_width must equal format_spec when every line fits"
    );
    // Idempotent at the same width (reflow_fixed_point / reflow_idempotent).
    let (sf2, errs) = mast_lang_parser::parse(&ascii(&reflowed));
    assert!(errs.is_empty(), "re-parse errors: {:?}", errs);
    let reflowed2 = mast_lang_format::format_spec_with_width(&sf2, 180);
    assert_eq!(
        reflowed, reflowed2,
        "reflow must be a fixed point at the same width"
    );
    // Word sequence preserved.
    let words_in: Vec<&str> = "para one alpha beta para two gamma delta"
        .split_whitespace()
        .collect();
    let words_out: Vec<&str> = reflowed
        .lines()
        .filter(|l| l.trim_start().starts_with("| "))
        .flat_map(|l| l.trim_start().trim_start_matches("| ").split_whitespace())
        .collect();
    assert_eq!(
        words_in, words_out,
        "reflow must preserve the word sequence"
    );
}

// ── format_rule ───────────────────────────────────────────────────────────────

/// Helper: build an Ast::Mspec from two rules for format_rule tests.
fn two_rule_ast() -> mast_lang_ast::Ast {
    use mast_lang_ast::{Lifecycle, RuleId, SpecId};
    let rules = vec![
        Rule {
            rule_id: RuleId::new(1),
            rule_status: Lifecycle::Pending,
            given: vec![text("precondition")],
            then: vec![text("postcondition")],
            ..Default::default()
        },
        Rule {
            rule_id: RuleId::new(2),
            rule_status: Lifecycle::Unset,
            given: vec![text("input")],
            then: vec![text("output")],
            ..Default::default()
        },
    ];
    mast_lang_ast::Ast::Mspec(SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("my-spec"),
        spec_title: "Test".to_string(),
        status: Lifecycle::Active,
        version: Some(1),
        rules,
        ..Default::default()
    })
}

#[test]
fn format_rule_first_rule() {
    let ast = two_rule_ast();
    let got = mast_lang_format::format_rule(&ast, mast_lang_ast::RuleId::new(1))
        .expect("R1 should be found");
    assert!(
        got.starts_with("Rule R1"),
        "should start with 'Rule R1', got: {got:?}"
    );
    assert!(
        got.contains("Given precondition"),
        "should contain Given clause"
    );
    assert!(
        got.contains("Then postcondition"),
        "should contain Then clause"
    );
    assert!(!got.contains("Rule R2"), "should not bleed into R2");
}

#[test]
fn format_rule_last_rule() {
    let ast = two_rule_ast();
    let got = mast_lang_format::format_rule(&ast, mast_lang_ast::RuleId::new(2))
        .expect("R2 should be found");
    assert!(
        got.starts_with("Rule R2"),
        "should start with 'Rule R2', got: {got:?}"
    );
    assert!(got.contains("Given input"), "should contain Given clause");
    assert!(!got.contains("Rule R1"), "should not include R1");
}

#[test]
fn format_rule_missing_returns_none() {
    let ast = two_rule_ast();
    let result = mast_lang_format::format_rule(&ast, mast_lang_ast::RuleId::new(99));
    assert!(result.is_none(), "non-existent rule should return None");
}

#[test]
fn format_rule_non_mspec_returns_none() {
    // An Ast::March variant has no rules — format_rule must return None.
    use mast_lang_ast::{Ast, MarchFile};
    let ast = Ast::March(MarchFile::default());
    let result = mast_lang_format::format_rule(&ast, mast_lang_ast::RuleId::new(1));
    assert!(result.is_none(), "non-mspec AST should return None");
}
