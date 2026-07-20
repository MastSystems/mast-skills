use mast_lang_ast::{file_ref_path, is_core_header_key};
/// R2: lang/ast — field-for-field parity with Go's ast package.
///
/// Tests verify that every public field and function on SpecFile, Rule,
/// Constraint, and friends compiles and behaves identically to the Go
/// originals. Field existence is proven by construction; function behavior
/// is proven by value assertions.
use mast_lang_ast::{
    BoundaryEntry, CiteEntry, Constraint, DefineEntry, Dependency, Direction, ExportEntry,
    HeaderField, OpenMarker, Pos, ProseValue, RefEntry, Rule, RuleSegment, SegmentKind, SpecFile,
    CORE_HEADER_KEYS,
};

// ── CORE_HEADER_KEYS ──────────────────────────────────────────────────────────

#[test]
fn core_header_keys_count_and_order() {
    assert_eq!(
        CORE_HEADER_KEYS,
        &["lang", "spec", "title", "status", "version", "extends"]
    );
}

// ── is_core_header_key ────────────────────────────────────────────────────────

#[test]
fn is_core_header_key_recognizes_all_six() {
    for key in ["lang", "spec", "title", "status", "version", "extends"] {
        assert!(is_core_header_key(key), "{key} must be a core key");
    }
}

#[test]
fn is_core_header_key_rejects_extension_keys() {
    for key in ["owner", "reviewer", "team", "arbitrary"] {
        assert!(!is_core_header_key(key), "{key} must not be a core key");
    }
}

// ── file_ref_path ─────────────────────────────────────────────────────────────

#[test]
fn file_ref_path_strips_prefix_and_hash_fragment() {
    assert_eq!(
        file_ref_path("@file=grammar/spec.ebnf#Symbol"),
        "grammar/spec.ebnf"
    );
}

#[test]
fn file_ref_path_strips_colon_fragment() {
    assert_eq!(
        file_ref_path("@file=src/handler.go:HandleRequest"),
        "src/handler.go"
    );
}

#[test]
fn file_ref_path_no_prefix_passthrough() {
    assert_eq!(file_ref_path("grammar/spec.ebnf"), "grammar/spec.ebnf");
}

#[test]
fn file_ref_path_hash_wins_over_colon() {
    // '#' found first → colon suffix inside fragment name is not stripped
    assert_eq!(file_ref_path("@file=foo.go#Sym:Method"), "foo.go");
}

// ── Pos ───────────────────────────────────────────────────────────────────────

#[test]
fn pos_default_is_zero() {
    let p = Pos::default();
    assert_eq!(p.line, 0);
    assert_eq!(p.col, 0);
}

#[test]
fn pos_equality() {
    let a = Pos { line: 3, col: 7 };
    let b = Pos { line: 3, col: 7 };
    assert_eq!(a, b);
}

// ── SpecFile field-for-field coverage ─────────────────────────────────────────
// Construct a SpecFile exercising every field; compilation alone proves parity.

#[test]
fn spec_file_all_fields_constructible() {
    let sf = SpecFile {
        header_fields: vec![HeaderField {
            key: "lang".to_string(),
            value: "mast/2".to_string(),
            pos: Pos { line: 1, col: 1 },
            multiline: false,
            key_range: mast_lang_ast::Range::default(),
        }],
        lang: "mast/2".to_string(),
        spec_id: mast_lang_ast::SpecId::from("example"),
        spec_title: "Example Spec".to_string(),
        status: mast_lang_ast::Lifecycle::Pending,
        version: Some(1),
        extends: Some(mast_lang_ast::ExtendsClause {
            spec_id: mast_lang_ast::SpecId::from("base"),
            min_version: Some(2),
            pos: Pos { line: 6, col: 1 },
        }),
        references: vec![RefEntry {
            symbol: "parser".to_string(),
            file_ref: "@file=parser.go".to_string(),
            method: String::new(),
            pos: Pos { line: 8, col: 3 },
            ..Default::default()
        }],
        uses: vec![],
        targets: vec![],
        deps: vec![Dependency {
            spec_id: mast_lang_ast::SpecId::from("lexer"),
            min_version: 1,
            pos: Pos { line: 12, col: 3 },
            ..Default::default()
        }],
        exports: vec![ExportEntry {
            name: "Token".to_string(),
            pos: Pos { line: 15, col: 3 },
            ..Default::default()
        }],
        exports_pos: Some(Pos { line: 14, col: 1 }),
        defines: vec![DefineEntry {
            name: "token".to_string(),
            value: "@file=token.go".to_string(),
            pos: Pos { line: 21, col: 3 },
            multiline: false,
            name_range: mast_lang_ast::Range::default(),
        }],
        boundary: vec![BoundaryEntry {
            direction: Direction::In,
            text: "raw source text".to_string(),
            pos: Pos { line: 24, col: 3 },
            multiline: false,
            ..Default::default()
        }],
        rules: vec![],
        invariant_entries: vec![mast_lang_ast::Invariant {
            id: mast_lang_ast::InvariantId {
                n: 1,
                name: Some("single-source".to_string()),
            },
            status: mast_lang_ast::Lifecycle::Active,
            text: vec![RuleSegment::text("always holds", 0)],
            multiline: false,
            constraints: vec![],
            pos: Pos { line: 26, col: 1 },
        }],
        compliance: vec![mast_lang_ast::ComplianceBlock {
            constitution: "mast-governance".to_string(),
            attr: mast_lang_ast::ComplianceAttr::MarchEnforcement {
                tier: "baseline".to_string(),
                certified: vec![mast_lang_ast::RuleId::new(1), mast_lang_ast::RuleId::new(2)],
                pending: vec![mast_lang_ast::RuleId::new(3)],
                waived: vec![(mast_lang_ast::RuleId::new(4), "delegated".to_string())],
            },
            pos: Pos { line: 27, col: 1 },
        }],
        lang_pos: Pos { line: 1, col: 1 },
        spec_id_pos: Pos { line: 2, col: 1 },
        status_pos: Pos { line: 3, col: 1 },
        version_pos: Pos { line: 4, col: 1 },
        references_pos: Pos { line: 7, col: 1 },
        targets_pos: Pos::default(),
        depends_pos: Pos { line: 11, col: 1 },
        define_pos: Pos { line: 20, col: 1 },
        boundary_pos: Pos { line: 23, col: 1 },
        tiers: None,
    };

    assert_eq!(sf.lang, "mast/2");
    assert_eq!(sf.spec_id, "example");
    assert_eq!(sf.version, Some(1));
    let ext = sf.extends.as_ref().expect("extends set");
    assert_eq!(ext.spec_id, "base");
    assert!(sf.exports_pos.is_some());
    assert_eq!(sf.exports.len(), 1);
    assert_eq!(sf.invariant_entries.len(), 1);
    assert_eq!(sf.invariant_entries[0].id.n, 1);
    assert_eq!(sf.compliance.len(), 1);
    assert_eq!(sf.compliance[0].constitution, "mast-governance");
    assert_eq!(
        sf.invariant_entries[0].id.name.as_deref(),
        Some("single-source")
    );
    assert_eq!(sf.references.len(), 1);
    assert_eq!(sf.deps.len(), 1);
}

// ── Rule field-for-field coverage ─────────────────────────────────────────────

#[test]
fn rule_all_fields_constructible() {
    let r = Rule {
        rule_id: mast_lang_ast::RuleId::new(5),
        name_suffix: Some("named".to_string()),
        rule_id_pos: Pos { line: 10, col: 6 },
        rule_id_range: mast_lang_ast::Range::default(),
        rule_status: mast_lang_ast::Lifecycle::Active,
        anchors: vec!["impl".to_string()],
        bindings: vec![mast_lang_ast::RuleBinding::Component(
            mast_lang_ast::ComponentBinding {
                domain: "store".to_string(),
                component: "Corpus".to_string(),
                port: Some("load".to_string()),
                pos: Pos { line: 10, col: 12 },
            },
        )],
        rule_stat_pos: Pos { line: 10, col: 10 },
        cites: vec![CiteEntry {
            spec_id: "core".to_string(),
            rule_id: 3,
            target: mast_lang_ast::CiteTarget::Rule,
            pos: Pos { line: 10, col: 20 },
        }],
        cites_pos: Some(Pos { line: 10, col: 15 }),
        given: vec![RuleSegment::text("a request arrives", 1)],
        given_pos: Pos { line: 11, col: 3 },
        when: vec![RuleSegment::placeholder("cache", 1)],
        when_pos: Pos { line: 12, col: 3 },
        then: vec![],
        then_pos: Pos { line: 13, col: 3 },
        constraints: vec![Constraint {
            key: "timeout".to_string(),
            value: vec![RuleSegment::text("30s", 0)],
            normative: mast_lang_ast::Normative::Must,
            multiline: false,
            pos: Pos { line: 14, col: 5 },
            ..Default::default()
        }],
        open_markers: vec![OpenMarker {
            value: "implement cache layer".to_string(),
            pos: Pos { line: 15, col: 5 },
        }],
    };

    assert_eq!(r.rule_id, 5);
    assert_eq!(r.rule_status, mast_lang_ast::Lifecycle::Active);
    assert_eq!(r.anchors, ["impl"]);
    assert_eq!(r.bindings.len(), 1);
    match &r.bindings[0] {
        mast_lang_ast::RuleBinding::Component(c) => {
            assert_eq!(c.domain, "store");
            assert_eq!(c.component, "Corpus");
            assert_eq!(c.port.as_deref(), Some("load"));
        }
        other => panic!("expected Component binding, got {other:?}"),
    }
    assert_eq!(r.cites.len(), 1);
    assert_eq!(r.cites[0].spec_id, "core");
    assert_eq!(r.cites[0].rule_id, 3);
    assert_eq!(r.cites_pos, Some(Pos { line: 10, col: 15 }));
    assert_eq!(r.given.len(), 1);
    assert_eq!(r.when.len(), 1);
    assert!(r.then.is_empty());
    assert_eq!(r.constraints.len(), 1);
    assert_eq!(r.constraints[0].normative, mast_lang_ast::Normative::Must);
    assert_eq!(r.open_markers.len(), 1);
}

// ── CiteEntry field-for-field coverage ───────────────────────────────────────

#[test]
fn cite_entry_all_fields_constructible() {
    let e = CiteEntry {
        spec_id: "lang-parser".to_string(),
        rule_id: 7,
        target: mast_lang_ast::CiteTarget::Rule,
        pos: Pos { line: 5, col: 12 },
    };
    assert_eq!(e.spec_id, "lang-parser");
    assert_eq!(e.rule_id, 7);
    assert_eq!(e.pos, Pos { line: 5, col: 12 });
}

#[test]
fn cite_entry_default_is_zero() {
    let e = CiteEntry::default();
    assert!(e.spec_id.is_empty());
    assert_eq!(e.rule_id, 0);
    assert_eq!(e.pos, Pos::default());
}

#[test]
fn rule_cites_absent_when_empty() {
    let r = Rule::default();
    assert!(r.cites.is_empty());
    assert!(r.cites_pos.is_none());
}

// ── Direction enum ────────────────────────────────────────────────────────────

#[test]
fn direction_variants_exist() {
    let _in = Direction::In;
    let _out = Direction::Out;
    assert_ne!(Direction::In, Direction::Out);
}

// ── SegmentKind enum ──────────────────────────────────────────────────────────

#[test]
fn segment_kind_variants_exist() {
    let _t = SegmentKind::Text;
    let _p = SegmentKind::Placeholder;
    assert_ne!(SegmentKind::Text, SegmentKind::Placeholder);
}

// ── Constraint multiline flag ─────────────────────────────────────────────────

#[test]
fn constraint_multiline_flag() {
    let c = Constraint {
        key: "body".to_string(),
        value: vec![RuleSegment::text("line one\nline two\n", 0)],
        normative: mast_lang_ast::Normative::None,
        multiline: true,
        pos: Pos::default(),
        ..Default::default()
    };
    assert!(c.multiline);
}

// ── SpecKind (`lint-kind-dispatch` R1–R3) ─────────────────────────────────────

#[cfg(test)]
mod spec_kind_tests {
    use mast_lang_ast::{HeaderField, Pos, SpecKind};

    fn make_fields(key: &str, value: &str) -> Vec<HeaderField> {
        vec![HeaderField {
            key: key.to_string(),
            value: value.to_string(),
            pos: Pos::default(),
            multiline: false,
            key_range: mast_lang_ast::Range::default(),
        }]
    }

    // R2: from_spec — absent key → Unset
    #[test]
    fn from_spec_absent_returns_unset() {
        let fields: Vec<HeaderField> = vec![];
        assert_eq!(SpecKind::from_spec(&fields), SpecKind::Unset);
    }

    // R2: from_spec — empty value → Unset
    #[test]
    fn from_spec_empty_value_returns_unset() {
        let fields = make_fields("kind", "");
        assert_eq!(SpecKind::from_spec(&fields), SpecKind::Unset);
    }

    // R2: from_spec — whitespace-only value → Unset
    #[test]
    fn from_spec_whitespace_value_returns_unset() {
        let fields = make_fields("kind", "   ");
        assert_eq!(SpecKind::from_spec(&fields), SpecKind::Unset);
    }

    // R2: from_spec — known values
    #[test]
    fn from_spec_known_values() {
        assert_eq!(
            SpecKind::from_spec(&make_fields("kind", "feature")),
            SpecKind::Feature
        );
        assert_eq!(
            SpecKind::from_spec(&make_fields("kind", "constitution")),
            SpecKind::Constitution
        );
        assert_eq!(
            SpecKind::from_spec(&make_fields("kind", "workflow")),
            SpecKind::Workflow
        );
        assert_eq!(
            SpecKind::from_spec(&make_fields("kind", "component")),
            SpecKind::Component
        );
    }

    // R2: from_spec — unrecognized value → Unknown(literal)
    #[test]
    fn from_spec_unknown_value_preserves_literal() {
        let k = SpecKind::from_spec(&make_fields("kind", "gadget"));
        assert_eq!(k, SpecKind::Unknown("gadget".to_string()));
    }

    // R3: effective — Unset maps to Feature
    #[test]
    fn effective_unset_returns_feature() {
        assert_eq!(SpecKind::Unset.effective(), SpecKind::Feature);
    }

    // R3: effective — all other variants return themselves
    #[test]
    fn effective_identity_for_known_variants() {
        assert_eq!(SpecKind::Feature.effective(), SpecKind::Feature);
        assert_eq!(SpecKind::Constitution.effective(), SpecKind::Constitution);
        assert_eq!(SpecKind::Workflow.effective(), SpecKind::Workflow);
        assert_eq!(SpecKind::Component.effective(), SpecKind::Component);
        assert_eq!(
            SpecKind::Unknown("bad".to_string()).effective(),
            SpecKind::Unknown("bad".to_string())
        );
    }

    // R1: six variants exist and derive Debug + Clone + PartialEq + Eq + Hash
    #[test]
    fn spec_kind_derives_debug_clone_partialeq_eq_hash() {
        use std::collections::HashSet;
        let mut set = HashSet::new();
        set.insert(SpecKind::Feature);
        set.insert(SpecKind::Constitution);
        set.insert(SpecKind::Workflow);
        set.insert(SpecKind::Component);
        set.insert(SpecKind::Unset);
        set.insert(SpecKind::Unknown("x".to_string()));
        assert_eq!(set.len(), 6);
        // Clone works
        let k = SpecKind::Feature.clone();
        assert_eq!(k, SpecKind::Feature);
        // Debug works
        let _ = format!("{:?}", SpecKind::Constitution);
    }
}

// ── ProseValue closed-sum exhaustiveness (lang-ast R12) ───────────────────────
//
// This test exhaustively matches every variant of `ProseValue` via
// `DefineEntry::prose_value()` and `BoundaryEntry::prose_value()`.
// If a third variant is ever added to `ProseValue`, this match will fail
// to compile — enforcing the compile-fail exhaustiveness law.

#[test]
fn prose_value_define_inline() {
    let e = DefineEntry {
        name: "k".to_string(),
        value: "single line".to_string(),
        multiline: false,
        ..Default::default()
    };
    match e.prose_value() {
        ProseValue::Inline(s) => assert_eq!(s, "single line"),
        ProseValue::PipeBlock(_) => panic!("expected Inline"),
    }
}

#[test]
fn prose_value_define_pipe_block() {
    let e = DefineEntry {
        name: "k".to_string(),
        value: "line one\nline two".to_string(),
        multiline: true,
        ..Default::default()
    };
    match e.prose_value() {
        ProseValue::Inline(_) => panic!("expected PipeBlock"),
        ProseValue::PipeBlock(s) => assert_eq!(s, "line one\nline two"),
    }
}

#[test]
fn prose_value_boundary_inline() {
    let e = BoundaryEntry {
        text: "single line".to_string(),
        multiline: false,
        ..Default::default()
    };
    match e.prose_value() {
        ProseValue::Inline(s) => assert_eq!(s, "single line"),
        ProseValue::PipeBlock(_) => panic!("expected Inline"),
    }
}

#[test]
fn prose_value_boundary_pipe_block() {
    let e = BoundaryEntry {
        text: "line one\nline two".to_string(),
        multiline: true,
        ..Default::default()
    };
    match e.prose_value() {
        ProseValue::Inline(_) => panic!("expected PipeBlock"),
        ProseValue::PipeBlock(s) => assert_eq!(s, "line one\nline two"),
    }
}
