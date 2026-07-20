#![forbid(unsafe_code)]

//! Typed-graph vocabulary for the mast corpus data plane.
//!
//! This crate owns the closed sum-types used by `mast-store` (and the future
//! L6 architecture store) to express nodes, edges, and cross-layer links over
//! the corpus. Per `specs/corpus-graph-unification.mspec` R1-R7 and
//! `specs/lang-march.mspec` R1, R22:
//!
//! * `NodeKind` / `EdgeKind` enumerate node and edge categories. `NodeKind`
//!   is a flat `#[non_exhaustive]` enum; call [`NodeKind::layer`] to derive
//!   which architectural layer a kind belongs to. `EdgeKind` retains the
//!   nested per-layer sub-enum form (`L7EdgeKind`, `L6EdgeKind`) because edge
//!   matches commonly dispatch on the whole layer at once.
//! * `Layer` tags every `Node` and `Edge` with the architectural layer that
//!   produced it (L7 spec text today, L6 architecture and L5 infra later).
//! * `NodeId` is itself a sum-type carrying the natural key for each
//!   `NodeKind` variant — the discriminant IS the kind, so pattern-matching
//!   on a `NodeId` yields both the kind and the key simultaneously.
//!   Variants are partitioned by a structural axis: a node either has no
//!   parent entity ([`RootNodeId`] — Spec, Domain, EdgeType, FileRef) or its
//!   identity includes a parent root's key ([`ChildNodeId`] — Rule, Define,
//!   Invariant, Component, Connection). This Root/Child split makes the
//!   "has a parent" property a compile-time invariant.
//! * `NodePayload` / `EdgePayload` hold the kind-specific data structs as
//!   nested layer sums (L7Payload + L6Payload, L7EdgePayload + L6EdgePayload)
//!   matching `NodeKind` / `EdgeKind`. Field shapes are field-for-field
//!   copies of today's `mast-store` record types for the L7 surface so the
//!   serde wire shape is byte-identical after the storage-layout pivot
//!   (`invariant.serde_byte_parity`). The outer wrappers use
//!   `#[serde(untagged)]` so the L7 wire shape is preserved unchanged.
//! * `Node` and `Edge` are the central typed-graph primitives that replace
//!   the per-record `Vec` slices in `mast-store`.
//! * `CrossLayerLink` carries references that cross a `Layer` boundary; in
//!   v1 the collection stays empty (no L7-only spec populates it).
//!
//! `mast-lang-ast`'s `Pos` type is re-exported here so source-line attribution
//! lives in one place — the `Node` and `Edge` `pos` fields use this re-export.
//! All other AST and identity types (`SpecId`, `RuleId`, `Lifecycle`,
//! `SpecFile`, `RuleSegment`, …) flow to `mast-store` through its own
//! narrow ingestion-time dependency on `mast-lang-ast`, not through this
//! crate. This keeps `mast-internal-graph-core` a sharp typed-graph
//! vocabulary rather than a broad AST-proxy facade.

use mast_lang_ast::{Lifecycle, RuleId, RuleIdSet, SpecId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ─── FileRefPath ──────────────────────────────────────────────────────────────

/// A validated file-reference path: any path that does NOT end in `.mspec`,
/// `.march`, or `.mtypes`. Those file types have their own first-class node
/// kinds in the corpus graph (`Spec`, `Domain`, `EdgeType`); a `References`
/// or `Targets` edge must point to a source file, documentation file, or
/// similar non-spec artifact.
///
/// Construction is the only validation point — holding a `FileRefPath` is
/// proof that the path is not a spec/arch/types file.
#[derive(Debug, Clone, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct FileRefPath(String);

impl FileRefPath {
    pub fn new(path: impl Into<String>) -> Result<Self, FileRefError> {
        let path = path.into();
        if is_spec_file_extension(&path) {
            return Err(FileRefError::SpecFilePath(path));
        }
        Ok(Self(path))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Error produced when a file-reference path points at a spec/arch/types file.
#[derive(Debug, thiserror::Error)]
pub enum FileRefError {
    #[error("file ref cannot point to a spec/arch/types file: {0}")]
    SpecFilePath(String),
}

fn is_spec_file_extension(path: &str) -> bool {
    path.ends_with(".mspec") || path.ends_with(".march") || path.ends_with(".mtypes")
}

// `Pos` is the only re-export from mast-lang-ast per the {pos_reexport}
// Define in corpus-graph-unification. Every other AST or identity type is
// imported privately in this crate where the payload structs need it, and
// downstream consumers reach those types via their own narrow lang-ast edge.
pub use mast_lang_ast::Pos;

// ─── Layer ────────────────────────────────────────────────────────────────────

/// The architectural layer that produced a `Node` or `Edge`.
///
/// Every node and edge stored in the corpus carries a `Layer` tag so a future
/// shared corpus can hold L7 spec text, L6 architecture, and L5 infrastructure
/// data side-by-side without ambiguity (`invariant.layer_tag_present`).
/// Records produced by `mast-store` from today's `.mspec` corpus are tagged
/// `Layer::L7Spec`.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq, Serialize)]
pub enum Layer {
    L7Spec,
    L6Arch,
    L5Infra,
}

// ─── NodeKind ─────────────────────────────────────────────────────────────────

/// Flat sum type categorising every kind of node the corpus can hold.
///
/// `NodeKind` is `#[non_exhaustive]` so future layers can add variants
/// without breaking existing exhaustive matches. The architectural layer a
/// node belongs to is NOT encoded in the variant wrapper — call
/// [`NodeKind::layer`] to derive it from the kind. This keeps pattern
/// matches flat: `NodeKind::Spec` instead of `NodeKind::L7(L7NodeKind::Spec)`.
///
/// Serde serialises each variant as its bare name (`NodeKind::Spec` → `"Spec"`)
/// matching the previous nested layout's `#[serde(untagged)]` wire shape —
/// `invariant.serde_byte_parity`.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq, Serialize)]
#[non_exhaustive]
pub enum NodeKind {
    // ── L7 spec-text layer ──────────────────────────────────────────────────
    Spec,
    Rule,
    Define,
    Invariant,
    // ── L6 architecture layer ───────────────────────────────────────────────
    /// L6 domain (`.march` file `spec:` value).
    Domain,
    /// L6 component declaration within a domain.
    Component,
    /// L6 connection (`edge <id>: A -[T]-> B` line).
    Connection,
    /// L6 edge-type declared in `arch.mtypes`. Project-global, no domain scope.
    EdgeType,
    /// L6 component-type declared in `arch.mtypes`. Project-global, no domain scope.
    ComponentType,
    // ── Project-global (layer-agnostic) ─────────────────────────────────────
    /// A non-spec source file referenced or targeted by corpus nodes.
    /// Path is guaranteed NOT to end in `.mspec`, `.march`, or `.mtypes`.
    /// Deduplicated by path across the entire corpus.
    FileRef,
}

impl NodeKind {
    /// Returns the architectural layer this node kind belongs to, or `None`
    /// for layer-agnostic kinds (currently only [`NodeKind::FileRef`]).
    pub fn layer(&self) -> Option<Layer> {
        match self {
            NodeKind::Spec | NodeKind::Rule | NodeKind::Define | NodeKind::Invariant => {
                Some(Layer::L7Spec)
            }
            NodeKind::Domain
            | NodeKind::Component
            | NodeKind::Connection
            | NodeKind::EdgeType
            | NodeKind::ComponentType => Some(Layer::L6Arch),
            NodeKind::FileRef => None,
        }
    }
}

// ─── EdgeKind ─────────────────────────────────────────────────────────────────

/// Closed sum type categorising every kind of edge the corpus can hold.
///
/// `EdgeKind` is `#[non_exhaustive]` over per-layer closed sub-enums per
/// `lang-march` R22 `nested_edge_kind`. `CitesPlaceholder` is intentionally
/// NOT a variant — placeholder-resolution lookups operate over rule-segment
/// text at query time, not as stored graph edges.
///
/// `#[serde(untagged)]` preserves the L7 wire shape per
/// `invariant.serde_byte_parity`.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq, Serialize)]
#[non_exhaustive]
#[serde(untagged)]
pub enum EdgeKind {
    L7(L7EdgeKind),
    L6(L6EdgeKind),
}

/// Closed (NOT `#[non_exhaustive]`) sub-enum of `EdgeKind` covering the L7
/// spec-text layer.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq, Serialize)]
pub enum L7EdgeKind {
    Cites,
    DependsOn,
    Extends,
    References,
    Targets,
}

/// Closed (NOT `#[non_exhaustive]`) sub-enum of `EdgeKind` covering the L6
/// architecture layer. Closure on the L6 surface includes `{Connects, Exposes, Composes}`.
/// `ImplementedBy` is explicitly excluded in v1.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq, Serialize)]
pub enum L6EdgeKind {
    Connects,
    Exposes,
    Composes,
}

// ─── Direction ────────────────────────────────────────────────────────────────

/// Walk direction for the corpus traversal engine.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq, Serialize)]
pub enum Direction {
    Outbound,
    Inbound,
}

// ─── NodeId ───────────────────────────────────────────────────────────────────

/// Identifier sum-type for nodes; the discriminant IS the kind.
///
/// Pattern-matching on a `NodeId` yields both the kind and the natural key
/// simultaneously, so no separate runtime kind field is needed. Variants
/// are partitioned by a structural axis: a node either has no parent entity
/// ([`RootNodeId`] — Spec, Domain, EdgeType, FileRef) or its identity
/// includes a parent root's key ([`ChildNodeId`] — Rule, Define, Invariant,
/// Component, Connection). This Root/Child split makes the "has a parent"
/// property a compile-time invariant.
///
/// Cross-root relationships (DependsOn, Extends, Cites, References→FileRef)
/// are modelled as typed edges in the corpus graph — foreign keys on both
/// endpoints. If both endpoints of an edge are `Root` nodes, the edge is
/// definitionally cross-tree.
#[derive(Debug, Clone, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum NodeId {
    /// Node with no parent entity — a corpus root.
    Root(RootNodeId),
    /// Node whose identity includes a parent root's key.
    Child(ChildNodeId),
}

/// `NodeId` variants with no parent entity.
///
/// Cross-root relationships (DependsOn, Extends, Cites, References→FileRef)
/// are modelled as typed edges in the corpus graph — foreign keys on both
/// endpoints. The root partition makes this structural: if both endpoints of
/// an edge are `Root` nodes, the edge is definitionally cross-tree.
#[derive(Debug, Clone, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum RootNodeId {
    /// L7 spec (`.mspec` file). Identity is the spec ID string.
    Spec(SpecId),
    /// L6 domain (`.march` file `spec:` value). Identity is the domain's spec ID.
    Domain(SpecId),
    /// L6 edge-type declared in `arch.mtypes`. Globally unique, no domain context.
    EdgeType(String),
    /// L6 component-type declared in `arch.mtypes`. Globally unique, no domain context.
    ComponentType(String),
    /// Non-spec file referenced or targeted by corpus nodes.
    /// Path guaranteed NOT to end in `.mspec`, `.march`, or `.mtypes`.
    FileRef(FileRefPath),
}

/// `NodeId` variants whose identity includes a parent root's key.
///
/// Every variant carries its parent's `SpecId` as the first field. The
/// [`parent_id`](Self::parent_id) accessor is infallible by construction —
/// child identity without a parent is structurally impossible.
#[derive(Debug, Clone, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ChildNodeId {
    // L7 children of Spec ───────────────────────────────────────────────────
    Rule(SpecId, u32),
    Define(SpecId, String),
    Invariant(SpecId, usize),
    // L6 children of Domain ─────────────────────────────────────────────────
    Component(SpecId, String),
    Connection(SpecId, String),
}

impl ChildNodeId {
    /// Returns the parent root's `SpecId` (spec ID for L7 children, domain ID
    /// for L6 children). Infallible by construction.
    pub fn parent_id(&self) -> &SpecId {
        match self {
            ChildNodeId::Rule(id, _)
            | ChildNodeId::Define(id, _)
            | ChildNodeId::Invariant(id, _)
            | ChildNodeId::Component(id, _)
            | ChildNodeId::Connection(id, _) => id,
        }
    }

    /// Returns the `NodeKind` discriminant of this child id.
    pub fn kind(&self) -> NodeKind {
        match self {
            ChildNodeId::Rule(_, _) => NodeKind::Rule,
            ChildNodeId::Define(_, _) => NodeKind::Define,
            ChildNodeId::Invariant(_, _) => NodeKind::Invariant,
            ChildNodeId::Component(_, _) => NodeKind::Component,
            ChildNodeId::Connection(_, _) => NodeKind::Connection,
        }
    }
}

impl RootNodeId {
    /// Returns the `NodeKind` discriminant of this root id.
    pub fn kind(&self) -> NodeKind {
        match self {
            RootNodeId::Spec(_) => NodeKind::Spec,
            RootNodeId::Domain(_) => NodeKind::Domain,
            RootNodeId::EdgeType(_) => NodeKind::EdgeType,
            RootNodeId::ComponentType(_) => NodeKind::ComponentType,
            RootNodeId::FileRef(_) => NodeKind::FileRef,
        }
    }
}

impl NodeId {
    /// Returns the `NodeKind` discriminant of this id.
    pub fn kind(&self) -> NodeKind {
        match self {
            NodeId::Root(r) => r.kind(),
            NodeId::Child(c) => c.kind(),
        }
    }

    /// Returns the parent `SpecId` for child nodes, or `None` for root nodes.
    ///
    /// Root nodes (Spec, Domain, EdgeType, FileRef) have no parent — they ARE
    /// the roots. Child nodes (Rule, Define, Invariant, Component, Connection)
    /// always have a parent; use [`ChildNodeId::parent_id`] directly when you
    /// already hold a `NodeId::Child`.
    pub fn owner(&self) -> Option<&SpecId> {
        match self {
            NodeId::Root(_) => None,
            NodeId::Child(c) => Some(c.parent_id()),
        }
    }

    // ── Ergonomic constructors ──────────────────────────────────────────
    //
    // The Root/Child split adds one layer of enum nesting; these helpers
    // let call sites stay flat-looking — `NodeId::rule(s, n)` instead of
    // `NodeId::Child(ChildNodeId::Rule(s, n))`.

    pub fn spec(id: SpecId) -> Self {
        NodeId::Root(RootNodeId::Spec(id))
    }
    pub fn rule(id: SpecId, n: u32) -> Self {
        NodeId::Child(ChildNodeId::Rule(id, n))
    }
    pub fn define(id: SpecId, name: String) -> Self {
        NodeId::Child(ChildNodeId::Define(id, name))
    }
    pub fn invariant(id: SpecId, ord: usize) -> Self {
        NodeId::Child(ChildNodeId::Invariant(id, ord))
    }
    pub fn domain(id: SpecId) -> Self {
        NodeId::Root(RootNodeId::Domain(id))
    }
    pub fn component(id: SpecId, name: String) -> Self {
        NodeId::Child(ChildNodeId::Component(id, name))
    }
    pub fn connection(id: SpecId, edge: String) -> Self {
        NodeId::Child(ChildNodeId::Connection(id, edge))
    }
    pub fn edge_type(name: String) -> Self {
        NodeId::Root(RootNodeId::EdgeType(name))
    }
    pub fn component_type(name: String) -> Self {
        NodeId::Root(RootNodeId::ComponentType(name))
    }
    pub fn file_ref(path: FileRefPath) -> Self {
        NodeId::Root(RootNodeId::FileRef(path))
    }
}

impl From<RootNodeId> for NodeId {
    fn from(r: RootNodeId) -> Self {
        NodeId::Root(r)
    }
}

impl From<ChildNodeId> for NodeId {
    fn from(c: ChildNodeId) -> Self {
        NodeId::Child(c)
    }
}

// ─── L7 payload data structs ──────────────────────────────────────────────────
//
// These are field-for-field copies of today's `mast-store` record types
// (`SpecRecord`, `RuleRecord`, `DefRecord`, `InvRecord`, `DepRecord`,
// `ExtRecord`, `CiteRecord`, `RefRecord`, `TargetRecord`). Field order,
// types, and serde attributes are preserved exactly so the JSON wire shape
// stays byte-identical after the storage-layout pivot in `mast-store`
// (`invariant.serde_byte_parity`).

/// Denormalized view of a linked spec.
#[derive(Debug, Clone, Serialize)]
pub struct SpecData {
    pub spec_id: SpecId,
    pub title: String,
    pub status: Lifecycle,
    pub version: u32,
    pub file_path: String,
    pub rule_count: usize,
    pub ref_count: usize,
    pub target_count: usize,
    /// Domain-internal: not part of CLI wire shape (Go's `jsonSpec` omits).
    #[serde(skip)]
    pub extends_id: SpecId,
    /// Domain-internal: not part of CLI wire shape (Go's `jsonSpec` omits).
    #[serde(skip)]
    pub dep_count: usize,
    /// Domain-internal: not part of CLI wire shape (Go's `jsonSpec` omits).
    #[serde(skip)]
    pub def_count: usize,
    /// Domain-internal: not part of CLI wire shape (Go's `jsonSpec` omits).
    #[serde(skip)]
    pub inv_count: usize,
    /// Extension-only header values (core keys filtered out). Always non-nil.
    /// Domain-internal: used by `specs_by_custom_field` query, not part of
    /// CLI wire shape (Go's `jsonSpec` omits).
    #[serde(skip)]
    pub custom_fields: HashMap<String, String>,
    /// Value of the optional `archetype:` extension header (empty string when
    /// the header is absent). Surfaced separately from `custom_fields` so the
    /// schema-side `Spec.archetype` resolver can return a real value without
    /// re-walking the custom-field map. Domain-internal: not part of CLI wire
    /// shape (Go's `jsonSpec` omits).
    #[serde(skip)]
    pub archetype: String,
    /// Constitution spec-ids this spec certifies compliance with via a mast/3
    /// `Compliance <C>` block (both the `.mspec` `MspecCertification` variant
    /// and the `.march` `MarchEnforcement` variant count). Sorted, deduplicated.
    /// This is the block-era counterpart to the legacy `certify-<C>:` extension
    /// header, which still lives in `custom_fields` for `.march` files that have
    /// not yet migrated. The governance facet (`governed_specs_for`) unions
    /// both sources. Empty when the spec declares no `Compliance` blocks.
    /// Domain-internal: not part of CLI wire shape.
    #[serde(skip)]
    pub certifies: Vec<String>,
    /// The canonical formatted source text for this spec, produced at
    /// corpus ingest time via `mast_lang_format::format_spec(&sf)`. The
    /// `mast spec read` runner consumes this through the schema bridge so
    /// the query path never re-reads the file or re-runs the formatter.
    /// Empty only for specs synthesized in-memory without passing through
    /// the formatter (which the load pipeline does not produce).
    /// Domain-internal: not part of CLI wire shape (the formatted text is
    /// source content, not a denormalized data field).
    #[serde(skip)]
    pub formatted: String,
    /// Per-constitution per-rule compliance states projected from this spec's
    /// mast/3 `Compliance <C>` blocks in the `MspecCertification(PerRule)` form
    /// (`certified: R1 / pending: R2 / waive: R3 because "..."`). Keyed by
    /// constitution spec-id. The `certified: yes` (`All`) shorthand is NOT
    /// recorded here — it certifies every rule and carries no per-rule pending/
    /// waive. This is the block-era replacement for the legacy
    /// `pending-<C>:` / `waive-<C>:` extension headers (gov-compliance). Empty
    /// when the spec declares no per-rule `Compliance` block.
    /// Domain-internal: not part of CLI wire shape.
    ///
    /// Boxed so the `SpecData` footprint (and therefore the `L7NodePayload::Spec`
    /// enum variant) stays small — per-rule compliance is rare, so the common
    /// case pays only a pointer.
    #[serde(skip)]
    pub mspec_compliance: Box<HashMap<String, MspecComplianceState>>,
}

/// The three per-rule compliance rule-id sets a `.mspec` `Compliance` block
/// declares for one constitution (the `MspecCert::PerRule` arm). Each field is
/// a [`RuleIdSet`] — the one cross-layer "set of rule ids" representation,
/// sorted+deduped behind a single constructor. Disjointness (a rule in at most
/// one set) is a lint invariant, not enforced structurally here. `RuleIdSet`
/// serializes to the same sorted JSON number array the prior `Vec<u32>` did.
#[derive(Debug, Clone, Default, Serialize)]
pub struct MspecComplianceState {
    pub certified: RuleIdSet,
    pub pending: RuleIdSet,
    pub waived: RuleIdSet,
}

/// Denormalized view of a rule within a spec.
#[derive(Debug, Clone, Serialize)]
pub struct RuleData {
    pub spec_id: SpecId,
    pub rule_id: RuleId,
    pub status: Lifecycle,
    pub constraint_count: usize,
    /// The normative prefix shared by every constraint on this rule
    /// (`MUST`, `MUST NOT`, `SHOULD`, `SHOULD NOT`, or `MAY`). `None` when
    /// constraints disagree on a prefix, when no constraints carry a
    /// normative prefix, or when the rule has no constraints. Domain-internal:
    /// not part of CLI wire shape.
    #[serde(skip)]
    pub normative_prefix: Option<String>,
    /// Distinct normative prefixes used across this rule's constraints, in
    /// the canonical longest-first order from `mast_lang_ast::NORMATIVE_PREFIXES`
    /// (`MUST NOT`, `MUST`, `SHOULD NOT`, `SHOULD`, `MAY`). Empty when no
    /// constraint carries a normative prefix. Domain-internal: not part of
    /// CLI wire shape.
    ///
    /// Renamed from `chips` in the Wave 2 chips-semantics carryforward:
    /// `Rule.chips` on the GraphQL schema is reserved for lifecycle
    /// markers per `lint-per-file-chips` (`[pending]` / `[active <anchor>]` /
    /// `[amended <anchor>]` / `[retired]`). The set of normative-prefix
    /// tokens is the SDL-side `Rule.normativePrefixes` field.
    #[serde(skip)]
    pub normative_prefixes: Vec<String>,
}

/// Denormalized view of a define entry.
#[derive(Debug, Clone, Serialize)]
pub struct DefineData {
    pub spec_id: SpecId,
    pub name: String,
    pub value: String,
    pub exported: bool,
    /// Source position of the Define entry. Domain-internal: not part of CLI
    /// wire shape.
    #[serde(skip)]
    pub pos: Pos,
}

/// Denormalized view of an invariant entry.
///
/// Covers both the legacy mast/2 preamble `Invariants` block and the mast/3
/// rules-section `Invariant I<n>[.name] [status]` entries. For preamble
/// entries `inv_id`/`name`/`status` carry their zero values (`0` / `None` /
/// `Lifecycle::Unset`); for rules-section entries they carry the parsed
/// identity and chip. `inv_id`/`name`/`status` are domain-internal — they are
/// `#[serde(skip)]` so the CLI wire shape (`mast list invariants --format
/// json`) stays byte-identical to the pre-mast/3 `{spec_id, ordinal, text}`
/// shape.
#[derive(Debug, Clone, Serialize)]
pub struct InvariantData {
    pub spec_id: SpecId,
    pub ordinal: usize,
    pub text: String,
    /// mast/3 invariant number (the `1` in `Invariant I1.name`). `0` for
    /// legacy preamble `Invariants` block entries. Domain-internal.
    #[serde(skip)]
    pub inv_id: u32,
    /// mast/3 optional `.name` suffix (`single-source` in `I1.single-source`).
    /// `None` for the bare `I1` form and for legacy preamble entries.
    /// Domain-internal.
    #[serde(skip)]
    pub name: Option<String>,
    /// mast/3 status chip (`[active]`, `[pending]`, ...). `Lifecycle::Unset` for
    /// legacy preamble entries. Domain-internal.
    #[serde(skip)]
    pub status: Lifecycle,
    /// Source position of the Invariant entry. Domain-internal: not part of
    /// CLI wire shape.
    #[serde(skip)]
    pub pos: Pos,
}

/// Denormalized record view of a reference entry.
///
/// Returned by `Corpus::all_refs` / `refs_by_spec` / `search_refs`. This is
/// the CLI wire shape — it carries `spec_id` and `file_path` that are encoded
/// structurally in the edge (`from: Spec → to: FileRef`) at the graph level.
#[derive(Debug, Clone, Serialize)]
pub struct RefData {
    pub spec_id: SpecId,
    pub symbol: String,
    pub file_path: String,
    /// Mirrors Go's `jsonFileEntry.Method json:"method,omitempty"`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub method: String,
    pub anchor_kind: mast_lang_ast::AnchorKind,
}

/// Denormalized record view of a target entry.
///
/// Returned by `Corpus::all_targets` / `targets_by_spec` / `search_targets`.
/// Same wire shape as [`RefData`]; the distinction (References vs Targets)
/// determines which corpus index the entry contributes to.
#[derive(Debug, Clone, Serialize)]
pub struct TargetData {
    pub spec_id: SpecId,
    pub symbol: String,
    pub file_path: String,
    /// Mirrors Go's `jsonFileEntry.Method json:"method,omitempty"`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub method: String,
    pub anchor_kind: mast_lang_ast::AnchorKind,
}

/// Slim payload carried by a `References` or `Targets` edge in the corpus
/// graph. The `spec_id` lives in `Edge.from` (a `Spec` node) and the
/// `file_path` lives in `Edge.to` (a [`FileRefPath`]-keyed `FileRef` node),
/// so only the symbol and optional method are stored here.
#[derive(Debug, Clone, Serialize)]
pub struct FileLinkData {
    pub symbol: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub method: String,
    pub anchor_kind: mast_lang_ast::AnchorKind,
}

/// Node payload for a [`GlobalNodeId::FileRef`] node.
#[derive(Debug, Clone, Serialize)]
pub struct FileRefData {
    pub file_path: String,
}

/// Denormalized view of a dependency edge.
#[derive(Debug, Clone, Serialize)]
pub struct DepData {
    pub importer_spec_id: SpecId,
    pub imported_spec_id: SpecId,
    pub min_version: u32,
}

/// Denormalized view of an extends edge (child extends parent).
#[derive(Debug, Clone, Serialize)]
pub struct ExtData {
    pub child_spec_id: SpecId,
    pub parent_spec_id: SpecId,
}

/// What a [`CiteData`] points at: a rule (`spec.R<n>`) or a rules-section
/// invariant (`spec.I<n>.name`). Mirrors `mast_lang_ast::CiteTarget` but lives
/// in graph-core so the data plane stays decoupled from the AST crate's wire
/// shape. Modelled as a closed sum so the store keys the cite index and the
/// CLI renders the `to` label by a structural `match`, not a string sniff.
///
/// The numeric component (`n`) lives on [`CiteData::target_rule_id`] for both
/// variants. The `Invariant` variant carries the required `.name` handle so the
/// index key is `spec.I<n>.name` and the citation graph skips the rule-node
/// edge (the target is an invariant, not a rule).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum CiteTargetKind {
    /// A `spec.R<n>` rule citation. The default.
    #[default]
    Rule,
    /// A `spec.I<n>.name` invariant citation; `name` is the dotted handle.
    Invariant { name: String },
}

impl CiteTargetKind {
    /// True for the [`CiteTargetKind::Rule`] variant.
    pub fn is_rule(&self) -> bool {
        matches!(self, CiteTargetKind::Rule)
    }
}

/// One entry from a rule's `Cites` clause: the citing rule cites the target rule.
#[derive(Debug, Clone, Serialize)]
pub struct CiteData {
    pub citing_spec_id: SpecId,
    pub citing_rule_id: RuleId,
    pub target_spec_id: SpecId,
    pub target_rule_id: RuleId,
    /// Discriminates a rule cite from an invariant cite. Domain-internal: the
    /// store branches on it for index keying and edge creation, and the CLI
    /// renders the target label from it. `#[serde(skip)]` keeps the existing
    /// `{citingSpecId, citingRuleId, targetSpecId, targetRuleId}` wire shape
    /// byte-identical.
    #[serde(skip)]
    pub target_kind: CiteTargetKind,
    pub pos: Pos,
}

// ─── L6 payload data structs ──────────────────────────────────────────────────
//
// Per lang-march R5 ({corpus_node_mapping}) the L6 closure is {Domain,
// Component, Connection, EdgeType} for NodeKind and {Connects, Exposes} for
// EdgeKind. Ports live as a Vec<String> attribute on Component payload, NOT
// as first-class nodes. These structs deliberately mirror the L7 pattern
// (file_path on every payload for the store's retained file_index, plus a
// concrete identity key) so Phase 3/4 ingest paths can wire them up cleanly.

/// Denormalized view of an L6 domain (the `spec:` value of a `.march` file).
#[derive(Debug, Clone, Serialize)]
pub struct DomainData {
    pub spec_id: SpecId,
    pub title: String,
    pub status: Lifecycle,
    pub version: u32,
    pub file_path: String,
    pub component_count: usize,
    pub edge_count: usize,
    /// The canonical formatted source text for this `.march` file,
    /// produced at corpus ingest time via
    /// `mast_lang_format::format(&Ast::March(mf.clone()))`. Symmetric with
    /// [`SpecData::formatted`]: domain-reading queries that need the file
    /// content (today: the future `mast domain read` analog) consume it
    /// through the schema bridge so the query path never re-reads the
    /// file or re-runs the formatter. Empty only for synthesized domains.
    /// Domain-internal: not part of any wire shape today.
    #[serde(skip)]
    pub formatted: String,
}

/// Denormalized view of an L6 component declaration. Ports live as a
/// `Vec<String>` attribute per lang-march R5 `component_struct_shape`;
/// `Port` is not a first-class NodeKind in v1.
#[derive(Debug, Clone, Serialize)]
pub struct ComponentData {
    pub domain_id: SpecId,
    pub name: String,
    pub component_kind: String,
    pub extends: Option<String>,
    pub ports: Vec<String>,
    pub exposes: Vec<String>,
    pub file_path: String,
}

/// Denormalized view of a single `!<type>[(status)]` edge-debt annotation
/// carried by an L6 connection (mast/3 `edge_debt` production). The `kind`
/// and `status` are the canonical lowercase strings from
/// `mast_lang_ast::DebtType::as_str` / `DebtStatus::as_str` (including any
/// out-of-vocab literal preserved verbatim by the permissive parser), so the
/// data plane stays string-denormalized in the same shape as other L6 facets
/// (e.g. `ComponentData::component_kind`).
#[derive(Debug, Clone, Serialize)]
pub struct ConnectionDebt {
    pub kind: String,
    pub status: String,
}

/// Denormalized view of an L6 connection (one `edge <id>: A -[<type>]-> B`
/// line). `edge_type` is `None` until the resolver's default-edge-type
/// lookup runs against the project's `.mtypes` file.
#[derive(Debug, Clone, Serialize)]
pub struct ConnectionData {
    pub domain_id: SpecId,
    pub id: String,
    pub from: String,
    pub to: String,
    pub edge_type: Option<String>,
    pub file_path: String,
    /// Zero-or-more edge-debt annotations projected from `EdgeDecl.debt`
    /// (mast/3 PR4d). Empty for edges carrying no `!<type>` marker.
    /// `skip_serializing_if` keeps the JSON wire shape parity with
    /// pre-debt fixtures (no `debt: []` noise), matching `EdgeDecl.debt`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub debt: Vec<ConnectionDebt>,
    /// Whether the edge carried a `reason:` continuation line. Sourced from
    /// `EdgeDecl.reason.is_some()`. `skip_serializing_if` omits the field
    /// when false so clean edges keep the pre-debt wire shape.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_reason: bool,
}

/// Denormalized view of an L6 edge-type declaration from `arch.mtypes`.
/// Edge-types are project-global (no domain context).
#[derive(Debug, Clone, Serialize)]
pub struct EdgeTypeData {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub file_path: String,
}

/// Denormalized view of an L6 component-type declaration from `arch.mtypes`.
/// Component-types are project-global (no domain context).
#[derive(Debug, Clone, Serialize)]
pub struct ComponentTypeData {
    pub name: String,
    pub description: Option<String>,
    pub file_path: String,
}

/// Denormalized view of an L6 `Exposes` edge (component → exposed port).
#[derive(Debug, Clone, Serialize)]
pub struct ExposeData {
    pub domain_id: SpecId,
    pub component: String,
    pub port: String,
    pub file_path: String,
}

/// Composes relationship: one Component composes another Component in the same domain.
#[derive(Debug, Clone, Serialize)]
pub struct ComposesData {
    pub domain_id: SpecId,
    pub composing_component: String,
    pub composed_component: String,
    pub file_path: String,
}

// ─── NodePayload / EdgePayload ────────────────────────────────────────────────

/// Closed sum type carrying the kind-specific data for a `Node`.
///
/// Variants are in bijection with `NodeKind` per
/// `invariant.node_kind_payload_bijection`. The enum is `#[non_exhaustive]`
/// over per-layer closed sub-enums (`L7NodePayload`, `L6NodePayload`) per
/// lang-march R22 `nested_node_payload`. What the type system enforces
/// statically: the inner per-layer sub-enums are CLOSED, so exhaustive
/// matches inside this crate (and inside `mast-store`) catch missing
/// variants at compile time per `within_layer_exhaustive`. What it does
/// NOT enforce: the outer `NodeKind` ↔ `NodePayload` bijection at `Node`
/// construction — `Node { kind: NodeKind::L7(_), payload: NodePayload::L6(_) }`
/// is structurally constructible but semantically illegal. That bijection
/// is asserted by `invariant.node_kind_payload_bijection`, validated by the
/// runtime debug-assertions in `push_node` / `push_edge` rather than by the
/// type system at the struct boundary.
///
/// `#[serde(untagged)]` preserves the L7 wire shape: the JSON emitted for
/// `NodePayload::L7(L7NodePayload::Spec(spec_data))` is identical to the
/// pre-refactor `NodePayload::Spec(spec_data)` output, satisfying
/// `invariant.serde_byte_parity`.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
#[serde(untagged)]
pub enum NodePayload {
    L7(L7NodePayload),
    L6(L6NodePayload),
}

/// Closed (NOT `#[non_exhaustive]`) sub-enum of `NodePayload` covering the
/// L7 spec-text layer. Exhaustive matches inside the crate are statically
/// checked per lang-march R22 `within_layer_exhaustive`.
#[derive(Debug, Clone, Serialize)]
pub enum L7NodePayload {
    Spec(SpecData),
    Rule(RuleData),
    Define(DefineData),
    Invariant(InvariantData),
    FileRef(FileRefData),
}

/// Closed sub-enum of `NodePayload` covering the L6 architecture layer per
/// lang-march R1 `node_kind_variants` / R5 `corpus_node_mapping`.
#[derive(Debug, Clone, Serialize)]
pub enum L6NodePayload {
    Domain(DomainData),
    Component(ComponentData),
    Connection(ConnectionData),
    EdgeType(EdgeTypeData),
    ComponentType(ComponentTypeData),
}

/// Closed sum type carrying the kind-specific data for an `Edge`.
///
/// Variants are in bijection with `EdgeKind` per
/// `invariant.edge_kind_payload_bijection`. The enum is `#[non_exhaustive]`
/// over per-layer closed sub-enums (`L7EdgePayload`, `L6EdgePayload`) per
/// lang-march R22 `nested_edge_payload`.
///
/// `#[serde(untagged)]` preserves the L7 wire shape per
/// `invariant.serde_byte_parity`.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
#[serde(untagged)]
pub enum EdgePayload {
    L7(L7EdgePayload),
    L6(L6EdgePayload),
}

/// Closed (NOT `#[non_exhaustive]`) sub-enum of `EdgePayload` covering the
/// L7 spec-text layer.
///
/// `References` and `Targets` carry [`FileLinkData`] (symbol + method only);
/// the `spec_id` is encoded in `Edge.from` and the `file_path` is encoded in
/// `Edge.to` (a [`GlobalNodeId::FileRef`] node).
#[derive(Debug, Clone, Serialize)]
pub enum L7EdgePayload {
    DependsOn(DepData),
    Extends(ExtData),
    Cites(CiteData),
    References(FileLinkData),
    Targets(FileLinkData),
}

/// Closed sub-enum of `EdgePayload` covering the L6 architecture layer per
/// lang-march R1 `edge_kind_variants`. `Connects` carries the connection
/// payload; `Exposes` carries the (component, port) tuple; `Composes` carries
/// the composing/composed component pair.
#[derive(Debug, Clone, Serialize)]
pub enum L6EdgePayload {
    Connects(ConnectionData),
    Exposes(ExposeData),
    Composes(ComposesData),
}

// ─── Node / Edge ──────────────────────────────────────────────────────────────

/// The central typed-graph node primitive.
///
/// Field order matches the spec's R7 `node_shape` constraint exactly.
#[derive(Debug, Clone, Serialize)]
pub struct Node {
    pub id: NodeId,
    pub layer: Layer,
    pub pos: Pos,
    pub file_path: String,
    pub payload: NodePayload,
}

/// The central typed-graph edge primitive.
///
/// Field order matches the spec's R7 `edge_shape` constraint exactly.
/// Per `invariant.intra_layer_edges_only`, both endpoints share the `layer`
/// value; cross-layer references live in `CrossLayerLink`, not here.
#[derive(Debug, Clone, Serialize)]
pub struct Edge {
    pub from: NodeId,
    pub to: NodeId,
    pub kind: EdgeKind,
    pub layer: Layer,
    pub pos: Pos,
    pub file_path: String,
    pub payload: EdgePayload,
}

// ─── CrossLayerLink ───────────────────────────────────────────────────────────

/// A reference that crosses a `Layer` boundary.
///
/// Stored separately from the primary `Edge` collection because edges carry a
/// single `Layer` tag and the walk engine filters by `EdgeKind` only, not by
/// source-and-target layer (`invariant.intra_layer_edges_only`). In v1 the
/// collection stays empty — no L7-only spec populates it.
#[derive(Debug, Clone, Serialize)]
pub struct CrossLayerLink {
    pub importing_spec_id: SpecId,
    pub alias: String,
    pub dotted_path: Vec<String>,
    pub resolved_node_id: NodeId,
    pub pos: Pos,
    pub file_path: String,
}
