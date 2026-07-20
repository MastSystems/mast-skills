/// R9: debug — dump produces S-expression AST.
///
/// Tests mirror Go's lang/debug/debug_test.go TestTree* cases. The
/// corpus_dump_parity test (below) wires the previously-deferred gate:
/// parse each specs/ file via R12's parser, dump via mast_lang_debug::dump,
/// and byte-diff against `go run ./cmd/mast lint debug <file>`.
use mast_lang_ast::{
    BoundaryEntry, Constraint, DefineEntry, Dependency, Direction, ExportEntry, OpenMarker, Pos,
    RefEntry, Rule, RuleSegment, SpecFile,
};
use mast_lang_debug::dump_spec as dump;

fn minimal() -> SpecFile {
    SpecFile {
        lang: "mast/2".to_string(),
        spec_id: "min".into(),
        spec_title: "Minimal spec".to_string(),
        status: mast_lang_ast::Lifecycle::Active,
        version: Some(1),
        ..Default::default()
    }
}

fn text(s: &str) -> RuleSegment {
    RuleSegment::text(s, 0)
}

fn placeholder(name: &str) -> RuleSegment {
    RuleSegment::placeholder(name, 0)
}

// ── header ────────────────────────────────────────────────────────────────────

#[test]
fn minimal_header() {
    let got = dump(&minimal());
    let want = "\
(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol min))
    (header_field
      (identifier title)
      :
      (text_to_eol Minimal spec))
    (header_field
      (identifier status)
      :
      (text_to_eol active))
    (header_field
      (identifier version)
      :
      (text_to_eol 1))))
";
    assert_eq!(got, want);
}

// ── references and targets ────────────────────────────────────────────────────

#[test]
fn references_and_targets() {
    let mut sf = minimal();
    sf.spec_id = "ref".into();
    sf.spec_title = "Ref test".to_string();
    sf.references = vec![
        RefEntry {
            symbol: "grammar".to_string(),
            file_ref: "@file=grammar/spec.ebnf".to_string(),
            ..Default::default()
        },
        RefEntry {
            symbol: "token".to_string(),
            file_ref: "@file=token/token.go#Token".to_string(),
            ..Default::default()
        },
    ];
    sf.targets = vec![RefEntry {
        symbol: "parser".to_string(),
        file_ref: "@file=parser/parser.go#Parse".to_string(),
        ..Default::default()
    }];

    let got = dump(&sf);
    assert!(
        got.contains("(references_block\n    References\n"),
        "missing references_block"
    );
    assert!(got.contains("(ref_entry\n      $\n      (identifier grammar)\n      (file_ref @file=grammar/spec.ebnf))"), "missing grammar ref_entry");
    assert!(
        got.contains("(targets_block\n    Targets"),
        "missing targets_block"
    );
    assert!(
        got.contains("(identifier parser)"),
        "missing parser identifier"
    );
}

// ── define block ──────────────────────────────────────────────────────────────

#[test]
fn define_block() {
    let mut sf = minimal();
    sf.spec_id = "def".into();
    sf.spec_title = "Define test".to_string();
    sf.status = mast_lang_ast::Lifecycle::Pending;
    sf.defines = vec![
        DefineEntry {
            name: "token_stream".to_string(),
            value: "the sequence of tokens produced by the lexer".to_string(),
            ..Default::default()
        },
        DefineEntry {
            name: "ast".to_string(),
            value: "the abstract syntax tree".to_string(),
            ..Default::default()
        },
    ];

    let got = dump(&sf);
    assert!(
        got.contains("(define_block\n    Define\n"),
        "missing define_block header"
    );
    assert!(
        got.contains("(define_entry\n      (identifier token_stream)\n      :\n      (text_to_eol the sequence of tokens produced by the lexer))"),
        "missing token_stream define_entry"
    );
    assert!(
        got.contains("(define_entry\n      (identifier ast)\n      :\n      (text_to_eol the abstract syntax tree))"),
        "missing ast define_entry"
    );
}

// ── boundary block ────────────────────────────────────────────────────────────

#[test]
fn boundary_block() {
    let mut sf = minimal();
    sf.spec_id = "bnd".into();
    sf.spec_title = "Boundary test".to_string();
    sf.status = mast_lang_ast::Lifecycle::Pending;
    sf.boundary = vec![
        BoundaryEntry {
            direction: Direction::In,
            text: "parsing and validation of .mspec files".to_string(),
            ..Default::default()
        },
        BoundaryEntry {
            direction: Direction::Out,
            text: "agent dispatch and cross-spec linking".to_string(),
            ..Default::default()
        },
    ];

    let got = dump(&sf);
    assert!(
        got.contains("(boundary_block\n    Boundary\n"),
        "missing boundary_block"
    );
    assert!(
        got.contains("(boundary_entry\n      (identifier in)\n      :\n      (text_to_eol parsing and validation of .mspec files))"),
        "missing in boundary_entry"
    );
    assert!(
        got.contains("(boundary_entry\n      (identifier out)\n      :\n      (text_to_eol agent dispatch and cross-spec linking))"),
        "missing out boundary_entry"
    );
}

// ── depends block ─────────────────────────────────────────────────────────────

#[test]
fn depends_block() {
    let mut sf = minimal();
    sf.spec_id = "dep".into();
    sf.spec_title = "Depends test".to_string();
    sf.deps = vec![
        Dependency {
            spec_id: "lexer".into(),
            min_version: 1,
            ..Default::default()
        },
        Dependency {
            spec_id: "parser".into(),
            min_version: 3,
            ..Default::default()
        },
    ];

    let got = dump(&sf);
    assert!(
        got.contains("(depends_block\n    Depends\n    on\n"),
        "missing depends_block"
    );
    assert!(
        got.contains("(dependency\n      (identifier lexer)\n      (version_constraint\n        >=\n        (integer 1)))"),
        "missing lexer dependency"
    );
    assert!(got.contains("(integer 3)"), "missing parser version 3");
}

// ── rule — plain text ─────────────────────────────────────────────────────────

#[test]
fn rule_plain_text() {
    let mut sf = minimal();
    sf.spec_id = "rul".into();
    sf.spec_title = "Rule test".to_string();
    sf.status = mast_lang_ast::Lifecycle::Pending;
    sf.rules = vec![Rule {
        given: vec![text("a request arrives")],
        then: vec![text("return 200")],
        ..Default::default()
    }];

    let got = dump(&sf);
    assert!(
        got.contains("(rule\n    (given_clause\n      Given\n"),
        "missing rule/given_clause"
    );
    assert!(
        got.contains("(text a request arrives)"),
        "missing given text"
    );
    assert!(
        got.contains("(then_clause\n      Then\n"),
        "missing then_clause"
    );
    assert!(got.contains("(text return 200)"), "missing then text");
}

// ── rule — with placeholders ──────────────────────────────────────────────────

#[test]
fn rule_with_placeholders() {
    let mut sf = minimal();
    sf.spec_id = "ph".into();
    sf.spec_title = "Placeholder test".to_string();
    sf.status = mast_lang_ast::Lifecycle::Pending;
    sf.rules = vec![Rule {
        given: vec![
            text("a "),
            placeholder("token_stream"),
            text(" is provided"),
        ],
        then: vec![text("produce an "), placeholder("ast")],
        ..Default::default()
    }];

    let got = dump(&sf);
    assert!(
        got.contains("(name token_stream)"),
        "missing token_stream placeholder name"
    );
    assert!(got.contains("(name ast)"), "missing ast placeholder name");
    // Both placeholders wrapped in (placeholder) nodes
    assert_eq!(
        got.matches("(placeholder").count(),
        2,
        "expected exactly 2 placeholder nodes"
    );
}

// ── rule — status chip ────────────────────────────────────────────────────────

#[test]
fn rule_with_status_chip() {
    let mut sf = minimal();
    sf.spec_id = "sc".into();
    sf.spec_title = "Status chip test".to_string();
    sf.rules = vec![
        Rule {
            given: vec![text("input arrives")],
            then: vec![text("parse it")],
            rule_status: mast_lang_ast::Lifecycle::Active,
            anchors: vec!["parser".to_string(), "lexer".to_string()],
            ..Default::default()
        },
        Rule {
            given: vec![text("a new feature")],
            then: vec![text("is implemented")],
            rule_status: mast_lang_ast::Lifecycle::Pending,
            ..Default::default()
        },
    ];

    let got = dump(&sf);
    assert!(got.contains("(status_chip\n"), "missing status_chip");
    assert!(
        got.contains("(rule_status active)"),
        "missing active status"
    );
    assert!(got.contains("(identifier parser)"), "missing parser anchor");
    assert!(got.contains("(identifier lexer)"), "missing lexer anchor");
    assert!(
        got.contains("(rule_status pending)"),
        "missing pending status"
    );
}

// ── rule — constraints and open marker ────────────────────────────────────────

#[test]
fn rule_with_constraints_and_open_marker() {
    let mut sf = minimal();
    sf.spec_id = "con".into();
    sf.spec_title = "Constraint test".to_string();
    sf.status = mast_lang_ast::Lifecycle::Pending;
    sf.rules = vec![Rule {
        given: vec![text("input arrives")],
        then: vec![text("parse it")],
        constraints: vec![
            Constraint {
                key: "header".to_string(),
                value: vec![RuleSegment::text(
                    "parse lang, spec, status, version in strict order",
                    0,
                )],
                ..Default::default()
            },
            Constraint {
                key: "success.name".to_string(),
                value: vec![RuleSegment::text("all fields present", 0)],
                ..Default::default()
            },
        ],
        open_markers: vec![OpenMarker {
            value: "should unknown keys be errors or warnings?".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    }];

    let got = dump(&sf);
    // Plain key → (identifier)
    assert!(
        got.contains("(identifier header)"),
        "plain key should use (identifier)"
    );
    // Dotted key → (dotted_key)
    assert!(
        got.contains("(dotted_key success.name)"),
        "dotted key should use (dotted_key)"
    );
    assert!(
        got.contains("(text_to_eol all fields present)"),
        "missing constraint value"
    );
    assert!(got.contains("(open_marker\n"), "missing open_marker node");
    assert!(
        got.contains("(text_to_eol should unknown keys be errors or warnings?)"),
        "missing open marker value"
    );
}

// ── rule — pipe-block multi-line constraint ──────────────────────────────────

#[test]
fn pipe_block_constraint() {
    let mut sf = minimal();
    sf.spec_id = "pb".into();
    sf.spec_title = "Pipe-block test".to_string();
    sf.status = mast_lang_ast::Lifecycle::Pending;
    sf.rules = vec![Rule {
        given: vec![text("input arrives")],
        then: vec![text("validate it")],
        constraints: vec![Constraint {
            key: "example".to_string(),
            value: vec![RuleSegment::text("line one\nline two\nline three", 0)],
            multiline: true,
            ..Default::default()
        }],
        ..Default::default()
    }];

    let got = dump(&sf);
    assert!(got.contains("(pipe_block\n"), "missing pipe_block node");
    assert!(got.contains("| line one"), "missing first line framing");
    assert!(got.contains("| line two"), "missing second line framing");
    assert!(got.contains("| line three"), "missing third line framing");
}

// ── rule — with rule_id (mast/2 Rule R<n> header) ────────────────────────────

#[test]
fn rule_with_rule_id() {
    let mut sf = minimal();
    sf.lang = "mast/2".to_string();
    sf.spec_id = "rh".into();
    sf.spec_title = "Rule header test".to_string();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(5),
        given: vec![text("condition")],
        then: vec![text("action")],
        ..Default::default()
    }];

    let got = dump(&sf);
    assert!(
        got.contains("(rule_header\n"),
        "expected rule_header node for rule with id"
    );
    assert!(got.contains("(rule_id R5)"), "expected R5 rule_id leaf");
}

// ── rule — without rule_id has no rule_header node ────────────────────────────

#[test]
fn rule_without_rule_id_has_no_rule_header() {
    let mut sf = minimal();
    sf.rules = vec![Rule {
        rule_id: mast_lang_ast::RuleId::new(0), // no id
        given: vec![text("input")],
        then: vec![text("output")],
        ..Default::default()
    }];

    let got = dump(&sf);
    assert!(
        !got.contains("(rule_header"),
        "rule with id=0 must not emit rule_header"
    );
}

// ── exports block ─────────────────────────────────────────────────────────────

#[test]
fn exports_block() {
    let mut sf = minimal();
    sf.lang = "mast/2".to_string();
    sf.exports_pos = Some(Pos::default());
    sf.exports = vec![
        ExportEntry {
            name: "sym1".to_string(),
            ..Default::default()
        },
        ExportEntry {
            name: "sym2".to_string(),
            ..Default::default()
        },
    ];

    let got = dump(&sf);
    assert!(
        got.contains("(exports_block\n    Exports\n"),
        "missing exports_block"
    );
    assert!(got.contains("(identifier sym1)"), "missing sym1");
    assert!(got.contains("(identifier sym2)"), "missing sym2");
}

// ── mast/3 PR5a: Invariant I<n>[.name] + R<n>.name dump coverage ─────────────

#[test]
fn mast3_invariant_decl_and_rule_name_suffix_dump() {
    use mast_lang_ast::AsciiBuffer;
    let input = concat!(
        "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 3\n\n",
        "Invariant I1.single-source [active]\n",
        "  every record is derived from the output of lint.Load\n",
        "    MUST load_reuse: calls lint.Load exactly once\n\n",
        "Rule R1.load-once [active]\n",
        "  Given a caller invokes load\n",
        "  Then load calls lint.Load exactly once\n",
    );
    let buf = AsciiBuffer::parse(input.to_string()).expect("ASCII");
    let (sf, errs) = mast_lang_parser::parse(&buf);
    assert!(errs.is_empty(), "parse errors: {:?}", errs);
    let got = dump(&sf);

    assert!(
        got.contains("(invariant_decl"),
        "dump must open an invariant_decl node:\n{got}"
    );
    assert!(
        got.contains("(invariant_id I1.single-source)"),
        "dump must cover the dotted invariant_id token:\n{got}"
    );
    assert!(
        got.contains("(invariant_status active)"),
        "dump must cover the invariant status chip:\n{got}"
    );
    assert!(
        got.contains("(rule_id R1.load-once)"),
        "dump must cover the dotted rule_id token:\n{got}"
    );
    // The invariant's inline MUST constraint is covered via the shared
    // constraint printer.
    assert!(
        got.contains("(normative MUST)") && got.contains("(identifier load_reuse)"),
        "dump must cover the invariant's inline MUST constraint:\n{got}"
    );
}

// ── mast/3 PR6: Compliance block dump coverage ───────────────────────────────

#[test]
fn mast3_compliance_block_dump() {
    use mast_lang_ast::AsciiBuffer;
    let input = concat!(
        "lang: mast/2\nspec: s\ntitle: S\nstatus: pending\nversion: 1\n\n",
        "Compliance mast-governance\n",
        "  certified: yes\n",
        "Compliance data-integrity\n",
        "  enforces: strict\n",
        "  certified: R1, R2\n",
        "  pending: R3\n",
        "  waive: R4 \"delegated to manager layer\"\n\n",
        "Rule R1\n  Given x\n  Then y\n",
    );
    let buf = AsciiBuffer::parse(input.to_string()).expect("ASCII");
    let (sf, errs) = mast_lang_parser::parse(&buf);
    assert!(errs.is_empty(), "parse errors: {:?}", errs);
    let got = dump(&sf);

    assert!(
        got.contains("(compliance_block"),
        "dump must open a compliance_block node:\n{got}"
    );
    assert!(
        got.contains("(constitution mast-governance)")
            && got.contains("(constitution data-integrity)"),
        "dump must cover both constitution IDENTs:\n{got}"
    );
    // .mspec shorthand `certified: yes`.
    assert!(
        got.contains("(value yes)"),
        "dump must cover the certified: yes shorthand:\n{got}"
    );
    // .march enforcement attrs.
    assert!(
        got.contains("(identifier enforces)") && got.contains("(value strict)"),
        "dump must cover the enforces attr:\n{got}"
    );
    // waive carries its justification String token.
    assert!(
        got.contains("(identifier waive)")
            && got.contains("(rule_id R4)")
            && got.contains("(string delegated to manager layer)"),
        "dump must cover the waive entry incl. justification:\n{got}"
    );
}

// Note: corpus_dump_parity (Go-vs-Rust live oracle) was removed as part of
// the Go-to-Rust cutover. Equivalent coverage now comes from corpus_goldens
// below (frozen .sexp golden bytes) plus the corpus_sweep certificate at
// docs/superpowers/plans/2026-04-25-corpus-sweep-certificate.txt.

/// Phase 1 cutover: corpus golden test. For each .sexp file under
/// testdata/ and testdata/goldens/, parse the matching `.mspec` / `.march` /
/// `.mtypes` input (located in the testutil crate's testdata) and assert
/// dump output is byte-identical to the frozen .sexp golden.
///
/// Wave B4 (`lang-format` R13 `round_trip_with_l6_l5`): handles all three
/// file kinds — the input extension drives the `FileKind` dispatch through
/// the unified parser entry (`parse_str`). L7 `.mspec` goldens continue to
/// live under `testdata/goldens/`; new L6/L5 goldens (`*.march.sexp`,
/// `*.mtypes.sexp`) sit alongside them and pair with fixtures under
/// `lang/testutil/testdata/valid/`.
#[test]
fn corpus_goldens() {
    use mast_lang_ast::{AsciiBuffer, Ast, FileKind};
    use mast_lang_debug::dump as dump_ast;
    use mast_lang_parser::parse_str;
    use std::path::PathBuf;
    let crate_dir = mast_lang_testutil::crate_path("lang/debug");
    let testutil_data = mast_lang_testutil::crate_path("lang/testutil/testdata");

    /// Map a `.sexp` golden stem to its source-fixture path. The new L6/L5
    /// goldens carry the source-file extension in the stem
    /// (`minimal.march.sexp`, `full.mtypes.sexp`) so the dispatch is
    /// unambiguous from the file name. Legacy L7 goldens (e.g. `kafka.sexp`)
    /// live under `valid/goldens/<stem>.mspec`.
    fn input_pair(
        sexp_path: &std::path::Path,
        testutil_data: &std::path::Path,
    ) -> (PathBuf, FileKind) {
        let name = sexp_path.file_name().unwrap().to_str().unwrap();
        // Strip a single `.sexp` suffix and decide whether the remaining
        // tail is one of the new compound stems (`.march` / `.mtypes` /
        // `.mspec`) or a plain L7 stem.
        let stem = name.strip_suffix(".sexp").unwrap_or(name);
        if let Some(base) = stem.strip_suffix(".march") {
            return (
                testutil_data.join("valid").join(format!("{base}.march")),
                FileKind::March,
            );
        }
        if let Some(base) = stem.strip_suffix(".mtypes") {
            return (
                testutil_data.join("valid").join(format!("{base}.mtypes")),
                FileKind::MarchTypes,
            );
        }
        if let Some(base) = stem.strip_suffix(".mspec") {
            return (
                testutil_data.join("valid").join(format!("{base}.mspec")),
                FileKind::Mspec,
            );
        }
        // Legacy L7 golden: stem with no compound extension.
        (
            testutil_data
                .join("valid/goldens")
                .join(format!("{stem}.mspec")),
            FileKind::Mspec,
        )
    }

    let mut pairs: Vec<(PathBuf, PathBuf, FileKind)> = vec![
        // Top-level L7 sexps for minimal / full pre-existed Wave B4.
        (
            crate_dir.join("testdata/minimal.sexp"),
            testutil_data.join("valid/minimal.mspec"),
            FileKind::Mspec,
        ),
        (
            crate_dir.join("testdata/full.sexp"),
            testutil_data.join("valid/full.mspec"),
            FileKind::Mspec,
        ),
    ];
    for entry in std::fs::read_dir(crate_dir.join("testdata/goldens")).expect("read goldens dir") {
        let sexp_path = entry.expect("dir entry").path();
        let (input_path, kind) = input_pair(&sexp_path, &testutil_data);
        pairs.push((sexp_path, input_path, kind));
    }

    let mut failures = Vec::new();
    for (sexp_path, input_path, kind) in &pairs {
        let source = std::fs::read_to_string(input_path)
            .unwrap_or_else(|e| panic!("read {input_path:?}: {e}"));
        let want = std::fs::read_to_string(sexp_path)
            .unwrap_or_else(|e| panic!("read {sexp_path:?}: {e}"));

        let buf = match AsciiBuffer::parse(source) {
            Ok(b) => b,
            Err(e) => {
                failures.push(format!(
                    "{}: non-ASCII content: {}",
                    sexp_path.file_name().unwrap().to_string_lossy(),
                    e
                ));
                continue;
            }
        };
        let (ast, errs) = parse_str(&buf, *kind);
        if !errs.is_empty() {
            failures.push(format!(
                "{}: parse errors: {:?}",
                sexp_path.file_name().unwrap().to_string_lossy(),
                errs
            ));
            continue;
        }
        // Guard against any future regression that re-introduces the
        // narrowing `_spec` wrapper for non-Mspec inputs.
        debug_assert!(
            matches!(
                (kind, &ast),
                (FileKind::Mspec, Ast::Mspec(_))
                    | (FileKind::March, Ast::March(_))
                    | (FileKind::MarchTypes, Ast::MarchTypes(_))
            ),
            "FileKind / Ast variant mismatch for {input_path:?}"
        );
        let got = dump_ast(&ast);
        if got != want {
            failures.push(format!(
                "{}: dump differs from golden ({} bytes vs {} bytes)",
                sexp_path.file_name().unwrap().to_string_lossy(),
                got.len(),
                want.len(),
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "corpus golden mismatches ({} pairs tested):\n{}",
        pairs.len(),
        failures.join("\n")
    );
}
