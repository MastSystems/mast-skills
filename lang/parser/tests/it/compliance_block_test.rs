/// Tests for the mast/3 `Compliance <constitution>` block parser (PR6a).
///
/// Covers:
///  - `.mspec` form: `Compliance <C>` + `certified: yes` -> MspecCertification{Yes}
///  - `.mspec` form: `certified: R1, R2` -> MspecCertification{Rules}
///  - `.march` form: `enforces:` + `certified:`/`pending:`/`waive:` -> MarchEnforcement
///  - waive carries a NON-OPTIONAL justification; bare `waive:` is a parse error
///  - variant selection: presence of `enforces:` -> MarchEnforcement, else MspecCertification
///  - `Compliance` is a soft keyword (IDENT + string compare), no lexer change
use mast_lang_ast::{AsciiBuffer, ComplianceAttr, MspecCert, RuleId};

fn parse(input: &str) -> (mast_lang_ast::SpecFile, Vec<mast_lang_parser::ParseError>) {
    let buf = AsciiBuffer::parse(input.to_string()).expect("test fixture is ASCII");
    mast_lang_parser::parse(&buf)
}

// ── absent ──────────────────────────────────────────────────────────────────

#[test]
fn compliance_absent_when_no_block() {
    let input =
        "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    assert!(sf.compliance.is_empty(), "expected no compliance blocks");
}

// ── (a) .mspec shorthand: certified: yes ─────────────────────────────────────

#[test]
fn compliance_mspec_certified_yes() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nCompliance mast-governance\n  certified: yes\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    assert_eq!(sf.compliance.len(), 1);
    let block = &sf.compliance[0];
    assert_eq!(block.constitution, "mast-governance");
    match &block.attr {
        ComplianceAttr::MspecCertification(cert) => {
            assert_eq!(*cert, MspecCert::All);
        }
        other => panic!("expected MspecCertification(All), got {:?}", other),
    }
}

// ── .mspec explicit list ─────────────────────────────────────────────────────

#[test]
fn compliance_mspec_certified_list() {
    let input = "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\nCompliance mast-governance\n  certified: R1, R2\n\nRule R1\n  Given x\n  Then y\n";
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    assert_eq!(sf.compliance.len(), 1);
    match &sf.compliance[0].attr {
        ComplianceAttr::MspecCertification(cert) => {
            assert_eq!(
                *cert,
                MspecCert::PerRule {
                    certified: vec![RuleId::new(1), RuleId::new(2)],
                    pending: vec![],
                    waived: vec![],
                }
            );
        }
        other => panic!("expected MspecCertification(PerRule), got {:?}", other),
    }
}

// ── R4 no_silent_drop: `certified: yes` + per-rule entries is a conflict ─────

#[test]
fn compliance_mspec_certified_yes_with_per_rule_entries_is_diagnosed() {
    // `certified: yes` (blanket) combined with explicit pending/certified/waive
    // lines would silently drop the per-rule sets onto MspecCert::All. Per
    // type-reflexes R4 no_silent_drop, the parser MUST surface a diagnostic
    // rather than discarding the conflicting input.
    let input = concat!(
        "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\n",
        "Compliance mast-governance\n",
        "  certified: yes\n",
        "  pending: R3\n",
        "  certified: R1\n\n",
        "Rule R1\n  Given x\n  Then y\n",
    );
    let (_sf, errors) = parse(input);
    assert!(
        errors.iter().any(|e| {
            let m = format!("{e}");
            m.contains("certified: yes") && m.contains("per-rule")
        }),
        "expected a conflict diagnostic for `certified: yes` + per-rule entries; got: {errors:?}"
    );
}

// ── (b) .march form with enforces + certified + pending + waive ──────────────

#[test]
fn compliance_march_enforcement_with_waive() {
    let input = concat!(
        "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\n",
        "Compliance mast-governance\n",
        "  enforces: baseline\n",
        "  certified: R1, R2\n",
        "  pending: R3\n",
        "  waive: R4 \"reason\"\n\n",
        "Rule R1\n  Given x\n  Then y\n",
    );
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    assert_eq!(sf.compliance.len(), 1);
    let block = &sf.compliance[0];
    assert_eq!(block.constitution, "mast-governance");
    match &block.attr {
        ComplianceAttr::MarchEnforcement {
            tier,
            certified,
            pending,
            waived,
        } => {
            assert_eq!(tier, "baseline");
            assert_eq!(*certified, vec![RuleId::new(1), RuleId::new(2)]);
            assert_eq!(*pending, vec![RuleId::new(3)]);
            assert_eq!(*waived, vec![(RuleId::new(4), "reason".to_string())]);
        }
        other => panic!("expected MarchEnforcement, got {:?}", other),
    }
}

// ── (c) waive WITHOUT justification is a parse error ─────────────────────────

#[test]
fn compliance_bare_waive_is_parse_error() {
    let input = concat!(
        "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\n",
        "Compliance mast-governance\n",
        "  enforces: baseline\n",
        "  waive: R4\n\n",
        "Rule R1\n  Given x\n  Then y\n",
    );
    let (_sf, errors) = parse(input);
    assert!(
        !errors.is_empty(),
        "expected a parse error for bare waive without justification"
    );
}

// ── multiple Compliance blocks (one per constitution) ────────────────────────

#[test]
fn compliance_multiple_blocks() {
    let input = concat!(
        "lang: mast/2\nspec: s\nstatus: pending\nversion: 1\n\n",
        "Compliance mast-governance\n",
        "  enforces: baseline\n",
        "  certified: R1\n",
        "Compliance data-integrity\n",
        "  enforces: strict\n",
        "  certified: R1, R2\n",
        "  pending: R3\n",
        "  waive: R4 \"delegated to manager layer\"\n\n",
        "Rule R1\n  Given x\n  Then y\n",
    );
    let (sf, errors) = parse(input);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    assert_eq!(sf.compliance.len(), 2);
    assert_eq!(sf.compliance[0].constitution, "mast-governance");
    assert_eq!(sf.compliance[1].constitution, "data-integrity");
}
