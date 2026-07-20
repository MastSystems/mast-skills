//! Per-file validator tests for gov-compliance R1–R5.
//!
//! Tests for the `Compliance <C>` block per-file validator
//! (`check_compliance_block`) and for the AST value-field utilities
//! `strip_waive_justification` and `parse_rule_id_list` still consumed by the
//! block parser. The block validator is also exercised through the full
//! `check()` pipeline via `TempProject` integration tests.

use mast_lang_ast::{parse_rule_id_list, strip_waive_justification};
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{check, check_compliance_block, FindingCode};

// ── strip_waive_justification unit tests ─────────────────────────────────────

/// R4: value with a quoted justification splits correctly.
#[test]
fn strip_justification_with_quotes() {
    let (rules, just) = strip_waive_justification("R1, R3 \"not applicable\"");
    assert_eq!(rules, "R1, R3");
    assert_eq!(just, Some("not applicable".to_string()));
}

/// R4: value without any quotes returns the original and `None`.
#[test]
fn strip_justification_none_when_no_quotes() {
    let (rules, just) = strip_waive_justification("R1, R3");
    assert_eq!(rules, "R1, R3");
    assert_eq!(just, None);
}

/// R4: empty-string justification `""` is captured (empty inner text).
#[test]
fn strip_justification_empty_string() {
    let (rules, just) = strip_waive_justification("R1 \"\"");
    assert_eq!(rules, "R1");
    assert_eq!(just, Some("".to_string()));
}

/// R4: justification with no rule IDs (just a quoted string) still parses.
#[test]
fn strip_justification_no_rules_only_quote() {
    let (rules, just) = strip_waive_justification("\"standalone justification\"");
    assert_eq!(rules, "");
    assert_eq!(just, Some("standalone justification".to_string()));
}

// ── parse_rule_id_list unit tests ────────────────────────────────────────────

/// R1: comma-separated rule IDs are parsed in order.
#[test]
fn rule_id_list_basic() {
    assert_eq!(parse_rule_id_list("R1, R3, R7"), vec![1, 3, 7]);
}

/// R1: single rule ID works.
#[test]
fn rule_id_list_single() {
    assert_eq!(parse_rule_id_list("R2"), vec![2]);
}

/// R4: justification is stripped before parsing rule IDs.
#[test]
fn rule_id_list_strips_justification() {
    assert_eq!(parse_rule_id_list("R2 \"legal exemption\""), vec![2]);
}

/// R1 empty: empty value produces empty vector.
#[test]
fn rule_id_list_empty() {
    assert_eq!(parse_rule_id_list(""), Vec::<u32>::new());
}

/// Malformed tokens (no `R` prefix, lowercase `r`) are dropped silently.
#[test]
fn rule_id_list_drops_malformed() {
    // "r2" is lowercase, "5" has no prefix — both are silently ignored.
    assert_eq!(parse_rule_id_list("R1, r2, 5"), vec![1]);
}

// ── PR6b: check_compliance_block per-file validator ──────────────────────────
//
// The new mast/3 indented `Compliance <constitution>` block on a `.mspec`
// (SpecFile.compliance). The `certified`/`pending`/`waived` rule IDs reference
// the CONSTITUTION's rules, not this spec's own rules, so the per-file
// validator does NOT check them against the enclosing spec (that is the
// linker's cross-spec `compliance_binding_check` job). The per-file validator
// only enforces structural invariants it can see locally: the constitution id
// is non-empty, and a MarchEnforcement tier is non-empty.

fn parse_mspec(src: &str) -> mast_lang_ast::SpecFile {
    let buf = mast_lang_ast::AsciiBuffer::parse(src.to_string()).expect("fixture is ASCII");
    let (sf, errs) = mast_lang_parser::parse(&buf);
    assert!(errs.is_empty(), "fixture must parse cleanly; got: {errs:?}");
    sf
}

/// Regression (the persist-layer shape): a spec declaring its own rules R1–R3
/// may certify a constitution's rules R1, R2, R12 — the certified IDs reference
/// the CONSTITUTION's rules, not the enclosing spec's, so certifying R12 (well
/// beyond this spec's own R1–R3) MUST NOT produce a per-file finding. Before the
/// fix the per-file validator wrongly checked these IDs against the enclosing
/// spec's own rule set and false-positived on persist-layer's `certified:
/// R1..R12` against mast-governance.
#[test]
fn compliance_block_certifies_constitution_rules_not_own_rules() {
    let sf = parse_mspec(concat!(
        "lang: mast/2\n",
        "spec: my-spec\n",
        "title: My Spec\n",
        "status: active\n",
        "version: 1\n",
        "Compliance mast-governance\n",
        "  certified: R1, R2, R12\n",
        "\n",
        "Rule R1 [active]\n",
        "  Given something\n",
        "  Then it holds\n",
        "    MUST a: first rule\n",
        "\n",
        "Rule R2 [active]\n",
        "  Given something\n",
        "  Then it holds\n",
        "    MUST b: second rule\n",
        "\n",
        "Rule R3 [active]\n",
        "  Given something\n",
        "  Then it holds\n",
        "    MUST c: third rule\n",
    ));
    let results = check_compliance_block(&sf);
    assert!(
        results.is_empty(),
        "certifying constitution rules (incl. R12, beyond this spec's own R1-R3) \
         must not produce a per-file finding; got: {results:?}"
    );
}

/// `certified: yes` shorthand certifies all rules — no per-ID check, no finding.
#[test]
fn compliance_block_certify_yes_ok() {
    let sf = parse_mspec(concat!(
        "lang: mast/2\n",
        "spec: my-spec\n",
        "title: My Spec\n",
        "status: active\n",
        "version: 1\n",
        "Compliance mast-governance\n",
        "  certified: yes\n",
        "\n",
        "Rule R1 [active]\n",
        "  Given something\n",
        "  Then it holds\n",
        "    MUST a: first rule\n",
    ));
    let results = check_compliance_block(&sf);
    assert!(
        results.is_empty(),
        "certified: yes must not produce a per-ID finding; got: {results:?}"
    );
}

/// A MarchEnforcement block (enforces: present) with an empty tier emits
/// ComplianceTierMissing. Built in-memory because the parser requires a tier
/// value after `enforces:`.
#[test]
fn compliance_block_march_enforcement_empty_tier_errors() {
    use mast_lang_ast::{ComplianceAttr, ComplianceBlock, Pos, SpecFile};
    let sf = SpecFile {
        compliance: vec![ComplianceBlock {
            constitution: "gov-constitution".to_string(),
            attr: ComplianceAttr::MarchEnforcement {
                tier: "  ".to_string(),
                certified: vec![],
                pending: vec![],
                waived: vec![],
            },
            pos: Pos { line: 6, col: 1 },
        }],
        ..SpecFile::default()
    };
    let results = check_compliance_block(&sf);
    assert!(
        results
            .iter()
            .any(|r| r.code == FindingCode::ComplianceTierMissing),
        "MarchEnforcement with empty tier must emit ComplianceTierMissing; got: {results:?}"
    );
}

/// An empty constitution identifier emits ComplianceConstitutionMissing.
#[test]
fn compliance_block_empty_constitution_errors() {
    use mast_lang_ast::{ComplianceAttr, ComplianceBlock, MspecCert, Pos, SpecFile};
    let sf = SpecFile {
        compliance: vec![ComplianceBlock {
            constitution: String::new(),
            attr: ComplianceAttr::MspecCertification(MspecCert::All),
            pos: Pos { line: 6, col: 1 },
        }],
        ..SpecFile::default()
    };
    let results = check_compliance_block(&sf);
    assert!(
        results
            .iter()
            .any(|r| r.code == FindingCode::ComplianceConstitutionMissing),
        "empty constitution id must emit ComplianceConstitutionMissing; got: {results:?}"
    );
}

// ── PR6c: .mspec Compliance block per-rule pending/waive (Option B) ───────────
//
// A `.mspec` may now declare per-rule certified/pending/waive states against a
// constitution (the `MspecCert::PerRule` arm). These integration tests exercise
// the full `check()` pipeline: rule existence in the constitution and the
// certified/pending/waived disjointness invariant (gov-compliance R18).

/// A minimal constitution declaring R1..R3 so per-rule existence checks have a
/// rule set to validate against.
const TRIPLE_CONST: &str = concat!(
    "lang: mast/2\nspec: triple-const\ntitle: Triple Const\n",
    "status: active\nversion: 1\nkind: constitution\n\n",
    "Tiers\n  base: R1, R2, R3\n\n",
    "Rule R1 [active]\n  Given x\n  Then y\n    MUST a: one\n\n",
    "Rule R2 [active]\n  Given x\n  Then y\n    MUST b: two\n\n",
    "Rule R3 [active]\n  Given x\n  Then y\n    MUST c: three\n",
);

/// A `.mspec` with a `Compliance` block declaring certified: R1 / pending: R2 /
/// waive: R3 "..." — all rules exist and are disjoint, so no compliance finding.
#[test]
fn integration_mspec_block_certified_pending_waive_clean() {
    let proj = TempProject::new();
    write_file(&proj.path, "triple-const.mspec", TRIPLE_CONST);
    write_file(
        &proj.path,
        "feature.mspec",
        concat!(
            "lang: mast/2\nspec: feature\ntitle: Feature\n",
            "status: active\nversion: 1\n\n",
            "Compliance triple-const\n",
            "  certified: R1\n",
            "  pending: R2\n",
            "  waive: R3 \"deferred to next release\"\n\n",
            "Rule R1 [active]\n  Given x\n  Then y\n    MUST a: one\n",
        ),
    );

    let results = check(&proj.path, None);
    let compliance: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::ComplianceUnknownRule)
        .collect();
    assert!(
        compliance.is_empty(),
        "disjoint existing certified/pending/waived rules must be clean; got: {compliance:?}"
    );
}

/// A `.mspec` block whose `pending:` lists a rule the constitution does not
/// declare (R9) must produce a ComplianceUnknownRule finding.
#[test]
fn integration_mspec_block_pending_unknown_rule_flagged() {
    let proj = TempProject::new();
    write_file(&proj.path, "triple-const.mspec", TRIPLE_CONST);
    write_file(
        &proj.path,
        "feature.mspec",
        concat!(
            "lang: mast/2\nspec: feature\ntitle: Feature\n",
            "status: active\nversion: 1\n\n",
            "Compliance triple-const\n",
            "  pending: R9\n\n",
            "Rule R1 [active]\n  Given x\n  Then y\n    MUST a: one\n",
        ),
    );

    let results = check(&proj.path, None);
    let compliance: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::ComplianceUnknownRule)
        .collect();
    assert_eq!(
        compliance.len(),
        1,
        "pending R9 (absent from constitution) must emit one ComplianceUnknownRule; got: {results:?}"
    );
}

/// A `.mspec` block listing the same rule in two states (certified AND pending)
/// must produce a disjointness ComplianceUnknownRule finding (gov-compliance R18).
#[test]
fn integration_mspec_block_overlapping_states_flagged() {
    let proj = TempProject::new();
    write_file(&proj.path, "triple-const.mspec", TRIPLE_CONST);
    write_file(
        &proj.path,
        "feature.mspec",
        concat!(
            "lang: mast/2\nspec: feature\ntitle: Feature\n",
            "status: active\nversion: 1\n\n",
            "Compliance triple-const\n",
            "  certified: R1\n",
            "  pending: R1\n\n",
            "Rule R1 [active]\n  Given x\n  Then y\n    MUST a: one\n",
        ),
    );

    let results = check(&proj.path, None);
    let overlap: Vec<_> = results
        .iter()
        .filter(|r| {
            r.code == FindingCode::ComplianceUnknownRule
                && r.message.contains("more than one state")
        })
        .collect();
    assert_eq!(
        overlap.len(),
        1,
        "R1 in both certified and pending must emit one disjointness finding; got: {results:?}"
    );
}
