//! Minimal coverage for the typed-graph vocabulary crate.
//!
//! The crate is primarily a collection of `Serialize` data structs; these
//! tests pin the surfaces that downstream `mast-store` consumers rely on:
//! `NodeId` Eq/Hash round-trips, stable variant names in `Serialize`
//! output for the closed enums, and payload data-struct round-trips.
//!
//! After lang-march R22, `NodeKind` / `EdgeKind` / `NodePayload` /
//! `EdgePayload` are nested per-layer sums (outer `#[non_exhaustive]`,
//! inner closed). The outer enums use `#[serde(untagged)]` so the L7 wire
//! shape (bare variant names for kinds, inner data-struct shapes for
//! payloads) is byte-identical to the pre-refactor output per
//! `invariant.serde_byte_parity`.

use std::collections::HashMap;

use mast_internal_graph_core::{
    ChildNodeId, CiteData, ComponentData, ConnectionData, DefineData, DepData, Direction,
    DomainData, EdgeKind, EdgeTypeData, ExposeData, ExtData, FileLinkData, FileRefPath,
    InvariantData, L6EdgeKind, L7EdgeKind, Layer, NodeId, NodeKind, RootNodeId, SpecData,
};
use mast_lang_ast::{Lifecycle, RuleId, SpecId};

// ─── NodeId Eq / Hash round-trips ────────────────────────────────────────────

#[test]
fn node_id_eq_and_hash_match_for_same_inputs() {
    let a = NodeId::spec(SpecId::new("alpha"));
    let b = NodeId::spec(SpecId::new("alpha"));
    assert_eq!(a, b);

    // HashMap lookup using one instance returns the entry inserted under
    // the other instance — i.e. Hash matches Eq.
    let mut m: HashMap<NodeId, u32> = HashMap::new();
    m.insert(a.clone(), 42);
    assert_eq!(m.get(&b), Some(&42));
}

#[test]
fn node_id_kind_discriminant_matches_variant() {
    assert_eq!(NodeId::spec(SpecId::new("s")).kind(), NodeKind::Spec);
    assert_eq!(NodeId::rule(SpecId::new("s"), 1).kind(), NodeKind::Rule);
    assert_eq!(
        NodeId::define(SpecId::new("s"), "n".into()).kind(),
        NodeKind::Define,
    );
    assert_eq!(
        NodeId::invariant(SpecId::new("s"), 0).kind(),
        NodeKind::Invariant,
    );
    assert_eq!(
        NodeId::file_ref(FileRefPath::new("src/foo.go").unwrap()).kind(),
        NodeKind::FileRef,
    );

    // L6 NodeId variants per lang-march R5.
    assert_eq!(NodeId::domain(SpecId::new("d")).kind(), NodeKind::Domain);
    assert_eq!(
        NodeId::component(SpecId::new("d"), "Web".into()).kind(),
        NodeKind::Component,
    );
    assert_eq!(
        NodeId::connection(SpecId::new("d"), "e1".into()).kind(),
        NodeKind::Connection,
    );
    assert_eq!(
        NodeId::edge_type("Connects".into()).kind(),
        NodeKind::EdgeType
    );
}

#[test]
fn node_id_owner_returns_owning_spec_or_domain_or_none() {
    let sid = SpecId::new("owner");
    // Root variants (Spec, Domain, EdgeType, FileRef) have no parent — owner() is None.
    assert_eq!(NodeId::spec(sid.clone()).owner(), None);
    assert_eq!(NodeId::domain(sid.clone()).owner(), None);
    assert_eq!(NodeId::edge_type("Connects".into()).owner(), None);
    assert_eq!(
        NodeId::file_ref(FileRefPath::new("src/foo.go").unwrap()).owner(),
        None,
    );

    // Child variants (Rule, Define, Invariant, Component, Connection) carry a
    // parent root's SpecId — owner() returns Some.
    assert_eq!(NodeId::rule(sid.clone(), 7).owner(), Some(&sid));
    assert_eq!(NodeId::define(sid.clone(), "x".into()).owner(), Some(&sid));
    assert_eq!(NodeId::invariant(sid.clone(), 3).owner(), Some(&sid));
    assert_eq!(
        NodeId::component(sid.clone(), "Web".into()).owner(),
        Some(&sid),
    );
    assert_eq!(
        NodeId::connection(sid.clone(), "e1".into()).owner(),
        Some(&sid),
    );
}

#[test]
fn child_node_id_parent_id_is_infallible() {
    // The point of the Root/Child split: when a caller already knows it
    // holds a `ChildNodeId`, the parent is reachable without `Option`
    // ceremony. This pins the infallibility contract.
    let sid = SpecId::new("owner");
    assert_eq!(ChildNodeId::Rule(sid.clone(), 9).parent_id(), &sid);
    assert_eq!(
        ChildNodeId::Define(sid.clone(), "x".into()).parent_id(),
        &sid,
    );
    assert_eq!(
        ChildNodeId::Component(sid.clone(), "Web".into()).parent_id(),
        &sid,
    );
}

#[test]
fn node_id_from_impls_lift_subtypes_into_outer() {
    // `From<RootNodeId> for NodeId` / `From<ChildNodeId> for NodeId`
    // let downstream code construct sub-values and lift into `NodeId`
    // without naming the outer variant.
    let root: NodeId = RootNodeId::Spec(SpecId::new("s")).into();
    assert_eq!(root.kind(), NodeKind::Spec);
    let edge_type: NodeId = RootNodeId::EdgeType("Connects".into()).into();
    assert_eq!(edge_type.kind(), NodeKind::EdgeType);
    let file_ref: NodeId = RootNodeId::FileRef(FileRefPath::new("src/foo.go").unwrap()).into();
    assert_eq!(file_ref.kind(), NodeKind::FileRef);
    let child: NodeId = ChildNodeId::Rule(SpecId::new("s"), 1).into();
    assert_eq!(child.kind(), NodeKind::Rule);
}

// ─── Serialize stability for closed enums ────────────────────────────────────

#[test]
fn node_kind_serializes_as_bare_variant_names() {
    // Pins the wire shape downstream JSON consumers (e.g. `mast describe
    // stats`) rely on. Flat enum variants serialize as their bare names —
    // `NodeKind::Spec` → `"Spec"` — byte-identical to the pre-refactor
    // nested-enum output.
    assert_eq!(serde_json::to_string(&NodeKind::Spec).unwrap(), "\"Spec\"");
    assert_eq!(serde_json::to_string(&NodeKind::Rule).unwrap(), "\"Rule\"");
    assert_eq!(
        serde_json::to_string(&NodeKind::Define).unwrap(),
        "\"Define\""
    );
    assert_eq!(
        serde_json::to_string(&NodeKind::Invariant).unwrap(),
        "\"Invariant\""
    );
    assert_eq!(
        serde_json::to_string(&NodeKind::FileRef).unwrap(),
        "\"FileRef\""
    );

    // L6 variants also serialize as bare names.
    assert_eq!(
        serde_json::to_string(&NodeKind::Domain).unwrap(),
        "\"Domain\""
    );
    assert_eq!(
        serde_json::to_string(&NodeKind::Component).unwrap(),
        "\"Component\""
    );
    assert_eq!(
        serde_json::to_string(&NodeKind::Connection).unwrap(),
        "\"Connection\""
    );
    assert_eq!(
        serde_json::to_string(&NodeKind::EdgeType).unwrap(),
        "\"EdgeType\""
    );
}

#[test]
fn edge_kind_serializes_as_bare_variant_names() {
    assert_eq!(
        serde_json::to_string(&EdgeKind::L7(L7EdgeKind::Cites)).unwrap(),
        "\"Cites\"",
    );
    assert_eq!(
        serde_json::to_string(&EdgeKind::L7(L7EdgeKind::DependsOn)).unwrap(),
        "\"DependsOn\"",
    );
    assert_eq!(
        serde_json::to_string(&EdgeKind::L7(L7EdgeKind::Extends)).unwrap(),
        "\"Extends\"",
    );
    assert_eq!(
        serde_json::to_string(&EdgeKind::L7(L7EdgeKind::References)).unwrap(),
        "\"References\"",
    );
    assert_eq!(
        serde_json::to_string(&EdgeKind::L7(L7EdgeKind::Targets)).unwrap(),
        "\"Targets\"",
    );

    // L6 inner variants per lang-march R1 `edge_kind_variants`.
    assert_eq!(
        serde_json::to_string(&EdgeKind::L6(L6EdgeKind::Connects)).unwrap(),
        "\"Connects\"",
    );
    assert_eq!(
        serde_json::to_string(&EdgeKind::L6(L6EdgeKind::Exposes)).unwrap(),
        "\"Exposes\"",
    );
}

#[test]
fn layer_serializes_as_bare_variant_names() {
    assert_eq!(serde_json::to_string(&Layer::L7Spec).unwrap(), "\"L7Spec\"");
    assert_eq!(serde_json::to_string(&Layer::L6Arch).unwrap(), "\"L6Arch\"");
    assert_eq!(
        serde_json::to_string(&Layer::L5Infra).unwrap(),
        "\"L5Infra\""
    );
}

#[test]
fn direction_serializes_as_bare_variant_names() {
    assert_eq!(
        serde_json::to_string(&Direction::Outbound).unwrap(),
        "\"Outbound\"",
    );
    assert_eq!(
        serde_json::to_string(&Direction::Inbound).unwrap(),
        "\"Inbound\"",
    );
}

// ─── Payload data structs: serialize shape ──────────────────────────────────

#[test]
fn spec_data_serializes_domain_internal_fields_skipped() {
    // `extends_id`, `dep_count`, `def_count`, `inv_count`, `custom_fields`
    // are `#[serde(skip)]` — they must NOT appear in the wire shape because
    // Go's `jsonSpec` omits them and store's byte-parity contract depends
    // on that.
    let s = SpecData {
        spec_id: SpecId::new("demo"),
        title: "Demo".into(),
        status: Lifecycle::Active,
        version: 1,
        file_path: "demo.mspec".into(),
        rule_count: 3,
        ref_count: 1,
        target_count: 2,
        extends_id: SpecId::new("base"),
        dep_count: 9,
        def_count: 9,
        inv_count: 9,
        custom_fields: HashMap::new(),
        archetype: "feature".into(),
        certifies: Vec::new(),
        formatted: String::new(),
        mspec_compliance: Box::new(HashMap::new()),
    };
    let json = serde_json::to_string(&s).unwrap();
    assert!(json.contains("\"spec_id\":\"demo\""));
    assert!(json.contains("\"rule_count\":3"));
    assert!(json.contains("\"ref_count\":1"));
    assert!(json.contains("\"target_count\":2"));
    // Domain-internal fields MUST be absent.
    assert!(!json.contains("extends_id"));
    assert!(!json.contains("dep_count"));
    assert!(!json.contains("def_count"));
    assert!(!json.contains("inv_count"));
    assert!(!json.contains("custom_fields"));
    assert!(!json.contains("archetype"));
    assert!(!json.contains("mspec_compliance"));
}

#[test]
fn file_ref_path_rejects_spec_extensions() {
    assert!(FileRefPath::new("src/foo.mspec").is_err());
    assert!(FileRefPath::new("arch/domain.march").is_err());
    assert!(FileRefPath::new("arch.mtypes").is_err());
    assert!(FileRefPath::new("src/foo.go").is_ok());
    assert!(FileRefPath::new("docs/README.md").is_ok());
    assert!(FileRefPath::new("path/to/file.ts").is_ok());
}

#[test]
fn file_link_data_method_skipped_when_empty() {
    // FileLinkData.method is `skip_serializing_if = "String::is_empty"`
    // (same contract as the former RefData/TargetData.method).
    let d = FileLinkData {
        symbol: "Foo".into(),
        method: String::new(),
        anchor_kind: mast_lang_ast::AnchorKind::Code,
    };
    let json = serde_json::to_string(&d).unwrap();
    assert!(!json.contains("method"), "method field present: {json}");

    let d_with_method = FileLinkData {
        symbol: "Foo".into(),
        method: "Bar".into(),
        anchor_kind: mast_lang_ast::AnchorKind::Code,
    };
    let json = serde_json::to_string(&d_with_method).unwrap();
    assert!(
        json.contains("\"method\":\"Bar\""),
        "expected method: {json}"
    );
}

#[test]
fn payload_structs_round_trip_field_values() {
    // Construct each payload struct and confirm field values survive a
    // serialize step (no panics, all fields present except #[serde(skip)]).
    let cd = CiteData {
        citing_spec_id: SpecId::new("a"),
        citing_rule_id: RuleId::new(1),
        target_spec_id: SpecId::new("b"),
        target_rule_id: RuleId::new(2),
        target_kind: Default::default(),
        pos: Default::default(),
    };
    let cd_json = serde_json::to_string(&cd).unwrap();
    assert!(cd_json.contains("\"citing_spec_id\":\"a\""));
    // `target_kind` is domain-internal and must not appear on the wire.
    assert!(!cd_json.contains("target_kind"));
    assert!(!cd_json.contains("\"kind\":"));

    let dd = DefineData {
        name: "greeting".into(),
        value: "hello".into(),
        spec_id: SpecId::new("s"),
        exported: true,
        pos: Default::default(),
    };
    let json = serde_json::to_string(&dd).unwrap();
    assert!(json.contains("\"name\":\"greeting\""));
    assert!(json.contains("\"exported\":true"));
    // `pos` is domain-internal and must not appear on the wire.
    assert!(!json.contains("\"pos\":"));

    let inv = InvariantData {
        ordinal: 0,
        spec_id: SpecId::new("s"),
        text: "stays alive".into(),
        inv_id: 0,
        name: None,
        status: Default::default(),
        pos: Default::default(),
    };
    let inv_json = serde_json::to_string(&inv).unwrap();
    assert!(inv_json.contains("\"ordinal\":0"));
    // `pos` is domain-internal and must not appear on the wire.
    assert!(!inv_json.contains("\"pos\":"));
    // mast/3 identity fields are domain-internal and must not appear either.
    assert!(!inv_json.contains("\"inv_id\":"));
    assert!(!inv_json.contains("\"status\":"));

    let dep = DepData {
        importer_spec_id: SpecId::new("a"),
        imported_spec_id: SpecId::new("b"),
        min_version: 3,
    };
    assert!(serde_json::to_string(&dep)
        .unwrap()
        .contains("\"min_version\":3"));

    let ext = ExtData {
        child_spec_id: SpecId::new("c"),
        parent_spec_id: SpecId::new("p"),
    };
    let json = serde_json::to_string(&ext).unwrap();
    assert!(json.contains("\"child_spec_id\":\"c\""));
    assert!(json.contains("\"parent_spec_id\":\"p\""));
}

// ─── L6 payload data structs ─────────────────────────────────────────────────

#[test]
fn l6_payload_structs_round_trip_field_values() {
    // Pin field-level wire shape for the L6 payload structs introduced by
    // lang-march R1 `node_kind_variants` / R5 `corpus_node_mapping`.
    let dom = DomainData {
        spec_id: SpecId::new("user-domain"),
        title: "User domain".into(),
        status: Lifecycle::Pending,
        version: 1,
        file_path: "arch/user.march".into(),
        component_count: 4,
        edge_count: 6,
        formatted: String::new(),
    };
    let json = serde_json::to_string(&dom).unwrap();
    assert!(json.contains("\"spec_id\":\"user-domain\""));
    assert!(json.contains("\"component_count\":4"));
    assert!(json.contains("\"edge_count\":6"));

    let comp = ComponentData {
        domain_id: SpecId::new("user-domain"),
        name: "Web".into(),
        component_kind: "component".into(),
        extends: None,
        ports: vec!["http".into()],
        exposes: vec!["billing.payments".into()],
        file_path: "arch/user.march".into(),
    };
    let json = serde_json::to_string(&comp).unwrap();
    assert!(json.contains("\"name\":\"Web\""));
    assert!(json.contains("\"ports\":[\"http\"]"));

    let conn = ConnectionData {
        domain_id: SpecId::new("user-domain"),
        id: "e1".into(),
        from: "Web".into(),
        to: "Db".into(),
        edge_type: Some("Connects".into()),
        file_path: "arch/user.march".into(),
        debt: Vec::new(),
        has_reason: false,
    };
    let json = serde_json::to_string(&conn).unwrap();
    assert!(json.contains("\"id\":\"e1\""));
    assert!(json.contains("\"from\":\"Web\""));
    assert!(json.contains("\"to\":\"Db\""));
    // Clean edge: debt/has_reason are skipped from the wire shape.
    assert!(!json.contains("debt"));
    assert!(!json.contains("has_reason"));

    let etype = EdgeTypeData {
        name: "Connects".into(),
        attrs: vec![("kind".into(), "rpc".into())],
        file_path: "arch.mtypes".into(),
    };
    let json = serde_json::to_string(&etype).unwrap();
    assert!(json.contains("\"name\":\"Connects\""));

    let exp = ExposeData {
        domain_id: SpecId::new("user-domain"),
        component: "Web".into(),
        port: "http".into(),
        file_path: "arch/user.march".into(),
    };
    let json = serde_json::to_string(&exp).unwrap();
    assert!(json.contains("\"component\":\"Web\""));
    assert!(json.contains("\"port\":\"http\""));
}
