#![forbid(unsafe_code)]
//! `SpecFile` maskable-field registry — single source of truth for `PatchInput`.
//!
//! The `maskable_field!` macro (P3-T1 parser + P3-T2 `impl MaskApply` emitter)
//! generates two items from the registry block below:
//!
//! 1. `pub struct PatchInput { ... }` — 11-field `InputObject` with `#[graphql(default)]`
//!    on every field.  The generated SDL is byte-identical to the Phase-2 hand-written
//!    version (INV-1: exact same field set, same types, same defaults).
//! 2. `impl MaskApply for PatchInput` — S4-ordered `apply_all` with §4.3 auto-flip.
//!
//! # Field set (INV-1 — exact match to `schema.graphql` + hand-written `input.rs`)
//!
//! 11 fields total:
//! - Scalars (3):          `title`, `status`, `version`
//! - Optional headers (2): `design`, `plan`
//! - Keyed-leaf colls (3): `rules`, `invariants`, `defines`
//! - Boundary (2):         `boundary_in` → SDL `boundaryIn`, `boundary_out` → SDL `boundaryOut`
//! - Structured (1):       `compliance`
//!
//! `SpecFile.deps` is intentionally absent — deps editing is deferred (no `dependsOn` field).
//!
//! # SDL byte-equality
//!
//! `boundary_in` / `boundary_out` use snake_case Rust identifiers.  `async_graphql`'s
//! automatic snake→camelCase conversion produces `boundaryIn` / `boundaryOut` in the SDL,
//! byte-identical to the hand-written struct.
//!
//! # `via` resolver contract
//!
//! Every field carries a `via <Resolver>` binding.  Each resolver implements
//! `MaskField<SpecFile>` with the matching `Wire` type.  A wrong or missing
//! `impl MaskField<SpecFile>` fails to compile at the `maskable_field!` line
//! (E0277 / E0599) — the compile-time parity guarantee.

use mast_internal_catalog_macros::maskable_field;

use crate::mask::apply::StatusField;
use crate::mask::field::{GateError, MaskField};
use crate::mask::input::{
    ComponentEntryInput, ComponentTypeEntryInput, DefineEntryInput, EdgeEntryInput,
    EdgeTypeEntryInput, HeaderFieldEntryInput, InvariantEntryInput, RuleEntryInput, RulePatchMode,
};
use crate::mask::resolvers::{
    boundary::BoundaryDirectionReplaceStructured,
    compliance::{ComplianceField, ComplianceWire},
    headers::HeadersCollection,
    keyed::{KeyedLeafCollection, LeafBody, LeafEntry, LeafSource},
    scalar::{OptionalHeaderField, ScalarField, VersionField},
};
use crate::mask::wire::{FieldUpdateBoundaryList, FieldUpdateString, FieldUpdateU32, Tri};
use mast_manager_core::patch::{
    apply_rule_add, apply_rule_remove, apply_rule_update, parse_single_component,
    parse_single_component_type, parse_single_edge, parse_single_edge_type, parse_single_invariant,
    parse_single_rule, Component, ComponentTypeDecl, DefineEntry, Direction, EdgeDecl,
    EdgeTypeDecl, Invariant, MarchFile, MtypesFile, PatchError, PatchLifecycle, Rule, RuleId,
    SpecFile,
};

// ─── make_define — structured converter for defines ─────────────────────────

/// Convert a `DefineEntryInput` to `DefineEntry` for `LeafSource::Structured`.
///
/// HARD-3: no sentinel-string codec; name + value arrive pre-structured.
fn make_define(d: DefineEntryInput) -> DefineEntry {
    DefineEntry {
        name: d.name,
        value: d.value.unwrap_or_default(),
        ..Default::default()
    }
}

// ─── `via` resolver wrappers ─────────────────────────────────────────────────
//
// The macro generates: `<#via as MaskField<#parent>>::apply(&#via, parent, arg)?;`
// For each field.  `arg` is either `self.f.decode()` (scalars/boundaries) or
// `self.f` (collections/structured, passed directly as `Vec<T>`).
//
// Scalar and boundary fields use thin unit-struct wrappers that forward to the
// real resolver.  Collection and structured fields use concrete impls that drive
// the full KeyedLeafCollection / ComplianceField pipeline.

/// Wrapper for `title` → `ScalarField { field: "title", set: |sf, v| sf.spec_title = v }`.
pub(crate) struct ScalarTitle;

impl MaskField<SpecFile> for ScalarTitle {
    type Wire = Tri<String>;
    fn apply(&self, sf: &mut SpecFile, update: Tri<String>) -> Result<(), GateError> {
        ScalarField {
            field: "title",
            set: |sf, v| sf.spec_title = v,
        }
        .apply(sf, update)
    }
}

/// Wrapper for `design` extension header.
pub(crate) struct DesignHeader;

impl MaskField<SpecFile> for DesignHeader {
    type Wire = Tri<String>;
    fn apply(&self, sf: &mut SpecFile, update: Tri<String>) -> Result<(), GateError> {
        OptionalHeaderField { key: "design" }.apply(sf, update)
    }
}

/// Wrapper for `plan` extension header.
pub(crate) struct PlanHeader;

impl MaskField<SpecFile> for PlanHeader {
    type Wire = Tri<String>;
    fn apply(&self, sf: &mut SpecFile, update: Tri<String>) -> Result<(), GateError> {
        OptionalHeaderField { key: "plan" }.apply(sf, update)
    }
}

/// Wrapper for `boundary_in` (SDL: `boundaryIn`) — replaces `In` direction
/// entries, preserving `BoundaryEntry.multiline` (Card 2.2-pre).
pub(crate) struct BoundaryIn;

impl MaskField<SpecFile> for BoundaryIn {
    type Wire = Tri<Vec<crate::mask::input::BoundaryEntryInput>>;
    fn apply(
        &self,
        sf: &mut SpecFile,
        update: Tri<Vec<crate::mask::input::BoundaryEntryInput>>,
    ) -> Result<(), GateError> {
        BoundaryDirectionReplaceStructured { dir: Direction::In }.apply(sf, update)
    }
}

/// Wrapper for `boundary_out` (SDL: `boundaryOut`) — replaces `Out` direction
/// entries, preserving `BoundaryEntry.multiline` (Card 2.2-pre).
pub(crate) struct BoundaryOut;

impl MaskField<SpecFile> for BoundaryOut {
    type Wire = Tri<Vec<crate::mask::input::BoundaryEntryInput>>;
    fn apply(
        &self,
        sf: &mut SpecFile,
        update: Tri<Vec<crate::mask::input::BoundaryEntryInput>>,
    ) -> Result<(), GateError> {
        BoundaryDirectionReplaceStructured {
            dir: Direction::Out,
        }
        .apply(sf, update)
    }
}

/// `rules` keyed-leaf collection resolver.
///
/// Wire: `Vec<RuleEntryInput>` passed directly (no `.decode()`).
///
/// Each entry resolves by precedence (Card 2.2-pre extends the `(text, delete)`
/// quadrant with `status` + `anchors`):
/// - `delete: true` → tombstone (via `KeyedLeafCollection`); `text` + `delete`
///   is the existing `DeleteWithBody` gate error.
/// - `rule_text: Some` → parse + upsert (via `KeyedLeafCollection`).  If `status`
///   is ALSO `Some`, the status + anchors are then applied on the upserted rule.
/// - `status: Some` (no text, no delete) → status-set on the EXISTING rule
///   (mirrors `apply_rule_set_status`): set `rule_status`, replace `anchors`.
/// - none of text/status/delete → `KeyOnly` gate error.
///
/// # Per-entry dispatch mode (Card C, Option 4)
///
/// When a `RuleEntryInput` carries an explicit `mode`, the resolver delegates to
/// the existence-checked manager ops instead of the unconditional keyed path:
/// - `Add`    → `apply_rule_add`    (raises `RuleIdCollision` if the id exists).
/// - `Update` → `apply_rule_update` (raises `RuleNotFound` / `RuleIdMismatch`).
/// - `Remove` → `apply_rule_remove` (raises `RuleNotFound` if the id is absent).
/// - `Upsert` / `None` → the CURRENT keyed-leaf path verbatim (backward-compatible).
///
/// `PatchError` from the manager surfaces as `GateError::Apply(..)` via the
/// already-imported `From`, mirroring the `set_status` precedent.  Existence
/// semantics are RULES-ONLY — the generic `KeyedLeafCollection` engine and the
/// sibling collections (defines/invariants/components/edges/edge-types/
/// component-types) are deliberately untouched.
pub(crate) struct RulesCollection;

impl RulesCollection {
    /// The keyed-leaf mechanism for text-upsert / tombstone (status-agnostic).
    fn keyed() -> KeyedLeafCollection<SpecFile, RuleId, Rule> {
        KeyedLeafCollection {
            name: "rules",
            source: LeafSource::Parse(parse_single_rule),
            key_of: |r: &Rule| r.rule_id,
            upsert: |sf: &mut SpecFile, _k: RuleId, rule: Rule| {
                let id = rule.rule_id;
                if let Some(slot) = sf.rules.iter_mut().find(|r| r.rule_id == id) {
                    *slot = rule;
                } else {
                    sf.rules.push(rule);
                }
            },
            remove: |sf: &mut SpecFile, k: &RuleId| {
                let before = sf.rules.len();
                sf.rules.retain(|r| &r.rule_id != k);
                sf.rules.len() != before
            },
        }
    }

    /// Set `status` + replace `anchors` on the existing rule `id` (mirrors
    /// `apply_rule_set_status`).  The active-requires-anchor invariant is enforced
    /// downstream by the lint write gate, not here.
    fn set_status(
        sf: &mut SpecFile,
        id: RuleId,
        status: &str,
        anchors: Vec<String>,
    ) -> Result<(), GateError> {
        let rule = sf
            .rules
            .iter_mut()
            .find(|r| r.rule_id == id)
            .ok_or(GateError::Apply(PatchError::RuleNotFound(id.get())))?;
        rule.rule_status = PatchLifecycle::from_literal(status);
        rule.anchors = anchors;
        Ok(())
    }

    /// The CURRENT keyed-leaf resolution for one entry (Upsert / `mode: None`).
    ///
    /// Unchanged from the pre-Card-C behavior: unconditional text-upsert /
    /// tombstone via `KeyedLeafCollection`, plus the status-set and KeyOnly
    /// branches.  Used for `RulePatchMode::Upsert` and when `mode` is omitted.
    fn keyed_entry(sf: &mut SpecFile, r: RuleEntryInput) -> Result<(), GateError> {
        let keyed = Self::keyed();
        let id = RuleId::new(r.id);
        let has_text = r.rule_text.is_some();
        // text-upsert / tombstone first (status-agnostic). For a pure
        // status-set (no text, no delete), skip the keyed pass so the
        // KeyOnly gate does not fire — the status branch below handles it.
        if has_text || r.delete {
            keyed.apply_entries(
                sf,
                vec![LeafEntry {
                    id: Some(id),
                    body: r.rule_text.map(LeafBody::Text),
                    delete: r.delete,
                }],
            )?;
        }
        // status-set: applies to the (possibly just-upserted) existing rule.
        if let Some(status) = r.status {
            Self::set_status(sf, id, &status, r.anchors)?;
        } else if !has_text && !r.delete {
            // No text, no status, no delete — key-only request is a gate error.
            keyed.apply_entries(
                sf,
                vec![LeafEntry {
                    id: Some(id),
                    body: None,
                    delete: false,
                }],
            )?;
        }
        Ok(())
    }

    /// `mode: Add` / `Update` require a parsed rule body.  A missing `rule_text`
    /// is a key-only request — the same `EntryFault::KeyOnly` gate the keyed path
    /// raises for a bodyless upsert.
    fn parse_body(r: &RuleEntryInput) -> Result<Rule, GateError> {
        let text = r.rule_text.as_deref().ok_or(GateError::Entry {
            coll: "rules",
            kind: crate::mask::field::EntryFault::KeyOnly,
        })?;
        Ok(parse_single_rule(text)?)
    }
}

impl MaskField<SpecFile> for RulesCollection {
    type Wire = Vec<RuleEntryInput>;

    fn apply(&self, sf: &mut SpecFile, entries: Vec<RuleEntryInput>) -> Result<(), GateError> {
        for r in entries {
            // `mode: None` defaults to `Upsert` — the current keyed behavior — so
            // every existing caller is unchanged (backward-compat).  Only the
            // three imperative modes delegate to the existence-checked manager
            // ops; their `PatchError` surfaces as `GateError::Apply(..)`.
            match r.mode.unwrap_or(RulePatchMode::Upsert) {
                RulePatchMode::Add => {
                    let rule = Self::parse_body(&r)?;
                    apply_rule_add(sf, rule)?;
                }
                RulePatchMode::Update => {
                    let id = RuleId::new(r.id);
                    let rule = Self::parse_body(&r)?;
                    apply_rule_update(sf, id, rule)?;
                }
                RulePatchMode::Remove => {
                    apply_rule_remove(sf, RuleId::new(r.id))?;
                }
                RulePatchMode::Upsert => {
                    Self::keyed_entry(sf, r)?;
                }
            }
        }
        Ok(())
    }
}

/// `invariants` keyed-leaf collection resolver.
///
/// Wire: `Vec<InvariantEntryInput>` passed directly (no `.decode()`).
/// Drives `KeyedLeafCollection<SpecFile, u32, Invariant>` with `LeafSource::Parse`.
pub(crate) struct InvariantsCollection;

impl MaskField<SpecFile> for InvariantsCollection {
    type Wire = Vec<InvariantEntryInput>;

    fn apply(&self, sf: &mut SpecFile, entries: Vec<InvariantEntryInput>) -> Result<(), GateError> {
        let col: KeyedLeafCollection<SpecFile, u32, Invariant> = KeyedLeafCollection {
            name: "invariants",
            source: LeafSource::Parse(parse_single_invariant),
            key_of: |inv: &Invariant| inv.id.n,
            upsert: |sf: &mut SpecFile, key: u32, inv: Invariant| {
                if let Some(slot) = sf.invariant_entries.iter_mut().find(|i| i.id.n == key) {
                    *slot = inv;
                } else {
                    sf.invariant_entries.push(inv);
                }
            },
            remove: |sf: &mut SpecFile, k: &u32| {
                let before = sf.invariant_entries.len();
                sf.invariant_entries.retain(|i| &i.id.n != k);
                sf.invariant_entries.len() != before
            },
        };
        let leaf_entries: Vec<LeafEntry<u32>> = entries
            .into_iter()
            .map(|i| LeafEntry {
                id: Some(i.id),
                body: i.invariant_text.map(LeafBody::Text),
                delete: i.delete,
            })
            .collect();
        col.apply_entries(sf, leaf_entries)
    }
}

/// `defines` keyed-leaf collection resolver.
///
/// Wire: `Vec<DefineEntryInput>` passed directly (no `.decode()`).
/// Drives `KeyedLeafCollection<SpecFile, String, DefineEntry, DefineEntryInput>`
/// with `LeafSource::Structured` (HARD-3: no sentinel-string codec).
pub(crate) struct DefinesCollection;

impl MaskField<SpecFile> for DefinesCollection {
    type Wire = Vec<DefineEntryInput>;

    fn apply(&self, sf: &mut SpecFile, entries: Vec<DefineEntryInput>) -> Result<(), GateError> {
        let col: KeyedLeafCollection<SpecFile, String, DefineEntry, DefineEntryInput> =
            KeyedLeafCollection {
                name: "defines",
                source: LeafSource::Structured(make_define),
                key_of: |d: &DefineEntry| d.name.clone(),
                upsert: |sf: &mut SpecFile, key: String, entry: DefineEntry| {
                    if let Some(slot) = sf.defines.iter_mut().find(|d| d.name == key) {
                        *slot = entry;
                    } else {
                        sf.defines.push(entry);
                    }
                },
                remove: |sf: &mut SpecFile, k: &String| {
                    let before = sf.defines.len();
                    sf.defines.retain(|d| &d.name != k);
                    sf.defines.len() != before
                },
            };
        let leaf_entries: Vec<LeafEntry<String, DefineEntryInput>> = entries
            .into_iter()
            .map(|d| {
                let name = d.name.clone();
                let has_value = d.value.is_some();
                let delete = d.delete;
                LeafEntry {
                    id: Some(name),
                    body: if has_value {
                        Some(LeafBody::Structured(d))
                    } else {
                        None
                    },
                    delete,
                }
            })
            .collect();
        col.apply_entries(sf, leaf_entries)
    }
}

// ─── P5-T3: MarchFile collection resolvers ───────────────────────────────────

/// `components` keyed-leaf collection resolver for `MarchFile`.
///
/// Wire: `Vec<ComponentEntryInput>` passed directly (no `.decode()`).
/// Drives `KeyedLeafCollection<MarchFile, String, Component>` with `LeafSource::Parse`.
pub(crate) struct ComponentsCollection;

impl MaskField<MarchFile> for ComponentsCollection {
    type Wire = Vec<ComponentEntryInput>;

    fn apply(
        &self,
        mf: &mut MarchFile,
        entries: Vec<ComponentEntryInput>,
    ) -> Result<(), GateError> {
        let col: KeyedLeafCollection<MarchFile, String, Component> = KeyedLeafCollection {
            name: "components",
            source: LeafSource::Parse(parse_single_component),
            key_of: |c: &Component| c.name.clone(),
            upsert: |mf: &mut MarchFile, key: String, comp: Component| {
                if let Some(slot) = mf.components.iter_mut().find(|c| c.name == key) {
                    *slot = comp;
                } else {
                    mf.components.push(comp);
                }
            },
            remove: |mf: &mut MarchFile, k: &String| {
                let before = mf.components.len();
                mf.components.retain(|c| &c.name != k);
                mf.components.len() != before
            },
        };
        let leaf_entries: Vec<LeafEntry<String>> = entries
            .into_iter()
            .map(|c| LeafEntry {
                id: Some(c.id),
                body: c.component_text.map(LeafBody::Text),
                delete: c.delete,
            })
            .collect();
        col.apply_entries(mf, leaf_entries)
    }
}

/// `edges` keyed-leaf collection resolver for `MarchFile`.
///
/// Wire: `Vec<EdgeEntryInput>` passed directly (no `.decode()`).
/// Drives `KeyedLeafCollection<MarchFile, String, EdgeDecl>` with `LeafSource::Parse`.
pub(crate) struct EdgesCollection;

impl MaskField<MarchFile> for EdgesCollection {
    type Wire = Vec<EdgeEntryInput>;

    fn apply(&self, mf: &mut MarchFile, entries: Vec<EdgeEntryInput>) -> Result<(), GateError> {
        let col: KeyedLeafCollection<MarchFile, String, EdgeDecl> = KeyedLeafCollection {
            name: "edges",
            source: LeafSource::Parse(parse_single_edge),
            key_of: |e: &EdgeDecl| e.id.clone(),
            upsert: |mf: &mut MarchFile, key: String, edge: EdgeDecl| {
                if let Some(slot) = mf.edges.iter_mut().find(|e| e.id == key) {
                    *slot = edge;
                } else {
                    mf.edges.push(edge);
                }
            },
            remove: |mf: &mut MarchFile, k: &String| {
                let before = mf.edges.len();
                mf.edges.retain(|e| &e.id != k);
                mf.edges.len() != before
            },
        };
        let leaf_entries: Vec<LeafEntry<String>> = entries
            .into_iter()
            .map(|e| LeafEntry {
                id: Some(e.id),
                body: e.edge_text.map(LeafBody::Text),
                delete: e.delete,
            })
            .collect();
        col.apply_entries(mf, leaf_entries)
    }
}

// ─── P5-T3: MtypesFile collection resolvers ──────────────────────────────────

/// `edge_types` keyed-leaf collection resolver for `MtypesFile`.
///
/// Wire: `Vec<EdgeTypeEntryInput>` passed directly (no `.decode()`).
/// Drives `KeyedLeafCollection<MtypesFile, String, EdgeTypeDecl>` with `LeafSource::Parse`.
pub(crate) struct EdgeTypesCollection;

impl MaskField<MtypesFile> for EdgeTypesCollection {
    type Wire = Vec<EdgeTypeEntryInput>;

    fn apply(
        &self,
        mf: &mut MtypesFile,
        entries: Vec<EdgeTypeEntryInput>,
    ) -> Result<(), GateError> {
        let col: KeyedLeafCollection<MtypesFile, String, EdgeTypeDecl> = KeyedLeafCollection {
            name: "edgeTypes",
            source: LeafSource::Parse(parse_single_edge_type),
            key_of: |et: &EdgeTypeDecl| et.name.clone(),
            upsert: |mf: &mut MtypesFile, key: String, et: EdgeTypeDecl| {
                if let Some(slot) = mf.edge_types.iter_mut().find(|e| e.name == key) {
                    *slot = et;
                } else {
                    mf.edge_types.push(et);
                }
            },
            remove: |mf: &mut MtypesFile, k: &String| {
                let before = mf.edge_types.len();
                mf.edge_types.retain(|e| &e.name != k);
                mf.edge_types.len() != before
            },
        };
        let leaf_entries: Vec<LeafEntry<String>> = entries
            .into_iter()
            .map(|e| LeafEntry {
                id: Some(e.name),
                body: e.edge_type_text.map(LeafBody::Text),
                delete: e.delete,
            })
            .collect();
        col.apply_entries(mf, leaf_entries)
    }
}

/// `component_types` keyed-leaf collection resolver for `MtypesFile`.
///
/// Wire: `Vec<ComponentTypeEntryInput>` passed directly (no `.decode()`).
/// Drives `KeyedLeafCollection<MtypesFile, String, ComponentTypeDecl>` with `LeafSource::Parse`.
/// Key is the component-type's `name` as `ComponentKind`; we use its `as_str()` as the key string.
pub(crate) struct ComponentTypesCollection;

impl MaskField<MtypesFile> for ComponentTypesCollection {
    type Wire = Vec<ComponentTypeEntryInput>;

    fn apply(
        &self,
        mf: &mut MtypesFile,
        entries: Vec<ComponentTypeEntryInput>,
    ) -> Result<(), GateError> {
        let col: KeyedLeafCollection<MtypesFile, String, ComponentTypeDecl> = KeyedLeafCollection {
            name: "componentTypes",
            source: LeafSource::Parse(parse_single_component_type),
            key_of: |ct: &ComponentTypeDecl| ct.name.as_str().to_string(),
            upsert: |mf: &mut MtypesFile, key: String, ct: ComponentTypeDecl| {
                if let Some(slot) = mf
                    .component_types
                    .iter_mut()
                    .find(|c| c.name.as_str() == key)
                {
                    *slot = ct;
                } else {
                    mf.component_types.push(ct);
                }
            },
            remove: |mf: &mut MtypesFile, k: &String| {
                let before = mf.component_types.len();
                mf.component_types.retain(|c| c.name.as_str() != k.as_str());
                mf.component_types.len() != before
            },
        };
        let leaf_entries: Vec<LeafEntry<String>> = entries
            .into_iter()
            .map(|e| LeafEntry {
                id: Some(e.name),
                body: e.component_type_text.map(LeafBody::Text),
                delete: e.delete,
            })
            .collect();
        col.apply_entries(mf, leaf_entries)
    }
}

// ─── Registry ─────────────────────────────────────────────────────────────────

maskable_field! {
    /// The full merge mask for a `patchSpec` mutation.
    ///
    /// Every field carries `#[graphql(default)]` so omitting it is `Unchanged` (no
    /// effect on that field).  The S4 merge order — scalars → collections →
    /// boundaries → compliance — is fixed in `MaskApply::apply_all`.
    ///
    /// An all-default (entirely-omitted) `PatchInput` is rejected with
    /// `GateError::EmptyMask`.
    parent SpecFile, input PatchInput {
        // ── Scalars ──
        /// Spec title (required field — `Clear` is a gate error).
        title   => scalar(required)              : FieldUpdateString   -> spec_title   via ScalarTitle,
        /// Spec lifecycle status (required field — `Clear` is a gate error).
        ///
        /// When omitted (`Unchanged`), the §4.3 auto-flip may promote the spec from
        /// `Pending` to `Active` if no pending rules remain after the merge.
        status  => scalar(required)              : FieldUpdateString   -> status       via StatusField,
        /// Spec version (required u32 — `Clear` is a gate error).
        version => scalar(req_u32)               : FieldUpdateU32      -> version      via VersionField,

        // ── Optional extension headers ──
        /// `design:` extension header (optional — `Clear` removes it).
        design  => optional_header(key="design") : FieldUpdateString   -> header_fields via DesignHeader,
        /// `plan:` extension header (optional — `Clear` removes it).
        plan    => optional_header(key="plan")   : FieldUpdateString   -> header_fields via PlanHeader,
        /// Generic extension headers (arbitrary non-core keys) — set/remove per key.
        headers => keyed_header                  : Vec<HeaderFieldEntryInput> -> header_fields via HeadersCollection,

        // ── Keyed-leaf collections (via = collection resolver; arg passed as raw Vec) ──
        /// Batch of rule upserts / tombstones.
        rules      => keyed_leaf_parse(parse_single_rule)       : Vec<RuleEntryInput>      -> rules           via RulesCollection,
        /// Batch of invariant upserts / tombstones.
        invariants => keyed_leaf_parse(parse_single_invariant)  : Vec<InvariantEntryInput> -> invariant_entries via InvariantsCollection,
        /// Batch of define upserts / tombstones.
        defines    => keyed_leaf_structured(make_define)         : Vec<DefineEntryInput>    -> defines         via DefinesCollection,

        // ── Boundary direction-replace (multiline-preserving — Card 2.2-pre) ──
        /// Replace all `in:` boundary entries (direction-scoped replace-list).
        boundary_in  => direction_replace(In)    : FieldUpdateBoundaryList -> boundary via BoundaryIn,
        /// Replace all `out:` boundary entries (direction-scoped replace-list).
        boundary_out => direction_replace(Out)   : FieldUpdateBoundaryList -> boundary via BoundaryOut,

        // ── Structured compliance ──
        /// Compliance block mutations (forward-only ratchet enforced by resolver).
        compliance => structured                 : Vec<ComplianceWire>   -> compliance  via ComplianceField,
    }

    /// Merge mask for a `patchMarch` mutation on a `.march` file.
    ///
    /// Fields `components` and `edges` are keyed-leaf collections;
    /// every field carries `#[graphql(default)]` so omitting it is `Unchanged`.
    ///
    /// No §4.3 auto-flip: `.march` files have no `Pending`/`Active` lifecycle
    /// managed by the mask layer (the seam contract from P5-T3).
    parent MarchFile, input MarchPatchInput {
        /// Batch of component upserts / tombstones.
        components => keyed_leaf_parse(parse_single_component) : Vec<ComponentEntryInput> -> components via ComponentsCollection,
        /// Batch of edge upserts / tombstones.
        edges      => keyed_leaf_parse(parse_single_edge)      : Vec<EdgeEntryInput>      -> edges      via EdgesCollection,
        /// Generic extension headers (arbitrary non-core keys) — set/remove per key.
        headers    => keyed_header                             : Vec<HeaderFieldEntryInput> -> header_fields via HeadersCollection,
    }

    /// Merge mask for a `patchMtypes` mutation on a `.mtypes` file.
    ///
    /// Fields `edgeTypes` (SDL: `edgeTypes`) and `componentTypes` (SDL: `componentTypes`)
    /// are keyed-leaf collections.
    /// No §4.3 auto-flip.
    parent MtypesFile, input MtypesPatchInput {
        /// Batch of edge-type upserts / tombstones.
        edge_types      => keyed_leaf_parse(parse_single_edge_type)      : Vec<EdgeTypeEntryInput>      -> edge_types      via EdgeTypesCollection,
        /// Batch of component-type upserts / tombstones.
        component_types => keyed_leaf_parse(parse_single_component_type) : Vec<ComponentTypeEntryInput> -> component_types via ComponentTypesCollection,
        /// Generic extension headers (arbitrary non-core keys) — set/remove per key.
        headers         => keyed_header                                  : Vec<HeaderFieldEntryInput> -> header_fields via HeadersCollection,
    }
}

// ─── Card C: rule-mode existence dispatch tests ──────────────────────────────
//
// These exercise `RulesCollection::apply` THROUGH the mask (the resolver), not
// the manager `patch.rs` ops directly.  They mirror the manager's existence
// tests but assert the `PatchError` arrives wrapped in `GateError::Apply(..)`,
// and that the spec is left unmutated on the error path.  The `Upsert`/`None`
// cases confirm the keyed-leaf behavior is unchanged (backward-compat).
#[cfg(test)]
mod card_c_rule_modes {
    use super::*;

    /// A minimally-valid rule body: `parse_single_rule` yields a `Rule` whose
    /// `rule_id` is `n`.
    fn rule_text(n: u32) -> String {
        format!("Rule R{n} [pending]\n  Given a\n  Then b\n")
    }

    /// Seed a `SpecFile` with one parsed rule `n` (via the real parser, so the
    /// fixture matches what a write would actually persist).
    fn spec_with_rule(n: u32) -> SpecFile {
        let mut sf = SpecFile::default();
        sf.rules
            .push(parse_single_rule(&rule_text(n)).expect("seed rule parses"));
        sf
    }

    fn entry(id: u32, mode: RulePatchMode, text: Option<String>) -> RuleEntryInput {
        RuleEntryInput {
            id,
            rule_text: text,
            mode: Some(mode),
            ..Default::default()
        }
    }

    fn apply(sf: &mut SpecFile, e: RuleEntryInput) -> Result<(), GateError> {
        RulesCollection.apply(sf, vec![e])
    }

    /// `Rule`/`SpecFile` do not derive `PartialEq`, so we snapshot the observable
    /// shape (rule ids + statuses) to assert the error path left the spec
    /// untouched.
    fn snapshot(sf: &SpecFile) -> Vec<(u32, PatchLifecycle)> {
        sf.rules
            .iter()
            .map(|r| (r.rule_id.get(), r.rule_status.clone()))
            .collect()
    }

    // ── Add ──────────────────────────────────────────────────────────────────

    #[test]
    fn add_on_existing_id_raises_collision_no_mutation() {
        let mut sf = spec_with_rule(1);
        let before = snapshot(&sf);
        let err = apply(&mut sf, entry(1, RulePatchMode::Add, Some(rule_text(1)))).unwrap_err();
        assert!(
            matches!(err, GateError::Apply(PatchError::RuleIdCollision(1))),
            "expected Apply(RuleIdCollision(1)), got {err:?}"
        );
        assert_eq!(
            snapshot(&sf),
            before,
            "Add collision must not mutate the spec"
        );
    }

    #[test]
    fn add_new_id_succeeds() {
        let mut sf = spec_with_rule(1);
        apply(&mut sf, entry(2, RulePatchMode::Add, Some(rule_text(2)))).unwrap();
        let ids: Vec<u32> = sf.rules.iter().map(|r| r.rule_id.get()).collect();
        assert_eq!(ids, vec![1, 2]);
    }

    // ── Update ────────────────────────────────────────────────────────────────

    #[test]
    fn update_absent_id_raises_not_found_no_mutation() {
        let mut sf = spec_with_rule(1);
        let before = snapshot(&sf);
        let err = apply(&mut sf, entry(9, RulePatchMode::Update, Some(rule_text(9)))).unwrap_err();
        assert!(
            matches!(err, GateError::Apply(PatchError::RuleNotFound(9))),
            "expected Apply(RuleNotFound(9)), got {err:?}"
        );
        assert_eq!(snapshot(&sf), before, "Update of absent id must not mutate");
    }

    #[test]
    fn update_body_id_mismatch_raises_mismatch_no_mutation() {
        // entry id is 1 but the body declares R2 → RuleIdMismatch.
        let mut sf = spec_with_rule(1);
        let before = snapshot(&sf);
        let err = apply(&mut sf, entry(1, RulePatchMode::Update, Some(rule_text(2)))).unwrap_err();
        assert!(
            matches!(
                err,
                GateError::Apply(PatchError::RuleIdMismatch {
                    expected: 1,
                    got: 2
                })
            ),
            "expected Apply(RuleIdMismatch {{1,2}}), got {err:?}"
        );
        assert_eq!(snapshot(&sf), before, "Update mismatch must not mutate");
    }

    #[test]
    fn update_existing_id_succeeds() {
        let mut sf = spec_with_rule(1);
        apply(&mut sf, entry(1, RulePatchMode::Update, Some(rule_text(1)))).unwrap();
        assert_eq!(sf.rules.len(), 1);
        assert_eq!(sf.rules[0].rule_id.get(), 1);
    }

    // ── Remove ────────────────────────────────────────────────────────────────

    #[test]
    fn remove_absent_id_raises_not_found_no_mutation() {
        let mut sf = spec_with_rule(1);
        let before = snapshot(&sf);
        let err = apply(&mut sf, entry(7, RulePatchMode::Remove, None)).unwrap_err();
        assert!(
            matches!(err, GateError::Apply(PatchError::RuleNotFound(7))),
            "expected Apply(RuleNotFound(7)), got {err:?}"
        );
        assert_eq!(snapshot(&sf), before, "Remove of absent id must not mutate");
    }

    #[test]
    fn remove_existing_id_succeeds() {
        let mut sf = spec_with_rule(1);
        apply(&mut sf, entry(1, RulePatchMode::Remove, None)).unwrap();
        assert!(sf.rules.is_empty());
    }

    // ── Upsert / None — backward-compat (unconditional keyed behavior) ─────────

    #[test]
    fn upsert_mode_replaces_existing_without_collision() {
        // Upsert over an existing id must NOT raise RuleIdCollision (that's the
        // Add-only guard) — it replaces in place, like the pre-Card-C path.
        let mut sf = spec_with_rule(1);
        apply(&mut sf, entry(1, RulePatchMode::Upsert, Some(rule_text(1)))).unwrap();
        assert_eq!(sf.rules.len(), 1);
        assert_eq!(sf.rules[0].rule_id.get(), 1);
    }

    #[test]
    fn upsert_mode_creates_when_absent() {
        let mut sf = SpecFile::default();
        apply(&mut sf, entry(5, RulePatchMode::Upsert, Some(rule_text(5)))).unwrap();
        assert_eq!(sf.rules.len(), 1);
        assert_eq!(sf.rules[0].rule_id.get(), 5);
    }

    #[test]
    fn mode_none_is_unconditional_keyed_upsert() {
        // `mode: None` (the default) keeps the keyed create-or-replace: creating
        // an absent rule and replacing an existing one both succeed silently.
        let mut sf = SpecFile::default();
        let mut e = entry(3, RulePatchMode::Upsert, Some(rule_text(3)));
        e.mode = None;
        apply(&mut sf, e).unwrap();
        assert_eq!(sf.rules.len(), 1);
        // Re-applying over the now-existing id with mode:None still succeeds
        // (no RuleIdCollision) — proving the keyed path, not Add, is taken.
        let mut e2 = entry(3, RulePatchMode::Upsert, Some(rule_text(3)));
        e2.mode = None;
        apply(&mut sf, e2).unwrap();
        assert_eq!(sf.rules.len(), 1);
    }

    #[test]
    fn add_without_body_is_key_only_gate() {
        // Add/Update require a body to parse; a missing one is the KeyOnly gate
        // (not a manager Apply error).
        let mut sf = SpecFile::default();
        let err = apply(&mut sf, entry(1, RulePatchMode::Add, None)).unwrap_err();
        assert!(
            matches!(err, GateError::Entry { coll: "rules", .. }),
            "expected Entry KeyOnly gate, got {err:?}"
        );
    }
}
