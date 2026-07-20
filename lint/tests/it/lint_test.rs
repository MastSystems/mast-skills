/// R13: lint per-file finding parity over specs/
///
/// Tests verify that mast_lint::lint and lint_with_schema produce identical
/// per-file findings to Go's lint.Lint across every spec in specs/, and that
/// lint_with_schema enforces extension-field enum rules correctly.
//
// (cache-hit probe v4 — first run on image with BAZELISK_HOME prefetch fix)
use mast_lang_ast::AsciiBuffer;
use mast_lint::{
    check_lang_extension_match, lint, lint_with_schema, lint_with_schema_for_path, FindingCode,
    Severity,
};
use mast_lint_schema::{core_schema, Cardinality, FieldDef, FieldType, Schema};
use std::path::PathBuf;
use std::str::FromStr;

/// Test-only wrapper that wraps a `&str` in `AsciiBuffer` and calls the
/// refined parser entry. The lsp-adapter ASCII-only refinement tightened
/// `mast_lang_parser::parse` to take `&AsciiBuffer`; this helper keeps the
/// per-file lint tests' hand-built fixtures concise while making the
/// refinement explicit at the boundary.
fn parse_spec(input: &str) -> (mast_lang_ast::SpecFile, Vec<mast_lang_parser::ParseError>) {
    let buf = AsciiBuffer::parse(input.to_string()).expect("test fixture is ASCII");
    mast_lang_parser::parse(&buf)
}

fn project_root() -> PathBuf {
    mast_lang_testutil::workspace_root()
}

// Note: corpus_lint_parity (Go-vs-Rust live oracle over specs/) was removed
// as part of the Go-to-Rust cutover. Equivalent coverage now comes from
// rust/cmd/rust-spec/tests/oracle_diff_test.rs (frozen Go-oracle output
// fixtures, captured in Phase 0) plus the corpus_sweep certificate at
// docs/superpowers/plans/2026-04-25-corpus-sweep-certificate.txt.

// ── R13 MUST schema-checks: lint_with_schema extension-field enum ─────────────

fn extension_schema() -> Schema {
    Schema {
        core: core_schema().core,
        extension: vec![FieldDef {
            name: "archetype".to_string(),
            field_type: FieldType::Enum,
            required: false,
            cardinality: Cardinality::Single,
            enum_values: vec![
                "feature".to_string(),
                "component".to_string(),
                "invariant".to_string(),
                "process".to_string(),
                "grammar".to_string(),
            ],
            when: None,
        }],
        ..Default::default()
    }
}

#[test]
fn lint_with_schema_invalid_enum_produces_error() {
    let schema = extension_schema();
    let content =
        "lang: mast/2\nspec: test\ntitle: Test\nstatus: pending\nversion: 1\narchetype: bad-value\n";
    let (sf, _) = parse_spec(content);

    let results = lint_with_schema(&sf, &schema);
    // M10: code is FindingCode::Schema(SchemaCode::InvalidEnum) — match
    // structurally rather than against the wire string.
    let errs: Vec<_> = results
        .iter()
        .filter(|r| {
            matches!(
                &r.code,
                mast_lint::FindingCode::Schema(mast_lint::SchemaCode::InvalidEnum)
            )
        })
        .collect();

    assert_eq!(
        errs.len(),
        1,
        "expected exactly one schema/invalid-enum finding; got: {results:?}"
    );
    assert!(
        errs[0].message.contains("archetype"),
        "message must name the field"
    );
    assert!(
        errs[0].message.contains("bad-value"),
        "message must include the bad value"
    );
}

#[test]
fn lint_with_schema_valid_enum_no_error() {
    let schema = extension_schema();
    let content =
        "lang: mast/2\nspec: test\ntitle: Test\nstatus: pending\nversion: 1\narchetype: feature\n";
    let (sf, _) = parse_spec(content);

    let results = lint_with_schema(&sf, &schema);
    // M10: code is now FindingCode; schema findings are Schema(SchemaCode).
    let schema_errs: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, mast_lint::FindingCode::Schema(_)))
        .collect();

    assert!(
        schema_errs.is_empty(),
        "valid enum value must produce no schema errors; got: {schema_errs:?}"
    );
}

#[test]
fn lint_with_schema_unknown_extension_key_warns() {
    let schema = extension_schema();
    let content =
        "lang: mast/2\nspec: test\ntitle: Test\nstatus: pending\nversion: 1\nunknown-key: val\n";
    let (sf, _) = parse_spec(content);

    let results = lint_with_schema(&sf, &schema);
    let warns: Vec<_> = results
        .iter()
        .filter(|r| r.message.contains("unknown extension field"))
        .collect();

    assert_eq!(
        warns.len(),
        1,
        "unknown extension key with non-empty schema must warn; got: {results:?}"
    );
}

// ── mast/3: `attached_to:` is fully retired — no special handling ─────────────
// The header carries no special meaning anymore. A residual `attached_to:` is
// treated like any other unrecognized header: the dedicated deprecation code is
// gone, and against a project extension schema it falls through to the generic
// `unknown-extension-field` warning.
#[test]
fn lint_residual_attached_to_is_plain_unknown_field() {
    let schema = extension_schema();
    let content =
        "lang: mast/2\nspec: test\ntitle: Test\nstatus: pending\nversion: 1\nattached_to: lang.Ast\n";
    let (sf, _) = parse_spec(content);

    let results = lint_with_schema(&sf, &schema);

    // The dedicated deprecation code no longer exists.
    assert!(
        !results
            .iter()
            .any(|r| r.code.to_string() == "imports/attached-to-deprecated"),
        "attached_to: must NOT emit a dedicated deprecation code; got: {results:?}"
    );
    // It is just an unknown extension field now.
    let warns: Vec<_> = results
        .iter()
        .filter(|r| r.message.contains("unknown extension field"))
        .collect();
    assert_eq!(
        warns.len(),
        1,
        "residual attached_to: must be a generic unknown-extension-field warning; got: {results:?}"
    );
    assert_eq!(warns[0].severity, Severity::Warning);
}

// ── M1 / §8.1: invalid boundary direction must produce a finding ──────────────
//
// Mirrors Go's `lint/lint_test.go:582 TestLintInvalidBoundaryDirection`. The
// parser preserves the bad literal in `Direction::Unknown(...)`; the lint
// validator at `rust/lint/src/lib.rs::check_boundary_directions` then emits a
// finding whose message matches Go's `validDirections[b.Direction]` shape.
//
// Before the §8.1 reshape, `Direction { In, Out }` was a closed enum; the
// parser silently coerced unknown directions to `Direction::In`, and the
// validator's `matches!(b.direction, Direction::In | Direction::Out)` was
// always-true (structurally impossible to fail). This test would not have
// caught the regression — it would have passed against a known-buggy build,
// because the validator never emitted the finding to begin with. With the new
// shape, `Direction::Unknown("inbound")` reaches the validator and the
// finding is emitted exactly as Go does it.
#[test]
fn lint_invalid_boundary_direction() {
    use mast_lang_ast::{BoundaryEntry, Direction, HeaderField, Pos, SpecFile};

    let sf = SpecFile {
        header_fields: vec![
            HeaderField {
                key: "lang".to_string(),
                value: "mast/2".to_string(),
                pos: Pos { line: 1, col: 1 },
                ..Default::default()
            },
            HeaderField {
                key: "spec".to_string(),
                value: "dir".to_string(),
                pos: Pos { line: 2, col: 1 },
                ..Default::default()
            },
            HeaderField {
                key: "title".to_string(),
                value: "t".to_string(),
                pos: Pos { line: 3, col: 1 },
                ..Default::default()
            },
            HeaderField {
                key: "status".to_string(),
                value: "draft".to_string(),
                pos: Pos { line: 4, col: 1 },
                ..Default::default()
            },
            HeaderField {
                key: "version".to_string(),
                value: "1".to_string(),
                pos: Pos { line: 5, col: 1 },
                ..Default::default()
            },
        ],
        lang: "mast/2".to_string(),
        spec_id: mast_lang_ast::SpecId::from("dir"),
        spec_title: "t".to_string(),
        status: mast_lang_ast::Lifecycle::Draft,
        version: Some(1),
        boundary_pos: Pos { line: 6, col: 1 },
        boundary: vec![
            BoundaryEntry {
                direction: Direction::In,
                text: "valid".to_string(),
                pos: Pos { line: 7, col: 3 },
                multiline: false,
                ..Default::default()
            },
            BoundaryEntry {
                direction: Direction::Unknown("inbound".to_string()),
                text: "invalid".to_string(),
                pos: Pos { line: 8, col: 3 },
                multiline: false,
                ..Default::default()
            },
        ],
        ..SpecFile::default()
    };

    let results = lint(&sf);
    let errs: Vec<_> = results
        .iter()
        .filter(|r| r.severity == Severity::Error)
        .collect();

    let want = r#"invalid boundary direction "inbound"; valid: in, out"#;
    let found = errs.iter().any(|e| e.message == want && e.pos.line == 8);
    assert!(
        found,
        "expected finding {:?} on line 8; got: {:?}",
        want,
        errs.iter()
            .map(|r| (&r.message, r.pos.line))
            .collect::<Vec<_>>()
    );
}

#[test]
fn lint_invalid_boundary_direction_via_parser_roundtrip() {
    // Verify that the parser preserves the bad literal in
    // `Direction::Unknown(...)` and that the lint validator picks it up. This
    // is the end-to-end §8.1 contract: parser produces a partial AST on
    // invalid input, lint flags the bad literal.
    let content = "lang: mast/2\nspec: dir\ntitle: t\nstatus: draft\nversion: 1\n\nBoundary\n  inbound: still invalid\n";
    let (sf, _parse_errors) = parse_spec(content);

    // The parser must have preserved the literal — not silently coerced.
    assert_eq!(sf.boundary.len(), 1);
    let dir = &sf.boundary[0].direction;
    assert!(
        matches!(dir, mast_lang_ast::Direction::Unknown(s) if s == "inbound"),
        "parser must preserve bad literal in Direction::Unknown; got: {:?}",
        dir
    );

    // The lint validator must flag it.
    let results = lint(&sf);
    let want = r#"invalid boundary direction "inbound"; valid: in, out"#;
    assert!(
        results.iter().any(|r| r.message == want),
        "expected lint finding {:?}; got: {:?}",
        want,
        results.iter().map(|r| &r.message).collect::<Vec<_>>()
    );
}

// ── Lifecycle (M6 / §8.1) ─────────────────────────────────────────────────────
//
// Mirrors Go's `lint/lint_test.go:467 TestLintInvalidStatus` and
// `lint_test.go:2319 TestLintHeaderFieldsInvalidStatusEnum`. The §8.1 contract
// requires the parser to preserve the bad literal as `Lifecycle::Unknown(...)`
// and the lint validator to flag it via the schema enum check on the
// `header_fields` slice (`check_header_fields`).
//
// This test would not have caught the regression if the parser silently
// coerced the bad literal — it would have passed against a buggy build,
// because the lint validator would never see the bad literal. With the
// `Lifecycle::Unknown(literal)` shape, the literal flows through the partial
// AST → `header_fields` → schema validation pipeline.

#[test]
fn lint_invalid_spec_status_via_parser_roundtrip() {
    // End-to-end §8.1 contract: parser produces a partial AST on invalid
    // status input, lint flags the bad literal via the schema enum check.
    let content = "lang: mast/2\nspec: bad\ntitle: t\nstatus: shipped\nversion: 1\n";
    let (sf, parse_errors) = parse_spec(content);
    assert!(
        parse_errors.is_empty(),
        "parser must accept invalid status (deferred to linter): {:?}",
        parse_errors
    );

    // Parser must have preserved the literal — not silently coerced.
    assert_eq!(
        sf.status,
        mast_lang_ast::Lifecycle::Unknown("shipped".to_string()),
        "parser must preserve bad status in Lifecycle::Unknown",
    );

    // The lint validator must flag it via the schema enum check.
    let results = lint(&sf);
    let want = r#"field "status" has invalid value "shipped"; want one of: draft, pending, queued, active, amended, retired"#;
    let found = results.iter().any(|r| r.message == want);
    assert!(
        found,
        "expected lint finding {:?}; got: {:?}",
        want,
        results.iter().map(|r| &r.message).collect::<Vec<_>>()
    );
}

#[test]
fn lint_invalid_rule_status_via_parser_roundtrip() {
    // The other §8.1 surface: rule status chip with an invalid literal.
    // Mirrors Go's `validRuleStatuses` check at `lint/lint.go:444`.
    let content = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n",
        "Rule R1 [shipped]\n",
        "  Given input arrives\n",
        "  Then output is produced\n"
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);
    assert_eq!(sf.rules.len(), 1);
    assert_eq!(
        sf.rules[0].rule_status,
        mast_lang_ast::Lifecycle::Unknown("shipped".to_string()),
        "parser must preserve bad rule status in Lifecycle::Unknown",
    );

    let results = lint(&sf);
    let want = r#"invalid rule status "shipped"; valid: pending, active, amended, retired"#;
    let errs: Vec<_> = results
        .iter()
        .filter(|r| r.severity == Severity::Error)
        .collect();
    let found = errs.iter().find(|r| r.message == want);
    assert!(
        found.is_some(),
        "expected lint finding {:?}; got: {:?}",
        want,
        errs.iter().map(|r| &r.message).collect::<Vec<_>>()
    );
    // Registry-staleness guard: the hint must name the real chip set
    // (`pending`, not the retired `new`), matching the message's valid list.
    let hint = found.unwrap().hint.as_deref().unwrap_or("");
    assert!(
        hint.contains("pending, active, amended, retired") && !hint.contains("new,"),
        "invalid-rule-status hint must name the actual chip set; hint: {hint:?}"
    );
}

#[test]
fn lint_invalid_rule_status_with_draft_literal() {
    // `[draft]` is a valid SPEC status but NOT a valid RULE status — Go's
    // `validRuleStatuses` excludes it. With the typed `Lifecycle` migration,
    // `Lifecycle::Draft` falls through the rule-status `match` to the
    // `other =>` arm, so the validator emits the same finding it would for
    // `Unknown(...)`. This guards against a regression where the typed
    // pattern accidentally accepted `Lifecycle::Draft` as valid for rules.
    let content = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n",
        "Rule R1 [draft]\n",
        "  Given input arrives\n",
        "  Then output is produced\n"
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);
    assert_eq!(sf.rules[0].rule_status, mast_lang_ast::Lifecycle::Draft);

    let results = lint(&sf);
    let want = r#"invalid rule status "draft"; valid: pending, active, amended, retired"#;
    let errs: Vec<_> = results
        .iter()
        .filter(|r| r.severity == Severity::Error)
        .collect();
    assert!(
        errs.iter().any(|r| r.message == want),
        "expected lint finding {:?}; got: {:?}",
        want,
        errs.iter().map(|r| &r.message).collect::<Vec<_>>()
    );
}

// ── M11 Validator trait registry (synthesis-notes §6.1 Move 6) ───────────────

#[test]
fn validator_registry_has_twenty_entries() {
    // R5 (cites): a 19th validator `CheckCiteFindings` ("cite-findings") was
    // appended for per-file cite clause checks (empty, self, duplicate, unnamed).
    // R6 (cites): a 20th validator `CheckSpecFileNotAllowed` was appended.
    // A 21st validator `CheckWhenSuggestion` (stylistic) was appended for the
    // conditional-Given / explicit-When suggestion.
    // A 22nd validator `CheckSuccessOracleShape` (stylistic) was appended for
    // the `success.<name>` falsifiable-anchor check.
    // A 23rd validator `CheckNormativeStyleMismatch` (stylistic) was appended
    // for the MUST + recommendation-language downgrade nudge.
    // A 24th validator `CheckGraduationReady` checks that new-status specs
    // with all rules implemented are flagged for graduation.
    // A 25th validator `CheckStaleDesignHeader` warns when active specs
    // still carry design: or plan: headers (design-lifecycle R9).
    // A 26th validator `CheckDesignPlanSuffix` validates design:/plan:
    // header suffix conventions (design-lifecycle R7, R8).
    // A 27th validator `CheckInvariantIds` validates mast/3 rules-section
    // `Invariant I<n>` uniqueness, sequential numbering, and chip validity.
    // A 28th validator `CheckComplianceBlock` (PR6b) validates mast/3
    // `Compliance <C>` blocks: constitution non-empty, MarchEnforcement tier
    // non-empty, and MspecCertification rule IDs exist locally.
    // A 29th validator `CheckProseWidth` (prose-width) errors when in-scope
    // prose exceeds the configured line-width budget and is wrappable.
    assert_eq!(mast_lint::CORE_VALIDATORS.len(), 29);
}

#[test]
fn validator_names_are_unique() {
    use std::collections::HashSet;
    let mut seen: HashSet<&str> = HashSet::new();
    for v in mast_lint::CORE_VALIDATORS {
        let name = v.name();
        assert!(
            seen.insert(name),
            "duplicate validator name {:?} in CORE_VALIDATORS",
            name
        );
        assert!(!name.is_empty(), "validator name must be non-empty");
    }
    assert_eq!(seen.len(), 29);
}

#[test]
fn validator_dispatch_matches_legacy_order() {
    // Pin the post-trait dispatch byte-equal to the legacy 18-call sequence
    // by running it against a spec rich enough to exercise multiple
    // validators. We synthesize a SpecFile in memory rather than touching
    // the filesystem so the test stays in the per-file lint lane and does
    // not couple to specs/.
    let content = concat!(
        "lang: mast/2\nspec: m11-fixture\ntitle: Fixture\nstatus: active\nversion: 1\n\n",
        "References\n",
        "  $a docs/foo.md\n",
        "  $a docs/foo.md\n", // duplicate-symbol from check_symbol_table
        "\n",
        "Defines\n",
        "  thing -- A whatsit\n",
        "  thing -- Another whatsit\n", // duplicate-define from check_duplicate_defines
        "\n",
        "Boundary\n",
        "  bogus inbound\n", // invalid-boundary-direction from check_boundary_directions
        "\n",
        "Rule R1\n",
        "  Given input arrives\n", // missing-rule-status-chip from check_rule_status
        "  Then output is produced\n",
    );
    let (sf, _) = parse_spec(content);

    // Direct registry dispatch (the new path).
    let from_registry = lint(&sf);

    // Reconstruct the legacy 18-call sequence inline for comparison. This
    // explicitly mirrors the pre-M11 body of `lint_with_schema`.
    let s = core_schema();
    let from_registry_explicit: Vec<_> = mast_lint::CORE_VALIDATORS
        .iter()
        .flat_map(|v| v.run(&sf, &s))
        .collect();

    // The two must be byte-identical: same ordering, same finding set.
    assert_eq!(from_registry.len(), from_registry_explicit.len());
    for (a, b) in from_registry.iter().zip(from_registry_explicit.iter()) {
        assert_eq!(a.severity, b.severity);
        assert_eq!(a.code.as_str(), b.code.as_str());
        assert_eq!(a.message, b.message);
        assert_eq!(a.pos.line, b.pos.line);
    }

    // Sanity: the fixture should produce *some* findings (otherwise the
    // ordering test asserts nothing meaningful).
    assert!(
        !from_registry.is_empty(),
        "fixture should trigger at least one validator finding"
    );
}

// ── M12 LinkVerifier trait registry (synthesis-notes §6.1 Move 8) ────────────

#[test]
fn link_verifier_registry_has_eleven_entries() {
    // The registry enumerates 13 verify-phase verifiers: the original 8 plus
    // `VerifyCites` (R7 cite-verify sub-checks), `VerifyEdgeProofs`
    // (lang-march R23 edge_proof), `VerifyGovernance`
    // (gov-linker-verify R16), `VerifyHeaderPaths`
    // (design-lifecycle R7/R8 header path existence), and
    // `VerifyComponentBindings` (mast/3 Phase 4b ref/binding-outside-uses).
    assert_eq!(mast_lint::LINK_VERIFIERS.len(), 13);
}

#[test]
fn link_verifier_names_are_unique() {
    use std::collections::HashSet;
    let mut seen: HashSet<&str> = HashSet::new();
    for v in mast_lint::LINK_VERIFIERS {
        let name = v.name();
        assert!(
            seen.insert(name),
            "duplicate verifier name {:?} in LINK_VERIFIERS",
            name
        );
        assert!(!name.is_empty(), "verifier name must be non-empty");
    }
    assert_eq!(seen.len(), 13);
}

#[test]
fn verify_graph_determinism_100x() {
    // Per the M12 acceptance gate: run `verify_graph` 100 times against the
    // same fixture and assert all 100 outputs are byte-identical. This
    // catches HashMap-iteration leaks where a verifier's output order
    // depends on (random) `HashMap` traversal ordering rather than an
    // explicit sort. Any nondeterminism in the verify phase shows up here
    // as a divergent run.
    //
    // The fixture exercises target-conflict + ref/target-overlap (the two
    // verifiers that consume HashMap-keyed indices), plus missing-dep and
    // shadowing for breadth.
    let root = project_root();
    let target = root.join("target").join("mast-determinism-fixture");
    let mast_dir = target.join(".mast");
    std::fs::create_dir_all(&mast_dir).expect("mkdir fixture .mast");
    // Clean any prior fixture dir contents (top-level only, leave .mast alone).
    if let Ok(entries) = std::fs::read_dir(&target) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    // Stage a mast.toml so `mast_lint::link` finds the project root.
    std::fs::write(target.join("mast.toml"), "specs_dir = \"specs\"\n").expect("write mast.toml");
    let specs_dir = target.join("specs");
    std::fs::create_dir_all(&specs_dir).expect("mkdir specs");
    if let Ok(entries) = std::fs::read_dir(&specs_dir) {
        for e in entries.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }

    // Two specs targeting the same file (triggers target-conflict on the
    // shared file), and a third referencing it (triggers ref/target-overlap).
    let dummy_path = target.join("dummy.txt");
    std::fs::write(&dummy_path, "method-marker\n").expect("write dummy");

    let spec_a = "lang: mast/2\nspec: deta\ntitle: A\nstatus: active\nversion: 1\n\n\
                  Targets\n  $ref @file=dummy.txt\n";
    let spec_b = "lang: mast/2\nspec: detb\ntitle: B\nstatus: active\nversion: 1\n\n\
                  Targets\n  $ref @file=dummy.txt\n";
    let spec_c = "lang: mast/2\nspec: detc\ntitle: C\nstatus: active\nversion: 1\n\n\
                  References\n  $ref @file=dummy.txt\n";

    std::fs::write(specs_dir.join("deta.mspec"), spec_a).expect("write deta");
    std::fs::write(specs_dir.join("detb.mspec"), spec_b).expect("write detb");
    std::fs::write(specs_dir.join("detc.mspec"), spec_c).expect("write detc");

    // Build the SpecGraph through the public `link` entry point, then run
    // `verify_graph` directly 100 times to assert determinism.
    let g = mast_lint::link(target.to_str().unwrap());
    let schema = core_schema();
    let root_path = target.as_path();

    let first = mast_lint::verify_graph(&g, &schema, root_path);
    for i in 1..100 {
        let nth = mast_lint::verify_graph(&g, &schema, root_path);
        assert_eq!(
            nth.len(),
            first.len(),
            "verify_graph iteration {i} produced different finding count: {} vs {}",
            first.len(),
            nth.len()
        );
        for (a, b) in first.iter().zip(nth.iter()) {
            assert_eq!(a.severity, b.severity, "iter {i}: severity mismatch");
            assert_eq!(a.code, b.code, "iter {i}: code mismatch");
            assert_eq!(a.spec_id, b.spec_id, "iter {i}: spec_id mismatch");
            assert_eq!(a.line, b.line, "iter {i}: line mismatch");
            assert_eq!(a.message, b.message, "iter {i}: message mismatch");
        }
    }
    // Sanity: the fixture should produce findings, otherwise the
    // determinism test asserts nothing meaningful.
    assert!(
        !first.is_empty(),
        "fixture should trigger at least one verifier finding"
    );
}

// ── L2: per-file unresolved-placeholder must SKIP dotted (cross-spec) refs ───
//
// The per-file `check_placeholders` validator runs in isolation and cannot
// resolve cross-spec references (those live in other files). A dotted name
// like `{base.term}` is the linker's responsibility — `verify_unresolved_refs`
// decides if it resolves through the imported `Depends on` graph. Per-file
// lint must not report false positives on dotted placeholders.
#[test]
fn l2_check_placeholders_skips_dotted_cross_spec_refs() {
    use mast_lint::FindingCode;

    let content = "lang: mast/2\nspec: x\ntitle: t\nstatus: active\nversion: 1\n\nDepends on\n  base >= 1\n\nDefine\n  foo: bar\n\nRule R1\n  Given a {base.term} and {foo}\n  Then output\n";
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);

    // No per-file UnresolvedPlaceholder for `{base.term}`.
    let dotted_err = results.iter().any(|r| {
        matches!(r.code, FindingCode::UnresolvedPlaceholder) && r.message.contains("base.term")
    });
    assert!(
        !dotted_err,
        "per-file lint must not report UnresolvedPlaceholder for dotted (cross-spec) refs; got: {:?}",
        results.iter().filter(|r| matches!(r.code, FindingCode::UnresolvedPlaceholder)).collect::<Vec<_>>()
    );
}

// ── L3: per-file UnresolvedPlaceholder must report the rule line, not 0 ─────
//
// Pre-fix the validator hard-coded `line: 0` on the emitted finding. The
// fix is to use the `Pos` of the parent rule clause that contains the
// placeholder (`given_pos` / `when_pos` / `then_pos`).
#[test]
fn l3_unresolved_placeholder_reports_rule_line_not_zero() {
    use mast_lint::FindingCode;

    let content = "lang: mast/2\nspec: x\ntitle: t\nstatus: active\nversion: 1\n\nRule R1\n  Given a {undefined_local} term\n  Then output\n";
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);

    let ph_err = results
        .iter()
        .find(|r| {
            matches!(r.code, FindingCode::UnresolvedPlaceholder)
                && r.message.contains("undefined_local")
        })
        .expect("expected UnresolvedPlaceholder finding");

    // Given clause is on line 8; the finding must point at it (or the rule
    // header line 7), not the hardcoded `0`.
    assert_ne!(
        ph_err.pos.line, 0,
        "UnresolvedPlaceholder must report a real rule line, got 0 for: {:?}",
        ph_err
    );
}

// ── M5: empty-block lint always emits a diagnostic for declared-but-empty ───
//
// Pre-fix `check_non_empty_blocks` gated on `pos.line > 0`, dropping the
// finding for blocks that the parser tracked via a `_set` flag but where the
// `_pos` was zero (e.g., programmatically constructed `SpecFile` values with
// `exports_set: true` and `exports_pos.line: 0`). The fix requires the
// validator to dispatch on a typed enum that combines `_pos` and `_set` so
// every declared-but-empty block surfaces a finding.
#[test]
fn m5_empty_exports_block_set_flag_without_pos_line_still_warns() {
    use mast_lang_ast::{Pos, SpecFile, SpecId};
    use mast_lint::FindingCode;

    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("x"),
        spec_title: "t".to_string(),
        status: mast_lang_ast::Lifecycle::Draft,
        version: Some(1),
        // exports_pos = Some(_) with line == 0 — pre-fix this was silently
        // ignored because the validator gated on `pos.line > 0` alone.
        exports_pos: Some(Pos { line: 0, col: 0 }),
        exports: vec![],
        ..SpecFile::default()
    };
    let results = lint(&sf);

    let empty_block = results
        .iter()
        .any(|r| matches!(r.code, FindingCode::EmptyBlock) && r.message.contains("Exports"));
    assert!(
        empty_block,
        "declared-but-empty Exports must produce EmptyBlock even when pos.line==0; got: {:?}",
        results
    );
}

// ── R5: cite per-file findings ────────────────────────────────────────────────

#[test]
fn lint_empty_cite_clause() {
    // R5 MUST empty_clause: Cites present (cites_pos set) but zero entries.
    // The parser records a parse error for the missing entry but still sets
    // cites_pos; lint must emit EmptyCite from the partial AST.
    use mast_lang_ast::{Lifecycle, Pos, Rule, RuleId, SpecFile, SpecId};
    use mast_lint::FindingCode;

    let rule = Rule {
        rule_id: RuleId::new(1),
        rule_id_pos: Pos { line: 7, col: 1 },
        rule_status: Lifecycle::Pending,
        rule_stat_pos: Pos { line: 7, col: 9 },
        cites_pos: Some(Pos { line: 8, col: 3 }),
        cites: vec![],
        ..Rule::default()
    };

    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("test"),
        spec_title: "Test".to_string(),
        status: Lifecycle::Pending,
        version: Some(1),
        rules: vec![rule],
        ..SpecFile::default()
    };

    let results = lint(&sf);
    assert!(
        results
            .iter()
            .any(|r| matches!(r.code, FindingCode::EmptyCite)),
        "expected EmptyCite finding; got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn lint_self_cite() {
    // R5 MUST self_reference: cite entry whose spec_id matches the containing
    // spec and rule_id matches the containing rule.
    use mast_lang_ast::{CiteEntry, Lifecycle, Pos, Rule, RuleId, SpecFile, SpecId};
    use mast_lint::FindingCode;

    let entry = CiteEntry {
        spec_id: "foo".to_string(),
        rule_id: 1,
        target: mast_lang_ast::CiteTarget::Rule,
        pos: Pos { line: 9, col: 5 },
    };
    let rule = Rule {
        rule_id: RuleId::new(1),
        rule_id_pos: Pos { line: 7, col: 1 },
        rule_status: Lifecycle::Pending,
        rule_stat_pos: Pos { line: 7, col: 9 },
        cites_pos: Some(Pos { line: 8, col: 3 }),
        cites: vec![entry],
        ..Rule::default()
    };

    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("foo"),
        spec_title: "Foo".to_string(),
        status: Lifecycle::Pending,
        version: Some(1),
        rules: vec![rule],
        ..SpecFile::default()
    };

    let results = lint(&sf);
    let self_cite = results
        .iter()
        .find(|r| matches!(r.code, FindingCode::SelfCite));
    assert!(
        self_cite.is_some(),
        "expected SelfCite finding; got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        self_cite.unwrap().pos.line,
        9,
        "line must point at entry pos"
    );
}

#[test]
fn lint_duplicate_cite() {
    // R5 MUST duplicate: same (spec_id, rule_id) pair appears twice in one
    // Cites clause — second occurrence gets DuplicateCite.
    use mast_lang_ast::{CiteEntry, Lifecycle, Pos, Rule, RuleId, SpecFile, SpecId};
    use mast_lint::FindingCode;

    let e1 = CiteEntry {
        spec_id: "bar".to_string(),
        rule_id: 2,
        target: mast_lang_ast::CiteTarget::Rule,
        pos: Pos { line: 9, col: 5 },
    };
    let e2 = CiteEntry {
        spec_id: "bar".to_string(),
        rule_id: 2,
        target: mast_lang_ast::CiteTarget::Rule,
        pos: Pos { line: 9, col: 13 },
    };
    let rule = Rule {
        rule_id: RuleId::new(1),
        rule_id_pos: Pos { line: 7, col: 1 },
        rule_status: Lifecycle::Pending,
        rule_stat_pos: Pos { line: 7, col: 9 },
        cites_pos: Some(Pos { line: 8, col: 3 }),
        cites: vec![e1, e2],
        ..Rule::default()
    };

    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("test"),
        spec_title: "Test".to_string(),
        status: Lifecycle::Pending,
        version: Some(1),
        rules: vec![rule],
        ..SpecFile::default()
    };

    let results = lint(&sf);
    let dupes: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, FindingCode::DuplicateCite))
        .collect();
    assert_eq!(
        dupes.len(),
        1,
        "expected exactly 1 DuplicateCite; got: {:?}",
        dupes
    );
    assert_eq!(
        dupes[0].pos.line, 9,
        "DuplicateCite line must point at second entry"
    );
}

#[test]
fn lint_unnamed_cite() {
    // R5 MUST unnamed_rule_check: Cites clause on Rule R0 (rule_id == 0)
    // produces UnnamedCite regardless of entry content.
    use mast_lang_ast::{CiteEntry, Lifecycle, Pos, Rule, RuleId, SpecFile, SpecId};
    use mast_lint::FindingCode;

    let entry = CiteEntry {
        spec_id: "other".to_string(),
        rule_id: 1,
        target: mast_lang_ast::CiteTarget::Rule,
        pos: Pos { line: 9, col: 5 },
    };
    let rule = Rule {
        rule_id: RuleId::new(0), // unnamed (R0)
        rule_id_pos: Pos { line: 7, col: 1 },
        rule_status: Lifecycle::Pending,
        rule_stat_pos: Pos { line: 7, col: 9 },
        cites_pos: Some(Pos { line: 8, col: 3 }),
        cites: vec![entry],
        ..Rule::default()
    };

    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("test"),
        spec_title: "Test".to_string(),
        status: Lifecycle::Pending,
        version: Some(1),
        rules: vec![rule],
        ..SpecFile::default()
    };

    let results = lint(&sf);
    assert!(
        results
            .iter()
            .any(|r| matches!(r.code, FindingCode::UnnamedCite)),
        "expected UnnamedCite finding; got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn lint_spec_file_not_allowed_references() {
    // R6 MUST extension_match: a References entry whose @file= path ends with
    // .mspec produces SpecFileNotAllowed at the entry's source line.
    use mast_lang_ast::{Lifecycle, Pos, RefEntry, SpecFile, SpecId};
    use mast_lint::FindingCode;

    let entry = RefEntry {
        symbol: "$sig_spec".to_string(),
        file_ref: "@file=specs/spec-file-signature.mspec".to_string(),
        method: String::new(),
        pos: Pos { line: 7, col: 3 },
        ..Default::default()
    };
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("test"),
        spec_title: "Test".to_string(),
        status: Lifecycle::Active,
        version: Some(1),
        references: vec![entry],
        references_pos: Pos { line: 6, col: 1 },
        ..SpecFile::default()
    };

    let results = lint(&sf);
    let finding = results
        .iter()
        .find(|r| matches!(r.code, FindingCode::SpecFileNotAllowed));
    assert!(
        finding.is_some(),
        "expected SpecFileNotAllowed finding; got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
    assert_eq!(finding.unwrap().pos.line, 7, "line must point at entry pos");
    assert_eq!(finding.unwrap().severity, mast_lint::Severity::Error);
}

#[test]
fn lint_spec_file_not_allowed_targets_exempt() {
    // R6 only fires on References entries; Targets entries with .mspec paths
    // must not produce SpecFileNotAllowed.
    use mast_lang_ast::{Lifecycle, Pos, RefEntry, SpecFile, SpecId};
    use mast_lint::FindingCode;

    let entry = RefEntry {
        symbol: "$testdata".to_string(),
        file_ref: "@file=lang/testutil/testdata/valid/minimal.mspec".to_string(),
        method: String::new(),
        pos: Pos { line: 8, col: 3 },
        ..Default::default()
    };
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("test"),
        spec_title: "Test".to_string(),
        status: Lifecycle::Active,
        version: Some(1),
        targets: vec![entry],
        targets_pos: Pos { line: 7, col: 1 },
        ..SpecFile::default()
    };

    let results = lint(&sf);
    assert!(
        !results
            .iter()
            .any(|r| matches!(r.code, FindingCode::SpecFileNotAllowed)),
        "Targets entry must not produce SpecFileNotAllowed; got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
}

// ── R3 (lint-per-file): `queued` aliases `new` ────────────────────────────────

#[test]
fn lint_queued_spec_exempt_from_completeness() {
    // R3: `queued` MUST be treated identically to `new` by the completeness
    // check — a queued spec with zero rules must NOT trigger MissingRule.
    let content = "lang: mast/2\nspec: q\ntitle: Q\nstatus: queued\nversion: 1\n";
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);
    assert_eq!(sf.status, mast_lang_ast::Lifecycle::Queued);

    let results = lint(&sf);
    let missing_rule: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, mast_lint::FindingCode::MissingRule))
        .collect();
    assert!(
        missing_rule.is_empty(),
        "queued spec must be exempt from active/amended rule-count requirement; got: {:?}",
        missing_rule.iter().map(|r| &r.message).collect::<Vec<_>>()
    );
}

#[test]
fn lint_queued_spec_rejects_active_rule_chip() {
    // R3: the rule chip compatibility behavior MUST forbid `[active]` rule
    // chips on a queued spec, just as it does on a new spec.
    let content = concat!(
        "lang: mast/2\nspec: q\ntitle: Q\nstatus: queued\nversion: 1\n\n",
        "References\n  $sym @file=foo.rs#bar\n\n",
        "Rule R1 [active $sym]\n",
        "  Given input arrives\n",
        "  Then output is produced\n"
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);
    assert_eq!(sf.status, mast_lang_ast::Lifecycle::Queued);

    let results = lint(&sf);
    let active_on_queued: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, mast_lint::FindingCode::NewSpecHasActiveRule))
        .collect();
    assert!(
        !active_on_queued.is_empty(),
        "queued spec with [active] rule must emit NewSpecHasActiveRule; got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn lint_queued_status_accepted_by_schema_enum() {
    // R3: `queued` is in the closed set of valid spec statuses, so the
    // header-fields validator must NOT emit a "field 'status' has invalid
    // value" finding for it.
    let content = "lang: mast/2\nspec: q\ntitle: Q\nstatus: queued\nversion: 1\n";
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);

    let results = lint(&sf);
    let bad_status: Vec<_> = results
        .iter()
        .filter(|r| r.message.contains(r#"field "status" has invalid value"#))
        .collect();
    assert!(
        bad_status.is_empty(),
        "queued must be a valid status; got: {:?}",
        bad_status.iter().map(|r| &r.message).collect::<Vec<_>>()
    );
}

// ── lang-march Task 3.4: per-extension lang ───────────────────────────────

/// Per `lang-march` R12 `resolver_severity_catalog`, the per-extension
/// `lang-extension-mismatch` and `edge-type-undeclared` codes round-trip
/// through `as_str()` exactly as documented in the catalog literal.
#[test]
fn lang_march_finding_codes_wire_strings_match_catalog() {
    let cases: &[(FindingCode, &str)] = &[
        (FindingCode::EdgeTypeUndeclared, "edge-type-undeclared"),
        (
            FindingCode::LangExtensionMismatch,
            "lang-extension-mismatch",
        ),
    ];
    for (code, wire) in cases {
        assert_eq!(
            code.as_str(),
            *wire,
            "FindingCode::{:?} must wire as {:?}",
            code,
            wire
        );
        let parsed = FindingCode::from_str(wire).expect("infallible");
        assert_eq!(
            &parsed, code,
            "round-trip FromStr({:?}) must yield {:?}",
            wire, code
        );
    }
}

/// A `.mspec` file with `lang: march/1` MUST produce a single
/// `lang-extension-mismatch` Error finding (Task 3.4).
#[test]
fn check_lang_extension_mismatch_mspec_with_march_lang() {
    let content = "lang: march/1\nspec: x\ntitle: T\nstatus: pending\nversion: 1\n";
    let (sf, _errs) = parse_spec(content);
    let results = check_lang_extension_match(&sf, "/tmp/x.mspec");
    let mismatches: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, FindingCode::LangExtensionMismatch))
        .collect();
    assert_eq!(
        mismatches.len(),
        1,
        ".mspec with lang: march/1 must emit exactly one mismatch; got: {:?}",
        results
    );
    assert_eq!(mismatches[0].severity, Severity::Error);
    assert!(
        mismatches[0].message.contains("mast/2"),
        "message must name the expected lang value: {}",
        mismatches[0].message
    );
    // Registry-staleness guard: scaffolds no longer emit a `lang:` header, so
    // the hint must present the header as optional and name header deletion
    // as a valid fix (missing `lang:` is silently accepted by this check).
    let hint = mismatches[0].hint.as_deref().unwrap_or("");
    assert!(
        hint.contains("optional `lang:` header") && hint.contains("deleting the `lang:` line"),
        "lang-extension-mismatch hint must teach the drop-the-header remedy; hint: {hint:?}"
    );
}

/// A `.march` file with `lang: mast/2` MUST produce a `lang-extension-mismatch`
/// Error finding (Task 3.4).
#[test]
fn check_lang_extension_mismatch_march_with_mspec_lang() {
    let content = "lang: mast/2\nspec: x\ntitle: T\nstatus: pending\nversion: 1\n";
    let (sf, _errs) = parse_spec(content);
    let results = check_lang_extension_match(&sf, "/tmp/arch.march");
    let mismatches: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, FindingCode::LangExtensionMismatch))
        .collect();
    assert_eq!(
        mismatches.len(),
        1,
        ".march with lang: mast/2 must emit exactly one mismatch; got: {:?}",
        results
    );
    assert_eq!(mismatches[0].severity, Severity::Error);
    assert!(
        mismatches[0].message.contains("march/1"),
        "message must name the expected lang value: {}",
        mismatches[0].message
    );
}

/// A `.mtypes` file with `lang: mast/2` MUST produce a `lang-extension-mismatch`
/// Error finding (Task 3.4).
#[test]
fn check_lang_extension_mismatch_mtypes_with_mspec_lang() {
    let content = "lang: mast/2\nspec: x\ntitle: T\nstatus: pending\nversion: 1\n";
    let (sf, _errs) = parse_spec(content);
    let results = check_lang_extension_match(&sf, "/tmp/arch.mtypes");
    let mismatches: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, FindingCode::LangExtensionMismatch))
        .collect();
    assert_eq!(
        mismatches.len(),
        1,
        ".mtypes with lang: mast/2 must emit exactly one mismatch; got: {:?}",
        results
    );
    assert_eq!(mismatches[0].severity, Severity::Error);
    assert!(
        mismatches[0].message.contains("march-types/1"),
        "message must name the expected lang value: {}",
        mismatches[0].message
    );
}

/// Correct pairings produce no `lang-extension-mismatch` finding (Task 3.4).
#[test]
fn check_lang_extension_match_correct_pairings_silent() {
    let cases: &[(&str, &str)] = &[
        (
            "/tmp/x.mspec",
            "lang: mast/2\nspec: x\ntitle: T\nstatus: pending\nversion: 1\n",
        ),
        (
            "/tmp/x.march",
            "lang: march/1\nspec: x\ntitle: T\nstatus: pending\nversion: 1\n",
        ),
        (
            "/tmp/x.mtypes",
            "lang: march-types/1\nspec: x\ntitle: T\nstatus: pending\nversion: 1\n",
        ),
    ];
    for (path, content) in cases {
        let (sf, _errs) = parse_spec(content);
        let results = check_lang_extension_match(&sf, path);
        let mismatches: Vec<_> = results
            .iter()
            .filter(|r| matches!(r.code, FindingCode::LangExtensionMismatch))
            .collect();
        assert!(
            mismatches.is_empty(),
            "correct pairing ({}, first line of content) must emit no mismatch; got: {:?}",
            path,
            mismatches
        );
    }
}

/// Files with unrecognized extensions or a missing `lang:` header silently
/// produce no `lang-extension-mismatch` finding — the schema's existing
/// `missing-required-field` check covers the latter, and discovery skips the
/// former upstream.
#[test]
fn check_lang_extension_match_skips_unknown_extension_and_missing_lang() {
    // Unknown extension: no finding even though lang is empty.
    let content_no_lang = "spec: x\ntitle: T\nstatus: pending\nversion: 1\n";
    let (sf, _errs) = parse_spec(content_no_lang);
    let results = check_lang_extension_match(&sf, "/tmp/x.txt");
    assert!(
        results.is_empty(),
        "unknown extension must be silent; got: {:?}",
        results
    );

    // Recognized extension but missing lang: still silent (defer to schema check).
    let results = check_lang_extension_match(&sf, "/tmp/x.mspec");
    assert!(
        results.is_empty(),
        "missing lang must defer to schema check; got: {:?}",
        results
    );
}

/// `lint_with_schema_for_path` composes the existing per-file validators with
/// the per-extension lang check (Task 3.4 integration).
#[test]
fn lint_with_schema_for_path_appends_lang_extension_check() {
    let content = "lang: march/1\nspec: x\ntitle: T\nstatus: pending\nversion: 1\n";
    let (sf, _errs) = parse_spec(content);
    let with_path = lint_with_schema_for_path(&sf, "/tmp/x.mspec", &core_schema());
    let without_path = lint_with_schema(&sf, &core_schema());
    // The path-aware entry must produce the mismatch finding; the path-blind
    // entry must not.
    assert!(
        with_path
            .iter()
            .any(|r| matches!(r.code, FindingCode::LangExtensionMismatch)),
        "lint_with_schema_for_path must emit lang-extension-mismatch; got: {:?}",
        with_path
    );
    assert!(
        !without_path
            .iter()
            .any(|r| matches!(r.code, FindingCode::LangExtensionMismatch)),
        "lint_with_schema (path-blind) must NOT emit lang-extension-mismatch; got: {:?}",
        without_path
    );
}

// ── check_when_suggestion: conditional Given without explicit When clause ─────
//
// Stylistic warning that nudges authors to lift conditional language out of
// the Given prose into an explicit `When` clause. Closed connective vocabulary:
// `if`, `once`, `unless`, `when`, `whenever`, `while`. Word-boundary match.

#[test]
fn check_when_suggestion_fires_on_when_connective_in_given() {
    let content = "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\nRule R1\n  Given the user when authenticated\n  Then output\n";
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);
    let hits: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, FindingCode::ConditionalGivenSuggestWhen))
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "expected exactly one ConditionalGivenSuggestWhen finding; got: {:?}",
        results
    );
    assert_eq!(
        hits[0].severity,
        Severity::Warning,
        "must be Warning (stylistic), not Error"
    );
    assert!(
        hits[0].message.contains("when"),
        "message must name the connective; got: {:?}",
        hits[0].message
    );
}

#[test]
fn check_when_suggestion_fires_on_if_connective_in_given() {
    let content = "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\nRule R1\n  Given a request if the flag is set\n  Then output\n";
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);
    let hits: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, FindingCode::ConditionalGivenSuggestWhen))
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "expected exactly one ConditionalGivenSuggestWhen finding; got: {:?}",
        results
    );
    assert!(
        hits[0].message.contains("if"),
        "message must name the connective; got: {:?}",
        hits[0].message
    );
}

#[test]
fn check_when_suggestion_suppressed_when_explicit_when_clause_present() {
    let content = "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\nRule R1\n  Given a request when the flag is set\n  When authenticated\n  Then output\n";
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);
    let hits: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, FindingCode::ConditionalGivenSuggestWhen))
        .collect();
    assert!(
        hits.is_empty(),
        "rules with an explicit When clause must not trigger the suggestion; got: {:?}",
        hits
    );
}

#[test]
fn check_when_suggestion_silent_on_unconditional_given() {
    let content = "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\nRule R1\n  Given a request from the client\n  Then output\n";
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);
    let hits: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, FindingCode::ConditionalGivenSuggestWhen))
        .collect();
    assert!(
        hits.is_empty(),
        "Given with no conditional connective must not trigger; got: {:?}",
        hits
    );
}

#[test]
fn check_when_suggestion_respects_word_boundary() {
    // `cliff` contains the substring `if` but must not trigger — word boundary.
    let content = "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\nRule R1\n  Given a cliff and a whiffle and onceuponatime\n  Then output\n";
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);
    let hits: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, FindingCode::ConditionalGivenSuggestWhen))
        .collect();
    assert!(
        hits.is_empty(),
        "substring matches inside other words must not trigger; got: {:?}",
        hits
    );
}

// ── check_success_oracle_shape: success.<name> falsifiable-anchor warning ─────
//
// Per `lang-sci` R1, reserved `success.<name>` constraints are intended as
// falsifiable test oracles. This stylistic warning flags bodies that read as
// prose paraphrase — no triple-quote, no backtick code span, no `$symbol`, no
// `"literal"`, no `@file=`, no `{placeholder}`, no numeric comparator.

fn count_success_oracle(content: &str) -> usize {
    let (sf, _) = parse_spec(content);
    lint(&sf)
        .iter()
        .filter(|r| matches!(r.code, FindingCode::SuccessCriterionNotFalsifiable))
        .count()
}

#[test]
fn check_success_oracle_shape_passes_triple_quote_body() {
    // Triple-quote multi-line constraint values are always considered
    // falsifiable enough; the validator skips them.
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1\n",
        "  Given input\n",
        "  Then output\n",
        "    success.x: \"\"\"\n",
        "      a falsifiable predicate\n",
        "    \"\"\"\n",
    );
    assert_eq!(count_success_oracle(content), 0);
}

#[test]
fn check_success_oracle_shape_passes_code_span() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1\n",
        "  Given input\n",
        "  Then output\n",
        "    success.x: a PR titled `feat: foo` passes\n",
    );
    assert_eq!(count_success_oracle(content), 0);
}

#[test]
fn check_success_oracle_shape_passes_quoted_string() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1\n",
        "  Given input\n",
        "  Then output\n",
        "    success.x: spec contains \"release-please\"\n",
    );
    assert_eq!(count_success_oracle(content), 0);
}

#[test]
fn check_success_oracle_shape_passes_symbol_reference() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "References\n",
        "  $loop_lib lang/loop/src/lib.rs\n",
        "\n",
        "Rule R1\n",
        "  Given input\n",
        "  Then output\n",
        "    success.x: $loop_lib compiles\n",
    );
    assert_eq!(count_success_oracle(content), 0);
}

#[test]
fn check_success_oracle_shape_passes_file_reference() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1\n",
        "  Given input\n",
        "  Then output\n",
        "    success.x: @file=lang/parser/src/lib.rs#parse_tokens returns Ok\n",
    );
    assert_eq!(count_success_oracle(content), 0);
}

#[test]
fn check_success_oracle_shape_passes_numeric_comparator() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1\n",
        "  Given input\n",
        "  Then output\n",
        "    success.x: lint runtime < 500ms over corpus\n",
    );
    assert_eq!(count_success_oracle(content), 0);
}

#[test]
fn check_success_oracle_shape_warns_on_iterative_push_prose() {
    // "3 to 4" contains digits but no comparator-then-digit pattern, so the
    // heuristic must NOT false-PASS this prose. Tightness check: the digit
    // following the word "to" doesn't satisfy `<= > == != = >=` followed by
    // a digit.
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1\n",
        "  Given input\n",
        "  Then output\n",
        "    success.x: a CI failure is resolved in one push rather than 3 to 4 iterative pushes\n",
    );
    let hits = count_success_oracle(content);
    assert_eq!(
        hits, 1,
        "prose with bare digits but no comparator must warn; got {} hits",
        hits
    );
}

#[test]
fn check_success_oracle_shape_warns_on_pure_prose() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1\n",
        "  Given input\n",
        "  Then output\n",
        "    success.x: the team feels confident about the change\n",
    );
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);
    let hits: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, FindingCode::SuccessCriterionNotFalsifiable))
        .collect();
    assert_eq!(hits.len(), 1, "pure prose must warn; got: {:?}", results);
    assert_eq!(
        hits[0].severity,
        Severity::Warning,
        "must be Warning (stylistic), not Error"
    );
    assert!(
        hits[0].message.contains("success.x"),
        "message must name the constraint key; got: {:?}",
        hits[0].message
    );
}

#[test]
fn check_success_oracle_shape_skips_invariant_keys() {
    // `invariant.<name>` is intentionally NOT flagged — its falsifiability
    // idiom differs (architectural assertions over the corpus).
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1\n",
        "  Given input\n",
        "  Then output\n",
        "    invariant.x: the team feels confident about the change\n",
    );
    assert_eq!(count_success_oracle(content), 0);
}

#[test]
fn check_success_oracle_shape_skips_non_reserved_keys() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1\n",
        "  Given input\n",
        "  Then output\n",
        "    my_check: the team feels confident about the change\n",
    );
    assert_eq!(count_success_oracle(content), 0);
}

// ── check_normative_style_mismatch: MUST + recommendation language warning ────
//
// Per `lang-sci` and Salzmann et al. 2025 (arXiv:2506.11068), `MUST` and
// `SHOULD` carry distinct deontological force. Constraints prefixed `MUST`
// whose body uses style-recommendation vocabulary ("prefer", "ideally",
// "where possible", etc.) collapse hard-contract and style signal, and are
// candidates for downgrade to `SHOULD`. Warning only; closed vocabulary;
// case-insensitive word-boundary match; one finding per constraint.

fn count_normative_style(content: &str) -> usize {
    let (sf, _) = parse_spec(content);
    lint(&sf)
        .iter()
        .filter(|r| matches!(r.code, FindingCode::MustWithStyleLanguage))
        .count()
}

#[test]
fn check_normative_style_mismatch_warns_on_prefer() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active]\n",
        "  Given x\n",
        "  Then y\n",
        "    MUST clean_pass: prefer the early-return style\n",
    );
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);
    let hits: Vec<_> = results
        .iter()
        .filter(|r| matches!(r.code, FindingCode::MustWithStyleLanguage))
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "expected exactly one MustWithStyleLanguage finding; got: {:?}",
        results
    );
    assert_eq!(
        hits[0].severity,
        Severity::Warning,
        "must be Warning (stylistic), not Error"
    );
    assert!(
        hits[0].message.contains("prefer"),
        "message must name the matched word; got: {:?}",
        hits[0].message
    );
    assert!(
        hits[0].message.contains("clean_pass"),
        "message must name the constraint key; got: {:?}",
        hits[0].message
    );
}

#[test]
fn check_normative_style_mismatch_warns_on_ideally() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active]\n",
        "  Given x\n",
        "  Then y\n",
        "    MUST budget: ideally completes in under 100ms\n",
    );
    assert_eq!(count_normative_style(content), 1);
}

#[test]
fn check_normative_style_mismatch_warns_on_where_possible() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active]\n",
        "  Given x\n",
        "  Then y\n",
        "    MUST style: where possible avoid recursion\n",
    );
    assert_eq!(count_normative_style(content), 1);
}

#[test]
fn check_normative_style_mismatch_dedups_overlapping_prefer_preferably() {
    // `preferably` overlaps with `prefer` in the vocabulary; with
    // `MatchKind::LeftmostLongest` the longer pattern wins, yielding exactly
    // one finding (not two). Without leftmost-longest, the default
    // leftmost-first would match `prefer` at position 2, fail the
    // word-boundary check (next byte `a` is alphanumeric), and silently
    // drop the warning entirely.
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active]\n",
        "  Given x\n",
        "  Then y\n",
        "    MUST style: a preferably non-recursive approach\n",
    );
    assert_eq!(count_normative_style(content), 1);
}

#[test]
fn check_normative_style_mismatch_silent_on_should_prefix() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active]\n",
        "  Given x\n",
        "  Then y\n",
        "    SHOULD clean_pass: prefer the early-return style\n",
    );
    assert_eq!(
        count_normative_style(content),
        0,
        "SHOULD constraints already express style guidance; must not fire"
    );
}

#[test]
fn check_normative_style_mismatch_silent_on_unmarked_constraint() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active]\n",
        "  Given x\n",
        "  Then y\n",
        "    clean_pass: prefer the early-return style\n",
    );
    assert_eq!(
        count_normative_style(content),
        0,
        "only plain MUST constraints are policed; got nonzero"
    );
}

#[test]
fn check_normative_style_mismatch_silent_on_must_not_prefix() {
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active]\n",
        "  Given x\n",
        "  Then y\n",
        "    MUST NOT shadow: encourage shadowing\n",
    );
    assert_eq!(
        count_normative_style(content),
        0,
        "MUST NOT is its own deontological category; must not fire"
    );
}

#[test]
fn check_normative_style_mismatch_respects_word_boundary() {
    // `preferrer` is a fabricated word that contains the substring `prefer`
    // but is not the word `prefer` — word-boundary check must reject.
    let content = concat!(
        "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active]\n",
        "  Given x\n",
        "  Then y\n",
        "    MUST style: this preferrer pattern is unrelated\n",
    );
    assert_eq!(
        count_normative_style(content),
        0,
        "substring matches inside other words must not trigger; got nonzero"
    );
}

// ── kind_dispatch (`lint-kind-dispatch` R5–R9) ────────────────────────────────

#[cfg(test)]
mod kind_dispatch_tests {
    use mast_lang_ast::SpecKind;
    use mast_lint::{
        kind_dispatch, lint_with_schema, COMPONENT_VALIDATORS, CONSTITUTION_VALIDATORS,
        CORE_VALIDATORS, FEATURE_VALIDATORS, WORKFLOW_VALIDATORS,
    };
    use mast_lint_schema::core_schema;

    use super::parse_spec;

    // R5: kind_dispatch accepts a SpecKind reference and returns a static slice.
    #[test]
    fn kind_dispatch_returns_correct_slices() {
        // Phase 0: all per-kind slices are empty; confirm dispatch returns them.
        let feat = kind_dispatch(&SpecKind::Feature);
        assert!(
            std::ptr::eq(feat, FEATURE_VALIDATORS),
            "Feature should dispatch to FEATURE_VALIDATORS"
        );
        let const_ = kind_dispatch(&SpecKind::Constitution);
        assert!(
            std::ptr::eq(const_, CONSTITUTION_VALIDATORS),
            "Constitution should dispatch to CONSTITUTION_VALIDATORS"
        );
        let wf = kind_dispatch(&SpecKind::Workflow);
        assert!(
            std::ptr::eq(wf, WORKFLOW_VALIDATORS),
            "Workflow should dispatch to WORKFLOW_VALIDATORS"
        );
        let comp = kind_dispatch(&SpecKind::Component);
        assert!(
            std::ptr::eq(comp, COMPONENT_VALIDATORS),
            "Component should dispatch to COMPONENT_VALIDATORS"
        );
    }

    // R4 / R8: Unknown maps to an empty slice (not one of the named slices).
    #[test]
    fn kind_dispatch_unknown_returns_empty_slice() {
        let unknown = kind_dispatch(&SpecKind::Unknown("gadget".to_string()));
        assert!(unknown.is_empty(), "Unknown must dispatch to empty slice");
    }

    // R8: Unset falls through to FEATURE_VALIDATORS (backward compatibility).
    #[test]
    fn kind_dispatch_unset_returns_feature_slice() {
        let unset = kind_dispatch(&SpecKind::Unset);
        assert!(
            std::ptr::eq(unset, FEATURE_VALIDATORS),
            "Unset should dispatch to FEATURE_VALIDATORS"
        );
    }

    // R9: lint_with_schema runs two phases; the result is at least as large as
    // CORE_VALIDATORS output alone (Phase 0: kind slices are empty, so results
    // are identical to CORE_VALIDATORS output).
    #[test]
    fn lint_with_schema_two_phase_smoke_feature() {
        let content =
            "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\nRule R1 [active]\n  Given x\n  Then y\n";
        let (sf, _) = parse_spec(content);
        let s = core_schema();
        // Two-phase result must equal CORE_VALIDATORS-only output when kind
        // slices are empty (Phase 0 invariant).
        let two_phase = lint_with_schema(&sf, &s);
        let core_only: Vec<_> = CORE_VALIDATORS
            .iter()
            .flat_map(|v| v.run(&sf, &s))
            .collect();
        assert_eq!(
            two_phase.len(),
            core_only.len(),
            "Phase 0: no extra findings from empty kind slices"
        );
    }

    // R10: lint() public entry doesn't require a kind argument (backward compat).
    #[test]
    fn lint_entry_signature_unchanged() {
        // Use a minimal active spec with anchor. The key assertion is that the
        // signature takes only `&SpecFile` — no kind argument required.
        let content =
            "lang: mast/2\nspec: x\ntitle: T\nstatus: active\nversion: 1\n\nTargets\n  $impl @file=lint/src/lib.rs#kind_dispatch\n\nRule R1 [active $impl]\n  Given x\n  Then y\n";
        let (sf, _) = parse_spec(content);
        // This must compile and run without a kind argument.
        // The return type is Vec<Result> — just ensure it runs without panic.
        let _results = mast_lint::lint(&sf);
    }

    // R8: FEATURE_VALIDATORS slice is named and accessible (R8 feature_slice).
    #[test]
    fn named_constants_are_exported() {
        let _ = FEATURE_VALIDATORS;
        let _ = CONSTITUTION_VALIDATORS;
        let _ = WORKFLOW_VALIDATORS;
        let _ = COMPONENT_VALIDATORS;
        let _ = CORE_VALIDATORS;
    }
}

// ── design-lifecycle per-file validator tests ─────────────────────────────────

#[test]
fn lint_stale_design_header_warns_on_active_spec() {
    use mast_lang_ast::{HeaderField, Lifecycle, Pos, SpecFile, SpecId};

    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("test"),
        spec_title: "Test".to_string(),
        status: Lifecycle::Active,
        version: Some(1),
        header_fields: vec![HeaderField {
            key: "design".to_string(),
            value: "docs/test-design.md".to_string(),
            pos: Pos { line: 6, col: 1 },
            ..Default::default()
        }],
        ..SpecFile::default()
    };
    let results = lint(&sf);
    let finding = results
        .iter()
        .find(|r| matches!(r.code, FindingCode::StaleDesignHeader));
    assert!(
        finding.is_some(),
        "expected StaleDesignHeader warning on active spec with design: header"
    );
    assert_eq!(finding.unwrap().severity, Severity::Warning);
}

#[test]
fn lint_stale_design_header_silent_on_new_spec() {
    use mast_lang_ast::{HeaderField, Lifecycle, Pos, SpecFile, SpecId};

    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("test"),
        spec_title: "Test".to_string(),
        status: Lifecycle::Pending,
        version: Some(1),
        header_fields: vec![HeaderField {
            key: "design".to_string(),
            value: "docs/test-design.md".to_string(),
            pos: Pos { line: 6, col: 1 },
            ..Default::default()
        }],
        ..SpecFile::default()
    };
    let results = lint(&sf);
    let finding = results
        .iter()
        .find(|r| matches!(r.code, FindingCode::StaleDesignHeader));
    assert!(
        finding.is_none(),
        "StaleDesignHeader should not fire on new-status specs"
    );
}

#[test]
fn lint_design_header_bad_suffix() {
    use mast_lang_ast::{HeaderField, Lifecycle, Pos, SpecFile, SpecId};

    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("test"),
        spec_title: "Test".to_string(),
        status: Lifecycle::Pending,
        version: Some(1),
        header_fields: vec![HeaderField {
            key: "design".to_string(),
            value: "docs/test-notes.md".to_string(),
            pos: Pos { line: 6, col: 1 },
            ..Default::default()
        }],
        ..SpecFile::default()
    };
    let results = lint(&sf);
    let finding = results
        .iter()
        .find(|r| matches!(r.code, FindingCode::DesignHeaderBadSuffix));
    assert!(
        finding.is_some(),
        "expected DesignHeaderBadSuffix for design: value not ending in -design.md"
    );
    assert_eq!(finding.unwrap().severity, Severity::Error);
}

#[test]
fn lint_design_header_good_suffix_passes() {
    use mast_lang_ast::{HeaderField, Lifecycle, Pos, SpecFile, SpecId};

    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("test"),
        spec_title: "Test".to_string(),
        status: Lifecycle::Pending,
        version: Some(1),
        header_fields: vec![HeaderField {
            key: "design".to_string(),
            value: "docs/test-design.md".to_string(),
            pos: Pos { line: 6, col: 1 },
            ..Default::default()
        }],
        ..SpecFile::default()
    };
    let results = lint(&sf);
    let finding = results
        .iter()
        .find(|r| matches!(r.code, FindingCode::DesignHeaderBadSuffix));
    assert!(finding.is_none(), "correct -design.md suffix should pass");
}

#[test]
fn lint_plan_header_bad_suffix() {
    use mast_lang_ast::{HeaderField, Lifecycle, Pos, SpecFile, SpecId};

    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("test"),
        spec_title: "Test".to_string(),
        status: Lifecycle::Pending,
        version: Some(1),
        header_fields: vec![HeaderField {
            key: "plan".to_string(),
            value: "docs/test-roadmap.md".to_string(),
            pos: Pos { line: 6, col: 1 },
            ..Default::default()
        }],
        ..SpecFile::default()
    };
    let results = lint(&sf);
    let finding = results
        .iter()
        .find(|r| matches!(r.code, FindingCode::PlanHeaderBadSuffix));
    assert!(
        finding.is_some(),
        "expected PlanHeaderBadSuffix for plan: value not ending in -plan.md"
    );
    assert_eq!(finding.unwrap().severity, Severity::Error);
}

#[test]
fn parser_classifies_anchor_kinds() {
    use mast_lang_ast::AnchorKind;
    let input = "\
lang: mast/2
spec: test
title: Test
status: pending
version: 1

Targets
  $design @file=docs/my-feature-design.md
  $plan @file=docs/my-feature-plan.md
  $context @file=AGENTS.md
  $claude @file=CLAUDE.md
  $skill @file=plugins/mast/skills/spec/SKILL.md
  $readme @file=README.md
  $code @file=src/lib.rs
";
    let (sf, errs) = parse_spec(input);
    assert!(errs.is_empty(), "parse errors: {errs:?}");
    assert_eq!(sf.targets.len(), 7);
    assert_eq!(sf.targets[0].anchor_kind, AnchorKind::Design);
    assert_eq!(sf.targets[1].anchor_kind, AnchorKind::Plan);
    assert_eq!(sf.targets[2].anchor_kind, AnchorKind::Context);
    assert_eq!(sf.targets[3].anchor_kind, AnchorKind::Context);
    assert_eq!(sf.targets[4].anchor_kind, AnchorKind::Skill);
    assert_eq!(sf.targets[5].anchor_kind, AnchorKind::Doc);
    assert_eq!(sf.targets[6].anchor_kind, AnchorKind::Code);

    assert!(AnchorKind::Design.blocks_graduation());
    assert!(AnchorKind::Plan.blocks_graduation());
    assert!(!AnchorKind::Context.blocks_graduation());
    assert!(!AnchorKind::Skill.blocks_graduation());
    assert!(!AnchorKind::Doc.blocks_graduation());
    assert!(!AnchorKind::Code.blocks_graduation());
}

// ── PR5b: rules-section `Invariant I<n>` entry validation ──────────────────────

#[test]
fn lint_invariant_entry_valid_passes() {
    // Sequential, unique, valid-status invariant entries produce no
    // invariant-specific findings.
    let content = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active $s]\n  Given a\n  Then b\n    MUST a: b\n\n",
        "Invariant I1.single-source [active]\n",
        "  the store is the single source of truth\n",
        "    MUST holds: always\n\n",
        "Invariant I2.zero-deps [active]\n",
        "  store has zero third-party deps\n",
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);
    assert_eq!(
        sf.invariant_entries.len(),
        2,
        "two invariant entries expected"
    );

    let results = lint(&sf);
    let bad: Vec<_> = results
        .iter()
        .filter(|r| {
            matches!(
                r.code,
                FindingCode::DuplicateInvariantId
                    | FindingCode::NonSequentialInvariantId
                    | FindingCode::InvalidInvariantStatus
            )
        })
        .collect();
    assert!(
        bad.is_empty(),
        "valid invariant entries should not trip invariant findings: {:?}",
        bad.iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn lint_invariant_entry_duplicate_id_errors() {
    let content = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n",
        "Invariant I1.first [active]\n  prose one\n\n",
        "Invariant I1.second [active]\n  prose two\n",
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);
    assert_eq!(sf.invariant_entries.len(), 2);

    let results = lint(&sf);
    let dup: Vec<_> = results
        .iter()
        .filter(|r| r.severity == Severity::Error && r.code == FindingCode::DuplicateInvariantId)
        .collect();
    assert_eq!(
        dup.len(),
        1,
        "exactly one DuplicateInvariantId error expected; got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn lint_invariant_entry_gap_is_not_a_finding() {
    // IDCONSIST: invariant numbering is NOT required to be sequential-from-1.
    // This mirrors rule-id validation, which `lint-per-file-rule-ids` scopes
    // to positivity + uniqueness ONLY (deliberate gaps allowed so retired /
    // graduated entries can leave numbering holes). I1 then I3 — a gap — must
    // produce no sequencing finding, exactly as `Rule R1` then `Rule R3` does.
    let content = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n",
        "Invariant I1.a [active]\n  prose\n\n",
        "Invariant I3.c [active]\n  prose\n",
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);

    let results = lint(&sf);
    let seq: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::NonSequentialInvariantId)
        .collect();
    assert!(
        seq.is_empty(),
        "invariant gap I1,I3 must not be a finding (parity with rules); got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
}

// ── P6a: invariant placeholders resolve `uses` imports like rule bodies ───────

#[test]
fn invariant_placeholder_accepts_uses_import() {
    // lang-march R11: the placeholder resolution precedence applies to
    // "rule text, invariants, or a cross-layer position" — a component name
    // brought in by `uses { component:X } from <domain>` must be accepted in
    // an Invariant body exactly as it is in a rule clause.
    let content = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n",
        "uses { component:Corpus } from store\n\n",
        "Invariant I1.read-only [active]\n",
        "  {Corpus} exposes no mutating method\n",
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);

    let results = lint(&sf);
    let unresolved: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::UnresolvedInvariantPlaceholder)
        .collect();
    assert!(
        unresolved.is_empty(),
        "a uses-imported component must resolve in invariant bodies: {:?}",
        unresolved
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn invariant_placeholder_without_define_or_uses_still_errors() {
    let content = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n",
        "Invariant I1.a [active]\n  {Nope} holds\n",
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);

    let results = lint(&sf);
    assert!(
        results
            .iter()
            .any(|r| r.code == FindingCode::UnresolvedInvariantPlaceholder),
        "an unknown invariant placeholder must still error; got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
}

// ── P6b: regex brace-quantifier placeholders get a teaching hint ──────────────

#[test]
fn regex_quantifier_in_rule_clause_gets_teaching_hint() {
    // `{3,32}` inside a backticked literal still parses as a placeholder
    // (there is no escape); the unresolved-placeholder finding must teach the
    // workaround instead of leaving the author to weaken the regex.
    let content = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n",
        "Rule R1 [active $s]\n",
        "  Given a handle matching `[a-z]{3,32}`\n",
        "  Then b\n    MUST a: b\n",
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);

    let results = lint(&sf);
    let finding = results
        .iter()
        .find(|r| r.code == FindingCode::UnresolvedPlaceholder)
        .expect("the quantifier parses as a placeholder and is unresolved");
    let hint = finding.hint.as_deref().unwrap_or("");
    assert!(
        hint.contains("regex brace quantifier") && hint.contains("Define entry"),
        "the finding must teach the quantifier trap + workaround; hint: {hint:?}"
    );
}

#[test]
fn regex_quantifier_in_invariant_gets_teaching_hint() {
    let content = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n",
        "Invariant I1.a [active]\n  ids match `[a-z]{3,32}` exactly\n",
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);

    let results = lint(&sf);
    let finding = results
        .iter()
        .find(|r| r.code == FindingCode::UnresolvedInvariantPlaceholder)
        .expect("the quantifier parses as a placeholder and is unresolved");
    let hint = finding.hint.as_deref().unwrap_or("");
    assert!(
        hint.contains("regex brace quantifier"),
        "the invariant finding must carry the quantifier hint; hint: {hint:?}"
    );
}

// ── P5: pending spec + [active] rule teaching hint ─────────────────────────────

#[test]
fn new_spec_has_active_rule_hint_names_set_status_fix() {
    let content = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: pending\nversion: 1\n\n",
        "Targets\n  $s @file=src/x.rs#f\n\n",
        "Rule R1 [active $s]\n  Given a\n  Then b\n    MUST a: b\n",
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);

    let results = lint(&sf);
    let finding = results
        .iter()
        .find(|r| r.code == FindingCode::NewSpecHasActiveRule)
        .expect("pending spec with [active] rule must emit NewSpecHasActiveRule");
    let hint = finding.hint.as_deref().unwrap_or("");
    assert!(
        hint.contains("rule set-status") && hint.contains("status: active"),
        "the finding must name the exact fixes (set-status auto-flip / header flip); hint: {hint:?}"
    );
}

#[test]
fn lint_invariant_entry_invalid_status_errors() {
    let content = concat!(
        "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n",
        "Invariant I1.a [shipped]\n  prose\n",
    );
    let (sf, parse_errors) = parse_spec(content);
    assert!(parse_errors.is_empty(), "parse: {:?}", parse_errors);
    assert_eq!(
        sf.invariant_entries[0].status,
        mast_lang_ast::Lifecycle::Unknown("shipped".to_string()),
    );

    let results = lint(&sf);
    let inv: Vec<_> = results
        .iter()
        .filter(|r| r.severity == Severity::Error && r.code == FindingCode::InvalidInvariantStatus)
        .collect();
    assert_eq!(
        inv.len(),
        1,
        "expected one InvalidInvariantStatus error; got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
}

// ── IDCONSIST: rule-id / invariant-id parity ──────────────────────────────────
//
// Sequential numeric IDs in the rules section (`Rule R<n>`) and the rules-section
// invariant entries (`Invariant I<n>`) MUST be validated identically: positivity
// + within-spec uniqueness, with NO sequential-from-1 / gap / out-of-order
// constraint. The spec tiebreaker is `lint-per-file-rule-ids` (active, certified),
// whose Boundary scopes rule-id validation to exactly positivity and uniqueness;
// the prior invariant-only sequential check had no governing spec and broke parity.

/// A spec body with rule IDs that gap (R1, R3) and a parallel one with invariant
/// IDs that gap (I1, I3). Helper keeps the two fixtures structurally aligned.
fn header() -> &'static str {
    "lang: mast/2\nspec: r\ntitle: R\nstatus: active\nversion: 1\n\n"
}

/// Count findings on a parsed spec that name an ID-sequencing violation. A
/// finding "is sequencing" iff it is the invariant sequencing code OR its
/// message mentions ordering ("out of order" / "sequential"). This deliberately
/// avoids hard-coding a `NonSequentialRuleId` code: the aligned contract is that
/// NO such rule-side code exists, so the parity assertion is "neither side emits
/// any sequencing finding."
fn sequencing_findings(sf: &mast_lang_ast::SpecFile) -> usize {
    lint(sf)
        .into_iter()
        .filter(|r| {
            r.code == FindingCode::NonSequentialInvariantId
                || r.message.contains("out of order")
                || r.message.contains("sequential")
        })
        .count()
}

#[test]
fn idconsist_gap_no_finding_for_either() {
    // R1, R3 (gap) and I1, I3 (gap) must BOTH yield no sequencing finding.
    let rule_src = format!(
        "{}Rule R1 [active]\n  Given a thing\n  Then output\n\n\
         Rule R3 [active]\n  Given another\n  Then output\n",
        header()
    );
    let inv_src = format!(
        "{}Invariant I1.a [active]\n  prose\n\nInvariant I3.c [active]\n  prose\n",
        header()
    );

    let (rsf, rerr) = parse_spec(&rule_src);
    let (isf, ierr) = parse_spec(&inv_src);
    assert!(rerr.is_empty(), "rule parse: {rerr:?}");
    assert!(ierr.is_empty(), "inv parse: {ierr:?}");

    let rseq = sequencing_findings(&rsf);
    let iseq = sequencing_findings(&isf);
    assert_eq!(rseq, 0, "rule gap must not be a sequencing finding");
    assert_eq!(iseq, 0, "invariant gap must not be a sequencing finding");
    assert_eq!(rseq, iseq, "rules and invariants must agree on gaps");
}

#[test]
fn idconsist_out_of_order_no_finding_for_either() {
    // R2 before R1 and I2 before I1 must BOTH yield no sequencing finding.
    let rule_src = format!(
        "{}Rule R2 [active]\n  Given a thing\n  Then output\n\n\
         Rule R1 [active]\n  Given another\n  Then output\n",
        header()
    );
    let inv_src = format!(
        "{}Invariant I2.a [active]\n  prose\n\nInvariant I1.b [active]\n  prose\n",
        header()
    );
    let (rsf, _) = parse_spec(&rule_src);
    let (isf, _) = parse_spec(&inv_src);
    let rseq = sequencing_findings(&rsf);
    let iseq = sequencing_findings(&isf);
    assert_eq!(
        rseq, 0,
        "rule out-of-order must not be a sequencing finding"
    );
    assert_eq!(
        iseq, 0,
        "invariant out-of-order must not be a sequencing finding"
    );
    assert_eq!(
        rseq, iseq,
        "rules and invariants must agree on out-of-order"
    );
}

#[test]
fn idconsist_not_from_one_no_finding_for_either() {
    // Starting at R2 / I2 (not 1) must BOTH yield no sequencing finding.
    let rule_src = format!(
        "{}Rule R2 [active]\n  Given a thing\n  Then output\n",
        header()
    );
    let inv_src = format!("{}Invariant I2.a [active]\n  prose\n", header());
    let (rsf, _) = parse_spec(&rule_src);
    let (isf, _) = parse_spec(&inv_src);
    let rseq = sequencing_findings(&rsf);
    let iseq = sequencing_findings(&isf);
    assert_eq!(rseq, 0, "rule not-from-1 must not be a sequencing finding");
    assert_eq!(
        iseq, 0,
        "invariant not-from-1 must not be a sequencing finding"
    );
    assert_eq!(rseq, iseq, "rules and invariants must agree on not-from-1");
}

#[test]
fn idconsist_duplicate_flagged_for_both_as_error() {
    // Duplicate IDs ARE a finding for both, at Error severity. R1,R1 and I1,I1.
    let rule_src = format!(
        "{}Rule R1 [active]\n  Given a thing\n  Then output\n\n\
         Rule R1 [active]\n  Given another\n  Then output\n",
        header()
    );
    let inv_src = format!(
        "{}Invariant I1.a [active]\n  prose\n\nInvariant I1.b [active]\n  prose\n",
        header()
    );
    let (rsf, _) = parse_spec(&rule_src);
    let (isf, _) = parse_spec(&inv_src);

    let rdup: Vec<_> = lint(&rsf)
        .into_iter()
        .filter(|r| r.code == FindingCode::DuplicateRuleId)
        .collect();
    let idup: Vec<_> = lint(&isf)
        .into_iter()
        .filter(|r| r.code == FindingCode::DuplicateInvariantId)
        .collect();
    assert_eq!(rdup.len(), 1, "exactly one DuplicateRuleId");
    assert_eq!(idup.len(), 1, "exactly one DuplicateInvariantId");
    assert_eq!(rdup.len(), idup.len(), "duplicate parity");
    assert_eq!(rdup[0].severity, Severity::Error, "rule dup is Error");
    assert_eq!(idup[0].severity, Severity::Error, "invariant dup is Error");
    // Parallel message wording: both name the prefixed id and the first line.
    assert!(
        rdup[0].message.contains("duplicate rule ID R1")
            && rdup[0].message.contains("first on line"),
        "rule dup message: {}",
        rdup[0].message
    );
    assert!(
        idup[0].message.contains("duplicate invariant ID I1")
            && idup[0].message.contains("first on line"),
        "invariant dup message: {}",
        idup[0].message
    );
}

// ── mast/3 PR6c: optional lang:/version: header fields ────────────────────────

#[test]
fn missing_lang_and_version_not_required() {
    // Under mast/3, `lang:` and `version:` are optional. A spec omitting both
    // must NOT emit MissingRequiredField for either, and lints clean.
    let (sf, perrs) = parse_spec("spec: test\ntitle: T\nstatus: draft\n");
    assert!(perrs.is_empty(), "parse errors: {perrs:?}");
    let results = lint(&sf);
    let missing: Vec<_> = results
        .iter()
        .filter(|r| {
            r.code == FindingCode::MissingRequiredField
                && (r.message.contains("lang") || r.message.contains("version"))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "absent lang:/version: must not be MissingRequiredField; got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
    let errors: Vec<_> = results
        .iter()
        .filter(|r| r.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "expected clean lint; got: {errors:?}");
}

#[test]
fn present_lang_value_still_validated() {
    // When `lang:` IS present, its enum value is still checked: a bogus value
    // must produce a finding (the value-validation path is unchanged).
    let (sf, _) = parse_spec("lang: bogus/9\nspec: test\ntitle: T\nstatus: active\nversion: 1\n");
    let results = lint(&sf);
    assert!(
        results.iter().any(|r| r.severity == Severity::Error
            && r.message.to_lowercase().contains("lang")
            || matches!(r.code, FindingCode::Schema(_))),
        "present-but-invalid lang value must still be flagged; got: {:?}",
        results
            .iter()
            .map(|r| (&r.code, &r.message))
            .collect::<Vec<_>>()
    );
}

// ── FIX 6: References symbol must not poison within-Targets dup detection ───
//
// `lint-per-file` R12 `within_block`: a duplicate is detected within a single
// block. A `$foo` once in References plus once in Targets is NOT a duplicate,
// but it previously poisoned the within-Targets check so a *genuine* within-
// Targets duplicate was missed.

#[test]
fn symbol_table_within_targets_duplicate_caught_despite_references_decl() {
    // `$foo` once in References + twice in Targets: the within-Targets dup
    // MUST fire, attributed to the Targets block.
    let content = concat!(
        "lang: mast/2\nspec: dup-symbol\ntitle: T\nstatus: active\nversion: 1\n\n",
        "References\n",
        "  $foo @file=docs/a.md\n",
        "\n",
        "Targets\n",
        "  $foo @file=src/a.rs\n",
        "  $foo @file=src/b.rs\n",
        "\n",
        "Rule R1 [active $foo]\n",
        "  Given x\n",
        "  Then y\n",
    );
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);
    let dups: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::DuplicateSymbol)
        .collect();
    assert_eq!(
        dups.len(),
        1,
        "expected exactly one within-Targets duplicate; got: {:?}",
        dups.iter().map(|r| &r.message).collect::<Vec<_>>()
    );
    assert_eq!(dups[0].severity, Severity::Error);
    assert!(
        dups[0].message.contains("Targets"),
        "duplicate should name the Targets block: {:?}",
        dups[0].message
    );
    assert!(dups[0].message.contains("$foo"));
}

#[test]
fn symbol_table_same_symbol_in_references_and_targets_is_not_a_duplicate() {
    // R12 explicitly permits the same symbol once in References and once in
    // Targets — no finding.
    let content = concat!(
        "lang: mast/2\nspec: cross-block\ntitle: T\nstatus: active\nversion: 1\n\n",
        "References\n",
        "  $foo @file=docs/a.md\n",
        "\n",
        "Targets\n",
        "  $foo @file=src/a.rs\n",
        "\n",
        "Rule R1 [active $foo]\n",
        "  Given x\n",
        "  Then y\n",
    );
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);
    let dups: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::DuplicateSymbol)
        .collect();
    assert!(
        dups.is_empty(),
        "same symbol across References and Targets is not a duplicate; got: {:?}",
        dups.iter().map(|r| &r.message).collect::<Vec<_>>()
    );
}

#[test]
fn symbol_table_within_references_duplicate_still_caught() {
    // Regression guard for the symmetric case.
    let content = concat!(
        "lang: mast/2\nspec: dup-ref\ntitle: T\nstatus: active\nversion: 1\n\n",
        "References\n",
        "  $bar @file=docs/a.md\n",
        "  $bar @file=docs/b.md\n",
        "\n",
        "Rule R1 [pending]\n",
        "  Given x\n",
        "  Then y\n",
    );
    let (sf, _) = parse_spec(content);
    let results = lint(&sf);
    let dups: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::DuplicateSymbol)
        .collect();
    assert_eq!(dups.len(), 1, "results: {results:?}");
    assert!(dups[0].message.contains("References"));
}

// ── FIX 7: duplicate name within an Exports block ──────────────────────────

#[test]
fn exports_duplicate_name_flagged() {
    let content = concat!(
        "lang: mast/2\nspec: dup-export\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Exports\n",
        "  widget\n",
        "  widget\n",
        "\n",
        "Define\n",
        "  widget: a thing\n",
        "\n",
        "Rule R1 [pending]\n",
        "  Given x\n",
        "  Then y\n",
    );
    let (sf, errs) = parse_spec(content);
    assert!(errs.is_empty(), "fixture must parse cleanly; got: {errs:?}");
    let results = lint(&sf);
    let dups: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::DuplicateExport)
        .collect();
    assert_eq!(
        dups.len(),
        1,
        "expected one duplicate-export finding; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
    assert_eq!(dups[0].severity, Severity::Error);
    assert!(dups[0].message.contains("widget"));
}

#[test]
fn exports_distinct_names_pass() {
    let content = concat!(
        "lang: mast/2\nspec: ok-export\ntitle: T\nstatus: active\nversion: 1\n\n",
        "Exports\n",
        "  widget\n",
        "  gadget\n",
        "\n",
        "Define\n",
        "  widget: a thing\n",
        "  gadget: another thing\n",
        "\n",
        "Rule R1 [pending]\n",
        "  Given x\n",
        "  Then y\n",
    );
    let (sf, errs) = parse_spec(content);
    assert!(errs.is_empty(), "fixture must parse cleanly; got: {errs:?}");
    let results = lint(&sf);
    assert!(
        !results
            .iter()
            .any(|r| r.code == FindingCode::DuplicateExport),
        "distinct export names must not flag: {results:?}"
    );
}
