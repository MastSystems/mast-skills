/// M3: `Serialize` derive on every public `mast_lang_ast` type.
///
/// Per `synthesis-notes.md` §1.7 (Move 1), AST types need `Serialize` so that
/// downstream milestones (M5 store/inspect record collapse, M19 `TextRow`
/// trait pair) can call `serde_json::to_value(...)` instead of hand-shaping
/// JSON. **M3 is purely additive** — these tests assert the wire shape is
/// stable for every public type, but no CLI consumer is migrated yet.
///
/// JSON shape choices documented at the top of `lang/ast/src/lib.rs`:
///   * camelCase field names everywhere (Go's AST is internal-only, no
///     `json:` tags; we pick a stable convention).
///   * `Direction` and `SegmentKind` serialize as bare strings, mirroring
///     Go's `type X string` shape.
use mast_lang_ast::{
    BoundaryEntry, CiteEntry, ComplianceAttr, ComponentKind, ComponentRef, ComponentTypeDecl,
    Constraint, DefineEntry, Dependency, Direction, ExportEntry, HeaderField, Lifecycle, MspecCert,
    Normative, OpenMarker, Pos, RefEntry, Rule, RuleId, RuleSegment, SegmentKind, SpecFile,
};
use serde_json::{json, to_value};

// ── Pos ──────────────────────────────────────────────────────────────────────

#[test]
fn pos_serializes_to_camelcase() {
    let p = Pos { line: 7, col: 13 };
    let v = to_value(&p).expect("Pos serializes");
    assert_eq!(v, json!({ "line": 7, "col": 13 }));
}

#[test]
fn pos_default_serializes() {
    let p = Pos::default();
    let v = to_value(&p).expect("Pos default serializes");
    assert_eq!(v, json!({ "line": 0, "col": 0 }));
}

// ── HeaderField ──────────────────────────────────────────────────────────────

#[test]
fn header_field_serializes() {
    let hf = HeaderField {
        key: "lang".into(),
        value: "mast/2".to_string(),
        pos: Pos { line: 1, col: 1 },
        ..Default::default()
    };
    let v = to_value(&hf).expect("HeaderField serializes");
    // `keyRange` is skipped on the wire when zero (the synthesized
    // default here), preserving byte-identical JSON for hand-built
    // AST nodes. Parser-built `HeaderField`s carry a non-zero range
    // and emit a `keyRange` key.
    assert_eq!(
        v,
        json!({ "key": "lang", "value": "mast/2", "pos": { "line": 1, "col": 1 } })
    );
}

// ── Direction ────────────────────────────────────────────────────────────────

#[test]
fn direction_in_serializes_as_bare_string() {
    let v = to_value(Direction::In).expect("Direction::In serializes");
    assert_eq!(v, json!("in"));
}

#[test]
fn direction_out_serializes_as_bare_string() {
    let v = to_value(Direction::Out).expect("Direction::Out serializes");
    assert_eq!(v, json!("out"));
}

#[test]
fn direction_unknown_preserves_literal() {
    // Mirrors Go's `type Direction string` — the bad literal flows through
    // the wire shape verbatim. See synthesis-notes.md §8.1.
    let v =
        to_value(Direction::Unknown("inbound".to_string())).expect("Direction::Unknown serializes");
    assert_eq!(v, json!("inbound"));
}

#[test]
fn direction_unknown_empty_string() {
    let v = to_value(Direction::Unknown(String::new())).expect("empty Unknown serializes");
    assert_eq!(v, json!(""));
}

// ── SegmentKind ──────────────────────────────────────────────────────────────

#[test]
fn segment_kind_text_serializes_lowercase() {
    let v = to_value(SegmentKind::Text).expect("SegmentKind::Text serializes");
    assert_eq!(v, json!("text"));
}

#[test]
fn segment_kind_placeholder_serializes_lowercase() {
    let v = to_value(SegmentKind::Placeholder).expect("SegmentKind::Placeholder serializes");
    assert_eq!(v, json!("placeholder"));
}

#[test]
fn component_kind_defaults_to_generic_component() {
    let kind = ComponentKind::default();
    assert_eq!(kind.as_str(), "component");
    assert!(kind.is_generic());
    assert_eq!(
        to_value(&kind).expect("ComponentKind serializes"),
        json!("component")
    );
}

#[test]
fn component_ref_serializes_as_bare_string() {
    let component_ref = ComponentRef::from("RateLimiter");
    assert_eq!(
        to_value(&component_ref).expect("ComponentRef serializes"),
        json!("RateLimiter")
    );
}

#[test]
fn component_type_decl_uses_strong_kind_name() {
    let decl = ComponentTypeDecl {
        name: ComponentKind::from("repository"),
        attrs: vec![("description".to_string(), "owns durable data".to_string())],
        pos: Pos { line: 3, col: 3 },
    };
    assert_eq!(
        to_value(&decl).expect("ComponentTypeDecl serializes"),
        json!({
            "name": "repository",
            "attrs": [["description", "owns durable data"]],
            "pos": { "line": 3, "col": 3 }
        })
    );
}

// ── BoundaryEntry (embeds Direction) ─────────────────────────────────────────

#[test]
fn boundary_entry_with_in_direction() {
    let b = BoundaryEntry {
        direction: Direction::In,
        text: "HTTP request".into(),
        pos: Pos { line: 5, col: 3 },
        multiline: false,
        ..Default::default()
    };
    let v = to_value(&b).expect("BoundaryEntry serializes");
    assert_eq!(
        v,
        json!({
            "direction": "in",
            "text": "HTTP request",
            "pos": { "line": 5, "col": 3 },
            "multiline": false
        })
    );
}

#[test]
fn boundary_entry_with_unknown_direction() {
    let b = BoundaryEntry {
        direction: Direction::Unknown("inbound".into()),
        text: "weird".into(),
        pos: Pos::default(),
        multiline: false,
        ..Default::default()
    };
    let v = to_value(&b).expect("BoundaryEntry with Unknown serializes");
    assert_eq!(
        v,
        json!({
            "direction": "inbound",
            "text": "weird",
            "pos": { "line": 0, "col": 0 },
            "multiline": false
        })
    );
}

// ── RefEntry / Dependency / ExportEntry / DefineEntry ────────────────────────

#[test]
fn ref_entry_serializes() {
    let r = RefEntry {
        symbol: "go_ast".into(),
        file_ref: "@file=lang/ast/ast.go#SpecFile".into(),
        method: "SpecFile".into(),
        pos: Pos { line: 8, col: 3 },
        ..Default::default()
    };
    let v = to_value(&r).expect("RefEntry serializes");
    assert_eq!(
        v,
        json!({
            "symbol": "go_ast",
            "fileRef": "@file=lang/ast/ast.go#SpecFile",
            "method": "SpecFile",
            "anchorKind": "code",
            "pos": { "line": 8, "col": 3 }
        })
    );
}

#[test]
fn dependency_serializes() {
    let d = Dependency {
        spec_id: "core".into(),
        min_version: 2,
        pos: Pos { line: 12, col: 3 },
        ..Default::default()
    };
    let v = to_value(&d).expect("Dependency serializes");
    assert_eq!(
        v,
        json!({
            "specId": "core",
            "minVersion": 2,
            "pos": { "line": 12, "col": 3 }
        })
    );
}

#[test]
fn export_entry_serializes() {
    let e = ExportEntry {
        name: "Token".into(),
        pos: Pos { line: 15, col: 3 },
        ..Default::default()
    };
    let v = to_value(&e).expect("ExportEntry serializes");
    assert_eq!(
        v,
        json!({ "name": "Token", "pos": { "line": 15, "col": 3 } })
    );
}

#[test]
fn define_entry_serializes() {
    let d = DefineEntry {
        name: "oracle".into(),
        value: "@file=cmd/mast".to_string(),
        pos: Pos { line: 21, col: 3 },
        multiline: false,
        ..Default::default()
    };
    let v = to_value(&d).expect("DefineEntry serializes");
    // `nameRange` is skipped on the wire when zero (default sentinel)
    // so the byte shape matches pre-`name_range` callers.
    assert_eq!(
        v,
        json!({
            "name": "oracle",
            "value": "@file=cmd/mast",
            "pos": { "line": 21, "col": 3 },
            "multiline": false
        })
    );
}

// ── RuleSegment ─────────────────────────────────────────────────────────────

// M26 typestate invariants: variants carry only the data they actually use.
// Pattern-match exposes shape; impossible states (e.g. Placeholder with a
// text value) cannot be constructed.
#[test]
fn rule_segment_text_variant_has_only_value_and_gap() {
    let s = RuleSegment::text("hello", 3);
    match s {
        RuleSegment::Text { value, gap } => {
            // The variant carries `value` and `gap`. There is no `placeholder`
            // field here — attempting to access one is a compile error.
            assert_eq!(value, "hello");
            assert_eq!(gap, 3);
        }
        other => panic!("expected Text, got {:?}", other),
    }
}

#[test]
fn rule_segment_placeholder_variant_has_only_name_and_gap() {
    let s = RuleSegment::placeholder("token", 2);
    match s {
        RuleSegment::Placeholder { name, gap } => {
            // The variant carries `name` and `gap`. There is no `text` field
            // here — attempting to access one is a compile error.
            assert_eq!(name, "token");
            assert_eq!(gap, 2);
        }
        other => panic!("expected Placeholder, got {:?}", other),
    }
}

#[test]
fn rule_segment_serialize_byte_matches_legacy() {
    // Phase B (1B) byte parity: the pre-M26 four-key shape (`kind, text,
    // placeholder, gap`) is preserved verbatim, with three additive
    // keys appended for the new variants (`symbol`, `fileRef`,
    // `quoted`). Inactive string fields remain `""`.
    let t = RuleSegment::text("hello", 1);
    assert_eq!(
        to_value(&t).unwrap(),
        json!({
            "kind": "text",
            "text": "hello",
            "placeholder": "",
            "symbol": "",
            "fileRef": "",
            "quoted": "",
            "gap": 1,
        })
    );
    let p = RuleSegment::placeholder("token", 0);
    assert_eq!(
        to_value(&p).unwrap(),
        json!({
            "kind": "placeholder",
            "text": "",
            "placeholder": "token",
            "symbol": "",
            "fileRef": "",
            "quoted": "",
            "gap": 0,
        })
    );
}

#[test]
fn rule_segment_text_serializes() {
    let s = RuleSegment::text("hello", 1);
    let v = to_value(&s).expect("RuleSegment serializes");
    assert_eq!(
        v,
        json!({
            "kind": "text",
            "text": "hello",
            "placeholder": "",
            "symbol": "",
            "fileRef": "",
            "quoted": "",
            "gap": 1
        })
    );
}

#[test]
fn rule_segment_placeholder_serializes() {
    let s = RuleSegment::placeholder("name", 0);
    let v = to_value(&s).expect("RuleSegment placeholder serializes");
    assert_eq!(
        v,
        json!({
            "kind": "placeholder",
            "text": "",
            "placeholder": "name",
            "symbol": "",
            "fileRef": "",
            "quoted": "",
            "gap": 0
        })
    );
}

#[test]
fn rule_segment_symbol_serializes() {
    let s = RuleSegment::symbol("ident", 2);
    let v = to_value(&s).expect("RuleSegment symbol serializes");
    assert_eq!(
        v,
        json!({
            "kind": "symbol",
            "text": "",
            "placeholder": "",
            "symbol": "ident",
            "fileRef": "",
            "quoted": "",
            "gap": 2
        })
    );
}

#[test]
fn rule_segment_file_ref_serializes() {
    let s = RuleSegment::file_ref("@file=path/to/x.rs", 1);
    let v = to_value(&s).expect("RuleSegment file_ref serializes");
    assert_eq!(
        v,
        json!({
            "kind": "fileRef",
            "text": "",
            "placeholder": "",
            "symbol": "",
            "fileRef": "@file=path/to/x.rs",
            "quoted": "",
            "gap": 1
        })
    );
}

#[test]
fn rule_segment_quoted_string_serializes() {
    let s = RuleSegment::quoted_string("\"abc\"", 0);
    let v = to_value(&s).expect("RuleSegment quoted_string serializes");
    assert_eq!(
        v,
        json!({
            "kind": "quotedString",
            "text": "",
            "placeholder": "",
            "symbol": "",
            "fileRef": "",
            "quoted": "\"abc\"",
            "gap": 0
        })
    );
}

// ── Constraint / OpenMarker ─────────────────────────────────────────────────

#[test]
fn constraint_serializes() {
    let c = Constraint {
        key: "timeout".into(),
        value: vec![RuleSegment::text("30s", 0)],
        normative: Normative::Must,
        multiline: false,
        pos: Pos { line: 14, col: 5 },
        ..Default::default()
    };
    let v = to_value(&c).expect("Constraint serializes");
    assert_eq!(
        v,
        json!({
            "key": "timeout",
            "value": "30s",
            "normative": "MUST",
            "multiline": false,
            "pos": { "line": 14, "col": 5 }
        })
    );
}

#[test]
fn open_marker_serializes() {
    let m = OpenMarker {
        value: "tracking issue #42".to_string(),
        pos: Pos { line: 15, col: 5 },
    };
    let v = to_value(&m).expect("OpenMarker serializes");
    assert_eq!(
        v,
        json!({
            "value": "tracking issue #42",
            "pos": { "line": 15, "col": 5 }
        })
    );
}

// ── Rule ─────────────────────────────────────────────────────────────────────

#[test]
fn rule_default_serializes() {
    let r = Rule::default();
    let v = to_value(&r).expect("Rule default serializes");
    // All fields are present even when empty (matching Go's default-marshal
    // behavior on a zero-valued struct — no `omitempty` here).
    assert_eq!(v["ruleId"], json!(0));
    assert_eq!(v["ruleStatus"], json!(""));
    assert_eq!(v["anchors"], json!([]));
    assert_eq!(v["cites"], json!([]));
    assert_eq!(v["given"], json!([]));
    assert_eq!(v["when"], json!([]));
    assert_eq!(v["then"], json!([]));
    assert_eq!(v["constraints"], json!([]));
    assert_eq!(v["openMarkers"], json!([]));
    // mast/3 byte-parity: a default (mast/2) Rule with no `.name` suffix must
    // NOT emit a `nameSuffix` key, so existing JSON fixtures round-trip.
    assert!(
        v.get("nameSuffix").is_none(),
        "default Rule must not emit nameSuffix"
    );
}

#[test]
fn rule_with_payload_serializes() {
    let r = Rule {
        rule_id: mast_lang_ast::RuleId::new(5),
        name_suffix: None,
        rule_id_pos: Pos { line: 10, col: 6 },
        rule_id_range: mast_lang_ast::Range::default(),
        rule_status: "active".into(),
        anchors: vec!["impl".into()],
        bindings: vec![],
        rule_stat_pos: Pos { line: 10, col: 10 },
        cites: vec![],
        cites_pos: None,
        given: vec![RuleSegment::text("a request arrives", 1)],
        given_pos: Pos { line: 11, col: 3 },
        when: vec![],
        when_pos: Pos::default(),
        then: vec![],
        then_pos: Pos { line: 13, col: 3 },
        constraints: vec![],
        open_markers: vec![],
    };
    let v = to_value(&r).expect("Rule serializes");
    assert_eq!(v["ruleId"], json!(5));
    assert_eq!(v["ruleStatus"], json!("active"));
    assert_eq!(v["anchors"], json!(["impl"]));
    assert_eq!(v["given"][0]["kind"], json!("text"));
    assert_eq!(v["given"][0]["text"], json!("a request arrives"));
    assert_eq!(v["givenPos"], json!({ "line": 11, "col": 3 }));
    assert_eq!(v["cites"], json!([]));
    // mast/3 byte-parity: a Rule with no component bindings must NOT emit a
    // `bindings` key (skip_serializing_if), so mast/2 fixtures round-trip.
    assert!(
        v.get("bindings").is_none(),
        "Rule with empty bindings must not emit a bindings key"
    );
}

#[test]
fn rule_with_component_binding_serializes() {
    // mast/3 Phase 4b: a Rule carrying a component/port binding emits a
    // `bindings` array with a tagged Component variant.
    let r = Rule {
        rule_status: "active".into(),
        bindings: vec![mast_lang_ast::RuleBinding::Component(
            mast_lang_ast::ComponentBinding {
                domain: "store".into(),
                component: "Corpus".into(),
                port: Some("load".into()),
                pos: Pos { line: 1, col: 12 },
            },
        )],
        ..Rule::default()
    };
    let v = to_value(&r).expect("Rule with binding serializes");
    assert_eq!(v["bindings"][0]["kind"], json!("component"));
    assert_eq!(v["bindings"][0]["domain"], json!("store"));
    assert_eq!(v["bindings"][0]["component"], json!("Corpus"));
    assert_eq!(v["bindings"][0]["port"], json!("load"));
    // `pos` is internal-only (#[serde(skip)]) — must not leak to the wire.
    assert!(
        v["bindings"][0].get("pos").is_none(),
        "binding pos must not serialize"
    );
}

// ── CiteEntry ──────────────────────────────────────────────────────────────

#[test]
fn cite_entry_serializes() {
    let e = CiteEntry {
        spec_id: "core".to_string(),
        rule_id: 3,
        target: mast_lang_ast::CiteTarget::Rule,
        pos: Pos { line: 5, col: 10 },
    };
    let v = to_value(&e).expect("CiteEntry serializes");
    assert_eq!(
        v,
        json!({
            "specId": "core",
            "ruleId": 3,
            "pos": { "line": 5, "col": 10 }
        })
    );
}

#[test]
fn cite_entry_default_serializes() {
    let e = CiteEntry::default();
    let v = to_value(&e).expect("CiteEntry default serializes");
    assert_eq!(
        v,
        json!({ "specId": "", "ruleId": 0, "pos": { "line": 0, "col": 0 } })
    );
}

#[test]
fn rule_default_includes_cites_fields() {
    let r = Rule::default();
    let v = to_value(&r).expect("Rule default serializes");
    assert_eq!(v["cites"], json!([]));
    assert_eq!(v["citesPos"], json!({ "line": 0, "col": 0 }));
}

// ── SpecFile (root) ─────────────────────────────────────────────────────────

#[test]
fn spec_file_default_serializes() {
    let sf = SpecFile::default();
    let v = to_value(&sf).expect("SpecFile default serializes");
    // Spot-check the key field shapes — exhaustive match would be brittle.
    assert_eq!(v["lang"], json!(""));
    assert_eq!(v["specId"], json!(""));
    assert_eq!(v["specTitle"], json!(""));
    assert_eq!(v["status"], json!(""));
    assert_eq!(v["version"], json!(0));
    assert_eq!(v["versionSet"], json!(false));
    assert_eq!(v["extendsId"], json!(""));
    assert_eq!(v["extendsHasVersion"], json!(false));
    assert_eq!(v["extendsSet"], json!(false));
    assert_eq!(v["exportsSet"], json!(false));
    // Empty vectors serialize as JSON arrays, not nulls.
    assert_eq!(v["headerFields"], json!([]));
    assert_eq!(v["references"], json!([]));
    assert_eq!(v["targets"], json!([]));
    assert_eq!(v["deps"], json!([]));
    assert_eq!(v["exports"], json!([]));
    // The legacy mast/2 preamble `invariants` block field was removed; the
    // wire shape must no longer emit an `invariants` key.
    assert!(
        v.get("invariants").is_none(),
        "removed mast/2 preamble field must not appear on the wire"
    );
    assert_eq!(v["defines"], json!([]));
    assert_eq!(v["boundary"], json!([]));
    assert_eq!(v["rules"], json!([]));
    // mast/3 byte-parity: an empty `invariant_entries` must NOT emit an
    // `invariantEntries` key so existing JSON fixtures round-trip unchanged.
    assert!(
        v.get("invariantEntries").is_none(),
        "default SpecFile must not emit invariantEntries"
    );
    // Pos fields all default to {0,0}.
    assert_eq!(v["langPos"], json!({ "line": 0, "col": 0 }));
    assert_eq!(v["specIdPos"], json!({ "line": 0, "col": 0 }));
}

#[test]
fn spec_file_with_payload_serializes() {
    let sf = SpecFile {
        lang: "mast/2".into(),
        spec_id: "rust-rewrite".into(),
        spec_title: "Full-parity Rust port".into(),
        status: "draft".into(),
        version: Some(1),
        ..Default::default()
    };
    let v = to_value(&sf).expect("SpecFile serializes");
    assert_eq!(v["lang"], json!("mast/2"));
    assert_eq!(v["specId"], json!("rust-rewrite"));
    assert_eq!(v["specTitle"], json!("Full-parity Rust port"));
    assert_eq!(v["status"], json!("draft"));
    assert_eq!(v["version"], json!(1));
    assert_eq!(v["versionSet"], json!(true));
}

// ── Stable byte-level emission ──────────────────────────────────────────────

#[test]
fn pos_to_string_is_stable() {
    // Compact JSON (default `to_string`) — no spaces. This is the form a
    // future M19 TextRow consumer will emit; the byte string must be stable
    // across runs and platforms.
    let p = Pos { line: 1, col: 1 };
    let s = serde_json::to_string(&p).expect("Pos to_string");
    assert_eq!(s, r#"{"line":1,"col":1}"#);
}

#[test]
fn direction_to_string_is_bare_quoted_literal() {
    // Verifies the `#[serde(untagged)]` shape: `Direction` serializes as a
    // bare JSON string for all three variants. This is the byte-shape Go's
    // `type Direction string` would produce if Go ever marshaled it (Go
    // currently does not — see top-of-lib comment).
    assert_eq!(
        serde_json::to_string(&Direction::In).expect("In to_string"),
        r#""in""#
    );
    assert_eq!(
        serde_json::to_string(&Direction::Out).expect("Out to_string"),
        r#""out""#
    );
    assert_eq!(
        serde_json::to_string(&Direction::Unknown("inbound".to_string()))
            .expect("Unknown to_string"),
        r#""inbound""#
    );
}

// ── Lifecycle serde shape (M6 / §8.1) ──────────────────────────────────────

#[test]
fn lifecycle_serializes_as_bare_string() {
    // Mirrors `direction_to_string_is_bare_quoted_literal`. Custom Serialize
    // impl forwards to `Display` (`as_str()`) so JSON emits a bare string for
    // every variant, matching Go's `type Status string` shape.
    assert_eq!(
        serde_json::to_string(&Lifecycle::Unset).expect("Unset to_string"),
        r#""""#
    );
    assert_eq!(
        serde_json::to_string(&Lifecycle::Active).expect("Active to_string"),
        r#""active""#
    );
    assert_eq!(
        serde_json::to_string(&Lifecycle::Amended).expect("Amended to_string"),
        r#""amended""#
    );
    assert_eq!(
        serde_json::to_string(&Lifecycle::Draft).expect("Draft to_string"),
        r#""draft""#
    );
    assert_eq!(
        serde_json::to_string(&Lifecycle::Pending).expect("Pending to_string"),
        r#""pending""#
    );
    assert_eq!(
        serde_json::to_string(&Lifecycle::Queued).expect("Queued to_string"),
        r#""queued""#
    );
    assert_eq!(
        serde_json::to_string(&Lifecycle::Retired).expect("Retired to_string"),
        r#""retired""#
    );
    assert_eq!(
        serde_json::to_string(&Lifecycle::Unknown("shipped".to_string()))
            .expect("Unknown to_string"),
        r#""shipped""#
    );
}

#[test]
fn lifecycle_unset_round_trips_with_empty_string() {
    // `Unset` renders to `""` on the wire (matches Go's zero-value behavior),
    // and `from_literal("")` parses back to Unset. Critical: byte parity with
    // Go's `mast query specs --format json` where `status` is the empty
    // string when missing.
    let v = serde_json::to_value(Lifecycle::Unset).expect("serialize");
    assert_eq!(v, json!(""));
    assert_eq!(Lifecycle::from_literal(""), Lifecycle::Unset);
}

#[test]
fn rule_with_unknown_rule_status_serializes() {
    // The §8.1 escape hatch must carry through to the wire shape: a partial
    // AST built by the parser with `Lifecycle::Unknown("WIP")` must serialize
    // the bad literal verbatim so the lint validator's finding mirrors the
    // input the user wrote.
    let r = Rule {
        rule_id: mast_lang_ast::RuleId::new(7),
        rule_status: Lifecycle::Unknown("WIP".to_string()),
        ..Default::default()
    };
    let v = to_value(&r).expect("Rule serializes");
    assert_eq!(v["ruleStatus"], json!("WIP"));
}

#[test]
fn spec_file_with_unknown_status_serializes() {
    // Same property at the top-level SpecFile.status field.
    let sf = SpecFile {
        lang: "mast/2".into(),
        spec_id: "demo".into(),
        spec_title: "Demo".into(),
        status: Lifecycle::Unknown("shipped".to_string()),
        version: Some(1),
        ..Default::default()
    };
    let v = to_value(&sf).expect("SpecFile serializes");
    assert_eq!(v["status"], json!("shipped"));
}

// ── M7: SpecId/RuleId serialize as bare scalars (#[serde(transparent)]) ──────

#[test]
fn spec_id_serializes_as_bare_string() {
    let id = mast_lang_ast::SpecId::from("custom-headers");
    // #[serde(transparent)] emits a bare JSON string, not a tuple-struct
    // wrapper. This matches Go's `type SpecID string` shape on the wire.
    assert_eq!(to_value(&id).unwrap(), json!("custom-headers"));
}

#[test]
fn rule_id_serializes_as_bare_integer() {
    let r = mast_lang_ast::RuleId::new(7);
    // #[serde(transparent)] emits a bare JSON number, not a tuple-struct
    // wrapper. Matches Go's `type RuleID uint32` shape on the wire.
    assert_eq!(to_value(r).unwrap(), json!(7));
}

#[test]
fn spec_id_accepts_invalid_literal_for_partial_ast() {
    // §8.1 contract: even invalid spec ID literals must round-trip through
    // serialization unchanged. The parser produces a partial AST with the
    // bad literal preserved; the lint validator can read it back.
    let bad = mast_lang_ast::SpecId::from("invalid spec id with spaces");
    assert_eq!(
        to_value(&bad).unwrap(),
        json!("invalid spec id with spaces")
    );
}

// ── ComplianceAttr Option-B wire compatibility ──────────────────────────────
//
// The `MspecCertification(MspecCert)` restructure MUST preserve the pre-change
// wire shape byte-identically for the (pending/waive-free) corpus, while
// emitting the new `pending`/`waived` keys only when non-empty.

#[test]
fn mspec_cert_all_serializes_as_certified_yes() {
    // `MspecCert::All` == the old `certified: yes` shorthand. No pending/waived
    // keys appear (they are skipped when empty).
    let attr = ComplianceAttr::MspecCertification(MspecCert::All);
    assert_eq!(
        to_value(&attr).unwrap(),
        json!({ "kind": "mspecCertification", "certified": "yes" })
    );
}

#[test]
fn mspec_cert_perrule_empty_matches_old_rules_shape() {
    // `PerRule` with empty pending/waived == the old `Rules(..)` form:
    // `{"kind":"mspecCertification","certified":{"rules":[..]}}` and NOTHING else.
    let attr = ComplianceAttr::MspecCertification(MspecCert::PerRule {
        certified: vec![RuleId::new(1), RuleId::new(2)],
        pending: vec![],
        waived: vec![],
    });
    assert_eq!(
        to_value(&attr).unwrap(),
        json!({ "kind": "mspecCertification", "certified": { "rules": [1, 2] } })
    );
}

#[test]
fn mspec_cert_perrule_emits_pending_and_waived_when_present() {
    // New capability: pending/waived appear only when non-empty.
    let attr = ComplianceAttr::MspecCertification(MspecCert::PerRule {
        certified: vec![RuleId::new(1)],
        pending: vec![RuleId::new(2)],
        waived: vec![(RuleId::new(3), "not applicable".to_string())],
    });
    assert_eq!(
        to_value(&attr).unwrap(),
        json!({
            "kind": "mspecCertification",
            "certified": { "rules": [1] },
            "pending": [2],
            "waived": [[3, "not applicable"]]
        })
    );
}

#[test]
fn march_enforcement_wire_shape_unchanged() {
    let attr = ComplianceAttr::MarchEnforcement {
        tier: "baseline".to_string(),
        certified: vec![RuleId::new(1)],
        pending: vec![],
        waived: vec![],
    };
    assert_eq!(
        to_value(&attr).unwrap(),
        json!({
            "kind": "marchEnforcement",
            "tier": "baseline",
            "certified": [1],
            "pending": [],
            "waived": []
        })
    );
}
