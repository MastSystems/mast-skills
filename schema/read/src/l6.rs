#![forbid(unsafe_code)]

//! L6 architecture-layer GraphQL object types.
//!
//! Per `projection-schema` R3 the schema declares `Component`, `Connection`,
//! and `Domain` covering the `lang-march` L6 surface from day one.
//!
//! `Component` and `Domain` are exposed via [`async_graphql::MergedObject`]
//! composition: hand-written core-field accessors merge with macro-generated
//! catalog-backed fields emitted by `register_catalog_entries!`. The
//! MergedObject derive preserves the outer struct name in SDL so the schema
//! still emits `type Component { ... }` / `type Domain { ... }`
//! byte-identically to the pre-Phase-6 hand-written impl.

use async_graphql::{MergedObject, Object, SimpleObject};
use mast_internal_catalog_macros::register_catalog_entries;
use mast_internal_graph_core::{ComponentData, ConnectionData, DomainData, EdgeTypeData};

use mast_schema_export::{Direction, EdgeKind, Lifecycle};

use crate::ids::{ComponentId, DomainId};
use crate::l7::Spec;

// ─── Component ────────────────────────────────────────────────────────────
//
// `MergedObject` composition over two sub-objects: hand-written core fields
// and macro-generated catalog-backed fields. The pre-Wave-1 `ComponentCrossLayer`
// hand-write returning `Vec::new()` for `attached_from_specs` has been replaced
// by the macro-emitted resolver below, which routes through
// `mast_store::catalog::AttachedFromSpecs` per `projection-schema` v4
// R13 `attached_from_specs_entry` and `invariant.schema_is_derived_shell`.
#[derive(MergedObject, Clone, Debug)]
pub struct Component(pub ComponentCoreFields, pub ComponentCatalog);

impl From<ComponentData> for Component {
    fn from(d: ComponentData) -> Self {
        Component(ComponentCoreFields(d.clone()), ComponentCatalog(d))
    }
}

#[derive(Clone, Debug)]
pub struct ComponentCoreFields(pub ComponentData);

#[Object]
impl ComponentCoreFields {
    async fn id(&self) -> ComponentId {
        ComponentId(format!("{}/{}", self.0.domain_id.as_str(), self.0.name))
    }
    async fn domain(&self) -> DomainId {
        DomainId(self.0.domain_id.as_str().to_string())
    }
    async fn name(&self) -> &str {
        &self.0.name
    }
    async fn ports(&self) -> &[String] {
        &self.0.ports
    }
    async fn file_path(&self) -> &str {
        &self.0.file_path
    }
    /// Component kind keyword from the component header (e.g., `component`,
    /// `service`, `database`). Defaults to `"component"` when no specific
    /// kind keyword is used (march-typing R6 component_kind_field).
    async fn component_kind(&self) -> &str {
        &self.0.component_kind
    }
    /// Optional `extends:` clause on the component header. `None` when
    /// the component does not extend another.
    async fn extends(&self) -> Option<&str> {
        self.0.extends.as_deref()
    }
    /// Sorted list of `expose:` values declared on the component.
    async fn exposes(&self) -> &[String] {
        &self.0.exposes
    }
}

#[derive(Clone, Debug)]
pub struct ComponentCatalog(pub ComponentData);

// ─── EdgeType ─────────────────────────────────────────────────────────────
//
// GraphQL wrapper for the `mast_store::EdgeTypeData` record, surfaced as
// `Component.edgeTypes` via the `mast_store::catalog::EdgeTypes` catalog
// entry per `projection-schema` v4 R3 `component_type` and R13
// `edge_types_entry`.

#[derive(Clone, Debug)]
pub struct EdgeType(pub EdgeTypeData);

impl From<EdgeTypeData> for EdgeType {
    fn from(d: EdgeTypeData) -> Self {
        EdgeType(d)
    }
}

#[Object]
impl EdgeType {
    async fn name(&self) -> &str {
        &self.0.name
    }
    async fn file_path(&self) -> &str {
        &self.0.file_path
    }
    /// Flat key/value attribute list as declared in `arch.mtypes`. Surfaced
    /// as a list of [`EdgeTypeAttr`] objects so async-graphql can derive a
    /// stable wire shape without a JSON-scalar fallback.
    async fn attrs(&self) -> Vec<EdgeTypeAttr> {
        self.0
            .attrs
            .iter()
            .map(|(k, v)| EdgeTypeAttr {
                key: k.clone(),
                value: v.clone(),
            })
            .collect()
    }
}

/// One `(key, value)` pair of an [`EdgeType`]'s attribute list.
#[derive(SimpleObject, Clone, Debug)]
pub struct EdgeTypeAttr {
    pub key: String,
    pub value: String,
}

// ─── ComponentType ────────────────────────────────────────────────────────
//
// GraphQL wrapper for the `mast_store::ComponentTypeData` record, surfaced as
// `Query.componentTypes` via the `mast_store::catalog::ComponentTypes` catalog
// entry (march-typing R7 component_types_query).

#[derive(Clone, Debug)]
pub struct ComponentType(pub mast_internal_graph_core::ComponentTypeData);

impl From<mast_internal_graph_core::ComponentTypeData> for ComponentType {
    fn from(d: mast_internal_graph_core::ComponentTypeData) -> Self {
        ComponentType(d)
    }
}

#[Object]
impl ComponentType {
    async fn name(&self) -> &str {
        &self.0.name
    }
    async fn file_path(&self) -> &str {
        &self.0.file_path
    }
    async fn description(&self) -> Option<&str> {
        self.0.description.as_deref()
    }
}

// ─── Connection ───────────────────────────────────────────────────────────

/// One `!<kind>[(status)]` edge-debt annotation carried by a [`Connection`].
/// Mirrors [`mast_internal_graph_core::ConnectionDebt`] one-for-one — `kind`
/// and `status` are the canonical lowercase strings from the store record
/// (mast/3 PR4d), surfaced here so the GraphQL waist reaches debt parity with
/// `mast list connections --with-debt`.
#[derive(SimpleObject, Clone, Debug)]
pub struct EdgeDebt {
    pub kind: String,
    pub status: String,
}

impl From<&mast_internal_graph_core::ConnectionDebt> for EdgeDebt {
    fn from(d: &mast_internal_graph_core::ConnectionDebt) -> Self {
        EdgeDebt {
            kind: d.kind.clone(),
            status: d.status.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Connection(pub ConnectionData);

impl From<ConnectionData> for Connection {
    fn from(d: ConnectionData) -> Self {
        Connection(d)
    }
}

#[Object]
impl Connection {
    async fn id(&self) -> &str {
        &self.0.id
    }
    async fn domain(&self) -> DomainId {
        DomainId(self.0.domain_id.as_str().to_string())
    }
    async fn from_component(&self) -> ComponentId {
        ComponentId(format!("{}/{}", self.0.domain_id.as_str(), self.0.from))
    }
    async fn to_component(&self) -> ComponentId {
        ComponentId(format!("{}/{}", self.0.domain_id.as_str(), self.0.to))
    }
    async fn edge_type(&self) -> Option<&str> {
        self.0.edge_type.as_deref()
    }
    async fn file_path(&self) -> &str {
        &self.0.file_path
    }
    /// Zero-or-more `!<kind>[(status)]` edge-debt annotations on this
    /// connection, projected from [`ConnectionData::debt`] (mast/3 PR4d).
    /// Empty for edges carrying no debt marker — the non-null list shape
    /// (`[EdgeDebt!]!`) keeps clean edges as `[]` rather than `null`.
    async fn debt(&self) -> Vec<EdgeDebt> {
        self.0.debt.iter().map(EdgeDebt::from).collect()
    }
    /// Whether this connection carried a `reason:` continuation line.
    /// Projected from [`ConnectionData::has_reason`].
    async fn has_reason(&self) -> bool {
        self.0.has_reason
    }
}

// ─── Domain ───────────────────────────────────────────────────────────────

#[derive(MergedObject, Clone, Debug)]
pub struct Domain(pub DomainCoreFields, pub DomainCatalog);

impl From<DomainData> for Domain {
    fn from(d: DomainData) -> Self {
        Domain(DomainCoreFields(d.clone()), DomainCatalog(d))
    }
}

#[derive(Clone, Debug)]
pub struct DomainCoreFields(pub DomainData);

#[Object]
impl DomainCoreFields {
    async fn id(&self) -> DomainId {
        DomainId(self.0.spec_id.as_str().to_string())
    }
    async fn title(&self) -> &str {
        &self.0.title
    }
    async fn status(&self) -> Lifecycle {
        (&self.0.status).into()
    }
    async fn version(&self) -> u32 {
        self.0.version
    }
    async fn file_path(&self) -> &str {
        &self.0.file_path
    }
    /// Count of components declared in the domain's `.march` file.
    /// Sourced from [`DomainData::component_count`].
    async fn component_count(&self) -> u32 {
        self.0.component_count as u32
    }
    /// Count of `edge <id>: ...` connections declared in the domain's
    /// `.march` file. Sourced from [`DomainData::edge_count`].
    async fn edge_count(&self) -> u32 {
        self.0.edge_count as u32
    }
    /// Canonical formatted source text for the `.march` file backing this
    /// domain. Sourced from [`DomainData::formatted`], pre-rendered at
    /// corpus ingest time via `mast_lang_format::format(&Ast::March(...))`.
    /// Symmetric with `Spec.formatted` — same data-layer-only contract.
    async fn formatted(&self) -> &str {
        &self.0.formatted
    }
}

#[derive(Clone, Debug)]
pub struct DomainCatalog(pub DomainData);

// ─── Macro-generated catalog resolvers ───────────────────────────────────

register_catalog_entries! {
    parent_impl ComponentCatalog {
        mast_store::catalog::ComponentOutboundConnections => outbound_connections: Vec<Component>,
        mast_store::catalog::ComponentInboundConnections => inbound_connections: Vec<Component>,
        mast_store::catalog::EdgeTypes => edge_types: Vec<EdgeType>,
        mast_store::catalog::AttachedFromSpecs => attached_from_specs: Vec<Spec>,
        // Depth- and direction-bounded L6 connection walk per
        // `projection-schema` v4 R9 `field_shape` and R13 `traverse_entry`.
        // The macro emits the `TraversalArgs` InputObject here — the
        // hand-written `Query.traverse` field in `query.rs` references
        // the same `TraversalArgs` type so the SDL declares ONE input
        // type total. Output is `Vec<ComponentId>` (the catalog returns
        // `"domain/name"` strings; `From<String> for ComponentId` projects
        // each into the scalar wrapper).
        mast_store::catalog::Connected with_args(TraversalArgs) -> mast_store::catalog::TraversalArgs {
            edge: EdgeKind,
            depth: Option<u32>,
            direction: Direction,
        } => connected: Vec<ComponentId>,
    }
    parent_impl DomainCatalog {
        mast_store::catalog::DomainComponents => components: Vec<Component>,
        // Cross-domain `Exposes`-edge walks per ADR-009 Lane U / US-C.
        // `imports` = other domains this domain's components expose into;
        // `importers` = the reverse. Both catalog entries return bare
        // domain spec-id strings (`Vec<String>`); `From<String> for DomainId`
        // projects each into the scalar wrapper. Backs `mast describe domain`.
        mast_store::catalog::DomainImports => imports: Vec<DomainId>,
        mast_store::catalog::DomainImporters => importers: Vec<DomainId>,
    }
}
