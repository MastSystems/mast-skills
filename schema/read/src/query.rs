#![forbid(unsafe_code)]

//! Root `Query` type. Each field corresponds 1:1 to a `Corpus` facet method
//! or a `mast_inspect` projection per `schema_field_per_facet`. Field
//! arguments are restricted to typed identifiers
//! (`SpecId`, `RuleRef`, `ComponentId`, `DomainId`) per
//! `no_field_args_other_than_id_and_cursor`; filter-shaped flags
//! (`--status`, `--file`, `--search`, …) are applied by the CLI on top of
//! the returned record list rather than as schema arguments.
//!
//! At v4 / Phase 7 the root `Query` is a `MergedObject` composition: the
//! hand-written `QueryRootCore` carries the still-hand-written resolvers,
//! and per-feature sub-objects (today: [`QueryRootSpecs`]) hold the
//! catalog-backed resolvers emitted by `register_catalog_entries!`. As
//! Wave 2 progresses the remaining hand-written resolvers migrate into
//! additional sub-objects per `invariant.schema_is_derived_shell`.

use std::sync::Arc;

use async_graphql::{Context, MergedObject, Object};
use mast_internal_catalog_macros::register_catalog_entries;
use mast_store::{Corpus, SpecId};

use crate::gov::{
    Constitution, DomainGovernance, DomainGovernanceDetail, EnforcementEntry,
    GovernanceForEnforcement, GovernanceForResult,
};
use crate::ids::{DomainId, SpecIdGql};
use crate::l6::{Component, Connection, Domain};
use crate::l7::{
    Cite, Define, Dep, Extends, Invariant, RefEntry, Rule, Spec, TargetEntry, XrayEdge,
};
use mast_schema_export::{FacetFilter, Lifecycle};

use crate::stats::Stats;

// Root `Query` GraphQL object. Composed of multiple sub-objects merged via
// `async_graphql::MergedObject`. Sub-object order is load-bearing — it
// determines the SDL field-declaration order on `type QueryRoot { ... }`.
//
// Sub-object ordering (and the fields each contributes) preserves the
// pre-Wave-2 SDL byte-shape as closely as possible:
//
// * `QueryRootSpecs` — the typed-Args optional `specs(args: SpecsInput)`
//   field; placed first so `specs` stays the first field on `QueryRoot`.
// * `QueryRootTypedLookups` — the typed-Args lookup resolvers (`spec`,
//   `rule`, `domain`, `component`, `citedByDefine`).
// * `QueryRootListCatalog` — the no-args browse-all resolvers (`rules`,
//   `refs`, `targets`, `deps`, `defines`, `invariants`, `extendsEdges`,
//   `cites`, `domains`, `components`, `connections`).
// * `QueryRootCore` — the still-hand-written resolvers (`pendingRules`,
//   `stats`).
// * `QueryRootGovernance` — governance resolvers (`constitutions`,
//   `domainGovernance`). Hand-written because the return types
//   (`Constitution`, `DomainGovernance`) carry projection logic that
//   the macro's `Into`-based collect helper cannot emit.
//
// The plain `//` comment (not `///`) is deliberate so the SDL emission
// omits a leading type-level docstring, matching the pre-Phase-7
// hand-written impl — mirrors the same convention on the `Spec` and
// `Rule` MergedObjects in `l7.rs`.
#[derive(MergedObject, Default)]
pub struct QueryRoot(
    pub QueryRootSpecs,
    pub QueryRootTypedLookups,
    pub QueryRootListCatalog,
    pub QueryRootTraversal,
    pub QueryRootFacetFiltered,
    pub QueryRootCore,
    pub QueryRootGovernance,
    pub QueryRootScope,
    pub QueryRootGraduate,
    pub crate::lintfmt::QueryRootLintFormat,
);

/// Hand-written `QueryRoot` half. Holds the small carve-out of resolvers
/// that have not migrated to `register_catalog_entries!`-emitted form:
/// `pendingRules` (re-hydration through `Corpus::rules_by_spec`) and
/// `stats` (the schema-side `Stats::from_corpus_stats` projection). Task
/// 2F owns the `pendingRules` migration; Task 2A's macro extension covers
/// every other resolver.
#[derive(Default)]
pub struct QueryRootCore;

/// Catalog-backed sub-object emitted by `register_catalog_entries!`.
/// Carries the typed-Args `specs(args: SpecsInput)` resolver migrated in
/// Wave 2 Task 2A. Kept as its own sub-object so the SDL still emits
/// `specs` as the first `QueryRoot` field.
#[derive(Default)]
pub struct QueryRootSpecs;

/// Catalog-backed sub-object emitted by `register_catalog_entries!` for
/// the typed-Args lookup resolvers migrated in Wave 2 Task 2B: `spec`,
/// `rule`, `domain`, `component`, and `citedByDefine`. Each carries a
/// typed `*Input` argument structurally equivalent to the pre-Task-2B
/// hand-written `(id: SpecIdGql!)` / `(rule_ref: RuleRef!)` /
/// `(name: String!)` signatures — the SDL field signature changes from
/// `spec(id: SpecIdGql!)` to `spec(args: SpecInput!)` (and similarly for
/// the other four), which is acceptable because the schema is
/// internal-only with no consumer yet.
#[derive(Default)]
pub struct QueryRootTypedLookups;

/// Catalog-backed sub-object emitted by `register_catalog_entries!` for
/// the no-args browse-all resolvers migrated in Wave 2 Task 2C. Field
/// order here is load-bearing — it determines the relative SDL order of
/// these eleven fields on `type QueryRoot { ... }`.
#[derive(Default)]
pub struct QueryRootListCatalog;

/// Hand-written sub-object holding the depth-bounded `Query.traverse(
/// spec:, args:)` resolver under the seed-plus-args carve-out per
/// `projection-schema` v5 R9 `field_shape` and `invariant.schema_is_derived_shell`.
/// Wave 2 Task 2D landed the catalog entry; the resolver is a thin
/// pass-through to `<Traverse as CatalogEntry>::read(...)`. Output is
/// `Vec<String>` — the catalog returns polymorphic content (spec IDs
/// for DependsOn/Extends, rule refs for Cites), so opaque strings are
/// the honest wire shape. Callers parse each element by edge kind and
/// re-query via `Query.spec(args:)` or `Query.rule(args:)` as needed.
#[derive(Default)]
pub struct QueryRootTraversal;

/// Hand-written `#[Object] impl` carve-out from
/// `invariant.schema_is_derived_shell`. Carries the three
/// `FacetFilter`-shaped list resolvers (`listSpecs`, `listRules`,
/// `listDefines`) landed in Wave 2 Task 2E per `projection-schema` v4
/// R4 `permitted_filter_input` and R13 `facet_filter_entry`.
///
/// These resolvers share a single `FacetFilter` InputObject (declared
/// in `scalars.rs`), but `register_catalog_entries!`'s current
/// `with_args` form emits one InputObject per registration and would
/// collide on the second/third entry. Promoting the macro to a
/// `with_args_shared` form that points at an existing InputObject is a
/// Wave 4.5+ carryforward; until then the resolver bodies below are
/// hand-written thin pass-throughs into the underlying
/// `mast_store::catalog::List*` `CatalogEntry::read` calls.
///
/// These are ADDITIVE to the existing `specs` / `rules` / `defines`
/// browse-all resolvers on `QueryRootSpecs` / `QueryRootListCatalog`
/// rather than replacements, per the Wave 2 Task 2E guidance: if a
/// caller wants the unfiltered list, the no-args resolvers serve it; if
/// the caller wants a filtered slice, the `FacetFilter`-aware resolvers
/// route to the corpus's pre-built index in one hop.
#[derive(Default)]
pub struct QueryRootFacetFiltered;

/// Hand-written `QueryRoot` sub-object holding the governance resolvers.
/// Carries `constitutions` and `domainGovernance`, which project through
/// `Corpus::constitutions`, `Corpus::tier_names_for`, `Corpus::tier_rule_set`,
/// and `Corpus::governed_specs_for` respectively. These live outside
/// `register_catalog_entries!` because the return types carry projection
/// helpers (`Constitution::from_spec_data`, `DomainGovernance::from_rollup`)
/// that the macro's `Into`-based collect helper cannot mechanize.
///
/// Per `projection-schema` `invariant.schema_is_derived_shell` carve-out:
/// both resolvers are documented thin pass-throughs to Corpus facet methods.
#[derive(Default)]
pub struct QueryRootGovernance;

/// Hand-written `QueryRoot` sub-object holding the `Query.scope(root:, files:)`
/// resolver (ADR-009 Lane U / US-scope). Like `Query.traverse`, the field
/// carries TWO seed-shaped arguments (`root: String!`, `files: [String!]!`) —
/// the changed-file diff that drives inspector scope — which the macro's
/// single-`with_args` form cannot emit. This is the seed-plus-args carve-out
/// per `projection-schema` `invariant.schema_is_derived_shell`: the body is a
/// thin pass-through to `<Scope as CatalogEntry>::read(corpus, &(), &args)`
/// with no additional logic, projecting each `mast_inspect::ScopeEntry` into
/// the GraphQL [`crate::l7::ScopeEntry`]. The `root`/`files` arguments are
/// seed args (precedent: `Query.governanceFor(path:)`, `Query.traverse(spec:)`),
/// admitted by `no_generic_args` via the allowlisted `String` types.
#[derive(Default)]
pub struct QueryRootScope;

/// Hand-written `QueryRoot` sub-object holding the `Query.graduate(specId:,
/// anchors:)` resolver (ADR-009 Lane U / US-D).
///
/// This is the ONE read resolver that is NOT backed by a pure-`Corpus`
/// catalog entry. Graduation emits canonical `.mspec` text by mutating a
/// cloned `SpecFile` AST and re-formatting via `mast_lang_format` — it
/// fundamentally requires the live `Spec<Linked>`, which the data plane
/// deliberately does not store (`Corpus` holds only flattened records). Per
/// the `mast-inspect` contract ("only `graduate` still takes a
/// `&Spec<Linked>`"), the resolver pulls the linked-spec AST map from the
/// injected [`crate::GraduateContext`] and calls `mast_inspect::graduate`
/// directly. This is the documented thin pass-through carve-out
/// (`projection-schema` `invariant.schema_is_derived_shell`, same I10 class as
/// `QueryRootGovernance` / `QueryRootTraversal`): no analysis lives here, only
/// the AST lookup + delegation. The field is also a seed-plus-args carve-out
/// for `no_generic_args` (`specId: SpecIdGql!` is a typed identifier;
/// `anchors: [AnchorInput!]!` is the seed payload, allowlisted by `AnchorInput`).
#[derive(Default)]
pub struct QueryRootGraduate;

register_catalog_entries! {
    root_impl QueryRootSpecs {
        // `specs` accepts the typed-Args input as a NULLABLE arg so the
        // field stays callable arg-less (additive evolution per
        // `projection-schema` v4 `invariant.additive_only`). When `args`
        // is omitted, the resolver passes `SpecsArgs::default()` —
        // byte-identical to the pre-Phase-7 hand-written body, which also
        // forwarded `SpecsArgs::default()`.
        mast_store::catalog::Specs with_args_optional(SpecsInput) -> mast_store::catalog::SpecsArgs {
            spec: Option<SpecIdGql>,
            status: Option<Lifecycle>,
            file: Option<String>,
            file_prefix: Option<String>,
        } => specs: Vec<Spec>,
    }
    root_impl QueryRootTypedLookups {
        // Each typed-Args lookup wraps a single ID-shaped field on the
        // pre-Task-2B hand-written resolver. The macro emits an
        // `InputObject` derive on each `*Input` plus a `From<*Input> for
        // *Args` projection that funnels via the existing `Into` impls
        // (`SpecIdGql -> SpecId`, `DomainId -> SpecId`, etc.).
        mast_store::catalog::Spec with_args(SpecInput) -> mast_store::catalog::SpecArgs {
            id: SpecIdGql,
        } => spec: Option<Spec>,
        mast_store::catalog::Rule with_args(RuleInput) -> mast_store::catalog::RuleArgs {
            spec: SpecIdGql,
            rule_id: u32,
        } => rule: Option<Rule>,
        mast_store::catalog::Domain with_args(DomainInput) -> mast_store::catalog::DomainArgs {
            id: DomainId,
        } => domain: Option<Domain>,
        mast_store::catalog::Component with_args(ComponentInput) -> mast_store::catalog::ComponentArgs {
            domain: DomainId,
            name: String,
        } => component: Option<Component>,
        mast_store::catalog::CitedByDefine with_args(CitedByDefineInput) -> mast_store::catalog::CitedByDefineArgs {
            name: String,
        } => cited_by_define: Vec<SpecIdGql>,
    }
    root_impl QueryRootListCatalog {
        // No-args browse-all resolvers migrated in Wave 2 Task 2C. Field
        // declaration order here mirrors the pre-Wave-2 hand-written
        // resolver order on `QueryRootCore`.
        mast_store::catalog::Rules => rules: Vec<Rule>,
        mast_store::catalog::Refs => refs: Vec<RefEntry>,
        mast_store::catalog::Targets => targets: Vec<TargetEntry>,
        mast_store::catalog::Deps => deps: Vec<Dep>,
        mast_store::catalog::Defines => defines: Vec<Define>,
        mast_store::catalog::Invariants => invariants: Vec<Invariant>,
        mast_store::catalog::Extends => extends_edges: Vec<Extends>,
        mast_store::catalog::Cites => cites: Vec<Cite>,
        mast_store::catalog::Domains => domains: Vec<Domain>,
        mast_store::catalog::Components => components: Vec<Component>,
        mast_store::catalog::Connections => connections: Vec<Connection>,
        mast_store::catalog::EdgeTypesRoot => edge_types: Vec<crate::l6::EdgeType>,
        mast_store::catalog::ComponentTypesRoot => component_types: Vec<crate::l6::ComponentType>,
        mast_store::catalog::XrayEdges => xray_edges: Vec<XrayEdge>,
    }
}

fn corpus<'a>(ctx: &'a Context<'_>) -> &'a Arc<Corpus> {
    ctx.data_unchecked::<Arc<Corpus>>()
}

fn compute_governance_stats(corpus: &Corpus) -> crate::stats::GovernanceStats {
    // Single computation site: the `Corpus::governance_stats` facet sums the
    // per-constitution rollups and deduplicates governed specs (`data-plane`
    // single-home rule). This resolver only adapts the `usize` facet shape into
    // the GraphQL `u32` projection.
    let g = corpus.governance_stats();
    crate::stats::GovernanceStats {
        constitutions: g.constitutions as u32,
        governed_specs: g.governed_specs as u32,
        governed_specs_raw: g.governed_specs_raw as u32,
        certified: g.certified as u32,
        pending: g.pending as u32,
        waived: g.waived as u32,
    }
}

// `QueryRootFacetFiltered` is a hand-written `#[Object] impl` carve-out
// from `invariant.schema_is_derived_shell`. It carries the three
// `list*(filter: FacetFilter!)` resolvers per `projection-schema` v4 R4
// / R13 that share one `FacetFilter` InputObject (declared in
// `scalars.rs`). The macro's current `with_args` form emits a NEW
// InputObject per registration, which would collide on the second and
// third entry — so until `register_catalog_entries!` grows a
// `with_args_shared` form that points at an existing InputObject (a
// Wave 4.5+ carryforward), these three resolvers stay hand-written as
// thin pass-throughs into the underlying `mast_store::catalog::List*`
// `CatalogEntry::read` calls.
#[Object]
impl QueryRootFacetFiltered {
    /// L7 spec list filtered by a [`FacetFilter`] selector. Routes
    /// through the [`mast_store::catalog::ListSpecs`] catalog entry per
    /// `projection-schema` v4 R13 `facet_filter_entry`. Field-level
    /// filter semantics: `status` > `file` > `file_prefix` > unfiltered.
    /// `name` / `name_prefix` / `kind` are silently ignored — they are
    /// not meaningful for specs.
    async fn list_specs(&self, ctx: &Context<'_>, filter: FacetFilter) -> Vec<Spec> {
        let args: mast_store::catalog::FacetFilter = filter.into();
        <mast_store::catalog::ListSpecs as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &(),
            &args,
        )
        .into_iter()
        .map(Spec::from)
        .collect()
    }

    /// Rule list filtered by a [`FacetFilter`] selector. Honors `status`
    /// only; other fields are silently ignored. Routes through
    /// [`mast_store::catalog::ListRules`] per R13 `facet_filter_entry`.
    async fn list_rules(&self, ctx: &Context<'_>, filter: FacetFilter) -> Vec<Rule> {
        let args: mast_store::catalog::FacetFilter = filter.into();
        <mast_store::catalog::ListRules as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &(),
            &args,
        )
        .into_iter()
        .map(Rule::from)
        .collect()
    }

    /// Define list filtered by a [`FacetFilter`] selector. Honors `name`
    /// only; other fields are silently ignored. Routes through
    /// [`mast_store::catalog::ListDefines`] per R13 `facet_filter_entry`.
    async fn list_defines(&self, ctx: &Context<'_>, filter: FacetFilter) -> Vec<Define> {
        let args: mast_store::catalog::FacetFilter = filter.into();
        <mast_store::catalog::ListDefines as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &(),
            &args,
        )
        .into_iter()
        .map(Define::from)
        .collect()
    }

    /// Ref list filtered by a [`FacetFilter`] selector. Honors `spec`
    /// and `search`; other fields are silently ignored. Routes through
    /// [`mast_store::catalog::ListRefs`].
    async fn list_refs(&self, ctx: &Context<'_>, filter: FacetFilter) -> Vec<crate::l7::RefEntry> {
        let args: mast_store::catalog::FacetFilter = filter.into();
        <mast_store::catalog::ListRefs as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &(),
            &args,
        )
        .into_iter()
        .map(crate::l7::RefEntry::from)
        .collect()
    }

    /// Target list filtered by a [`FacetFilter`] selector. Honors `spec`
    /// and `search`. Routes through [`mast_store::catalog::ListTargets`].
    async fn list_targets(
        &self,
        ctx: &Context<'_>,
        filter: FacetFilter,
    ) -> Vec<crate::l7::TargetEntry> {
        let args: mast_store::catalog::FacetFilter = filter.into();
        <mast_store::catalog::ListTargets as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &(),
            &args,
        )
        .into_iter()
        .map(crate::l7::TargetEntry::from)
        .collect()
    }

    /// Dep list filtered by a [`FacetFilter`] selector. Honors `spec`
    /// only. Routes through [`mast_store::catalog::ListDeps`].
    async fn list_deps(&self, ctx: &Context<'_>, filter: FacetFilter) -> Vec<crate::l7::Dep> {
        let args: mast_store::catalog::FacetFilter = filter.into();
        <mast_store::catalog::ListDeps as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &(),
            &args,
        )
        .into_iter()
        .map(crate::l7::Dep::from)
        .collect()
    }

    /// Invariant list filtered by a [`FacetFilter`] selector. Honors
    /// `spec` and `search`. Routes through
    /// [`mast_store::catalog::ListInvariants`].
    async fn list_invariants(&self, ctx: &Context<'_>, filter: FacetFilter) -> Vec<Invariant> {
        let args: mast_store::catalog::FacetFilter = filter.into();
        <mast_store::catalog::ListInvariants as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &(),
            &args,
        )
        .into_iter()
        .map(Invariant::from)
        .collect()
    }

    /// Extends-edge list filtered by a [`FacetFilter`] selector. Honors
    /// `spec` only. Routes through [`mast_store::catalog::ListExtends`].
    async fn list_extends(
        &self,
        ctx: &Context<'_>,
        filter: FacetFilter,
    ) -> Vec<crate::l7::Extends> {
        let args: mast_store::catalog::FacetFilter = filter.into();
        <mast_store::catalog::ListExtends as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &(),
            &args,
        )
        .into_iter()
        .map(crate::l7::Extends::from)
        .collect()
    }

    /// Cite list filtered by a [`FacetFilter`] selector. Honors `spec`
    /// (matches `citing_spec`). Routes through
    /// [`mast_store::catalog::ListCites`].
    async fn list_cites(&self, ctx: &Context<'_>, filter: FacetFilter) -> Vec<crate::l7::Cite> {
        let args: mast_store::catalog::FacetFilter = filter.into();
        <mast_store::catalog::ListCites as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &(),
            &args,
        )
        .into_iter()
        .map(crate::l7::Cite::from)
        .collect()
    }
}

// `Query.traverse` is hand-written rather than macro-emitted because the
// SDL field signature `traverse(spec: SpecIdGql!, args: TraversalArgs!)`
// per `projection-schema` v5 R9 `field_shape` carries TWO arguments —
// the macro's `with_args` form emits exactly one. This is the
// seed-plus-args carve-out documented in `projection-schema` v5
// `invariant.schema_is_derived_shell` and R9 `field_shape` /
// `carve_out_documented`: the body is a thin pass-through to
// `<Traverse as CatalogEntry>::read(corpus, &seed, &args)` with no
// additional logic. The macro-emitted `Component.connected` resolver in
// `l6.rs` declares the `TraversalArgs` InputObject; this resolver
// references the same type so the SDL declares ONE input type total.
// Both resolvers route through the corresponding
// `mast_store::catalog::*` `CatalogEntry` impl.
//
// ── Wire-shape choice for the `[String!]!` return type ─────────────────
//
// Per `projection-schema` v5 R9 `facet_delegation`, the underlying
// catalog walk dispatches on `args.edge`:
//
//   * `DependsOn` / `Extends` → returns bare spec IDs (e.g. `"core"`).
//   * `Cites` → returns rule references in dotted form
//     (e.g. `"projection-schema.R7"`).
//   * `Connects` → unreachable from this root-bound entry; the L6 walk
//     is bound to [`crate::l6::Component::connected`].
//
// The runtime value-set is therefore polymorphic across edge kinds. A
// `Vec<SpecIdGql>` return wraps every result in `SpecIdGql(...)`, which
// is honest for the deps/extends edges but mis-types the Cites edge
// (rule refs are not spec IDs). The SDL is the canonical wire contract
// per `invariant.schema_is_published_contract`; a type that lies about
// its content is worse than an opaque string that consumers parse by
// edge kind.
//
// The honest typing is `Vec<String>` → `[String!]!`. Callers parse each
// element based on the `edge` argument they passed:
//   * `DependsOn` / `Extends` → spec ID (re-query via `Query.spec(...)`)
//   * `Cites` → `<spec>.R<n>` rule reference (parse on `.` then query
//     `Query.rule(args:)`)
//
// A future spec amendment MAY introduce a typed union or per-edge
// resolver split; for v5 honest-string is the contract.
#[Object]
impl QueryRootTraversal {
    /// Depth-bounded graph walk seeded by a single spec. Per
    /// `projection-schema` v5 R9 `field_shape`, the field accepts a
    /// `spec: SpecIdGql!` seed argument plus a `TraversalArgs!` input
    /// carrying the `edge`, `depth`, and `direction` knobs.
    ///
    /// Returns a `[String!]!` of opaque identifiers whose shape depends
    /// on the `edge` argument:
    /// * `DependsOn` / `Extends` → bare spec IDs (e.g. `"core"`).
    /// * `Cites` → rule references in dotted `<spec>.R<n>` form.
    /// * `Connects` → empty (L6 walks are bound to
    ///   [`crate::l6::Component`]`.connected`).
    ///
    /// Consumers parse each element by edge kind. This honest-string
    /// shape is preferable to wrapping each value in `SpecIdGql(...)`,
    /// which would mis-type the Cites edge.
    async fn traverse(
        &self,
        ctx: &Context<'_>,
        spec: SpecIdGql,
        args: crate::l6::TraversalArgs,
    ) -> Vec<String> {
        let store_args: mast_store::catalog::TraversalArgs = args.into();
        let seed = mast_store::SpecId::from(spec.0);
        <mast_store::catalog::Traverse as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &seed,
            &store_args,
        )
    }
}

// `Query.scope` is hand-written rather than macro-emitted because the SDL
// field signature `scope(root: String!, files: [String!]!)` carries TWO
// seed-shaped arguments — the macro's `with_args` form emits exactly one.
// This is the seed-plus-args carve-out documented in `projection-schema`
// `invariant.schema_is_derived_shell` (same shape as `Query.traverse` and
// `Query.governanceFor`): the body is a thin pass-through to
// `<Scope as CatalogEntry>::read(corpus, &(), &args)`, projecting each
// `mast_inspect::ScopeEntry` into the GraphQL `crate::l7::ScopeEntry`.
#[Object]
impl QueryRootScope {
    /// Deterministic inspector scope for a diff: every spec brought into
    /// scope by the `files` changed under project `root`, sorted by spec ID.
    ///
    /// A spec is spec-touched when its own `.mspec` file is in the diff, and
    /// target-touched when a changed file is one of its `Targets` anchors.
    /// Spec-touched wins when both apply. Empty `files` yields an empty list.
    ///
    /// Routes through the [`mast_inspect::catalog::Scope`] catalog entry per
    /// `data-plane` v3 R22 `canonical_lives_in_inspect`, so the in-process CLI
    /// (`mast list scope`) and this resolver project byte-identical rows.
    async fn scope(
        &self,
        ctx: &Context<'_>,
        root: String,
        files: Vec<String>,
    ) -> Vec<crate::l7::ScopeEntry> {
        let args = mast_inspect::catalog::ScopeArgs { root, files };
        <mast_inspect::catalog::Scope as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &(),
            &args,
        )
        .into_iter()
        .map(crate::l7::ScopeEntry::from)
        .collect()
    }
}

// `Query.graduate` is hand-written and is the sole read resolver NOT backed
// by a pure-`Corpus` catalog entry — see `QueryRootGraduate` for the full
// rationale. It pulls the linked-spec AST map from the injected
// `GraduateContext` and calls `mast_inspect::graduate` directly (the
// documented `graduate` exception). Every error path returns a GraphQL field
// error whose message is byte-identical to the legacy in-process
// `run_inspect_graduate` stderr so the CLI reroute reproduces the exact
// wording + exit code.
#[Object]
impl QueryRootGraduate {
    /// Preview graduating a spec's `[pending]` rule chips to `[active $anchor ...]`.
    ///
    /// `specId` selects the `.mspec` spec; `anchors` maps each `[pending]` rule's
    /// `ruleId` to the symbol(s) (References/Targets entries) that anchor it.
    /// Returns the canonical re-formatted spec text plus the graduated rule
    /// IDs, or a field error (unknown/non-mspec spec, or an anchor-validation
    /// failure) whose message mirrors the CLI's exact stderr.
    ///
    /// Requires the [`crate::GraduateContext`] (linked-spec AST map) in the
    /// request context — injected only by the in-process executor. This is the
    /// documented thin pass-through carve-out: graduation re-formats a mutated
    /// `SpecFile` AST, which the pure-`Corpus` projection layer cannot reach.
    async fn graduate(
        &self,
        ctx: &Context<'_>,
        spec_id: SpecIdGql,
        anchors: Vec<crate::l7::AnchorInput>,
    ) -> async_graphql::Result<crate::l7::GraduatePreview> {
        let gctx = ctx.data::<crate::GraduateContext>().map_err(|_| {
            async_graphql::Error::new(
                "graduate: linked-spec context not available on this transport",
            )
        })?;
        // Project the GraphQL anchors into the primitive `(rule_id, symbols)`
        // pairs the inspect facade consumes — schema may not name a
        // `mast-lang-*` `RuleId` per `build-topology`, so the typed map is
        // rebuilt inside `mast_inspect::graduate_by_id`.
        let anchor_pairs: Vec<(u32, Vec<String>)> = anchors
            .into_iter()
            .map(|a| {
                if a.rule_id < 1 {
                    return Err(async_graphql::Error::new(format!(
                        "graduate: invalid rule id {}: rule ids must be >= 1",
                        a.rule_id
                    )));
                }
                Ok((a.rule_id as u32, a.symbols))
            })
            .collect::<async_graphql::Result<Vec<(u32, Vec<String>)>>>()?;
        match mast_inspect::graduate_by_id(&gctx.0, spec_id.0.as_str(), &anchor_pairs) {
            Ok(res) => Ok(crate::l7::GraduatePreview::from(res)),
            Err(msg) => Err(async_graphql::Error::new(msg)),
        }
    }
}

#[Object]
impl QueryRootCore {
    /// Rules with pending status, sorted by `(spec_id, rule_id)`.
    ///
    /// Routes through `mast_inspect::catalog::PendingHydrated` per
    /// `data-plane` v3 R22 `graphql_consumes_catalog_entry`. The hydrated
    /// catalog entry returns `Vec<RuleRecord>` (the full per-rule record
    /// re-hydrated from each `(spec_id, rule_id)` pending pair); this
    /// resolver projects each `RuleRecord` into the GraphQL `Rule` wrapper
    /// via `Rule::from`. All re-hydration logic now lives inside the
    /// `PendingHydrated::read` body per `projection-schema` v4
    /// `invariant.schema_is_derived_shell`; this resolver is a thin
    /// `.into_iter().map(Into::into).collect()` pass-through that is the
    /// same shape the `register_catalog_entries!` macro emits for any
    /// `Vec<T>`-output entry.
    async fn pending_rules(&self, ctx: &Context<'_>) -> Vec<Rule> {
        <mast_inspect::catalog::PendingHydrated as mast_internal_catalog_core::CatalogEntry>::read(
            corpus(ctx),
            &(),
            &(),
        )
        .into_iter()
        .map(Rule::from)
        .collect()
    }

    // ── Stats ─────────────────────────────────────────────────────────────

    async fn stats(&self, ctx: &Context<'_>) -> Stats {
        // Route through the typed catalog entry per `data-plane` v3 R21
        // `store_catalog_module` / `facet_delegation`. The catalog's
        // `GqlOutput` is `mast_store::CorpusStats` (a plain Rust struct);
        // the schema-side `Stats::from_corpus_stats` performs the GraphQL
        // projection here, preserving the two-layer split. The macro's
        // `Into`-based collect helper isn't a match for this projection
        // (the schema-side `Stats` is a `SimpleObject` whose constructor
        // is not `Into<Stats>`), so this resolver stays hand-written.
        // The fully-qualified `<X as CatalogEntry>::read` syntax disambiguates
        // from the schema-side `Stats` type in scope.
        let c = corpus(ctx);
        let corpus_stats =
            <mast_store::catalog::Stats as mast_internal_catalog_core::CatalogEntry>::read(
                c,
                &(),
                &(),
            );
        let gov = compute_governance_stats(c);
        Stats::from_corpus_stats(corpus_stats, gov)
    }

    // ── Pattern Detection ──────────────────────────────────────────────────

    /// Detected patterns in the corpus.
    ///
    /// Returns all patterns detected by the blueprint-patterns engine
    /// per `blueprint-patterns` R1 `pattern_detection_entry`. Each pattern
    /// is a structural or heuristic finding: extension chains, fan-out hubs,
    /// circular dependencies, cross-layer breaches, etc.
    ///
    /// Routes through `mast_inspect::patterns::detect_all(corpus)` which
    /// runs every detector and aggregates the results. Detectors are pure
    /// functions — no side effects, no I/O.
    async fn patterns(&self, ctx: &Context<'_>) -> Vec<crate::patterns::PatternMatch> {
        mast_inspect::patterns::detect_all(corpus(ctx))
            .into_iter()
            .map(Into::into)
            .collect()
    }
}

// ── Governance resolvers ──────────────────────────────────────────────────────
//
// `QueryRootGovernance` is a hand-written `#[Object]` carve-out from
// `invariant.schema_is_derived_shell`. It carries the two governance root
// fields (`constitutions` and `domainGovernance`) that project through the
// `Corpus` governance facets:
//
//   * `constitutions` → `Corpus::constitutions` + per-constitution
//     `Corpus::tier_names_for` + `Corpus::tier_rule_set` (assembled into
//     `Constitution::from_spec_data`).
//   * `domainGovernance(specId)` → `Corpus::constitution_compliance` (assembled
//     into `DomainGovernance::from_rollup`).
//
// The macro's `Into`-based collect helper cannot emit these because the
// projection helpers are not `Into<T>` conversions; they require additional
// Corpus-lookup context (tier sets, governed-spec lists) at projection time.
#[Object]
impl QueryRootGovernance {
    /// All constitution specs in the corpus, sorted by spec ID.
    ///
    /// A spec is a constitution when its `kind:` extension header carries
    /// the value `"constitution"`. Each entry carries the spec ID, its
    /// lifecycle status, and the tiers declared in its `Tiers` block (if any).
    ///
    /// Routes through `Corpus::constitutions` (via the
    /// `mast_store::catalog::Constitutions` catalog entry) plus
    /// `Corpus::tier_names_for` + `Corpus::tier_rule_set` per the governance
    /// facet contract.
    async fn constitutions(&self, ctx: &Context<'_>) -> Vec<Constitution> {
        let corpus = corpus(ctx);
        <mast_store::catalog::Constitutions as mast_internal_catalog_core::CatalogEntry>::read(
            corpus,
            &(),
            &(),
        )
        .into_iter()
        .map(|spec_data| {
            let cid = SpecId::new(spec_data.spec_id.as_str());
            let tier_entries = corpus
                .tier_names_for(&cid)
                .into_iter()
                .map(|name| {
                    let rules = corpus
                        .tier_rule_set(&cid, &name)
                        .map(|s| {
                            let mut v: Vec<i32> = s.into_iter().map(|r| r as i32).collect();
                            v.sort_unstable();
                            v
                        })
                        .unwrap_or_else(|| {
                            debug_assert!(
                                false,
                                "tier_names_for returned tier `{}` for constitution `{}` \
                                 but tier_rule_set returned None — store invariant violated",
                                name,
                                cid.as_str()
                            );
                            Vec::new()
                        });
                    (name, rules)
                })
                .collect();
            let rollup = corpus.constitution_compliance(&cid);
            let total = rollup.governed as i32;
            let compliance = if spec_data.status == mast_store::Lifecycle::Draft || total == 0 {
                (0, 0, 0, total)
            } else {
                let dg = crate::gov::DomainGovernance::from_rollup(&cid, &rollup);
                (
                    dg.certified_count,
                    dg.pending_count,
                    dg.unclaimed_count,
                    total,
                )
            };
            // Enforcing-domains compliance table + unenforced count (US-C).
            let enforcing_rows =
                <mast_store::catalog::ConstitutionEnforcingDomains as mast_internal_catalog_core::CatalogEntry>::read(
                    corpus,
                    &spec_data,
                    &(),
                );
            let unenforced =
                (corpus.domains().len() as i64 - enforcing_rows.len() as i64).max(0) as i32;
            let enforcing_domains = enforcing_rows
                .into_iter()
                .map(crate::gov::DomainComplianceEntry::from)
                .collect();
            Constitution::from_spec_data(
                &spec_data,
                tier_entries,
                compliance,
                enforcing_domains,
                unenforced,
            )
        })
        .collect()
    }

    /// Compliance summary for all specs governed by the given constitution.
    ///
    /// A spec is "governed" by constitution `C` when it carries any of the
    /// extension headers `certify-C:`, `pending-C:`, or `waive-C:`. The
    /// returned [`DomainGovernance`] counts how many governed specs fall into
    /// each compliance state.
    ///
    /// Returns `None` when no specs are governed by the given constitution ID
    /// (either the constitution does not exist, or no spec references it).
    ///
    /// Routes through `Corpus::governed_specs_for` per the governance facet
    /// contract.
    async fn constitution_compliance(
        &self,
        ctx: &Context<'_>,
        constitution_id: String,
    ) -> Option<DomainGovernance> {
        let corpus = corpus(ctx);
        let cid = SpecId::new(&constitution_id);
        let rollup = corpus.constitution_compliance(&cid);
        if rollup.governed == 0 {
            return None;
        }
        Some(DomainGovernance::from_rollup(&cid, &rollup))
    }

    async fn domain_governance_detail(
        &self,
        ctx: &Context<'_>,
        domain_id: String,
    ) -> Option<DomainGovernanceDetail> {
        let corpus = corpus(ctx);
        let domain_spec_id = SpecId::new(&domain_id);
        let domain = corpus.domain_by_id(&domain_id)?;
        let march_file = domain.file_path.clone();
        let roots = corpus.domain_roots_for(&domain_spec_id);
        let enforcements = corpus.domain_enforcements_for(&domain_spec_id);
        let mut all_active: Vec<String> = corpus
            .constitutions()
            .iter()
            .filter(|s| matches!(s.status, mast_store::Lifecycle::Active))
            .map(|s| s.spec_id.as_str().to_string())
            .collect();
        all_active.sort();
        let enforced_ids: std::collections::BTreeSet<&str> = enforcements
            .iter()
            .map(|e| e.constitution_id.as_str())
            .collect();
        let unenforced: Vec<String> = all_active
            .iter()
            .filter(|id| !enforced_ids.contains(id.as_str()))
            .cloned()
            .collect();
        let governed_count = {
            let mut ids = std::collections::BTreeSet::<String>::new();
            for t in &corpus.all_targets() {
                let path = crate::gov::file_ref_path(&t.file_path);
                if roots.iter().any(|r| path.starts_with(r.as_str())) {
                    ids.insert(t.spec_id.as_str().to_string());
                }
            }
            ids.len()
        };
        let entries: Vec<EnforcementEntry> = enforcements
            .iter()
            .map(|record| {
                let tier_rules =
                    corpus.tier_rule_set(&SpecId::new(&record.constitution_id), &record.tier_name);
                let status = tier_rules
                    .as_ref()
                    .map(|r| crate::gov::compliance_label_from_record(r, record))
                    .unwrap_or_else(|| "CERTIFYING (0%)".to_string());
                let cs: std::collections::HashSet<u32> = record.certified.iter_u32().collect();
                let ws: std::collections::HashSet<u32> = record.waived.iter_u32().collect();
                // Collect the sorted in-tier rule-id sets (not just counts) so the
                // daemon `describe governance` renderer can reproduce the
                // in-process rule-id lists byte-for-byte.
                let sorted_in_tier = |keep: &dyn Fn(&u32) -> bool| -> Vec<i32> {
                    let mut v: Vec<i32> = tier_rules
                        .as_ref()
                        .map(|r| r.iter().filter(|x| keep(x)).map(|x| *x as i32).collect())
                        .unwrap_or_default();
                    v.sort_unstable();
                    v
                };
                let cert_rules = sorted_in_tier(&|x| cs.contains(x));
                let pend_rules = sorted_in_tier(&|x| !cs.contains(x) && !ws.contains(x));
                let waiv_rules = sorted_in_tier(&|x| ws.contains(x));
                let tier_total = tier_rules.as_ref().map(|r| r.len()).unwrap_or(0);
                EnforcementEntry {
                    constitution_id: record.constitution_id.clone(),
                    tier_name: record.tier_name.clone(),
                    certified: cert_rules.len() as i32,
                    pending: pend_rules.len() as i32,
                    waived: waiv_rules.len() as i32,
                    status,
                    certified_rules: cert_rules,
                    pending_rules: pend_rules,
                    waived_rules: waiv_rules,
                    tier_total: tier_total as i32,
                }
            })
            .collect();
        Some(DomainGovernanceDetail {
            domain_id,
            march_file,
            roots,
            enforcements: entries,
            unenforced_active_constitutions: unenforced,
            governed_spec_count: governed_count as i32,
        })
    }

    async fn governance_for(&self, ctx: &Context<'_>, path: String) -> GovernanceForResult {
        let corpus = corpus(ctx);
        let domain_data_opt = corpus.governance_for(&path);
        let did_opt = domain_data_opt
            .as_ref()
            .map(|d| d.spec_id.as_str().to_string());
        let matching_root: Option<String> = did_opt.as_ref().and_then(|did| {
            corpus
                .domain_roots_for(&SpecId::new(did))
                .iter()
                .filter(|r| path.starts_with(r.as_str()))
                .max_by_key(|r| r.len())
                .cloned()
        });
        let (mf, enf) = match &did_opt {
            None => (None, Vec::new()),
            Some(did) => {
                let mf = corpus.domain_by_id(did).map(|d| d.file_path.clone());
                let el = corpus.domain_enforcements_for(&SpecId::new(did));
                let entries: Vec<GovernanceForEnforcement> = el
                    .iter()
                    .map(|e| {
                        let tr =
                            corpus.tier_rule_set(&SpecId::new(&e.constitution_id), &e.tier_name);
                        GovernanceForEnforcement {
                            constitution_id: e.constitution_id.clone(),
                            tier_name: e.tier_name.clone(),
                            rule_range: tr
                                .map(|r| crate::gov::format_rule_ids_set(&r))
                                .unwrap_or_default(),
                        }
                    })
                    .collect();
                (mf, entries)
            }
        };
        GovernanceForResult {
            file: path,
            domain: did_opt,
            march_file: mf,
            root: matching_root,
            enforced_constitutions: enf,
        }
    }
}
