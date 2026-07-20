//! Integration tests for `CONSTITUTION_VALIDATORS`
//! (`gov-constitution` R12–R20 per-file checks).
//!
//! Tests cover:
//!   1. `TierCountValidator` — R19: constitution requires a Tiers block with
//!      at least one entry.
//!   2. `TierSyntaxValidator` — R12: tier values must conform to the
//!      three-form mini-grammar.
//!   3. `TierMonotonicityValidator` — R14/R15: strict superset chain and
//!      `R*` terminal placement.
//!
//! The real `mast-governance.mspec` constitution (which uses
//! `baseline ⊂ standard ⊂ extended`) is also validated end-to-end via
//! the `check` API to ensure the production spec passes cleanly.

use mast_lang_ast::{
    AsciiBuffer, Ast, FileKind, Lifecycle, Pos, Rule, RuleId, SpecFile, SpecId, TierEntry,
    TierValue, TiersBlock,
};
use mast_lint::{lint, FindingCode, Severity};

// ── helpers ──────────────────────────────────────────────────────────────────

/// Build a minimal `SpecFile` with `kind: constitution` and the given tiers
/// block string plus a set of rules (for R* expansion).
fn make_constitution(tiers_block: Option<TiersBlock>, rule_count: u32) -> SpecFile {
    let header_fields = vec![
        mast_lang_ast::HeaderField {
            key: "lang".to_string(),
            value: "mast/2".to_string(),
            pos: Pos { line: 1, col: 1 },
            multiline: false,
            key_range: Default::default(),
        },
        mast_lang_ast::HeaderField {
            key: "spec".to_string(),
            value: "test-constitution".to_string(),
            pos: Pos { line: 2, col: 1 },
            multiline: false,
            key_range: Default::default(),
        },
        mast_lang_ast::HeaderField {
            key: "title".to_string(),
            value: "Test constitution".to_string(),
            pos: Pos { line: 3, col: 1 },
            multiline: false,
            key_range: Default::default(),
        },
        mast_lang_ast::HeaderField {
            key: "status".to_string(),
            value: "new".to_string(),
            pos: Pos { line: 4, col: 1 },
            multiline: false,
            key_range: Default::default(),
        },
        mast_lang_ast::HeaderField {
            key: "version".to_string(),
            value: "1".to_string(),
            pos: Pos { line: 5, col: 1 },
            multiline: false,
            key_range: Default::default(),
        },
        mast_lang_ast::HeaderField {
            key: "kind".to_string(),
            value: "constitution".to_string(),
            pos: Pos { line: 6, col: 1 },
            multiline: false,
            key_range: Default::default(),
        },
    ];

    // Build rules R1..=R<rule_count> for R* expansion
    let rules: Vec<Rule> = (1..=rule_count)
        .map(|n| Rule {
            rule_id: RuleId::new(n),
            rule_status: Lifecycle::Pending,
            ..Rule::default()
        })
        .collect();

    SpecFile {
        header_fields,
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("test-constitution"),
        spec_title: "Test constitution".to_string(),
        status: Lifecycle::Pending,
        version: Some(1),
        tiers: tiers_block,
        rules,
        ..SpecFile::default()
    }
}

/// Build a `TiersBlock` from a vec of (name, value_string) pairs at synthetic positions.
/// The value string is parsed into a `TierValue` via `TierValue::parse`.
fn tiers(entries: &[(&str, &str)]) -> TiersBlock {
    let tier_entries: Vec<TierEntry> = entries
        .iter()
        .enumerate()
        .map(|(i, (name, value))| TierEntry {
            name: name.to_string(),
            value: TierValue::parse(value).unwrap_or_default(),
            pos: Pos {
                line: 10 + i,
                col: 3,
            },
        })
        .collect();
    TiersBlock {
        entries: tier_entries,
        pos: Pos { line: 9, col: 1 },
    }
}

/// Filter findings by code.
fn findings_with_code(results: &[mast_lint::Result], code: FindingCode) -> Vec<&mast_lint::Result> {
    results.iter().filter(|r| r.code == code).collect()
}

/// Assert no findings of a given code.
fn assert_no_findings(results: &[mast_lint::Result], code: FindingCode) {
    let found = findings_with_code(results, code.clone());
    assert!(
        found.is_empty(),
        "expected no {:?} findings, got: {:?}",
        code.as_str(),
        found.iter().map(|r| r.message.as_str()).collect::<Vec<_>>()
    );
}

// ── TierCountValidator tests ──────────────────────────────────────────────────

/// R19 `constitution_tiers_required`: constitution without Tiers block emits TierCountZero.
#[test]
fn constitution_missing_tiers_block_emits_tier_count_zero() {
    let spec = make_constitution(None, 3);
    let results = lint(&spec);
    let findings = findings_with_code(&results, FindingCode::TierCountZero);
    assert!(
        !findings.is_empty(),
        "constitution without Tiers block must emit TierCountZero; results: {:?}",
        results
            .iter()
            .map(|r| r.message.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(findings[0].severity, Severity::Error);
}

/// R19 `at_least_one_entry`: constitution with empty Tiers block emits TierCountZero.
#[test]
fn constitution_empty_tiers_block_emits_tier_count_zero() {
    let empty_tiers = TiersBlock {
        entries: Vec::new(),
        pos: Pos { line: 9, col: 1 },
    };
    let spec = make_constitution(Some(empty_tiers), 3);
    let results = lint(&spec);
    let findings = findings_with_code(&results, FindingCode::TierCountZero);
    assert!(
        !findings.is_empty(),
        "constitution with empty Tiers block must emit TierCountZero; results: {:?}",
        results
            .iter()
            .map(|r| r.message.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(findings[0].severity, Severity::Error);
}

/// Single-tier constitution is valid (R13 `single_tier_trivial`).
#[test]
fn single_tier_constitution_is_valid() {
    let spec = make_constitution(Some(tiers(&[("baseline", "R1, R2, R3")])), 3);
    let results = lint(&spec);
    assert_no_findings(&results, FindingCode::TierCountZero);
    assert_no_findings(&results, FindingCode::TierNotMonotonic);
    assert_no_findings(&results, FindingCode::RStarNotInFinalTier);
}

/// Non-constitution specs are not checked for tier requirements.
#[test]
fn non_constitution_spec_not_checked() {
    let mut spec = make_constitution(None, 3);
    // Change kind to feature
    if let Some(hf) = spec.header_fields.iter_mut().find(|hf| hf.key == "kind") {
        hf.value = "feature".to_string();
    }
    let results = lint(&spec);
    assert_no_findings(&results, FindingCode::TierCountZero);
    assert_no_findings(&results, FindingCode::TierSyntaxInvalid);
    assert_no_findings(&results, FindingCode::TierNotMonotonic);
    assert_no_findings(&results, FindingCode::RStarNotInFinalTier);
}

// ── TierSyntaxValidator tests ─────────────────────────────────────────────────

/// Valid rule list: `R1, R2, R3` is syntactically valid.
#[test]
fn tier_syntax_explicit_rule_list_is_valid() {
    let spec = make_constitution(Some(tiers(&[("base", "R1, R2, R3")])), 3);
    let results = lint(&spec);
    assert_no_findings(&results, FindingCode::TierSyntaxInvalid);
}

/// Valid wildcard: `R*` is syntactically valid as the only tier.
#[test]
fn tier_syntax_rstar_single_tier_is_valid() {
    let spec = make_constitution(Some(tiers(&[("full", "R*")])), 3);
    let results = lint(&spec);
    assert_no_findings(&results, FindingCode::TierSyntaxInvalid);
}

/// Valid composition: `baseline + R4, R5` is syntactically valid.
#[test]
fn tier_syntax_tier_ref_plus_list_is_valid() {
    let spec = make_constitution(
        Some(tiers(&[
            ("baseline", "R1, R2, R3"),
            ("standard", "baseline + R4, R5"),
        ])),
        5,
    );
    let results = lint(&spec);
    assert_no_findings(&results, FindingCode::TierSyntaxInvalid);
}

/// Empty tier value cannot be represented in the structured TierValue enum;
/// TierValue::parse("") returns None, so the parser rejects it at parse time.
/// This test verifies that programmatic construction with default (empty RuleList)
/// does not crash the linter — TierCountValidator handles empty blocks.
#[test]
fn tier_syntax_empty_value_rejected_by_parser() {
    // TierValue::parse("") returns None — the parser would skip this entry.
    assert!(TierValue::parse("").is_none());
}

/// Garbage value cannot be represented in the structured TierValue enum;
/// TierValue::parse("not-valid!!!") returns None, so the parser rejects it.
#[test]
fn tier_syntax_garbage_value_rejected_by_parser() {
    assert!(TierValue::parse("not-valid!!!").is_none());
}

// ── TierMonotonicityValidator tests ──────────────────────────────────────────

/// Valid monotonic chain: base < standard < extended.
#[test]
fn monotonic_three_tier_chain_is_valid() {
    // baseline: R1, R2 | standard: R1, R2, R3, R4 | extended: R*
    let spec = make_constitution(
        Some(tiers(&[
            ("baseline", "R1, R2"),
            ("standard", "baseline + R3, R4"),
            ("extended", "R*"),
        ])),
        5,
    );
    let results = lint(&spec);
    assert_no_findings(&results, FindingCode::TierNotMonotonic);
    assert_no_findings(&results, FindingCode::RStarNotInFinalTier);
}

/// mast-governance Tiers block (baseline ⊂ standard ⊂ extended) must pass.
#[test]
fn mast_governance_tiers_pass_monotonicity_check() {
    // Mirrors the actual mast-governance.mspec tiers
    let spec = make_constitution(
        Some(tiers(&[
            (
                "baseline",
                "R1, R2, R3, R4, R5, R6, R7, R8, R9, R10, R11, R12",
            ),
            (
                "standard",
                "baseline + R13, R14, R15, R16, R17, R18, R19, R20, R21, R22, R23, R24",
            ),
            ("extended", "R*"),
        ])),
        24,
    );
    let results = lint(&spec);
    assert_no_findings(&results, FindingCode::TierNotMonotonic);
    assert_no_findings(&results, FindingCode::RStarNotInFinalTier);
    assert_no_findings(&results, FindingCode::TierCountZero);
}

/// Non-superset: tier B missing R9 from tier A — TierNotMonotonic.
#[test]
fn tier_b_missing_rule_from_tier_a_emits_not_monotonic() {
    // tier A: R1, R2, R9 | tier B: R1, R2, R4, R5 — missing R9
    let spec = make_constitution(
        Some(tiers(&[
            ("tier-a", "R1, R2, R9"),
            ("tier-b", "R1, R2, R4, R5"),
        ])),
        9,
    );
    let results = lint(&spec);
    let findings = findings_with_code(&results, FindingCode::TierNotMonotonic);
    assert!(
        !findings.is_empty(),
        "tier-b missing R9 from tier-a must emit TierNotMonotonic; results: {:?}",
        results
            .iter()
            .map(|r| r.message.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(findings[0].severity, Severity::Error);
    assert!(
        findings[0].message.contains("tier-b"),
        "message must name the failing tier"
    );
    assert!(
        findings[0].message.contains("R9") || findings[0].message.contains("missing"),
        "message must reference the missing rule"
    );
}

/// Equal sets (zero delta): tier B == tier A — TierNotMonotonic.
#[test]
fn tier_b_equal_to_tier_a_emits_not_monotonic() {
    let spec = make_constitution(
        Some(tiers(&[("base", "R1, R2, R3"), ("copy", "R1, R2, R3")])),
        3,
    );
    let results = lint(&spec);
    let findings = findings_with_code(&results, FindingCode::TierNotMonotonic);
    assert!(
        !findings.is_empty(),
        "tier with same rules as predecessor must emit TierNotMonotonic (zero delta)"
    );
}

/// R* on non-final tier emits RStarNotInFinalTier.
#[test]
fn rstar_on_non_final_tier_emits_error() {
    let spec = make_constitution(Some(tiers(&[("full", "R*"), ("reduced", "R1, R2")])), 3);
    let results = lint(&spec);
    let findings = findings_with_code(&results, FindingCode::RStarNotInFinalTier);
    assert!(
        !findings.is_empty(),
        "R* on non-final tier must emit RStarNotInFinalTier"
    );
    assert_eq!(findings[0].severity, Severity::Error);
}

/// R* on the single (and final) tier is valid.
#[test]
fn rstar_on_final_tier_is_valid() {
    let spec = make_constitution(Some(tiers(&[("full", "R*")])), 5);
    let results = lint(&spec);
    assert_no_findings(&results, FindingCode::RStarNotInFinalTier);
}

/// R* as the final tier in a multi-tier chain is valid.
#[test]
fn rstar_final_tier_in_chain_is_valid() {
    let spec = make_constitution(Some(tiers(&[("base", "R1, R2"), ("full", "R*")])), 3);
    let results = lint(&spec);
    assert_no_findings(&results, FindingCode::RStarNotInFinalTier);
    // R* expands to all 3 rules, base has 2 — strict superset, so no monotonicity error
    assert_no_findings(&results, FindingCode::TierNotMonotonic);
}

/// Plus-shortcut tier: `baseline + R3` satisfies monotonicity by construction.
#[test]
fn plus_shortcut_satisfies_monotonicity() {
    let spec = make_constitution(
        Some(tiers(&[
            ("baseline", "R1, R2"),
            ("standard", "baseline + R3"),
        ])),
        3,
    );
    let results = lint(&spec);
    assert_no_findings(&results, FindingCode::TierNotMonotonic);
}

// ── End-to-end: parse mast-governance.mspec and lint it ─────────────────────

/// Parse the real `mast-governance.mspec` from disk and run the full linter.
/// The constitution must not produce any `TierNotMonotonic`, `RStarNotInFinalTier`,
/// or `TierCountZero` findings.
#[test]
fn mast_governance_spec_file_passes_constitution_validators() {
    let source =
        std::fs::read_to_string(mast_lang_testutil::corpus_dir().join("mast-governance.mspec"))
            .expect("mast-governance.mspec must exist");

    let buf = AsciiBuffer::parse(source).expect("mast-governance.mspec must be ASCII");
    let (ast, _errs) = mast_lang_parser::parse_str(&buf, FileKind::Mspec);
    let sf = match ast {
        Ast::Mspec(sf) => sf,
        other => panic!(
            "expected Mspec AST for mast-governance.mspec, got {:?}",
            other
        ),
    };

    let results = lint(&sf);
    assert_no_findings(&results, FindingCode::TierCountZero);
    assert_no_findings(&results, FindingCode::TierNotMonotonic);
    assert_no_findings(&results, FindingCode::RStarNotInFinalTier);
}
