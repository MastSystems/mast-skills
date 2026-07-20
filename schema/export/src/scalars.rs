#![forbid(unsafe_code)]

//! Schema-side enums and small value types projected from the corpus.

use async_graphql::Enum;
use mast_internal_graph_core::Pos as RawPos;
use mast_store::Lifecycle as RawLifecycle;

/// GraphQL projection of `mast_lang_ast::Lifecycle`. Variant names are the
/// PascalCase form of the spec/rule status header values.
#[derive(Enum, Copy, Clone, Eq, PartialEq, Debug)]
pub enum Lifecycle {
    Unset,
    Draft,
    Pending,
    Queued,
    Active,
    Amended,
    Retired,
}

impl From<&RawLifecycle> for Lifecycle {
    fn from(v: &RawLifecycle) -> Self {
        match v {
            RawLifecycle::Unset => Lifecycle::Unset,
            RawLifecycle::Draft => Lifecycle::Draft,
            RawLifecycle::Pending => Lifecycle::Pending,
            RawLifecycle::Queued => Lifecycle::Queued,
            RawLifecycle::Active => Lifecycle::Active,
            RawLifecycle::Amended => Lifecycle::Amended,
            RawLifecycle::Retired => Lifecycle::Retired,
            // `Unknown` carries a freeform header value the parser couldn't
            // resolve to a known status. The wire shape projects it as
            // `Unset` so downstream consumers see a closed enum.
            RawLifecycle::Unknown(_) => Lifecycle::Unset,
        }
    }
}

// Project the schema-side `Lifecycle` enum back into the data-plane
// `mast_store::Lifecycle`. Used by the `register_catalog_entries!`-emitted
// `From<*Input> for *Args` body when a typed-args entry's `Args` carries
// `Option<Lifecycle>` (e.g. `SpecsArgs::status`). `Unknown(_)` cannot be
// expressed on the wire — a `Lifecycle::Unset` round-trips back to
// `RawLifecycle::Unset`, not the original `Unknown(header_text)`.
mast_internal_convert::project_enum! {
    Lifecycle => RawLifecycle {
        Unset => Unset,
        Draft => Draft,
        Pending => Pending,
        Queued => Queued,
        Active => Active,
        Amended => Amended,
        Retired => Retired,
    }
}

/// Source position. Mirrors `mast_lang_ast::Pos`'s public surface as a
/// schema object so resolvers can hand back the line / column tuple.
#[derive(async_graphql::SimpleObject, Clone, Debug)]
pub struct SourcePos {
    pub line: u32,
    pub column: u32,
}

impl From<&RawPos> for SourcePos {
    fn from(p: &RawPos) -> Self {
        SourcePos {
            line: p.line as u32,
            column: p.col as u32,
        }
    }
}

/// GraphQL projection of [`mast_store::catalog::TraversalEdge`] per
/// `projection-schema` v4 R9 `traversal_args_input`. The four variants
/// (`DependsOn`, `Extends`, `Cites`, `Connects`) match the edge sets the
/// `Corpus` traversal facets expose; `Connects` is admitted only on
/// `Component.connected(args:)` per R9 `field_shape`.
#[derive(Enum, Copy, Clone, Eq, PartialEq, Debug)]
pub enum EdgeKind {
    DependsOn,
    Extends,
    Cites,
    Connects,
    Composes,
}

/// Project the schema-side `EdgeKind` enum back into the data-plane
/// [`mast_store::catalog::TraversalEdge`]. Used by the
/// `register_catalog_entries!`-emitted `From<TraversalArgsInput>` body
/// when the typed-args entry's `Args` carries an `edge` field.
impl From<EdgeKind> for mast_store::catalog::TraversalEdge {
    fn from(v: EdgeKind) -> Self {
        match v {
            EdgeKind::DependsOn => mast_store::catalog::TraversalEdge::DependsOn,
            EdgeKind::Extends => mast_store::catalog::TraversalEdge::Extends,
            EdgeKind::Cites => mast_store::catalog::TraversalEdge::Cites,
            EdgeKind::Connects => mast_store::catalog::TraversalEdge::Connects,
            EdgeKind::Composes => mast_store::catalog::TraversalEdge::Composes,
        }
    }
}

/// GraphQL projection of [`mast_store::catalog::TraversalDirection`] per
/// `projection-schema` v4 R9 `traversal_args_input`. `Out` is the default
/// walk direction (outbound from the seed); `In` walks inbound. The two
/// variants line up 1:1 with `mast-internal-graph-core::Direction` but
/// are projected through a separate `mast-store` enum so the `mast-store`
/// public surface stays free of `async-graphql`'s `Enum` derive.
#[derive(Enum, Copy, Clone, Eq, PartialEq, Debug)]
pub enum Direction {
    In,
    Out,
}

mast_internal_convert::project_enum! {
    Direction => mast_store::catalog::TraversalDirection {
        In => In,
        Out => Out,
    }
}

/// Shared filter input for the `listSpecs` / `listRules` / `listDefines`
/// resolvers per `projection-schema` v4 R4 `permitted_filter_input` and
/// R13 `facet_filter_entry`. Field set is exactly `status`, `file`,
/// `filePrefix`, `name`, `namePrefix`, `kind` (all optional, all
/// nullable on the wire); unsupported variants are silently ignored by
/// the underlying catalog entry per the `unknown_id_safe` convention.
///
/// Hand-written rather than macro-emitted because three resolvers share
/// the same input type — the `register_catalog_entries!` macro emits a
/// fresh InputObject per `with_args(...)` invocation, which would
/// collide on the second registration. Declaring the InputObject here
/// once and referencing it from all three hand-written resolvers
/// preserves the "one input type" invariant in R4 commentary.
#[derive(::async_graphql::InputObject, Clone, Debug)]
pub struct FacetFilter {
    pub status: Option<Lifecycle>,
    pub file: Option<String>,
    pub file_prefix: Option<String>,
    pub name: Option<String>,
    pub name_prefix: Option<String>,
    pub kind: Option<String>,
    /// Per-spec restriction for entity kinds indexed by `spec_id`
    /// (`listRules` / `listRefs` / `listTargets` / `listDeps` /
    /// `listInvariants` / `listExtends` / `listCites`). Silently ignored
    /// by `listSpecs`.
    pub spec: Option<String>,
    /// Case-insensitive substring search across the entity's canonical
    /// text fields. Silently ignored where no `search_*` corpus index
    /// exists for the entity kind (today: `deps`, `extends`, `cites`).
    pub search: Option<String>,
}

impl From<FacetFilter> for mast_store::catalog::FacetFilter {
    fn from(v: FacetFilter) -> Self {
        mast_store::catalog::FacetFilter {
            status: v.status.map(::core::convert::Into::into),
            file: v.file,
            file_prefix: v.file_prefix,
            name: v.name,
            name_prefix: v.name_prefix,
            kind: v.kind,
            spec: v.spec,
            search: v.search,
        }
    }
}
