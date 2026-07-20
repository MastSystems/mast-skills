//! Format-stable `Deserialize` round-trip for the `SpecFile` AST tree.
//!
//! CARD F6-pre: `mast_lang_ast::SpecFile` (and the whole reachable type tree)
//! gained a `Deserialize` path so a JSON-serialized `SpecFile` can be reparsed.
//! Some fields are LOSSY on the wire — `Constraint.value` and `Invariant.text`
//! are `Vec<RuleSegment>` flattened to a single string by `render_segments`, so
//! deserialization reconstructs them as ONE `RuleSegment::Text { value, gap: 0 }`.
//! That reconstruction is *format-stable*: the formatter re-emits identical
//! bytes because `render_segments(&[Text{value, gap:0}])` returns the string
//! verbatim. This test pins exactly that law:
//!
//! ```text
//! format(deserialize(serialize(sf))) == format(sf)   (byte-for-byte)
//! ```
//!
//! This test lives in `lang/format/` (not `lang/ast/`) because it needs BOTH
//! the `mast_lang_ast` `Deserialize` impl AND `mast_lang_format::format`, and
//! `lang/format` depends on `lang/ast` (not vice-versa).

use mast_lang_ast::{
    AsciiBuffer, Ast, ComplianceAttr, ComplianceBlock, Constraint, Invariant, InvariantId,
    Lifecycle, MspecCert, Normative, Pos, Rule, RuleId, RuleSegment, SpecFile, TierEntry,
    TierValue, TiersBlock,
};
use mast_lang_format::format;
use mast_lang_parser::parse;

/// Serialize → deserialize → assert the formatter re-emits byte-identical text.
fn assert_format_stable(sf: SpecFile) {
    let json = serde_json::to_string(&sf).expect("SpecFile serializes");
    let reparsed: SpecFile =
        serde_json::from_str(&json).expect("SpecFile deserializes from its own JSON");
    assert_eq!(
        format(&Ast::Mspec(reparsed)),
        format(&Ast::Mspec(sf)),
        "format(deserialize(serialize(sf))) must byte-match format(sf)"
    );
}

/// Parse real `.mspec` source into a `SpecFile`, asserting no parse errors so
/// the round-trip operates on a structurally complete AST.
fn parse_spec(src: &str) -> SpecFile {
    let buf = AsciiBuffer::parse(src.to_string()).expect("fixture is ASCII");
    let (sf, errs) = parse(&buf);
    assert!(errs.is_empty(), "fixture parsed with errors: {errs:?}");
    sf
}

#[test]
fn roundtrip_minimal_spec() {
    let sf = parse_spec(
        "lang: mast/2\n\
         spec: minimal\n\
         status: active\n\
         version: 1\n",
    );
    assert_format_stable(sf);
}

#[test]
fn roundtrip_payload_rich_spec_from_source() {
    // A payload-rich spec exercised through the real parser: preamble blocks,
    // a rule with normative constraints, a `success.*` dotted key, Given/When/
    // Then, and an `Invariants`-style inline invariant constraint.
    let sf = parse_spec(
        "lang: mast/2
spec: payload-rich
title: Payload rich
status: active
version: 3
extends: parent >= 2

References
  $oracle @file=cmd/mast

Depends on
  core >= 2

Exports
  Token

Define
  term_a: a description

Boundary
  in: an HTTP request arrives
  out: a response leaves

Rule R1.load-once [active]
  Given a {request} arrives
  When the cache is cold
  Then the {value} is computed
    MUST timeout: 30s
    SHOULD success.parses: the parser accepts it
",
    );
    assert_format_stable(sf);
}

/// Directly-constructed payload covering the blocks the parser path above does
/// not surface as ergonomically: a `Tiers` block, an `Invariants` (rules-
/// section invariant) entry, and a `Compliance` block. The lossy `Constraint`
/// and `Invariant.text` fields are deliberately exercised here.
#[test]
fn roundtrip_constructed_tiers_invariants_compliance() {
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: "constructed".into(),
        spec_title: "Constructed payload".to_string(),
        status: Lifecycle::Active,
        version: Some(1),
        tiers: Some(TiersBlock {
            entries: vec![
                TierEntry {
                    name: "baseline".to_string(),
                    value: TierValue::Wildcard,
                    pos: Pos::default(),
                },
                TierEntry {
                    name: "advanced".to_string(),
                    value: TierValue::Additive {
                        base_tier: "baseline".to_string(),
                        extra_rules: vec![7],
                    },
                    pos: Pos::default(),
                },
            ],
            pos: Pos::default(),
        }),
        rules: vec![Rule {
            rule_id: RuleId::new(1),
            rule_status: Lifecycle::Active,
            given: vec![RuleSegment::text("a precondition holds", 0)],
            then: vec![RuleSegment::text("the outcome follows", 0)],
            constraints: vec![Constraint {
                key: "invariant.single_source".to_string(),
                value: vec![RuleSegment::text("one home for every concept", 0)],
                normative: Normative::Must,
                multiline: false,
                ..Default::default()
            }],
            ..Default::default()
        }],
        invariant_entries: vec![Invariant {
            id: InvariantId {
                n: 1,
                name: Some("single-source".to_string()),
            },
            status: Lifecycle::Active,
            text: vec![RuleSegment::text("every concept has exactly one home", 0)],
            multiline: false,
            constraints: vec![Constraint {
                key: "success.holds".to_string(),
                value: vec![RuleSegment::text("the assertion is upheld", 0)],
                normative: Normative::Should,
                multiline: false,
                ..Default::default()
            }],
            pos: Pos::default(),
        }],
        compliance: vec![ComplianceBlock {
            constitution: "mast-governance".to_string(),
            attr: ComplianceAttr::MspecCertification(MspecCert::PerRule {
                certified: vec![RuleId::new(1)],
                pending: vec![],
                waived: vec![],
            }),
            pos: Pos::default(),
        }],
        ..Default::default()
    };
    assert_format_stable(sf);
}

/// `Compliance: yes` shorthand (`MspecCert::All`) survives the wire round-trip:
/// it serializes as `{"certified":"yes"}` and must deserialize back to `All`.
#[test]
fn roundtrip_compliance_certify_yes() {
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: "certify-yes".into(),
        spec_title: "Certify yes".to_string(),
        status: Lifecycle::Active,
        version: Some(1),
        rules: vec![Rule {
            rule_id: RuleId::new(1),
            rule_status: Lifecycle::Active,
            given: vec![RuleSegment::text("g", 0)],
            then: vec![RuleSegment::text("t", 0)],
            ..Default::default()
        }],
        compliance: vec![ComplianceBlock {
            constitution: "mast-governance".to_string(),
            attr: ComplianceAttr::MspecCertification(MspecCert::All),
            pos: Pos::default(),
        }],
        ..Default::default()
    };
    // The `All` variant must survive the JSON round-trip exactly (not just be
    // format-stable) since the formatter renders `certify` shorthand.
    let json = serde_json::to_string(&sf).unwrap();
    let reparsed: SpecFile = serde_json::from_str(&json).unwrap();
    assert!(matches!(
        reparsed.compliance[0].attr,
        ComplianceAttr::MspecCertification(MspecCert::All)
    ));
    assert_format_stable(sf);
}

/// Every spec in the project's own corpus must round-trip format-stably.
#[test]
fn roundtrip_corpus_specs() {
    let root = mast_lang_testutil::workspace_root();
    let specs_dir = root.join("specs");
    let entries = std::fs::read_dir(&specs_dir).expect("read specs/ dir");
    let mut checked = 0usize;
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("mspec") {
            continue;
        }
        let src = std::fs::read_to_string(&path).expect("read spec file");
        let buf = match AsciiBuffer::parse(src) {
            Ok(b) => b,
            Err(_) => continue, // non-ASCII corpus file: out of scope here
        };
        let (sf, errs) = parse(&buf);
        if !errs.is_empty() {
            continue; // skip files the parser flags; round-trip targets clean ASTs
        }
        assert_format_stable(sf);
        checked += 1;
    }
    assert!(
        checked > 0,
        "expected to round-trip at least one corpus spec"
    );
}
