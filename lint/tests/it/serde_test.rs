/// M4: `Serialize` derive on `mast_lint::Result`, `mast_lint::LinkError`, and
/// the schema types (`Severity`, `FieldDef`, `FieldType`, `Cardinality`,
/// `Schema`).
///
/// Per `synthesis-notes.md` §1.7 (Move 1), lint and schema types need
/// `Serialize` so downstream milestones (M5 store/inspect record collapse,
/// M19 `TextRow` trait pair) can call `serde_json::to_value(...)` instead of
/// hand-shaping JSON. **M4 is purely additive** — these tests assert the
/// wire shape is stable, but no CLI consumer is migrated yet (the hand-rolled
/// `serde_json::json!({...})` block at `rust/cli/src/lint.rs:182-211` stays
/// until M19).
///
/// JSON shape choices, documented at the top of the respective `lib.rs`:
///   * `Severity` serializes as bare lowercase strings (`"info"`, `"warning"`,
///     `"error"`) matching the strings produced by both Go's
///     `cli/lint.go:32-37` `jsonResult.severity` and the existing
///     `mast_store::LoadIssue.severity` stringification at
///     `rust/store/src/lib.rs:175-179`.
///   * `Result` mirrors Go's wire shape from `cli/lint.go:32-37`:
///     `{ "severity": ..., "message": ..., "line": ..., "spec": ...(omitempty) }`
///     with `spec_id` renamed to `spec` and empty strings skipped.
///   * `LinkError` is internal-only; uses camelCase for stylistic consistency
///     with the rest of the workspace.
///   * `FieldType` uses kebab-case (`"text"`, `"spec-ref"`, `"spec-constraint"`)
///     to match the parser tokens in extension schemas.
///   * `Cardinality` lowercase (`"single"` / `"multiple"`).
///   * `FieldDef` and `Schema` use camelCase for stylistic consistency.
use mast_lang_ast::Pos;
use mast_lint::{LinkError, Result, Severity};
use mast_lint_schema::{Cardinality, FieldDef, FieldType, Schema};
use serde_json::{json, to_value};

// ── Severity ─────────────────────────────────────────────────────────────────

#[test]
fn severity_emits_lowercase_strings() {
    // Round-trip through serde_json so the test exercises the actual
    // `Serialize` impl, not just our manual stringification.
    assert_eq!(
        serde_json::to_string(&Severity::Info).expect("Info to_string"),
        "\"info\""
    );
    assert_eq!(
        serde_json::to_string(&Severity::Warning).expect("Warning to_string"),
        "\"warning\""
    );
    assert_eq!(
        serde_json::to_string(&Severity::Error).expect("Error to_string"),
        "\"error\""
    );

    // Confirm the bare-string shape matches what `to_value` projects.
    assert_eq!(to_value(Severity::Info).unwrap(), json!("info"));
    assert_eq!(to_value(Severity::Warning).unwrap(), json!("warning"));
    assert_eq!(to_value(Severity::Error).unwrap(), json!("error"));
}

// ── Result ───────────────────────────────────────────────────────────────────

#[test]
fn result_serializes_with_correct_keys() {
    // Linker finding (no `file`, only `spec_id` → renamed to `spec`).
    // M10: code is `FindingCode::default()` (Unknown(empty), skipped on wire).
    let r = Result {
        severity: Severity::Warning,
        code: mast_lint::FindingCode::default(),
        message: "ref/target overlap: foo".to_string(),
        pos: Pos { line: 15, col: 1 },
        file: String::new(),
        spec_id: mast_lang_ast::SpecId::from("custom-headers"),
        ..Result::default()
    };
    let v = to_value(&r).expect("Result serializes");
    assert_eq!(
        v,
        json!({
            "severity": "warning",
            "message": "ref/target overlap: foo",
            "pos": { "line": 15, "col": 1 },
            "spec": "custom-headers"
        })
    );

    // Confirm keys: severity / message / pos / spec; no file, no code.
    let obj = v.as_object().expect("object");
    assert!(!obj.contains_key("file"));
    assert!(!obj.contains_key("code"));
    assert!(!obj.contains_key("specId"));
    assert!(obj.contains_key("spec"));
}

#[test]
fn result_per_file_finding_uses_file_not_spec() {
    // Per-file finding (set `file`, leave `spec_id` empty).
    // M10: code is the typed `Schema(SchemaCode::EmptyText)` variant; wire
    // bytes still emit `"schema/empty-text"`.
    let r = Result {
        severity: Severity::Error,
        code: mast_lint::FindingCode::Schema(mast_lint::SchemaCode::EmptyText),
        message: "field \"title\" requires a non-empty text value".to_string(),
        pos: Pos { line: 3, col: 1 },
        file: "/tmp/t.mspec".to_string(),
        spec_id: mast_lang_ast::SpecId::default(),
        ..Result::default()
    };
    let v = to_value(&r).expect("Result serializes");
    assert_eq!(
        v,
        json!({
            "severity": "error",
            "code": "schema/empty-text",
            "message": "field \"title\" requires a non-empty text value",
            "pos": { "line": 3, "col": 1 },
            "file": "/tmp/t.mspec"
        })
    );
    let obj = v.as_object().expect("object");
    assert!(!obj.contains_key("spec"));
    assert!(!obj.contains_key("spec_id"));
}

#[test]
fn result_empty_strings_are_skipped() {
    let r = Result {
        severity: Severity::Error,
        code: mast_lint::FindingCode::default(),
        message: "msg".to_string(),
        pos: Pos { line: 1, col: 1 },
        file: String::new(),
        spec_id: mast_lang_ast::SpecId::default(),
        ..Result::default()
    };
    let v = to_value(&r).expect("Result serializes");
    let obj = v.as_object().expect("object");
    // Required fields present.
    assert!(obj.contains_key("severity"));
    assert!(obj.contains_key("message"));
    assert!(obj.contains_key("pos"));
    // Optional empty strings skipped.
    assert!(!obj.contains_key("code"));
    assert!(!obj.contains_key("file"));
    assert!(!obj.contains_key("spec"));
}

// ── LinkError ────────────────────────────────────────────────────────────────

#[test]
fn link_error_serializes() {
    // M10: LinkError gained a `code: FindingCode` field. The Serialize derive
    // emits it as a bare camelCase key carrying the wire string.
    let le = LinkError {
        spec_id: mast_lang_ast::SpecId::from("alpha"),
        line: 12,
        severity: Severity::Error,
        code: mast_lint::FindingCode::UndeclaredImport,
        message: "missing dependency: beta".to_string(),
        range: mast_lint::Range::default(),
        hint: None,
    };
    let v = to_value(&le).expect("LinkError serializes");
    assert_eq!(
        v,
        json!({
            "specId": "alpha",
            "line": 12,
            "severity": "error",
            "code": "undeclared-import",
            "message": "missing dependency: beta"
        })
    );
}

#[test]
fn link_error_graph_level_finding_serializes() {
    // Graph-level finding (no spec_id, line=0).
    let le = LinkError {
        spec_id: mast_lang_ast::SpecId::default(),
        line: 0,
        severity: Severity::Error,
        code: mast_lint::FindingCode::CycleDetected,
        message: "import cycle: a -> b -> a".to_string(),
        range: mast_lint::Range::default(),
        hint: None,
    };
    let v = to_value(&le).expect("LinkError serializes");
    assert_eq!(
        v,
        json!({
            "specId": "",
            "line": 0,
            "severity": "error",
            "code": "cycle-detected",
            "message": "import cycle: a -> b -> a"
        })
    );
}

// ── Schema types ─────────────────────────────────────────────────────────────

#[test]
fn field_type_emits_kebab_case() {
    assert_eq!(to_value(FieldType::Text).unwrap(), json!("text"));
    assert_eq!(to_value(FieldType::Integer).unwrap(), json!("integer"));
    assert_eq!(to_value(FieldType::Enum).unwrap(), json!("enum"));
    assert_eq!(to_value(FieldType::SpecRef).unwrap(), json!("spec-ref"));
    assert_eq!(
        to_value(FieldType::SpecConstraint).unwrap(),
        json!("spec-constraint")
    );
}

#[test]
fn cardinality_emits_lowercase() {
    assert_eq!(to_value(Cardinality::Single).unwrap(), json!("single"));
    assert_eq!(to_value(Cardinality::Multiple).unwrap(), json!("multiple"));
}

#[test]
fn field_def_serializes_with_camelcase() {
    let fd = FieldDef {
        name: "owner".to_string(),
        field_type: FieldType::Enum,
        required: true,
        cardinality: Cardinality::Single,
        enum_values: vec!["alice".to_string(), "bob".to_string()],
        when: None,
    };
    let v = to_value(&fd).expect("FieldDef serializes");
    assert_eq!(
        v,
        json!({
            "name": "owner",
            "fieldType": "enum",
            "required": true,
            "cardinality": "single",
            "enumValues": ["alice", "bob"]
        })
    );
}

#[test]
fn schema_serializes_core_and_extension() {
    let s = Schema {
        core: vec![FieldDef {
            name: "lang".to_string(),
            field_type: FieldType::Enum,
            required: true,
            cardinality: Cardinality::Single,
            enum_values: vec!["mast/2".to_string(), "mast/2".to_string()],
            when: None,
        }],
        extension: vec![],
        ..Default::default()
    };
    let v = to_value(&s).expect("Schema serializes");
    let obj = v.as_object().expect("object");
    assert!(obj.contains_key("core"));
    assert!(obj.contains_key("extension"));
    assert_eq!(
        obj["core"][0],
        json!({
            "name": "lang",
            "fieldType": "enum",
            "required": true,
            "cardinality": "single",
            "enumValues": ["mast/2", "mast/2"]
        })
    );
    assert_eq!(obj["extension"], json!([]));
}

// ── Byte-parity vs Go oracle ────────────────────────────────────────────────

/// Byte-parity test against Go's `mast lint check --format json` for a known
/// repo finding. Reconstructs the equivalent `mast_lint::Result` in Rust,
/// projects to the Go wire shape via `serde_json::to_value`, and compares
/// keys + values byte-for-byte.
///
/// This locks in the M4 invariant that the `Serialize` derive can produce
/// the same JSON shape Go's hand-rolled `cli/lint.go:32-37` `jsonResult`
/// produces, *should* a future consumer (M19 TextRow trait pair) want to
/// migrate the hand-rolled CLI code at `rust/cli/src/lint.rs:182-211` to
/// `to_value`. Until M19, this test is documentation: it proves the door is
/// open.
///
/// The Go wire shape is intentionally narrower than `Result`'s full Serialize
/// output (no `pos.col`, no `file`, no `code`). The test reshapes the
/// projection to match Go's keys exactly.
#[test]
fn result_byte_parity_against_go_lint_check_shape() {
    // Reconstructed from `mast lint check --format json . | jq '.[0]'` in
    // the worktree corpus on 2026-04-25 (a stable warning that has held for
    // multiple iterations: ref/target overlap on lang/parser/parser.go in
    // custom-headers spec, line 15).
    let r = Result {
        severity: Severity::Warning,
        code: mast_lint::FindingCode::RefTargetOverlap,
        message: "ref/target overlap: \"lang/parser/parser.go\" is targeted by [custom-headers lang-parser lang-sci] and referenced by [core spec-access]".to_string(),
        pos: Pos { line: 15, col: 0 }, // Go only emits `line`; col is stripped.
        file: String::new(),
        spec_id: mast_lang_ast::SpecId::from("custom-headers"),
        ..Result::default()
    };

    // Project to Go's wire shape (severity, message, line, spec).
    let v = to_value(&r).expect("Result serializes");
    let obj = v.as_object().expect("object");
    let go_shape = json!({
        "severity": obj["severity"],
        "message": obj["message"],
        "line": obj["pos"]["line"],
        "spec": obj["spec"],
    });

    // Expected Go output (captured from `mast lint check --format json .`).
    let expected = json!({
        "severity": "warning",
        "message": "ref/target overlap: \"lang/parser/parser.go\" is targeted by [custom-headers lang-parser lang-sci] and referenced by [core spec-access]",
        "line": 15,
        "spec": "custom-headers",
    });

    assert_eq!(go_shape, expected);
}

// ── M10 / synthesis-notes.md §1.2 + §2 Move 4 + §8.1 ────────────────────────
//
// `FindingCode` enum (closed vocab + §8.1 `Unknown(String)` escape hatch),
// `SchemaCode` enum (closed 22-variant), and the round-trip discipline that
// preserves byte-parity with Go's wire strings on the `code` field.

use mast_lint::{FindingCode, SchemaCode};
use std::str::FromStr;

#[test]
fn schema_code_emits_wire_string_for_every_variant() {
    // Every variant must Display to its exact Go wire string (R13 byte parity).
    let cases: &[(SchemaCode, &str)] = &[
        (SchemaCode::EmptyElement, "schema/empty-element"),
        (SchemaCode::EmptyText, "schema/empty-text"),
        (SchemaCode::InvalidInteger, "schema/invalid-integer"),
        (SchemaCode::InvalidEnum, "schema/invalid-enum"),
        (SchemaCode::InvalidSpecRef, "schema/invalid-spec-ref"),
        (
            SchemaCode::InvalidSpecConstraint,
            "schema/invalid-spec-constraint",
        ),
        (SchemaCode::NoExtension, "schema/no-extension"),
        (SchemaCode::DuplicateField, "schema/duplicate-field"),
        (SchemaCode::CoreKeyCollision, "schema/core-key-collision"),
        (SchemaCode::MalformedLine, "schema/malformed-line"),
        (SchemaCode::OrphanAttribute, "schema/orphan-attribute"),
        (SchemaCode::BadIndent, "schema/bad-indent"),
        (SchemaCode::UnknownAttribute, "schema/unknown-attribute"),
        (SchemaCode::IoError, "schema/io-error"),
        (SchemaCode::MissingType, "schema/missing-type"),
        (SchemaCode::UnknownType, "schema/unknown-type"),
        (SchemaCode::MissingRequired, "schema/missing-required"),
        (SchemaCode::InvalidRequired, "schema/invalid-required"),
        (SchemaCode::InvalidCardinality, "schema/invalid-cardinality"),
        (SchemaCode::MissingValues, "schema/missing-values"),
        (SchemaCode::InvalidValues, "schema/invalid-values"),
        (SchemaCode::UnexpectedValues, "schema/unexpected-values"),
    ];
    for (code, wire) in cases {
        assert_eq!(code.to_string(), *wire, "Display mismatch on {code:?}");
        assert_eq!(code.as_str(), *wire, "as_str mismatch on {code:?}");
        // Round-trip via serde_json::to_value — the manual Serialize impl
        // forwards to as_str so the JSON shape is the bare wire string.
        assert_eq!(
            to_value(code).unwrap(),
            json!(*wire),
            "Serialize mismatch on {code:?}"
        );
        // FromStr is the inverse.
        assert_eq!(
            SchemaCode::from_str(wire).expect("known SchemaCode parses"),
            *code,
            "FromStr mismatch on {wire}"
        );
    }
}

#[test]
fn schema_code_from_str_rejects_unknown() {
    let res = SchemaCode::from_str("schema/never-emitted");
    assert!(res.is_err(), "unknown schema/* must error");
    assert_eq!(
        format!("{}", res.unwrap_err()),
        "unknown schema code: \"schema/never-emitted\""
    );
}

#[test]
fn finding_code_round_trips_via_display_fromstr() {
    // For every closed variant, Display→FromStr→Display must be the identity.
    // This is the M1/M6 pattern: the wire string is the canonical id.
    let codes: &[FindingCode] = &[
        FindingCode::Schema(SchemaCode::EmptyText),
        FindingCode::DuplicateHeaderField,
        FindingCode::MissingRequiredField,
        FindingCode::MissingRequiredExtensionField,
        FindingCode::ExtensionKeyNotLowercase,
        FindingCode::UnknownExtensionField,
        FindingCode::EmptyBlock,
        FindingCode::InvalidBoundaryDirection,
        FindingCode::DuplicateDefine,
        FindingCode::WeaselWord,
        FindingCode::OpenMarker,
        FindingCode::MissingRule,
        FindingCode::UnresolvedPlaceholder,
        FindingCode::RationaleKey,
        FindingCode::NewSpecMissingOpenMarkers,
        FindingCode::MissingRuleStatusChip,
        FindingCode::InvalidRuleStatus,
        FindingCode::NewRuleHasAnchors,
        FindingCode::ImplementedRuleMissingAnchor,
        FindingCode::UndeclaredRuleAnchor,
        FindingCode::NewSpecHasActiveRule,
        FindingCode::DuplicateSymbol,
        FindingCode::DefineUsesFileRef,
        FindingCode::ExportNotDefined,
        FindingCode::NonPositiveRuleId,
        FindingCode::DuplicateRuleId,
        FindingCode::UnresolvedInvariantPlaceholder,
        FindingCode::ExtendsSelfReference,
        FindingCode::ExtendsDuplicatesDepends,
        FindingCode::ReservedKeyBadSuffix,
        FindingCode::DuplicateReservedKey,
        FindingCode::SuccessCriterionNotFalsifiable,
        FindingCode::ConditionalGivenSuggestWhen,
        FindingCode::MustWithStyleLanguage,
        FindingCode::EmptyCite,
        FindingCode::SelfCite,
        FindingCode::DuplicateCite,
        FindingCode::UnnamedCite,
        FindingCode::FileIo,
        FindingCode::UndeclaredImport,
        FindingCode::ExtendsUnknownSpec,
        FindingCode::UnresolvedSpecRef,
        FindingCode::UnresolvedSpecConstraint,
        FindingCode::SpecConstraintVersionMismatch,
        FindingCode::UnresolvedReference,
        FindingCode::TargetConflict,
        FindingCode::RefTargetOverlap,
        FindingCode::DefineShadowsImport,
        FindingCode::FileRefPathMissing,
        FindingCode::FileRefMethodNotFound,
        FindingCode::FileRefIoError,
        FindingCode::CycleDetected,
        FindingCode::DuplicateSpecId,
        FindingCode::SpecFileNotAllowed,
        FindingCode::CiteUnknownTarget,
        FindingCode::CiteMissingLock,
        FindingCode::CiteUnknownPrefix,
        FindingCode::CiteStalePin,
        FindingCode::CiteNeedsReack,
        FindingCode::CiteDanglingPin,
    ];
    for code in codes {
        let wire = code.to_string();
        let parsed = FindingCode::from_str(&wire).expect("Infallible round-trip");
        assert_eq!(*code, parsed, "round-trip mismatch on {code:?}");
        assert_eq!(parsed.to_string(), wire, "Display reflexivity on {code:?}");
        // Round-trip through serde Serialize as the bare wire string.
        assert_eq!(
            to_value(code).unwrap(),
            json!(wire),
            "Serialize bare-string mismatch on {code:?}"
        );
    }
}

#[test]
fn finding_code_unknown_preserves_literal() {
    // §8.1 escape hatch: an unknown wire string must round-trip verbatim.
    // Mirrors `direction_unknown_preserves_literal` (M1) and
    // `lifecycle_unknown_preserves_literal` (M6).
    let parsed = FindingCode::from_str("not-a-known-code").expect("FromStr is Infallible");
    assert_eq!(parsed, FindingCode::Unknown("not-a-known-code".to_string()));
    assert_eq!(parsed.to_string(), "not-a-known-code");
    // schema/* unknown also routes to Unknown(literal) — preserves byte parity
    // even if Go grows a new schema code we haven't enumerated.
    let parsed2 = FindingCode::from_str("schema/future-code").unwrap();
    assert_eq!(
        parsed2,
        FindingCode::Unknown("schema/future-code".to_string())
    );
    assert_eq!(parsed2.to_string(), "schema/future-code");
    // Empty string is the §8.1 sentinel for "no code"; serializes as skipped.
    let empty = FindingCode::default();
    assert!(empty.is_empty());
    assert_eq!(empty.to_string(), "");
}

#[test]
fn finding_code_schema_variant_forwards_to_schema_code_wire_string() {
    // The Schema(...) variant must emit identical wire bytes to a freestanding
    // SchemaCode so a CLI consumer can match either shape interchangeably.
    let code = FindingCode::Schema(SchemaCode::InvalidSpecConstraint);
    assert_eq!(code.to_string(), "schema/invalid-spec-constraint");
    assert_eq!(
        to_value(&code).unwrap(),
        json!("schema/invalid-spec-constraint")
    );
}

#[test]
fn finding_code_is_dependency_suppressible_only_for_target_overlap_kinds() {
    // The load-bearing M10 invariant: only the two known dep-suppressible
    // kinds opt in. Adding a new one is a single-arm change here and the
    // suppression post-pass picks it up structurally.
    assert!(FindingCode::TargetConflict.is_dependency_suppressible());
    assert!(FindingCode::RefTargetOverlap.is_dependency_suppressible());
    // Spot-check the non-suppressible kinds.
    for code in &[
        FindingCode::CycleDetected,
        FindingCode::UndeclaredImport,
        FindingCode::WeaselWord,
        FindingCode::Schema(SchemaCode::EmptyText),
    ] {
        assert!(
            !code.is_dependency_suppressible(),
            "{code:?} must NOT opt in"
        );
    }
}

#[test]
fn finding_code_default_serialize_skips_field() {
    // §8.1 sentinel default: when `code` is `Unknown(empty)` the
    // `skip_serializing_if = "FindingCode::is_empty"` predicate must drop it
    // from the wire so we match Go's omitempty behavior.
    let r = Result {
        severity: Severity::Error,
        code: FindingCode::default(), // Unknown(empty)
        message: "msg".to_string(),
        pos: Pos { line: 1, col: 1 },
        file: String::new(),
        spec_id: mast_lang_ast::SpecId::default(),
        ..Result::default()
    };
    let v = to_value(&r).unwrap();
    let obj = v.as_object().unwrap();
    assert!(!obj.contains_key("code"), "default code must skip");
}

#[test]
fn link_error_includes_code_field_in_serialize() {
    // Confirm M10's new `code` field appears as a camelCase key with the
    // wire string. (LinkError has no Go JSON counterpart; this is for
    // tooling/test-introspection only — the CLI projects to `Result` first.)
    let le = LinkError {
        spec_id: mast_lang_ast::SpecId::from("alpha"),
        line: 7,
        severity: Severity::Warning,
        code: FindingCode::TargetConflict,
        message: "target conflict".to_string(),
        range: mast_lint::Range::default(),
        hint: None,
    };
    let v = to_value(&le).unwrap();
    assert_eq!(v["code"], json!("target-conflict"));
    assert_eq!(v["severity"], json!("warning"));
    assert_eq!(v["line"], json!(7));
    assert_eq!(v["specId"], json!("alpha"));
}
