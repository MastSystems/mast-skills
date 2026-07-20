/// R11: lint/schema — core schema, field types, and lookup.
use mast_lang_ast::Pos;
use mast_lint_schema::{
    core_schema, is_core, validate, Cardinality, FieldType, SchemaCode, Severity,
};

#[test]
fn severity_order() {
    assert!(
        Severity::Info < Severity::Warning,
        "Info must be less than Warning"
    );
    assert!(
        Severity::Warning < Severity::Error,
        "Warning must be less than Error"
    );
    assert!(
        Severity::Info < Severity::Error,
        "Info must be less than Error"
    );
}

#[test]
fn core_schema_has_six_fields() {
    let s = core_schema();
    assert_eq!(s.core.len(), 6, "expected 6 core fields");
    // mast/3 Phase 4a: the built-in `attached_to` extension field is retired.
    // Attachment derives from `uses { component:X } from <domain>` imports;
    // `core_schema()` declares no built-in extension fields.
    assert_eq!(
        s.extension.len(),
        0,
        "expected no built-in extension fields"
    );
}

#[test]
fn core_schema_field_names() {
    let s = core_schema();
    let names: Vec<&str> = s.core.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["lang", "spec", "title", "status", "version", "extends"]
    );
}

#[test]
fn core_schema_field_types() {
    let s = core_schema();
    assert_eq!(s.core[0].field_type, FieldType::Enum); // lang
    assert_eq!(s.core[1].field_type, FieldType::Text); // spec
    assert_eq!(s.core[2].field_type, FieldType::Text); // title
    assert_eq!(s.core[3].field_type, FieldType::Enum); // status
    assert_eq!(s.core[4].field_type, FieldType::Integer); // version
    assert_eq!(s.core[5].field_type, FieldType::SpecConstraint); // extends
}

#[test]
fn core_schema_required_fields() {
    let s = core_schema();
    // mast/3 PR6c: `lang`, `version`, and `extends` are OPTIONAL core fields;
    // `spec`, `title`, and `status` remain required.
    for f in &s.core {
        match f.name.as_str() {
            "lang" | "version" | "extends" => {
                assert!(!f.required, "{} should be optional", f.name)
            }
            _ => assert!(f.required, "{} should be required", f.name),
        }
    }
}

#[test]
fn core_schema_cardinalities_are_single() {
    let s = core_schema();
    for f in &s.core {
        assert_eq!(
            f.cardinality,
            Cardinality::Single,
            "{} should be Single",
            f.name
        );
    }
}

#[test]
fn lang_enum_values_admit_mast2_and_march_signatures() {
    // Per `custom-headers` R2 / `lang-march` R20 custom_headers_amendment:
    // the `lang` enum admits the three signatures `mast/2`, `march/1`, and
    // `march-types/1`. Per-extension enforcement (which signature is legal
    // in which file extension) is a separate validator.
    let s = core_schema();
    let lang = &s.core[0];
    assert_eq!(
        lang.enum_values,
        ["mast/2", "march/1", "march-types/1"],
        "lang must admit mast/2 (.mspec), march/1 (.march), and march-types/1 (.mtypes)",
    );
}

#[test]
fn lang_enum_accepts_all_three_signatures() {
    let s = core_schema();
    let lang = &s.core[0];
    let pos = Pos { line: 1, col: 1 };
    for value in ["mast/2", "march/1", "march-types/1"] {
        let results = validate("lang", value, pos.clone(), lang);
        assert!(
            results.is_empty(),
            "expected {value:?} to pass the lang enum check, got {results:?}",
        );
    }
}

#[test]
fn lang_enum_rejects_unknown_signature() {
    let s = core_schema();
    let lang = &s.core[0];
    let pos = Pos { line: 1, col: 1 };
    let results = validate("lang", "bogus/1", pos, lang);
    assert_eq!(
        results.len(),
        1,
        "expected exactly one finding for an unknown signature, got {results:?}",
    );
    assert_eq!(results[0].code, SchemaCode::InvalidEnum);
    assert_eq!(results[0].severity, Severity::Error);
}

#[test]
fn status_enum_values() {
    let s = core_schema();
    let status = &s.core[3];
    assert_eq!(
        status.enum_values,
        ["draft", "pending", "queued", "active", "amended", "retired"]
    );
}

#[test]
fn lookup_core_field() {
    let s = core_schema();
    let (f, is_core) = s.lookup("lang").unwrap();
    assert_eq!(f.name, "lang");
    assert!(is_core);
}

#[test]
fn lookup_missing_returns_none() {
    let s = core_schema();
    assert!(s.lookup("unknown").is_none());
}

#[test]
fn lookup_core_wins_over_extension() {
    use mast_lint_schema::{FieldDef, Schema};
    let s = Schema {
        core: vec![FieldDef {
            name: "lang".to_string(),
            field_type: FieldType::Enum,
            required: true,
            cardinality: Cardinality::Single,
            enum_values: vec!["mast/2".to_string()],
            when: None,
        }],
        extension: vec![FieldDef {
            name: "lang".to_string(), // collision: core wins
            field_type: FieldType::Text,
            required: false,
            cardinality: Cardinality::Single,
            enum_values: vec![],
            when: None,
        }],
        ..Default::default()
    };
    let (f, is_core) = s.lookup("lang").unwrap();
    assert!(is_core, "core must win on collision");
    assert_eq!(f.field_type, FieldType::Enum, "core's Enum type must win");
}

#[test]
fn is_core_recognizes_all_six_keys() {
    for key in ["lang", "spec", "title", "status", "version", "extends"] {
        assert!(is_core(key), "{key} should be a core key");
    }
}

#[test]
fn is_core_rejects_unknown_keys() {
    for key in ["owner", "reviewer", "arbitrary"] {
        assert!(!is_core(key), "{key} should not be a core key");
    }
}

// ── WhenClause (`lint-kind-dispatch` R12–R13) ─────────────────────────────────

#[cfg(test)]
mod when_clause_tests {
    use mast_lint_schema::{Cardinality, FieldDef, FieldType, WhenClause};

    // R12: WhenClause carries field and value strings.
    #[test]
    fn when_clause_fields_are_accessible() {
        let w = WhenClause {
            field: "kind".to_string(),
            value: "constitution".to_string(),
        };
        assert_eq!(w.field, "kind");
        assert_eq!(w.value, "constitution");
    }

    // WhenClause derives Debug, Clone, PartialEq, Eq.
    #[test]
    fn when_clause_derives_debug_clone_partialeq_eq() {
        let w1 = WhenClause {
            field: "kind".to_string(),
            value: "constitution".to_string(),
        };
        let w2 = w1.clone();
        assert_eq!(w1, w2);
        // Debug
        let _ = format!("{:?}", w1);
    }

    // FieldDef.when is None by default (core schema fields).
    #[test]
    fn field_def_when_is_none_in_core_schema() {
        let schema = mast_lint_schema::core_schema();
        for f in &schema.core {
            assert!(
                f.when.is_none(),
                "core field {:?} should have no when clause",
                f.name
            );
        }
        for f in &schema.extension {
            assert!(
                f.when.is_none(),
                "extension field {:?} should have no when clause",
                f.name
            );
        }
    }

    // FieldDef.when can be set to Some(WhenClause).
    #[test]
    fn field_def_with_when_clause() {
        let f = FieldDef {
            name: "tiers".to_string(),
            field_type: FieldType::Text,
            required: true,
            cardinality: Cardinality::Single,
            enum_values: vec![],
            when: Some(WhenClause {
                field: "kind".to_string(),
                value: "constitution".to_string(),
            }),
        };
        let w = f.when.as_ref().expect("when should be Some");
        assert_eq!(w.field, "kind");
        assert_eq!(w.value, "constitution");
    }

    // WhenClause serializes to camelCase JSON keys.
    #[test]
    fn when_clause_serializes_camel_case() {
        let w = WhenClause {
            field: "kind".to_string(),
            value: "constitution".to_string(),
        };
        let json = serde_json::to_string(&w).expect("serialize WhenClause");
        assert!(json.contains("\"field\""), "field key in JSON: {json}");
        assert!(json.contains("\"value\""), "value key in JSON: {json}");
        assert!(json.contains("\"kind\""), "field value in JSON: {json}");
        assert!(
            json.contains("\"constitution\""),
            "value value in JSON: {json}"
        );
    }

    // FieldDef with when=None omits the `when` key in JSON.
    #[test]
    fn field_def_when_none_omitted_from_json() {
        let f = FieldDef {
            name: "owner".to_string(),
            field_type: FieldType::Text,
            required: false,
            cardinality: Cardinality::Single,
            enum_values: vec![],
            when: None,
        };
        let json = serde_json::to_string(&f).expect("serialize FieldDef");
        assert!(
            !json.contains("\"when\""),
            "when=None should be omitted from JSON: {json}"
        );
    }
}
