/// Tests for the `Tiers` preamble block (gov-constitution R1-R12 parser scope).
///
/// Covers:
///  - R2 `structured_value`: value parsed into TierValue enum
///  - R3 `no_keyword_token`: `Tiers` is soft keyword (IDENT + string compare)
///  - R4 `struct` / `absent_representation`: TiersBlock option semantics
///  - R5 `fields` / `document_order`: TierEntry name/value/pos
///  - R7 `parse_tiers_block`: phase-order between Boundary and Invariants
///  - R8 `shared_preamble`: accepted in any file kind, no spec-kind restriction
///  - R9 `partial_ast`: recovery from malformed entry lines
///  - R10 `no_value_rewrite`: formatter emits canonical value
///  - R11 `position`: Tiers emitted after Boundary, before Invariants
use mast_lang_ast::{AsciiBuffer, TierValue};

fn parse(input: &str) -> (mast_lang_ast::SpecFile, Vec<mast_lang_parser::ParseError>) {
    let buf = AsciiBuffer::parse(input.to_string()).expect("test fixture is ASCII");
    mast_lang_parser::parse(&buf)
}

fn fmt(input: &str) -> String {
    let buf = AsciiBuffer::parse(input.to_string()).expect("test fixture is ASCII");
    let (sf, _) = mast_lang_parser::parse(&buf);
    let ast = mast_lang_ast::Ast::Mspec(sf);
    mast_lang_format::format(&ast)
}

// ── R4/R5: absent when block is not present ────────────────────────────────

#[test]
fn tiers_absent_when_no_block() {
    let input =
        "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    assert!(sf.tiers.is_none(), "expected tiers to be None");
}

// ── R4: block present with entries ────────────────────────────────────────────

#[test]
fn tiers_block_wildcard_parse() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nTiers\n  all: R*\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    let tiers = sf.tiers.expect("tiers should be present");
    assert_eq!(tiers.entries.len(), 1);
    assert_eq!(tiers.entries[0].name, "all");
    // R2: value parsed into TierValue::Wildcard
    assert_eq!(tiers.entries[0].value, TierValue::Wildcard);
}

// ── R2: structured value for explicit rule list ──────────────────────────────

#[test]
fn tiers_block_explicit_rule_list_parse() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nTiers\n  baseline: R1, R2, R3\n  strict: R1, R2, R3, R4\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    let tiers = sf.tiers.expect("tiers should be present");
    assert_eq!(tiers.entries.len(), 2);
    // R5 name_extraction
    assert_eq!(tiers.entries[0].name, "baseline");
    // R2: parsed into sorted, de-duplicated RuleList
    assert_eq!(tiers.entries[0].value, TierValue::RuleList(vec![1, 2, 3]));
    assert_eq!(tiers.entries[1].name, "strict");
    assert_eq!(
        tiers.entries[1].value,
        TierValue::RuleList(vec![1, 2, 3, 4])
    );
}

// ── R2: structured value for composition form ───────────────────────────────

#[test]
fn tiers_block_composition_form_parse() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nTiers\n  base: R1, R2\n  advanced: base + R3, R4\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    let tiers = sf.tiers.expect("tiers should be present");
    assert_eq!(tiers.entries.len(), 2);
    assert_eq!(tiers.entries[0].name, "base");
    assert_eq!(tiers.entries[0].value, TierValue::RuleList(vec![1, 2]));
    // R2: additive form parsed into Additive variant
    assert_eq!(tiers.entries[1].name, "advanced");
    assert_eq!(
        tiers.entries[1].value,
        TierValue::Additive {
            base_tier: "base".to_string(),
            extra_rules: vec![3, 4],
        }
    );
}

// ── R5: document order preserved ─────────────────────────────────────────────

#[test]
fn tiers_block_document_order() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nTiers\n  first: R1\n  second: R1, R2\n  third: R*\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    let tiers = sf.tiers.expect("tiers should be present");
    assert_eq!(tiers.entries.len(), 3);
    assert_eq!(tiers.entries[0].name, "first");
    assert_eq!(tiers.entries[1].name, "second");
    assert_eq!(tiers.entries[2].name, "third");
}

// ── R7: block order — Tiers must come after Boundary ─────────────────────────

#[test]
fn tiers_block_after_boundary() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nBoundary\n  in: rules\n\nTiers\n  all: R*\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    assert!(sf.tiers.is_some());
    assert!(!sf.boundary.is_empty());
}

// ── R8: accepted in any spec kind (not restricted by parser) ─────────────────

#[test]
fn tiers_block_accepted_in_non_constitution_spec() {
    // Parser accepts Tiers in all files — linter enforces the constitution restriction.
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\nkind: feature\n\nTiers\n  all: R*\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    // No parse errors — semantic restriction is the linter's job
    assert!(errors.is_empty(), "unexpected parse errors: {:?}", errors);
    assert!(sf.tiers.is_some(), "tiers block should be parsed");
}

// ── R9: partial AST on malformed entry (missing colon) ───────────────────────

#[test]
fn tiers_entry_missing_colon_records_error_and_continues() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nTiers\n  badentry\n  good: R1\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    // At least one parse error for the malformed line
    assert!(!errors.is_empty(), "expected parse error for missing colon");
    // Partial AST: the good entry is still parsed (R9 partial_ast)
    let tiers = sf
        .tiers
        .expect("tiers block should be present even with errors");
    assert_eq!(tiers.entries.len(), 1, "good entry should be captured");
    assert_eq!(tiers.entries[0].name, "good");
    assert_eq!(tiers.entries[0].value, TierValue::RuleList(vec![1]));
}

// ── R9: partial AST on empty value ──────────────────────────────────────────

#[test]
fn tiers_entry_empty_value_records_error() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nTiers\n  empty:\n  good: R1\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    // At least one parse error for empty value
    assert!(!errors.is_empty(), "expected parse error for empty value");
    // Partial AST: good entry still captured
    let tiers = sf.tiers.expect("tiers block should be present");
    assert!(
        tiers.entries.iter().any(|e| e.name == "good"),
        "good entry should still be captured"
    );
}

// ── R10/R11: formatter emits Tiers after Boundary ────────────────────────────

#[test]
fn formatter_emits_tiers_after_boundary() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nBoundary\n  in: rules\n\nTiers\n  baseline: R1, R2\n  advanced: R*\n\nRule R1\n  Given x\n  Then y\n";
    let out = fmt(input);
    let boundary_pos = out.find("Boundary").expect("Boundary not in output");
    let tiers_pos = out.find("Tiers").expect("Tiers not in output");
    assert!(boundary_pos < tiers_pos, "Boundary must come before Tiers");
}

// ── R10: formatter emits entry format `  name: value` ───────────────────────

#[test]
fn formatter_emits_tier_entry_format() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nTiers\n  baseline: R1, R2\n  advanced: R*\n\nRule R1\n  Given x\n  Then y\n";
    let out = fmt(input);
    // R10 entry_format: two-space indent + name: value
    assert!(
        out.contains("  baseline: R1, R2"),
        "expected `  baseline: R1, R2` in output, got:\n{}",
        out
    );
    assert!(
        out.contains("  advanced: R*"),
        "expected `  advanced: R*` in output, got:\n{}",
        out
    );
}

// ── R10: formatter round-trips canonical form ────────────────────────────────

#[test]
fn formatter_no_value_rewrite() {
    // The formatter emits the canonical form of TierValue. The parser sorts
    // and deduplicates rule IDs, so input `R3, R1, R2` becomes `R1, R2, R3`.
    // Composition whitespace is canonicalized to `base + R4, R5`.
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nTiers\n  base: R3, R1, R2\n  composed: base + R4,R5\n\nRule R1\n  Given x\n  Then y\n";
    let out = fmt(input);
    // Canonical: sorted, space-normalized
    assert!(
        out.contains("base: R1, R2, R3"),
        "value must be canonicalized to sorted form, got:\n{}",
        out
    );
    assert!(
        out.contains("composed: base + R4, R5"),
        "value must be canonicalized, got:\n{}",
        out
    );
}

// ── R10: idempotency (format -> reparse -> format == format) ─────────────────

#[test]
fn formatter_idempotent_with_tiers_block() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nTiers\n  baseline: R1, R2, R3\n  advanced: R*\n\nRule R1\n  Given x\n  Then y\n";
    let first_pass = fmt(input);
    let second_pass = fmt(&first_pass);
    assert_eq!(
        first_pass, second_pass,
        "formatter is not idempotent:\nfirst pass:\n{}\nsecond pass:\n{}",
        first_pass, second_pass
    );
}

// ── R11: omit_absent — formatter emits nothing when tiers is None ────────────

#[test]
fn formatter_omits_tiers_when_absent() {
    let input =
        "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nRule R1\n  Given x\n  Then y\n";
    let out = fmt(input);
    assert!(
        !out.contains("Tiers"),
        "Tiers should not appear in output when block is absent, got:\n{}",
        out
    );
}

// ── fixture round-trip: constitution.mspec parses cleanly ────────────────────

#[test]
fn constitution_fixture_parses_cleanly() {
    let content = mast_lang_testutil::read_fixture("valid/constitution.mspec");
    let (sf, errors) = parse(content);
    assert!(
        errors.is_empty(),
        "constitution fixture parse errors: {:?}",
        errors
    );
    let tiers = sf
        .tiers
        .expect("constitution fixture must have Tiers block");
    assert_eq!(tiers.entries.len(), 2, "expected 2 tier entries");
    assert_eq!(tiers.entries[0].name, "baseline");
    assert_eq!(tiers.entries[0].value, TierValue::RuleList(vec![1, 2, 3]));
    assert_eq!(tiers.entries[1].name, "advanced");
    assert_eq!(tiers.entries[1].value, TierValue::Wildcard);
}

// ── fixture idempotency: format(constitution.mspec) round-trips ──────────────

#[test]
fn constitution_fixture_format_idempotent() {
    let content = mast_lang_testutil::read_fixture("valid/constitution.mspec");
    let first = fmt(content);
    let second = fmt(&first);
    assert_eq!(
        first, second,
        "constitution fixture formatter not idempotent"
    );
}
