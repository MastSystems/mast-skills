//! Tests for the file-kind-aware default exported set helper.
//!
//! Covers `lang-march` R19 `exported_set_default_l6` and
//! `lint-linker-phases` R3 `exports_default_per_layer`:
//!
//!   .mspec (L7)  -> every `Define` name (regression).
//!   .march (L6)  -> every `Component` ∪ every named `EdgeDecl` ID ∪ the
//!                   `spec:` header value (the file's single `Domain`).
//!   .mtypes (L5) -> every `EdgeTypeDecl` name.
//!
//! Explicit `Exports` blocks still take precedence per the existing R3
//! historic wording — when set, only the listed names are exported.

use mast_lang_ast::{
    Ast, Component, DefineEntry, EdgeDecl, EdgeTypeDecl, ExportEntry, HeaderField, MarchFile,
    MtypesFile, Pos, SpecFile, SpecId,
};
use mast_lint::{
    default_exports, default_exports_march, default_exports_mspec, default_exports_mtypes,
};

fn header(key: &str, value: &str) -> HeaderField {
    HeaderField {
        key: key.to_string(),
        value: value.to_string(),
        pos: Pos::default(),
        ..Default::default()
    }
}

fn define(name: &str) -> DefineEntry {
    DefineEntry {
        name: name.to_string(),
        value: "v".to_string(),
        pos: Pos::default(),
        multiline: false,
        ..Default::default()
    }
}

fn component(name: &str) -> Component {
    Component {
        name: name.to_string(),
        component_kind: Default::default(),
        component_type: None,
        extends: None,
        ports: Vec::new(),
        exposes: Vec::new(),
        composes: Vec::new(),
        pos: Pos::default(),
    }
}

fn edge_decl(id: &str, from: &str, to: &str, edge_type: Option<&str>) -> EdgeDecl {
    EdgeDecl {
        id: id.to_string(),
        from: from.to_string(),
        to: to.to_string(),
        edge_type: edge_type.map(|s| s.to_string()),
        proof: None,
        pos: Pos::default(),
        ..Default::default()
    }
}

fn edge_type_decl(name: &str) -> EdgeTypeDecl {
    EdgeTypeDecl {
        name: name.to_string(),
        attrs: Vec::new(),
        pos: Pos::default(),
    }
}

// ── R3 regression: .mspec default = every Define name ──────────────────

#[test]
fn mspec_default_exports_lists_every_define() {
    let sf = SpecFile {
        spec_id: SpecId::from("demo"),
        defines: vec![define("foo"), define("bar")],
        exports_pos: None,
        ..SpecFile::default()
    };
    let out = default_exports_mspec(&sf);
    assert_eq!(out, vec!["foo".to_string(), "bar".to_string()]);

    // Same via the Ast-dispatching entry point.
    let ast = Ast::Mspec(sf);
    assert_eq!(
        default_exports(&ast),
        vec!["foo".to_string(), "bar".to_string()]
    );
}

// ── R19 .march default = components ∪ named edge IDs ∪ domain ───────────

#[test]
fn march_default_exports_lists_components_edges_and_domain() {
    let mf = MarchFile {
        header_fields: vec![header("spec", "arch")],
        components: vec![component("Web"), component("Db")],
        edges: vec![edge_decl("e1", "Web", "Db", Some("HTTP"))],
        ..MarchFile::default()
    };
    let out = default_exports_march(&mf);
    // Order: components first, then edges, then domain.
    assert_eq!(
        out,
        vec![
            "Web".to_string(),
            "Db".to_string(),
            "e1".to_string(),
            "arch".to_string(),
        ]
    );

    // Same via the Ast-dispatching entry point.
    assert_eq!(default_exports(&Ast::March(mf)), out);
}

#[test]
fn march_default_exports_filters_empty_edge_ids() {
    // R7 `required_edge_id` rejects empty IDs at parse time; the projection
    // is defensive and still skips them if they appear.
    let mf = MarchFile {
        header_fields: vec![header("spec", "arch")],
        components: vec![component("Web")],
        edges: vec![
            edge_decl("", "Web", "Db", None),
            edge_decl("real", "Web", "Db", None),
        ],
        ..MarchFile::default()
    };
    let out = default_exports_march(&mf);
    assert_eq!(
        out,
        vec!["Web".to_string(), "real".to_string(), "arch".to_string()]
    );
}

#[test]
fn march_default_exports_omits_empty_domain() {
    // No `spec:` header => no domain name appended. (Real .march files always
    // declare it per R20, but the projection is total.)
    let mf = MarchFile {
        header_fields: vec![],
        components: vec![component("Web")],
        edges: vec![edge_decl("e1", "Web", "Db", None)],
        ..MarchFile::default()
    };
    let out = default_exports_march(&mf);
    assert_eq!(out, vec!["Web".to_string(), "e1".to_string()]);
}

// ── R19 .mtypes default = every EdgeTypeDecl name ──────────────────────

#[test]
fn mtypes_default_exports_lists_every_edge_type() {
    let mf = MtypesFile {
        header_fields: vec![header("spec", "types-v1")],
        edge_types: vec![edge_type_decl("HTTP"), edge_type_decl("Kafka")],
        ..MtypesFile::default()
    };
    let out = default_exports_mtypes(&mf);
    assert_eq!(out, vec!["HTTP".to_string(), "Kafka".to_string()]);

    // Same via the Ast-dispatching entry point.
    assert_eq!(default_exports(&Ast::MarchTypes(mf)), out);
}

// ── Explicit `Exports` block precedence (per existing R3 wording) ──────

// The default-exports helpers project ONLY the file-kind default set; the
// `is_exported<S>(spec, kind, name)` helper combines that with the
// explicit Exports block (when present) via `sf.exports_pos.is_some()`. This test
// pins down that a .march file's explicit Exports block does NOT appear
// in the default set (the projection is the default; precedence lives in
// `is_exported`).
//
// More directly: an .march file with an `Exports` block restricts its
// effective exported set to only the listed entries. The projection here
// returns the default — but the per-spec `exports_pos` Option (also set on
// MarchFile via the shared front-end's exports parser) is consulted in
// the resolver layer. We assert the projection shape stays default-only;
// Wave B's resolver work will compose them.
#[test]
fn march_explicit_exports_block_does_not_shrink_default_projection() {
    let mf = MarchFile {
        header_fields: vec![header("spec", "arch")],
        components: vec![component("Web"), component("Db")],
        edges: vec![edge_decl("e1", "Web", "Db", None)],
        // An explicit Exports block listing only `Web` — the default-set
        // projection is independent and still lists all of components ∪
        // edges ∪ domain.
        exports: vec![ExportEntry {
            name: "Web".to_string(),
            pos: Pos::default(),
            ..Default::default()
        }],
        ..MarchFile::default()
    };
    let out = default_exports_march(&mf);
    assert_eq!(
        out,
        vec![
            "Web".to_string(),
            "Db".to_string(),
            "e1".to_string(),
            "arch".to_string(),
        ]
    );
}
