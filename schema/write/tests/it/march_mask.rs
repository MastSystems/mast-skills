//! P5-T3: MarchPatchInput / MtypesPatchInput — keyed-leaf upsert + empty-mask guard.
//!
//! These tests prove that:
//! 1. `MarchPatchInput::apply_all` correctly upserts / tombstones `Component` and
//!    `EdgeDecl` entries in a `MarchFile` transient.
//! 2. `MtypesPatchInput::apply_all` correctly upserts / tombstones `EdgeTypeDecl` and
//!    `ComponentTypeDecl` entries in a `MtypesFile` transient.
//! 3. Both `apply_all` implementations reject an all-empty mask with `GateError::EmptyMask`.
//! 4. `MarchPatchInput` and `MtypesPatchInput` structs implement `Default` + `Clone`
//!    (compile-time witness that the `maskable_field!` macro generated them correctly).
//!
//! Per the card LOAD-BEARING TESTING PRINCIPLE:
//! - All tests operate directly on AST transients (`MarchFile`/`MtypesFile`) — zero I/O.
//! - The parse helpers (`parse_single_component` etc.) are tested via the keyed-leaf
//!   mechanism, exercising the full `LeafSource::Parse` round-trip.
//! - The empty-mask guard is the P5-T3 seam contract obligation.

use mast_manager_core::patch::{parse_single_component, parse_single_edge, parse_single_edge_type};
use mast_manager_core::patch::{MarchFile, MtypesFile};
use mast_schema_write::mask::field::GateError;
use mast_schema_write::mask::input::{
    ComponentEntryInput, ComponentTypeEntryInput, EdgeEntryInput, EdgeTypeEntryInput,
    HeaderFieldEntryInput, MarchPatchInput, MtypesPatchInput,
};

// ─── Helpers ─────────────────────────────────────────────────────────────────

/// Minimal `.march` component snippet: one `adapter` component named `MyAdapter`.
///
/// `parse_single_component` parses the whole text as a `.march` file; components
/// are declared at the top level (no `Components:` section header).
const COMPONENT_TEXT: &str = "adapter MyAdapter\n  port: run\n";

/// Alternative component text — uses `library` kind (for the replace test).
const LIBRARY_COMPONENT_TEXT: &str = "library MyAdapter\n  port: api\n";

/// Minimal `.march` edge snippet: one edge named `e1`.
///
/// `.march` edge declarations in the `Edges` section use the
/// `edge <id>: <From> -[<EdgeType>]-> <To>` syntax.
const EDGE_TEXT: &str = "Edges\n  edge e1: MyAdapter -[Connects]-> OtherComp\n";

/// Minimal `.mtypes` edge-type snippet.
///
/// `.mtypes` edge-type declarations live in an `EdgeTypes` block.
const EDGE_TYPE_TEXT: &str = "EdgeTypes\n  edge-type Syncs\n    semantics: data sync dependency\n";

/// Minimal `.mtypes` component-type snippet.
const COMPONENT_TYPE_TEXT: &str =
    "ComponentTypes\n  component-type proxy\n    description: forwarding proxy component\n";

// ─── parse_single_* smoke tests (the parse helpers must work before we use them) ─

#[test]
fn parse_single_component_succeeds() {
    let c = parse_single_component(COMPONENT_TEXT)
        .expect("parse_single_component must succeed on valid component text");
    assert_eq!(c.name, "MyAdapter", "component name must be MyAdapter");
}

#[test]
fn parse_single_edge_succeeds() {
    let e =
        parse_single_edge(EDGE_TEXT).expect("parse_single_edge must succeed on valid edge text");
    assert_eq!(e.id, "e1", "edge id must be e1");
}

#[test]
fn parse_single_edge_type_succeeds() {
    let et = parse_single_edge_type(EDGE_TYPE_TEXT)
        .expect("parse_single_edge_type must succeed on valid edge-type text");
    assert_eq!(et.name, "Syncs", "edge-type name must be Syncs");
}

// ─── MarchPatchInput::apply_all — empty-mask guard ───────────────────────────

#[test]
fn march_mask_empty_mask_rejected() {
    let input = MarchPatchInput::default();
    let _clone = input.clone(); // Clone derive must be present
    let mut mf = MarchFile::default();
    let err = input
        .apply_all(&mut mf)
        .expect_err("all-default MarchPatchInput must be rejected");
    assert!(
        matches!(err, GateError::EmptyMask),
        "expected GateError::EmptyMask, got: {err:?}"
    );
}

#[test]
fn mtypes_mask_empty_mask_rejected() {
    let input = MtypesPatchInput::default();
    let _clone = input.clone(); // Clone derive must be present
    let mut mf = MtypesFile::default();
    let err = input
        .apply_all(&mut mf)
        .expect_err("all-default MtypesPatchInput must be rejected");
    assert!(
        matches!(err, GateError::EmptyMask),
        "expected GateError::EmptyMask, got: {err:?}"
    );
}

// ─── MarchPatchInput::apply_all — component upsert round-trip ────────────────

#[test]
fn march_mask_component_upsert_creates() {
    let mut mf = MarchFile::default();
    assert!(mf.components.is_empty(), "pre-condition: no components");

    let input = MarchPatchInput {
        components: vec![ComponentEntryInput {
            id: "MyAdapter".to_string(),
            component_text: Some(COMPONENT_TEXT.to_string()),
            delete: false,
        }],
        ..Default::default()
    };
    input
        .apply_all(&mut mf)
        .expect("component upsert must succeed");

    assert_eq!(mf.components.len(), 1, "one component must be present");
    assert_eq!(
        mf.components[0].name, "MyAdapter",
        "component name must match"
    );
}

#[test]
fn march_mask_component_upsert_replaces() {
    // Pre-seed MyAdapter with a different shape, then upsert again.
    let mut mf = MarchFile::default();

    // First upsert: create
    MarchPatchInput {
        components: vec![ComponentEntryInput {
            id: "MyAdapter".to_string(),
            component_text: Some(COMPONENT_TEXT.to_string()),
            delete: false,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("first upsert must succeed");
    let first_kind = mf.components[0].component_kind.clone();

    // Second upsert: replace with a different component kind (library instead of adapter)
    MarchPatchInput {
        components: vec![ComponentEntryInput {
            id: "MyAdapter".to_string(),
            component_text: Some(LIBRARY_COMPONENT_TEXT.to_string()),
            delete: false,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("replace upsert must succeed");

    assert_eq!(
        mf.components.len(),
        1,
        "replace must not duplicate the component"
    );
    assert_eq!(mf.components[0].name, "MyAdapter");
    assert_ne!(
        mf.components[0].component_kind, first_kind,
        "component kind must be updated in place"
    );
}

#[test]
fn march_mask_component_tombstone_removes() {
    let mut mf = MarchFile::default();

    // First create MyAdapter.
    MarchPatchInput {
        components: vec![ComponentEntryInput {
            id: "MyAdapter".to_string(),
            component_text: Some(COMPONENT_TEXT.to_string()),
            delete: false,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("create must succeed");
    assert_eq!(mf.components.len(), 1);

    // Now tombstone it.
    MarchPatchInput {
        components: vec![ComponentEntryInput {
            id: "MyAdapter".to_string(),
            component_text: None,
            delete: true,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("tombstone must succeed");

    assert!(
        mf.components.is_empty(),
        "tombstone must remove the component"
    );
}

// ─── MarchPatchInput::apply_all — edge upsert round-trip ─────────────────────

#[test]
fn march_mask_edge_upsert_creates() {
    let mut mf = MarchFile::default();

    let input = MarchPatchInput {
        edges: vec![EdgeEntryInput {
            id: "e1".to_string(),
            edge_text: Some(EDGE_TEXT.to_string()),
            delete: false,
        }],
        ..Default::default()
    };
    input.apply_all(&mut mf).expect("edge upsert must succeed");

    assert_eq!(mf.edges.len(), 1, "one edge must be present");
    assert_eq!(mf.edges[0].id, "e1", "edge id must match");
}

#[test]
fn march_mask_edge_tombstone_removes() {
    let mut mf = MarchFile::default();

    // Create e1.
    MarchPatchInput {
        edges: vec![EdgeEntryInput {
            id: "e1".to_string(),
            edge_text: Some(EDGE_TEXT.to_string()),
            delete: false,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("create edge must succeed");
    assert_eq!(mf.edges.len(), 1);

    // Tombstone e1.
    MarchPatchInput {
        edges: vec![EdgeEntryInput {
            id: "e1".to_string(),
            edge_text: None,
            delete: true,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("tombstone edge must succeed");

    assert!(mf.edges.is_empty(), "tombstone must remove the edge");
}

// ─── MtypesPatchInput::apply_all — edge_type upsert round-trip ───────────────

#[test]
fn mtypes_mask_edge_type_upsert_creates() {
    let mut mf = MtypesFile::default();

    let input = MtypesPatchInput {
        edge_types: vec![EdgeTypeEntryInput {
            name: "Syncs".to_string(),
            edge_type_text: Some(EDGE_TYPE_TEXT.to_string()),
            delete: false,
        }],
        ..Default::default()
    };
    input
        .apply_all(&mut mf)
        .expect("edge-type upsert must succeed");

    assert_eq!(mf.edge_types.len(), 1, "one edge-type must be present");
    assert_eq!(mf.edge_types[0].name, "Syncs", "edge-type name must match");
}

#[test]
fn mtypes_mask_edge_type_tombstone_removes() {
    let mut mf = MtypesFile::default();

    // Create Syncs.
    MtypesPatchInput {
        edge_types: vec![EdgeTypeEntryInput {
            name: "Syncs".to_string(),
            edge_type_text: Some(EDGE_TYPE_TEXT.to_string()),
            delete: false,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("create edge-type must succeed");

    // Tombstone Syncs.
    MtypesPatchInput {
        edge_types: vec![EdgeTypeEntryInput {
            name: "Syncs".to_string(),
            edge_type_text: None,
            delete: true,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("tombstone edge-type must succeed");

    assert!(
        mf.edge_types.is_empty(),
        "tombstone must remove the edge-type"
    );
}

// ─── MtypesPatchInput::apply_all — component_type upsert round-trip ──────────

#[test]
fn mtypes_mask_component_type_upsert_creates() {
    let mut mf = MtypesFile::default();

    let input = MtypesPatchInput {
        component_types: vec![ComponentTypeEntryInput {
            name: "proxy".to_string(),
            component_type_text: Some(COMPONENT_TYPE_TEXT.to_string()),
            delete: false,
        }],
        ..Default::default()
    };
    input
        .apply_all(&mut mf)
        .expect("component-type upsert must succeed");

    assert_eq!(
        mf.component_types.len(),
        1,
        "one component-type must be present"
    );
    assert_eq!(
        mf.component_types[0].name.as_str(),
        "proxy",
        "component-type name must match"
    );
}

#[test]
fn mtypes_mask_component_type_tombstone_removes() {
    let mut mf = MtypesFile::default();

    // Create proxy.
    MtypesPatchInput {
        component_types: vec![ComponentTypeEntryInput {
            name: "proxy".to_string(),
            component_type_text: Some(COMPONENT_TYPE_TEXT.to_string()),
            delete: false,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("create component-type must succeed");

    // Tombstone proxy.
    MtypesPatchInput {
        component_types: vec![ComponentTypeEntryInput {
            name: "proxy".to_string(),
            component_type_text: None,
            delete: true,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("tombstone component-type must succeed");

    assert!(
        mf.component_types.is_empty(),
        "tombstone must remove the component-type"
    );
}

// ─── Card 2.2-pre (1): generic headers on .march AND .mtypes via the mask ─────
//
// Before this card, `.march` / `.mtypes` masks had NO header field at all.  The
// generic `headers` keyed-leaf now gives both kinds mask-mediated header editing
// for the first time.

#[test]
fn march_mask_sets_arbitrary_header() {
    let mut mf = MarchFile::default();
    MarchPatchInput {
        headers: vec![HeaderFieldEntryInput {
            key: "owner".to_string(),
            value: Some("arch-team".to_string()),
            delete: false,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("arbitrary header must land on .march");
    assert!(
        mf.header_fields
            .iter()
            .any(|hf| hf.key == "owner" && hf.value == "arch-team"),
        "owner header must be present on .march"
    );
}

#[test]
fn march_mask_header_only_is_not_empty() {
    // A header-only march mask must NOT be rejected as EmptyMask.
    let mut mf = MarchFile::default();
    let res = MarchPatchInput {
        headers: vec![HeaderFieldEntryInput {
            key: "owner".to_string(),
            value: Some("x".to_string()),
            delete: false,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf);
    assert!(res.is_ok(), "header-only march mask must apply: {res:?}");
}

#[test]
fn march_mask_header_empty_value_rejected() {
    let mut mf = MarchFile::default();
    let err = MarchPatchInput {
        headers: vec![HeaderFieldEntryInput {
            key: "owner".to_string(),
            value: Some("  ".to_string()),
            delete: false,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect_err("empty header value must be rejected on .march");
    assert!(
        matches!(err, GateError::Apply(_)),
        "expected apply gate error, got: {err:?}"
    );
}

#[test]
fn mtypes_mask_sets_arbitrary_header() {
    let mut mf = MtypesFile::default();
    MtypesPatchInput {
        headers: vec![HeaderFieldEntryInput {
            key: "owner".to_string(),
            value: Some("types-team".to_string()),
            delete: false,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("arbitrary header must land on .mtypes");
    assert!(
        mf.header_fields
            .iter()
            .any(|hf| hf.key == "owner" && hf.value == "types-team"),
        "owner header must be present on .mtypes"
    );
}

#[test]
fn mtypes_mask_header_remove() {
    let mut mf = MtypesFile::default();
    // Seed a header, then remove it via delete.
    MtypesPatchInput {
        headers: vec![HeaderFieldEntryInput {
            key: "owner".to_string(),
            value: Some("seed".to_string()),
            delete: false,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("seed header");

    MtypesPatchInput {
        headers: vec![HeaderFieldEntryInput {
            key: "owner".to_string(),
            value: None,
            delete: true,
        }],
        ..Default::default()
    }
    .apply_all(&mut mf)
    .expect("remove header");
    assert!(
        mf.header_fields.iter().all(|hf| hf.key != "owner"),
        "owner header must be removed on .mtypes"
    );
}
