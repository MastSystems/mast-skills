//! Typed catalog entries surfacing `mast-store` reads to both the in-process
//! CLI dispatcher and the GraphQL schema, per `data-plane` v3 R21
//! `store_catalog_module`.
//!
//! Each `pub struct` in this module implements
//! [`mast_internal_catalog_core::CatalogEntry`] whose `read` body delegates to
//! a named facet method on [`Corpus`] per `data-plane` v3 R21 `facet_delegation`
//! and `invariant.facet_methods_back_catalog_entries`. The companion
//! `#[derive(SchemaField)]` from `mast-internal-catalog-macros` enforces the
//! `CatalogEntry` trait bound at compile time, satisfying
//! `projection-schema` v4 `invariant.parity_compile_enforced`.
//!
//! The module is FLAT — no nested `pub mod` submodules, no re-exports of items
//! from sibling modules — so the future registry-totality archtest (per
//! `projection-schema` v4 `invariant.catalog_registry_totality`) can enumerate
//! every `pub struct` here without recursion.

use mast_internal_catalog_core::CatalogEntry;
use mast_internal_catalog_macros::SchemaField;

use crate::{
    ChildNodeId, CiteData, ComponentData, ConnectionData, Corpus, CorpusStats, DefineData, DepData,
    Direction, DomainData, EdgeTypeData, ExtData, FacetSel, InvariantData, Lifecycle, NodeId,
    RefData, RuleData, SpecData, SpecId, TargetData,
};

/// Catalog entry for `Query.stats` — corpus-wide entity counts and
/// per-status histograms. Delegates to [`Corpus::stats`].
///
/// Root-level (`Parent = ()`) and no arguments (`Args = ()`). The
/// `GqlOutput` is the plain Rust [`CorpusStats`] struct; the schema-side
/// `mast_schema::Stats` `SimpleObject` performs the GraphQL projection in
/// its hand-written resolver. This keeps `mast-store` free of any
/// `async-graphql` dependency per `data-plane` v3 `invariant.zero_deps`
/// (extended by the `serialization_carveout` to permit `serde` only).
#[derive(SchemaField)]
pub struct Stats;

impl CatalogEntry for Stats {
    type Parent = ();
    type Args = ();
    type Output = CorpusStats;
    type GqlOutput = CorpusStats;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> CorpusStats {
        corpus.stats()
    }
}

/// Args for the [`Specs`] catalog entry, mirroring the closed flag set
/// the CLI's `mast list specs` subcommand consumes today (`--status`,
/// `--file`, `--file-prefix`) plus the by-id lookup that the schema's
/// `spec(id:)` field already exposes. Plain Rust struct — no
/// `async_graphql::InputObject` derive here so `mast-store` stays free of
/// third-party deps per `data-plane` v3 `invariant.zero_deps` (extended
/// by the `serialization_carveout` to permit `serde` only). The GraphQL
/// `InputObject` wrapper lands in a later phase when
/// `register_catalog_entries!` materializes the schema-layer projection.
///
/// Dispatch in [`<Specs as CatalogEntry>::read`] is priority-ordered:
/// `spec` > `status` > `file` > `file_prefix` > all-specs. Callers that
/// set more than one field will see only the highest-priority one
/// applied; the CLI's existing mutually-exclusive-flag check (in
/// `cli/src/query.rs::run_query_specs` via `select_and_load`) is the
/// stricter layer.
#[derive(Debug, Default, Clone)]
pub struct SpecsArgs {
    /// Exact spec id lookup. Highest priority arm.
    pub spec: Option<SpecId>,
    /// Lifecycle status filter (active / new / draft / retired / …).
    pub status: Option<Lifecycle>,
    /// Exact file-path filter against the `file_index` keys.
    pub file: Option<String>,
    /// File-path prefix filter against the sorted file paths.
    pub file_prefix: Option<String>,
}

/// Catalog entry for `Query.specs` — every L7 spec, optionally filtered
/// by a single arg field in priority order. Delegates to the named
/// [`Corpus::spec_by_id`], [`Corpus::specs_by_status_typed`],
/// [`Corpus::specs`] (with [`FacetSel::ByFile`] / [`FacetSel::ByFilePrefix`]),
/// and [`Corpus::all_specs`] facets per `data-plane` v3 R21
/// `facet_delegation` and `invariant.facet_methods_back_catalog_entries`.
///
/// Root-level (`Parent = ()`); `Args = SpecsArgs` exercises the typed-args
/// path. `Output = Vec<SpecData>` (plain Rust); the schema-side
/// `mast_schema::Spec` `Object` wraps each element in its hand-written
/// resolver path, matching how `Stats` defers GraphQL projection until the
/// schema layer.
///
/// The all-`None` `SpecsArgs::default()` instance produces the same
/// `Vec<SpecData>` as the historical [`Corpus::all_specs`] call, in lex
/// order, so the GraphQL `Query.specs` field can route through the catalog
/// today without surfacing args to clients (Phase 6 wires the
/// `InputObject` projection at the schema layer).
#[derive(SchemaField)]
pub struct Specs;

impl CatalogEntry for Specs {
    type Parent = ();
    type Args = SpecsArgs;
    type Output = Vec<SpecData>;
    type GqlOutput = Vec<SpecData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &SpecsArgs) -> Vec<SpecData> {
        if let Some(id) = &args.spec {
            corpus.spec_by_id(id.as_str()).into_iter().collect()
        } else if let Some(status) = &args.status {
            corpus.specs_by_status_typed(status)
        } else if let Some(path) = &args.file {
            corpus.specs(&FacetSel::ByFile(path.clone()))
        } else if let Some(prefix) = &args.file_prefix {
            corpus.specs(&FacetSel::ByFilePrefix(prefix.clone()))
        } else {
            corpus.all_specs()
        }
    }
}

// ─── Root list catalog entries ────────────────────────────────────────────────
//
// Each entry below mirrors a `Query.*` root field that returns the full
// browse-all list for an entity kind. `Parent = ()`, `Args = ()`, and
// `Output = GqlOutput = Vec<*Data>` — plain Rust both sides; the schema-side
// `*Object` wrappers project to GraphQL in their hand-written resolvers per
// the two-layer split. Each `read` body is a single delegation to the named
// `Corpus::all_*` (or L6 root) facet method per `data-plane` v3 R21
// `facet_delegation` and `invariant.facet_methods_back_catalog_entries`.

/// Catalog entry for `Query.rules`. Delegates to [`Corpus::all_rules`].
#[derive(SchemaField)]
pub struct Rules;

impl CatalogEntry for Rules {
    type Parent = ();
    type Args = ();
    type Output = Vec<RuleData>;
    type GqlOutput = Vec<RuleData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<RuleData> {
        corpus.all_rules()
    }
}

/// Catalog entry for `Query.refs`. Delegates to [`Corpus::all_refs`].
#[derive(SchemaField)]
pub struct Refs;

impl CatalogEntry for Refs {
    type Parent = ();
    type Args = ();
    type Output = Vec<RefData>;
    type GqlOutput = Vec<RefData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<RefData> {
        corpus.all_refs()
    }
}

/// Catalog entry for `Query.targets`. Delegates to [`Corpus::all_targets`].
#[derive(SchemaField)]
pub struct Targets;

impl CatalogEntry for Targets {
    type Parent = ();
    type Args = ();
    type Output = Vec<TargetData>;
    type GqlOutput = Vec<TargetData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<TargetData> {
        corpus.all_targets()
    }
}

/// Catalog entry for `Query.deps`. Delegates to [`Corpus::all_deps`].
#[derive(SchemaField)]
pub struct Deps;

impl CatalogEntry for Deps {
    type Parent = ();
    type Args = ();
    type Output = Vec<DepData>;
    type GqlOutput = Vec<DepData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<DepData> {
        corpus.all_deps()
    }
}

/// Catalog entry for `Query.defines`. Delegates to [`Corpus::all_defs`].
#[derive(SchemaField)]
pub struct Defines;

impl CatalogEntry for Defines {
    type Parent = ();
    type Args = ();
    type Output = Vec<DefineData>;
    type GqlOutput = Vec<DefineData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<DefineData> {
        corpus.all_defs()
    }
}

/// Catalog entry for `Query.invariants`. Delegates to [`Corpus::all_invs`].
#[derive(SchemaField)]
pub struct Invariants;

impl CatalogEntry for Invariants {
    type Parent = ();
    type Args = ();
    type Output = Vec<InvariantData>;
    type GqlOutput = Vec<InvariantData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<InvariantData> {
        corpus.all_invs()
    }
}

/// Catalog entry for `Query.extendsEdges`. Delegates to [`Corpus::all_extends`].
#[derive(SchemaField)]
pub struct Extends;

impl CatalogEntry for Extends {
    type Parent = ();
    type Args = ();
    type Output = Vec<ExtData>;
    type GqlOutput = Vec<ExtData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<ExtData> {
        corpus.all_extends()
    }
}

/// Catalog entry for `Query.cites`. Delegates to [`Corpus::all_cites`].
///
/// The R4 5-method-family collapse to a single filtered entry is deferred —
/// today's surface is the unfiltered all-cites listing.
#[derive(SchemaField)]
pub struct Cites;

impl CatalogEntry for Cites {
    type Parent = ();
    type Args = ();
    type Output = Vec<CiteData>;
    type GqlOutput = Vec<CiteData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<CiteData> {
        corpus.all_cites()
    }
}

/// Catalog entry for `Query.constitutions`. Delegates to [`Corpus::constitutions`].
///
/// Returns every spec with `kind: constitution` in the corpus, sorted by
/// spec ID. The `GqlOutput` is `Vec<SpecData>` — the schema-side
/// `mast_schema::gov::Constitution` wrapper projects the relevant fields
/// (id, status, tiers) for the GraphQL wire shape.
#[derive(SchemaField)]
pub struct Constitutions;

impl CatalogEntry for Constitutions {
    type Parent = ();
    type Args = ();
    type Output = Vec<SpecData>;
    type GqlOutput = Vec<SpecData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<SpecData> {
        corpus.constitutions()
    }
}

/// Catalog entry for `Query.domains`. Delegates to [`Corpus::domains`].
#[derive(SchemaField)]
pub struct Domains;

impl CatalogEntry for Domains {
    type Parent = ();
    type Args = ();
    type Output = Vec<DomainData>;
    type GqlOutput = Vec<DomainData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<DomainData> {
        corpus.domains()
    }
}

/// Catalog entry for `Query.components`. Delegates to [`Corpus::components`].
#[derive(SchemaField)]
pub struct Components;

impl CatalogEntry for Components {
    type Parent = ();
    type Args = ();
    type Output = Vec<ComponentData>;
    type GqlOutput = Vec<ComponentData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<ComponentData> {
        corpus.components()
    }
}

/// Catalog entry for `Query.connections`. Delegates to [`Corpus::connections`].
#[derive(SchemaField)]
pub struct Connections;

impl CatalogEntry for Connections {
    type Parent = ();
    type Args = ();
    type Output = Vec<ConnectionData>;
    type GqlOutput = Vec<ConnectionData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<ConnectionData> {
        corpus.connections()
    }
}

// ─── Single-lookup root catalog entries ───────────────────────────────────────
//
// Each entry below mirrors a `Query.<entity>(id)` style root field that
// returns a single record (`Option<*Data>`) or a narrow filtered list. Args
// types are plain Rust structs — no `async_graphql::InputObject` derive here
// so `mast-store` stays free of third-party deps per `data-plane` v3
// `invariant.zero_deps`. The schema-side `register_catalog_entries!` macro
// (Phase 6) will materialize the GraphQL `InputObject` projection.
//
// Naming convention: the struct names (`Spec`, `Rule`, `Domain`, `Component`)
// intentionally collide with the schema-side wrapper types of the same name.
// Schema call sites disambiguate via fully-qualified `mast_store::catalog::*`
// paths in the `<X as CatalogEntry>::read(...)` invocation.

/// Args for the [`Spec`] catalog entry — single by-id lookup.
#[derive(Debug, Clone)]
pub struct SpecArgs {
    pub id: SpecId,
}

/// Catalog entry for `Query.spec(id)`. Delegates to [`Corpus::spec_by_id`].
/// Returns `None` when the spec id is unknown per
/// [`Corpus`]'s `invariant.unknown_id_safe` contract.
#[derive(SchemaField)]
pub struct Spec;

impl CatalogEntry for Spec {
    type Parent = ();
    type Args = SpecArgs;
    type Output = Option<SpecData>;
    type GqlOutput = Option<SpecData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &SpecArgs) -> Option<SpecData> {
        corpus.spec_by_id(args.id.as_str())
    }
}

/// Args for the [`Rule`] catalog entry — single by-(spec, rule_id) lookup.
#[derive(Debug, Clone)]
pub struct RuleArgs {
    pub spec: SpecId,
    pub rule_id: u32,
}

/// Catalog entry for `Query.rule(ruleRef)`. Walks the rules of the named spec
/// via [`Corpus::rules_by_spec`] and returns the entry whose `rule_id`
/// matches; returns `None` if the spec or rule_id is unknown.
#[derive(SchemaField)]
pub struct Rule;

impl CatalogEntry for Rule {
    type Parent = ();
    type Args = RuleArgs;
    type Output = Option<RuleData>;
    type GqlOutput = Option<RuleData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &RuleArgs) -> Option<RuleData> {
        corpus
            .rules_by_spec(args.spec.as_str())
            .into_iter()
            .find(|r| r.rule_id.get() == args.rule_id)
    }
}

/// Args for the [`Domain`] catalog entry — single by-id lookup on the L6
/// domain set. The `id` is the spec ID of a `.march` file.
#[derive(Debug, Clone)]
pub struct DomainArgs {
    pub id: SpecId,
}

/// Catalog entry for `Query.domain(id)`. Walks [`Corpus::domains`] and
/// returns the entry whose `spec_id` matches; returns `None` if unknown.
#[derive(SchemaField)]
pub struct Domain;

impl CatalogEntry for Domain {
    type Parent = ();
    type Args = DomainArgs;
    type Output = Option<DomainData>;
    type GqlOutput = Option<DomainData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &DomainArgs) -> Option<DomainData> {
        corpus.domain_by_id(args.id.as_str())
    }
}

/// Args for the [`Component`] catalog entry — single by-(domain, name) lookup.
#[derive(Debug, Clone)]
pub struct ComponentArgs {
    pub domain: SpecId,
    pub name: String,
}

/// Catalog entry for `Query.component(id)`. Walks [`Corpus::components`]
/// and returns the entry whose `(domain_id, name)` pair matches; returns
/// `None` if unknown.
#[derive(SchemaField)]
pub struct Component;

impl CatalogEntry for Component {
    type Parent = ();
    type Args = ComponentArgs;
    type Output = Option<ComponentData>;
    type GqlOutput = Option<ComponentData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &ComponentArgs) -> Option<ComponentData> {
        corpus.component_by_id(args.domain.as_str(), &args.name)
    }
}

/// Args for the [`CitedByDefine`] catalog entry — spec IDs that cite a
/// Define key. The `name` is the Define identifier itself (not a filter
/// predicate), matching the `define_key_is_identifier` carve-out referenced
/// in `projection-schema` R4 commentary.
#[derive(Debug, Clone)]
pub struct CitedByDefineArgs {
    pub name: String,
}

/// Catalog entry for `Query.citedByDefine(name)`. Delegates to
/// [`Corpus::cited_by`]; returns the list of spec IDs that cite the named
/// Define.
#[derive(SchemaField)]
pub struct CitedByDefine;

impl CatalogEntry for CitedByDefine {
    type Parent = ();
    type Args = CitedByDefineArgs;
    type Output = Vec<String>;
    type GqlOutput = Vec<String>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &CitedByDefineArgs) -> Vec<String> {
        corpus.cited_by(&args.name)
    }
}

// ─── Spec parent-bound catalog entries ────────────────────────────────────────
//
// Each entry below mirrors a `Spec.*` GraphQL field on the schema-side `Spec`
// wrapper. `Parent = SpecData`, `Args = ()`, and the `read` body delegates to
// the matching `Corpus::*_by_spec` (or graph-traversal) facet keyed on the
// parent's `spec_id`. The schema-side resolvers call
// `<X as CatalogEntry>::read(corpus, &self.0, &())`.

/// Catalog entry for `Spec.rules`. Delegates to [`Corpus::rules_by_spec`].
#[derive(SchemaField)]
pub struct SpecRules;

impl CatalogEntry for SpecRules {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<RuleData>;
    type GqlOutput = Vec<RuleData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<RuleData> {
        corpus.rules_by_spec(parent.spec_id.as_str())
    }
}

/// Catalog entry for `Spec.refs`. Delegates to [`Corpus::refs_by_spec`].
#[derive(SchemaField)]
pub struct SpecRefs;

impl CatalogEntry for SpecRefs {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<RefData>;
    type GqlOutput = Vec<RefData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<RefData> {
        corpus.refs_by_spec(parent.spec_id.as_str())
    }
}

/// Catalog entry for `Spec.targets`. Delegates to [`Corpus::targets_by_spec`].
#[derive(SchemaField)]
pub struct SpecTargets;

impl CatalogEntry for SpecTargets {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<TargetData>;
    type GqlOutput = Vec<TargetData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<TargetData> {
        corpus.targets_by_spec(parent.spec_id.as_str())
    }
}

/// Catalog entry for `Spec.deps`. Delegates to [`Corpus::deps_by_spec`].
#[derive(SchemaField)]
pub struct SpecDeps;

impl CatalogEntry for SpecDeps {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<DepData>;
    type GqlOutput = Vec<DepData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<DepData> {
        corpus.deps_by_spec(parent.spec_id.as_str())
    }
}

/// Catalog entry for `Spec.defines`. Delegates to [`Corpus::defs_by_spec`].
#[derive(SchemaField)]
pub struct SpecDefines;

impl CatalogEntry for SpecDefines {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<DefineData>;
    type GqlOutput = Vec<DefineData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<DefineData> {
        corpus.defs_by_spec(parent.spec_id.as_str())
    }
}

/// Catalog entry for `Spec.invariants`. Delegates to [`Corpus::invs_by_spec`].
#[derive(SchemaField)]
pub struct SpecInvariants;

impl CatalogEntry for SpecInvariants {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<InvariantData>;
    type GqlOutput = Vec<InvariantData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<InvariantData> {
        corpus.invs_by_spec(parent.spec_id.as_str())
    }
}

/// Catalog entry for `Spec.extends`. Delegates to [`Corpus::extends_by_spec`].
#[derive(SchemaField)]
pub struct SpecExtends;

impl CatalogEntry for SpecExtends {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<ExtData>;
    type GqlOutput = Vec<ExtData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<ExtData> {
        corpus.extends_by_spec(parent.spec_id.as_str())
    }
}

/// Catalog entry for `Spec.importers`. Delegates to [`Corpus::importers`];
/// the returned `Vec<String>` is the list of spec IDs that transitively
/// import the parent spec.
#[derive(SchemaField)]
pub struct SpecImporters;

impl CatalogEntry for SpecImporters {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<String>;
    type GqlOutput = Vec<String>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<String> {
        corpus.importers(parent.spec_id.as_str())
    }
}

/// Catalog entry for `Spec.importees`. Delegates to [`Corpus::importees`];
/// the returned `Vec<String>` is the list of spec IDs the parent spec
/// transitively imports.
#[derive(SchemaField)]
pub struct SpecImportees;

impl CatalogEntry for SpecImportees {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<String>;
    type GqlOutput = Vec<String>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<String> {
        corpus.importees(parent.spec_id.as_str())
    }
}

/// Catalog entry for `Spec.citedBy`. Delegates to [`Corpus::cites_to_spec`];
/// every citation edge whose `target_spec_id` matches the parent spec.
#[derive(SchemaField)]
pub struct SpecCitedBy;

impl CatalogEntry for SpecCitedBy {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<CiteData>;
    type GqlOutput = Vec<CiteData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<CiteData> {
        corpus.cites_to_spec(parent.spec_id.as_str())
    }
}

/// Catalog entry for `Spec.blockedBy`. Delegates to [`Corpus::blocking_specs`];
/// the transitive closure of `Depends on` and `extends` edges out of the
/// parent spec, filtered to specs whose status is not `Active`. An empty
/// result means the spec is ready to be implemented per `projection-schema`
/// R2 `blocked_by_semantics`.
#[derive(SchemaField)]
pub struct SpecBlockedBy;

impl CatalogEntry for SpecBlockedBy {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<SpecData>;
    type GqlOutput = Vec<SpecData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<SpecData> {
        corpus.blocking_specs(parent.spec_id.as_str())
    }
}

// ─── Rule parent-bound catalog entries ────────────────────────────────────────
//
// Each entry below mirrors a `Rule.*` GraphQL field on the schema-side `Rule`
// wrapper. `Parent = RuleData`, `Args = ()`, and the `read` body delegates to
// the matching `Corpus::cites_by_rule` / `Corpus::rule_cited_by` facet keyed
// on the parent's `(spec_id, rule_id)` pair.

/// Catalog entry for `Rule.cites`. Delegates to [`Corpus::cites_by_rule`];
/// every outbound citation edge whose `(citing_spec_id, citing_rule_id)`
/// matches the parent rule.
#[derive(SchemaField)]
pub struct RuleCites;

impl CatalogEntry for RuleCites {
    type Parent = RuleData;
    type Args = ();
    type Output = Vec<CiteData>;
    type GqlOutput = Vec<CiteData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &RuleData, _args: &()) -> Vec<CiteData> {
        corpus.cites_by_rule(parent.spec_id.as_str(), parent.rule_id.get())
    }
}

/// Catalog entry for `Rule.citedBy`. Delegates to [`Corpus::rule_cited_by`];
/// every inbound citation edge whose `(target_spec_id, target_rule_id)`
/// matches the parent rule.
#[derive(SchemaField)]
pub struct RuleCitedBy;

impl CatalogEntry for RuleCitedBy {
    type Parent = RuleData;
    type Args = ();
    type Output = Vec<CiteData>;
    type GqlOutput = Vec<CiteData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &RuleData, _args: &()) -> Vec<CiteData> {
        corpus.rule_cited_by(parent.spec_id.as_str(), parent.rule_id.get())
    }
}

/// Catalog entry for `Invariant.citedBy`. Delegates to
/// [`Corpus::invariant_cited_by`]; every inbound citation edge whose target is
/// the parent invariant, keyed by `(spec_id, inv_id, name)`. Backs
/// `mast describe cited-by <spec> I<n>.name` (ADR-009 Lane U / US-C). An
/// invariant with no `.name` suffix (the bare `I<n>` form, or a legacy preamble
/// `Invariants` entry with `inv_id == 0`) is never a cite target, so the empty
/// name yields an empty result via the index miss.
#[derive(SchemaField)]
pub struct InvariantCitedBy;

impl CatalogEntry for InvariantCitedBy {
    type Parent = InvariantData;
    type Args = ();
    type Output = Vec<CiteData>;
    type GqlOutput = Vec<CiteData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &InvariantData, _args: &()) -> Vec<CiteData> {
        let name = parent.name.as_deref().unwrap_or("");
        corpus.invariant_cited_by(parent.spec_id.as_str(), parent.inv_id, name)
    }
}

// ─── L6 parent-bound catalog entries ──────────────────────────────────────────
//
// Each entry below mirrors a `Component.*` / `Domain.*` GraphQL field on the
// schema-side L6 wrappers. `Parent = ComponentData` / `Parent = DomainData`;
// the `read` body delegates to the matching `Corpus` facet keyed on the
// parent's identity fields.

/// Catalog entry for `Component.outboundConnections`. Walks
/// [`Corpus::connected_components`] in the [`Direction::Outbound`] direction
/// and resolves each returned `NodeId` back to its [`ComponentData`] via
/// [`Corpus::components`], preserving today's `components_from_node_ids`
/// shape in the schema-side helper.
#[derive(SchemaField)]
pub struct ComponentOutboundConnections;

impl CatalogEntry for ComponentOutboundConnections {
    type Parent = ComponentData;
    type Args = ();
    type Output = Vec<ComponentData>;
    type GqlOutput = Vec<ComponentData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &ComponentData, _args: &()) -> Vec<ComponentData> {
        let ids =
            corpus.connected_components(&parent.domain_id, &parent.name, Direction::Outbound, None);
        components_from_node_ids(corpus, &ids)
    }
}

/// Catalog entry for `Component.inboundConnections`. Walks
/// [`Corpus::connected_components`] in the [`Direction::Inbound`] direction
/// and resolves each returned `NodeId` back to its [`ComponentData`].
#[derive(SchemaField)]
pub struct ComponentInboundConnections;

impl CatalogEntry for ComponentInboundConnections {
    type Parent = ComponentData;
    type Args = ();
    type Output = Vec<ComponentData>;
    type GqlOutput = Vec<ComponentData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &ComponentData, _args: &()) -> Vec<ComponentData> {
        let ids =
            corpus.connected_components(&parent.domain_id, &parent.name, Direction::Inbound, None);
        components_from_node_ids(corpus, &ids)
    }
}

/// Catalog entry for `Domain.components`. Delegates to
/// [`Corpus::components_by_domain`].
#[derive(SchemaField)]
pub struct DomainComponents;

impl CatalogEntry for DomainComponents {
    type Parent = DomainData;
    type Args = ();
    type Output = Vec<ComponentData>;
    type GqlOutput = Vec<ComponentData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &DomainData, _args: &()) -> Vec<ComponentData> {
        corpus.components_by_domain(&parent.spec_id)
    }
}

/// Catalog entry for `Domain.imports` — the `uses { component:X } from <domain>`
/// imports THIS domain declares, each rendered as `<source-domain>
/// (component:<name>)`. Reads the declared `uses` relationship directly via
/// [`Corpus::domain_imports`] (sorted by `(source_domain, component)`) rather
/// than reconstructing it from resolved `Exposes` edges, so the projection
/// matches what the linker consumes for cross-domain resolution. Byte-aligned
/// with the direct-Corpus `run_describe_domain` oracle's `imports` line
/// (`cli/src/inspect.rs`). Backs `mast describe domain` (ADR-009 Lane U / US-C).
#[derive(SchemaField)]
pub struct DomainImports;

impl CatalogEntry for DomainImports {
    type Parent = DomainData;
    type Args = ();
    type Output = Vec<String>;
    type GqlOutput = Vec<String>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &DomainData, _args: &()) -> Vec<String> {
        corpus
            .domain_imports(&parent.spec_id)
            .into_iter()
            .map(|imp| format!("{} (component:{})", imp.source_domain, imp.component))
            .collect()
    }
}

/// Catalog entry for `Domain.importers` — the OTHER domains that import one of
/// THIS domain's components via a `uses { component:X } from <this>` clause, the
/// reverse of [`DomainImports`]. Reads [`Corpus::domain_importers`] and
/// deduplicates to distinct importer domain IDs (lex-sorted via `BTreeSet`).
/// Byte-aligned with the `run_describe_domain` oracle's `importers` line. Backs
/// `mast describe domain` (ADR-009 Lane U / US-C).
#[derive(SchemaField)]
pub struct DomainImporters;

impl CatalogEntry for DomainImporters {
    type Parent = DomainData;
    type Args = ();
    type Output = Vec<String>;
    type GqlOutput = Vec<String>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &DomainData, _args: &()) -> Vec<String> {
        let others: std::collections::BTreeSet<String> = corpus
            .domain_importers(&parent.spec_id)
            .into_iter()
            .map(|imp| imp.importer_domain.to_string())
            .collect();
        others.into_iter().collect()
    }
}

/// One row of a constitution's enforcing-domains compliance table — the
/// per-(domain, tier) rollup the `mast describe constitution` oracle emits.
/// Plain Rust struct (no `async_graphql` derive) so `mast-store` stays free of
/// third-party deps per `data-plane` `invariant.zero_deps`; the schema-side
/// wrapper projects each field. `certified_count`/`tier_total` render as the
/// `{certified}/{total}` CLI cell; `status` is the precomputed compliance label
/// (`CERTIFIED` / `CERTIFIED WITH WAIVERS` / `CERTIFYING (n%)`).
#[derive(Debug, Clone)]
pub struct DomainComplianceRow {
    pub domain: String,
    pub tier: String,
    pub certified_count: u32,
    pub tier_total: u32,
    pub pending_count: u32,
    pub waived_count: u32,
    pub status: String,
}

/// Catalog entry for `Constitution.enforcingDomains` — the per-domain
/// compliance table over the domains enforcing this constitution (ADR-009
/// Lane U / US-C). `Parent` is the constitution `SpecData`. Mirrors the
/// `run_describe_constitution` oracle (`cli/src/inspect.rs`): walks
/// [`Corpus::domains_enforcing`], dedupes to one [`DomainEnforcementRecord`]
/// per domain via [`Corpus::domain_enforcements_for`] filtered to this
/// constitution, intersects each enforced tier's rule set
/// ([`Corpus::tier_rule_set`]) with the record's certified/waived sets, and
/// emits a [`DomainComplianceRow`] per domain in BTreeMap (lex domain-id)
/// order.
#[derive(SchemaField)]
pub struct ConstitutionEnforcingDomains;

impl CatalogEntry for ConstitutionEnforcingDomains {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<DomainComplianceRow>;
    type GqlOutput = Vec<DomainComplianceRow>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<DomainComplianceRow> {
        let constitution_id = &parent.spec_id;
        let cid = constitution_id.as_str();
        // Dedupe to one enforcement record per domain (lex-ordered).
        let mut enforcing: std::collections::BTreeMap<String, crate::DomainEnforcementRecord> =
            std::collections::BTreeMap::new();
        for (domain_id, tier_name) in corpus.domains_enforcing(constitution_id) {
            for record in corpus.domain_enforcements_for(&SpecId::from(domain_id.as_str())) {
                if record.constitution_id == cid && record.tier_name == tier_name {
                    enforcing.insert(domain_id.clone(), record);
                }
            }
        }
        enforcing
            .into_iter()
            .map(|(domain, record)| {
                let tier_rules = corpus
                    .tier_rule_set(constitution_id, &record.tier_name)
                    .unwrap_or_default();
                let certified_set: std::collections::HashSet<u32> =
                    record.certified.iter_u32().collect();
                let waived_set: std::collections::HashSet<u32> = record.waived.iter_u32().collect();
                let certified_count = tier_rules
                    .iter()
                    .filter(|r| certified_set.contains(r))
                    .count() as u32;
                let waived_count =
                    tier_rules.iter().filter(|r| waived_set.contains(r)).count() as u32;
                let pending_count = tier_rules
                    .iter()
                    .filter(|r| !certified_set.contains(r) && !waived_set.contains(r))
                    .count() as u32;
                let tier_total = tier_rules.len() as u32;
                let status = compliance_label_str(tier_total, certified_count, waived_count);
                DomainComplianceRow {
                    domain,
                    tier: record.tier_name,
                    certified_count,
                    tier_total,
                    pending_count,
                    waived_count,
                    status,
                }
            })
            .collect()
    }
}

/// The compliance status label for a single (domain, tier) enforcement row.
/// Pure mirror of the `compliance_label` helper in `cli/src/inspect.rs` (and
/// `gov::compliance_label_from_record`): empty tier → `CERTIFYING (0%)`; all
/// rules certified, none waived → `CERTIFIED`; all certified-or-waived (some
/// waived) → `CERTIFIED WITH WAIVERS`; otherwise `CERTIFYING (n%)` where `n`
/// is the integer percent of the tier certified.
fn compliance_label_str(tier_total: u32, certified: u32, waived: u32) -> String {
    if tier_total == 0 {
        return "CERTIFYING (0%)".to_string();
    }
    let pending = tier_total.saturating_sub(certified).saturating_sub(waived);
    if pending == 0 && waived == 0 {
        "CERTIFIED".to_string()
    } else if pending == 0 && waived > 0 {
        "CERTIFIED WITH WAIVERS".to_string()
    } else {
        format!("CERTIFYING ({}%)", (certified * 100) / tier_total)
    }
}

// ─── Cross-layer parent-bound catalog entries (R13) ───────────────────────────
//
// L7 ↔ L6 attachments per `projection-schema` v4 `cross_layer_fields` and R13
// `attached_components_entry` / `attached_from_specs_entry`. Both entries read
// from [`Corpus::cross_layer_links`] (populated by the linker per `lang-march`
// R13 `cross_layer_link_projection`) and join against [`Corpus::components`]
// to surface the full `ComponentData` / `SpecData` records.

/// Catalog entry for `Spec.attachedComponents`. Walks
/// [`Corpus::cross_layer_links`] for entries whose `importing_spec_id` matches
/// the parent spec and whose `resolved_node_id` resolves to an L6 Component,
/// then projects each to its full [`ComponentData`] record via
/// [`Corpus::components`]. The returned `Vec` preserves the order of the
/// underlying `cross_layer_links` collection (which is sorted at construction
/// time per `data-plane` v3 `invariant.deterministic_order_preserved`).
///
/// Backs `Spec.attachedComponents` per `projection-schema` v4 R13
/// `attached_components_entry` and `cross_layer_fields`.
#[derive(SchemaField)]
pub struct AttachedComponents;

impl CatalogEntry for AttachedComponents {
    type Parent = SpecData;
    type Args = ();
    type Output = Vec<ComponentData>;
    type GqlOutput = Vec<ComponentData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecData, _args: &()) -> Vec<ComponentData> {
        // mast/3 Phase 4a: the attachment set is derived uniformly from the
        // spec's `uses { component:X } from <domain>` imports (and, from
        // Phase 4b, rule chip component bindings), surfaced through
        // `cross_layer_links`. The retired `attached_to:` header is gone —
        // attachment is purely computed, with no explicit source. Dedupe by
        // node id, preserving the deterministic `cross_layer_links` order per
        // `invariant.deterministic_order_preserved`.
        let links = corpus.cross_layer_links();
        let mut node_ids: Vec<NodeId> = Vec::new();
        let mut seen: std::collections::HashSet<NodeId> = std::collections::HashSet::new();
        for link in &links {
            if link.importing_spec_id != parent.spec_id {
                continue;
            }
            if let NodeId::Child(ChildNodeId::Component(_, _)) = &link.resolved_node_id {
                if seen.insert(link.resolved_node_id.clone()) {
                    node_ids.push(link.resolved_node_id.clone());
                }
            }
        }
        components_from_node_ids(corpus, &node_ids)
    }
}

/// Catalog entry for `Component.attachedFromSpecs`. Walks
/// [`Corpus::cross_layer_links`] for entries whose `resolved_node_id`
/// resolves to the parent component (matching on `(domain_id, name)`), then
/// projects each `importing_spec_id` to its full [`SpecData`] record via
/// [`Corpus::spec_by_id`].
///
/// Backs `Component.attachedFromSpecs` per `projection-schema` v4 R13
/// `attached_from_specs_entry` and `cross_layer_fields`.
#[derive(SchemaField)]
pub struct AttachedFromSpecs;

impl CatalogEntry for AttachedFromSpecs {
    type Parent = ComponentData;
    type Args = ();
    type Output = Vec<SpecData>;
    type GqlOutput = Vec<SpecData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &ComponentData, _args: &()) -> Vec<SpecData> {
        // TODO: a dedicated `cross_layer_links_for_component(domain, name)` facet
        // on Corpus would eliminate the full-list clone here. At current corpus
        // scale (dozens of specs) this is acceptable; the per-ref spec_by_id
        // lookups are already O(1).
        let links = corpus.cross_layer_links();
        let mut out: Vec<SpecData> = Vec::new();
        let mut seen: std::collections::HashSet<SpecId> = std::collections::HashSet::new();
        for link in &links {
            let matches = matches!(
                &link.resolved_node_id,
                NodeId::Child(ChildNodeId::Component(d, n))
                    if d == &parent.domain_id && n == &parent.name
            );
            if !matches {
                continue;
            }
            if seen.insert(link.importing_spec_id.clone()) {
                if let Some(s) = corpus.spec_by_id(link.importing_spec_id.as_str()) {
                    out.push(s);
                }
            }
        }
        out
    }
}

// ─── L6 EdgeTypes parent-bound entry (R13 edge_types_entry) ──────────────────

/// Catalog entry for `Component.edgeTypes`. Surfaces the `EdgeTypeData`
/// records governing the parent component's outbound and inbound
/// connections per `projection-schema` v4 R13 `edge_types_entry`.
///
/// `read` walks [`Corpus::connections`] for every connection whose `from` or
/// `to` matches the parent's `(domain_id, name)` pair, collects the unique
/// `edge_type` names referenced, and then looks each one up in
/// [`Corpus::edge_types`]. Connections whose `edge_type` is `None` (no
/// `.mtypes` resolution) contribute nothing; missing edge-type declarations
/// are silently skipped (the linker has already emitted a diagnostic).
/// Results are sorted by edge-type name for deterministic order.
#[derive(SchemaField)]
pub struct EdgeTypes;

impl CatalogEntry for EdgeTypes {
    type Parent = ComponentData;
    type Args = ();
    type Output = Vec<EdgeTypeData>;
    type GqlOutput = Vec<EdgeTypeData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &ComponentData, _args: &()) -> Vec<EdgeTypeData> {
        let mut names: Vec<String> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        for conn in corpus.connections_for_component(parent.domain_id.as_str(), &parent.name) {
            if let Some(et) = &conn.edge_type {
                if seen.insert(et.clone()) {
                    names.push(et.clone());
                }
            }
        }
        names.sort();
        let mut out: Vec<EdgeTypeData> = Vec::with_capacity(names.len());
        for n in &names {
            if let Some(et) = corpus.edge_type_by_name(n) {
                out.push(et);
            }
        }
        out
    }
}

/// Resolve a list of component `NodeId`s back to the full `ComponentData`
/// records, preserving the order of `ids`. Mirrors the schema-side
/// `components_from_node_ids` helper that the L6 catalog entries used to
/// inline at the resolver layer.
fn components_from_node_ids(corpus: &Corpus, ids: &[NodeId]) -> Vec<ComponentData> {
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let NodeId::Child(ChildNodeId::Component(domain, name)) = id {
            if let Some(c) = corpus.component_by_id(domain.as_str(), name) {
                out.push(c);
            }
        }
    }
    out
}

// ─── FacetFilter input + filter-aware list catalog entries (R4 / R13) ───────
//
// The plain Rust `FacetFilter` struct mirrors the schema-side `FacetFilter`
// InputObject one-for-one per `projection-schema` v4 R4
// `permitted_filter_input` and R13 `facet_filter_entry`. Field names match
// the spec text exactly: `status`, `file`, `file_prefix`, `name`,
// `name_prefix`, `kind`. The schema-side `register_catalog_entries!` macro
// materializes the matching `InputObject` derive in the schema crate; the
// `From<FacetFilterInput> for FacetFilter` body funnels each input field
// through the existing `Into` impls (`Lifecycle -> RawLifecycle` etc).
//
// Dispatch in each `read` body is priority-ordered to mirror `SpecsArgs`:
// the highest-priority populated field wins. Multiple populated fields
// are not an error — the CLI's existing mutually-exclusive-flag check is
// the stricter layer.

/// Args for the [`ListSpecs`] / [`ListRules`] / [`ListDefines`] catalog
/// entries, mirroring `projection-schema` v4 R4 `permitted_filter_input`
/// and R13 `facet_filter_entry`. Closed field set: `status`, `file`,
/// `file_prefix`, `name`, `name_prefix`, `kind`.
///
/// Per the spec the field set is "exactly" these six; the entries above
/// implement only the variants their underlying `Corpus` facets support
/// (e.g. `ListRules` honors `status` only; `ListDefines` honors `name` /
/// `name_prefix` only). Unsupported variants are silently skipped — the
/// `unknown_id_safe` analog: callers asking for a filter the facet does
/// not implement get the unfiltered list.
#[derive(Debug, Default, Clone)]
pub struct FacetFilter {
    pub status: Option<Lifecycle>,
    pub file: Option<String>,
    pub file_prefix: Option<String>,
    pub name: Option<String>,
    pub name_prefix: Option<String>,
    pub kind: Option<String>,
    /// Per-spec restriction for entity kinds indexed by `spec_id`
    /// (`rules`, `refs`, `targets`, `deps`, `defines`, `invariants`,
    /// `extends`, `cites`). Silently ignored by [`ListSpecs`] (specs
    /// have no parent spec).
    pub spec: Option<String>,
    /// Case-insensitive substring search across the entity's canonical
    /// text fields. Routes to the matching `Corpus::search_*` facet;
    /// silently ignored where no `search_*` index exists.
    pub search: Option<String>,
}

/// Catalog entry for the `Query.listSpecs(filter:)` projection-schema v4
/// R13 `facet_filter_entry` variant. Delegates priority-ordered to
/// [`Corpus::specs_by_status_typed`], [`Corpus::specs`] with
/// [`FacetSel::ByFile`] / [`FacetSel::ByFilePrefix`], else
/// [`Corpus::all_specs`]. `name` / `name_prefix` / `kind` are not
/// meaningful for specs and are silently ignored.
#[derive(SchemaField)]
pub struct ListSpecs;

impl CatalogEntry for ListSpecs {
    type Parent = ();
    type Args = FacetFilter;
    type Output = Vec<SpecData>;
    type GqlOutput = Vec<SpecData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &FacetFilter) -> Vec<SpecData> {
        if let Some(status) = &args.status {
            corpus.specs_by_status_typed(status)
        } else if let Some(path) = &args.file {
            corpus.specs(&FacetSel::ByFile(path.clone()))
        } else if let Some(prefix) = &args.file_prefix {
            corpus.specs(&FacetSel::ByFilePrefix(prefix.clone()))
        } else if let Some(query) = &args.search {
            corpus.specs(&FacetSel::Search(query.clone()))
        } else {
            corpus.all_specs()
        }
    }
}

/// Catalog entry for the `Query.listRules(filter:)` projection-schema v4
/// R13 `facet_filter_entry` variant. Delegates to
/// [`Corpus::rules_by_status_typed`] when `status` is populated; else
/// returns [`Corpus::all_rules`]. `file` / `name` / `kind` are silently
/// ignored — the rules facet is keyed on `(spec_id, rule_id)` only.
#[derive(SchemaField)]
pub struct ListRules;

impl CatalogEntry for ListRules {
    type Parent = ();
    type Args = FacetFilter;
    type Output = Vec<RuleData>;
    type GqlOutput = Vec<RuleData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &FacetFilter) -> Vec<RuleData> {
        if let Some(spec) = &args.spec {
            corpus.rules(&FacetSel::BySpec(SpecId::from(spec.as_str())))
        } else if let Some(status) = &args.status {
            corpus.rules_by_status_typed(status)
        } else {
            corpus.all_rules()
        }
    }
}

/// Catalog entry for the future `Query.listRefs(filter:)`. `spec` routes
/// to [`Corpus::refs_by_spec`]; `search` to [`Corpus::search_refs`];
/// otherwise [`Corpus::all_refs`]. Other `FacetFilter` arms are silently
/// ignored (refs index only by spec and search).
#[derive(SchemaField)]
pub struct ListRefs;

impl CatalogEntry for ListRefs {
    type Parent = ();
    type Args = FacetFilter;
    type Output = Vec<RefData>;
    type GqlOutput = Vec<RefData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &FacetFilter) -> Vec<RefData> {
        if let Some(spec) = &args.spec {
            corpus.refs(&FacetSel::BySpec(SpecId::from(spec.as_str())))
        } else if let Some(q) = &args.search {
            corpus.refs(&FacetSel::Search(q.clone()))
        } else {
            corpus.all_refs()
        }
    }
}

/// Catalog entry for the future `Query.listTargets(filter:)`. `spec`
/// routes to [`Corpus::targets_by_spec`]; `search` to
/// [`Corpus::search_targets`]; otherwise [`Corpus::all_targets`].
#[derive(SchemaField)]
pub struct ListTargets;

impl CatalogEntry for ListTargets {
    type Parent = ();
    type Args = FacetFilter;
    type Output = Vec<TargetData>;
    type GqlOutput = Vec<TargetData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &FacetFilter) -> Vec<TargetData> {
        if let Some(spec) = &args.spec {
            corpus.targets(&FacetSel::BySpec(SpecId::from(spec.as_str())))
        } else if let Some(q) = &args.search {
            corpus.targets(&FacetSel::Search(q.clone()))
        } else {
            corpus.all_targets()
        }
    }
}

/// Catalog entry for the future `Query.listDeps(filter:)`. `spec` routes
/// to [`Corpus::deps_by_spec`]; otherwise [`Corpus::all_deps`]. Deps have
/// no search index.
#[derive(SchemaField)]
pub struct ListDeps;

impl CatalogEntry for ListDeps {
    type Parent = ();
    type Args = FacetFilter;
    type Output = Vec<DepData>;
    type GqlOutput = Vec<DepData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &FacetFilter) -> Vec<DepData> {
        if let Some(spec) = &args.spec {
            corpus.deps(&FacetSel::BySpec(SpecId::from(spec.as_str())))
        } else {
            corpus.all_deps()
        }
    }
}

/// Catalog entry for the future `Query.listInvariants(filter:)`. `spec`
/// routes to [`Corpus::invs_by_spec`]; `search` to
/// [`Corpus::search_invs`] (if present); otherwise [`Corpus::all_invs`].
#[derive(SchemaField)]
pub struct ListInvariants;

impl CatalogEntry for ListInvariants {
    type Parent = ();
    type Args = FacetFilter;
    type Output = Vec<InvariantData>;
    type GqlOutput = Vec<InvariantData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &FacetFilter) -> Vec<InvariantData> {
        if let Some(spec) = &args.spec {
            corpus.invariants(&FacetSel::BySpec(SpecId::from(spec.as_str())))
        } else if let Some(q) = &args.search {
            corpus.invariants(&FacetSel::Search(q.clone()))
        } else {
            corpus.all_invs()
        }
    }
}

/// Catalog entry for the future `Query.listExtends(filter:)`. `spec`
/// routes to [`Corpus::extends`] with [`FacetSel::BySpec`] (matching
/// either child or parent); otherwise [`Corpus::all_extends`].
#[derive(SchemaField)]
pub struct ListExtends;

impl CatalogEntry for ListExtends {
    type Parent = ();
    type Args = FacetFilter;
    type Output = Vec<ExtData>;
    type GqlOutput = Vec<ExtData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &FacetFilter) -> Vec<ExtData> {
        if let Some(spec) = &args.spec {
            corpus.extends(&FacetSel::BySpec(SpecId::from(spec.as_str())))
        } else {
            corpus.all_extends()
        }
    }
}

/// Root-level catalog entry for the project's L6 edge-type vocabulary.
/// `Parent = ()`, `Args = ()`. Returns the full edge-type list declared
/// in the project's `.mtypes` file. Mirrors the per-component
/// [`EdgeTypes`] entry (which returns only the edge types referenced
/// by a single component); the root entry surfaces the whole vocabulary
/// for `mast list edge-types`.
#[derive(SchemaField)]
pub struct EdgeTypesRoot;

impl CatalogEntry for EdgeTypesRoot {
    type Parent = ();
    type Args = ();
    type Output = Vec<EdgeTypeData>;
    type GqlOutput = Vec<EdgeTypeData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<EdgeTypeData> {
        corpus.edge_types()
    }
}

/// Root-level component-types entry for `Query.componentTypes` per
/// march-typing R7 component_types_query. Routes to
/// [`Corpus::component_types`] and surfaces the project's `.mtypes`
/// ComponentTypes vocabulary.
#[derive(SchemaField)]
pub struct ComponentTypesRoot;

impl CatalogEntry for ComponentTypesRoot {
    type Parent = ();
    type Args = ();
    type Output = Vec<mast_internal_graph_core::ComponentTypeData>;
    type GqlOutput = Vec<mast_internal_graph_core::ComponentTypeData>;
    type Corpus = Corpus;

    fn read(
        corpus: &Corpus,
        _parent: &(),
        _args: &(),
    ) -> Vec<mast_internal_graph_core::ComponentTypeData> {
        corpus.component_types()
    }
}

/// Catalog entry for the future `Query.listCites(filter:)`. `spec`
/// routes to [`Corpus::cites`] with [`FacetSel::BySpec`]; otherwise
/// [`Corpus::all_cites`].
#[derive(SchemaField)]
pub struct ListCites;

impl CatalogEntry for ListCites {
    type Parent = ();
    type Args = FacetFilter;
    type Output = Vec<CiteData>;
    type GqlOutput = Vec<CiteData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &FacetFilter) -> Vec<CiteData> {
        if let Some(spec) = &args.spec {
            corpus.cites_from_spec(spec)
        } else {
            corpus.all_cites()
        }
    }
}

/// Catalog entry for the `Query.listDefines(filter:)` projection-schema v4
/// R13 `facet_filter_entry` variant. Delegates priority-ordered to
/// [`Corpus::defs_by_name`] (when `name` is populated), else
/// [`Corpus::all_defs`]. `name_prefix` is currently ignored — the corpus
/// has no per-prefix Define index; future work can add one and route
/// here.
#[derive(SchemaField)]
pub struct ListDefines;

impl CatalogEntry for ListDefines {
    type Parent = ();
    type Args = FacetFilter;
    type Output = Vec<DefineData>;
    type GqlOutput = Vec<DefineData>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &FacetFilter) -> Vec<DefineData> {
        if let Some(search) = &args.search {
            corpus.search_defs(search.as_str())
        } else if let Some(name) = &args.name {
            corpus.defs_by_name(name.as_str())
        } else if let Some(spec) = &args.spec {
            corpus.defs_by_spec(spec.as_str())
        } else {
            corpus.all_defs()
        }
    }
}

// ─── Traversal catalog entries (projection-schema R9 / R13) ───────────────────
//
// The plain Rust `TraversalEdge` / `TraversalDirection` enums and
// `TraversalArgs` struct live here per `data-plane` v3 R21
// `store_catalog_module`; the schema-side `register_catalog_entries!`
// macro emits the matching `EdgeKind` / `Direction` / `TraversalArgs`
// GraphQL Enum + InputObject types and the `From<*Schema> for *Store`
// conversions. `mast-store` stays free of any `async-graphql` dependency
// per `invariant.zero_deps`.

/// Edge kind dimension of a [`TraversalArgs`]. Each variant maps to a
/// distinct `Corpus` traversal facet (`importees_within` for `DependsOn`,
/// `descendants_within` for `Extends`, `cites_outbound` for `Cites`,
/// `connected_components` for `Connects`).
///
/// `DependsOn` is the default so a fresh `TraversalArgs::default()` walks
/// the L7 dependency graph outward, byte-aligned with the CLI's existing
/// `mast graph <id> --edge deps --direction out` behavior.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Default)]
pub enum TraversalEdge {
    #[default]
    DependsOn,
    Extends,
    Cites,
    Connects,
    /// L6 `Composes`-edge walk, bound (like `Connects`) to [`Connected`].
    /// Routes to [`Corpus::composes_components`] rather than
    /// `connected_components`, so `mast graph <c> --edge composes` walks the
    /// composition edge set distinctly (ADR-009 Lane U / US-C).
    Composes,
}

/// Walk direction dimension of a [`TraversalArgs`]. `Out` is the default
/// per `projection-schema` v4 R9 `traversal_args_input`.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Default)]
pub enum TraversalDirection {
    In,
    #[default]
    Out,
}

/// Args for the [`Traverse`] and [`Connected`] catalog entries —
/// the typed input mirror of the GraphQL `TraversalArgs` InputObject per
/// `projection-schema` v4 R9 `traversal_args_input`. Plain Rust struct,
/// no `async_graphql::InputObject` derive so `mast-store` stays free of
/// third-party deps; the schema-side `register_catalog_entries!` macro
/// materializes the matching `InputObject` and `From<*Schema>` impl.
#[derive(Debug, Clone, Default)]
pub struct TraversalArgs {
    /// Which edge kind to walk.
    pub edge: TraversalEdge,
    /// Depth bound. `None` means unbounded.
    pub depth: Option<u32>,
    /// Walk direction. `Out` walks outbound from the seed; `In` walks
    /// inbound.
    pub direction: TraversalDirection,
}

/// Catalog entry for `Query.traverse(spec: SpecId!, args: TraversalArgs!)`
/// per `projection-schema` v4 R9 `field_shape` and R13 `traverse_entry`.
///
/// The `Parent` is `SpecId` — the seed of the walk. The `read` body
/// dispatches on `args.edge`:
///
/// * `DependsOn` → [`Corpus::importees`] (when `direction == Out`) or
///   [`Corpus::importers`] (when `direction == In`), bounded by
///   `args.depth.map(...)` when provided.
/// * `Extends` → [`Corpus::descendants`] (Out) or [`Corpus::ancestors`]
///   (In), bounded similarly.
/// * `Cites` → [`Corpus::cites_outbound`] / [`Corpus::cites_inbound`].
/// * `Connects` → unreachable from the root entry (the spec-keyed seed
///   is L7; the L6 connection walk is bound to [`Connected`] below).
///   Returns an empty `Vec` rather than panicking per the
///   `unknown_id_safe` convention.
///
/// Output is `Vec<String>` (spec IDs) — the GraphQL projection wraps each
/// in `SpecIdGql`. Per the Task 2D execution note, returning IDs is the
/// simpler path: callers re-query via `Query.spec(args:)` for the full
/// `Spec` object.
#[derive(SchemaField)]
pub struct Traverse;

impl CatalogEntry for Traverse {
    type Parent = SpecId;
    type Args = TraversalArgs;
    type Output = Vec<String>;
    type GqlOutput = Vec<String>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecId, args: &TraversalArgs) -> Vec<String> {
        let seed = parent.as_str();
        let depth = args.depth.map(|d| d as i32);
        match (args.edge, args.direction) {
            (TraversalEdge::DependsOn, TraversalDirection::Out) => match depth {
                Some(d) => corpus.importees_within(seed, d),
                None => corpus.importees(seed),
            },
            (TraversalEdge::DependsOn, TraversalDirection::In) => match depth {
                Some(d) => corpus.importers_within(seed, d),
                None => corpus.importers(seed),
            },
            (TraversalEdge::Extends, TraversalDirection::Out) => match depth {
                Some(d) => corpus.descendants_within(seed, d),
                None => corpus.descendants(seed),
            },
            (TraversalEdge::Extends, TraversalDirection::In) => match depth {
                Some(d) => corpus.ancestors_within(seed, d),
                None => corpus.ancestors(seed),
            },
            (TraversalEdge::Cites, TraversalDirection::Out) => {
                corpus.cites_outbound(seed, depth.unwrap_or(0))
            }
            (TraversalEdge::Cites, TraversalDirection::In) => {
                corpus.cites_inbound(seed, depth.unwrap_or(0))
            }
            // L6 connection/composition walks are bound to [`Connected`]; the
            // root entry's spec-keyed seed has no Connects/Composes semantics.
            (TraversalEdge::Connects, _) | (TraversalEdge::Composes, _) => Vec::new(),
        }
    }
}

/// Catalog entry for `Component.connected(args: TraversalArgs!)` per
/// `projection-schema` v4 R9 `field_shape` and R13 `traverse_entry`. The
/// `Parent` is `ComponentData` and `args.edge` MUST be
/// [`TraversalEdge::Connects`] — any other value returns an empty `Vec`
/// per the `unknown_id_safe` convention.
///
/// Walks [`Corpus::connected_components`] in the requested direction and
/// projects each returned `NodeId` to its `"domain/name"` string form so
/// the schema layer can wrap each in a `ComponentId` scalar. Mirrors the
/// existing [`ComponentOutboundConnections`] / [`ComponentInboundConnections`]
/// entries but exposes the depth and direction knobs through
/// [`TraversalArgs`].
#[derive(SchemaField)]
pub struct Connected;

impl CatalogEntry for Connected {
    type Parent = ComponentData;
    type Args = TraversalArgs;
    type Output = Vec<String>;
    type GqlOutput = Vec<String>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &ComponentData, args: &TraversalArgs) -> Vec<String> {
        let direction = match args.direction {
            TraversalDirection::Out => Direction::Outbound,
            TraversalDirection::In => Direction::Inbound,
        };
        let depth = args.depth.map(|d| d as usize);
        // `Connects` and `Composes` are the two L6 component-walk edge kinds
        // bound to this entry; any other edge (the L7 root-bound kinds) returns
        // empty per the `unknown_id_safe` convention.
        let ids = match args.edge {
            TraversalEdge::Connects => {
                corpus.connected_components(&parent.domain_id, &parent.name, direction, depth)
            }
            TraversalEdge::Composes => {
                corpus.composes_components(&parent.domain_id, &parent.name, direction, depth)
            }
            _ => return Vec::new(),
        };
        ids.into_iter()
            .filter_map(|n| match n {
                NodeId::Child(ChildNodeId::Component(d, name)) => {
                    Some(format!("{}/{}", d.as_str(), name))
                }
                _ => None,
            })
            .collect()
    }
}

// ─── XrayEdges — aggregated spec→spec and spec↔component edge list ────────────

/// One edge in the aggregated X-Ray edge list. `from` and `to` are node IDs
/// (spec IDs for L7 nodes, `"<domain>/<component>"` for L6 component nodes).
/// `kind` is the canonical edge-kind string used by the web frontend's
/// `EdgeKind` type union.
#[derive(Clone, Debug)]
pub struct XrayEdgeItem {
    pub from: String,
    pub to: String,
    pub kind: &'static str,
}

/// Catalog entry for `Query.xrayEdges` — the aggregated list of all
/// spec→spec, spec→component, and component→component edges across the
/// full corpus. Aggregates five L7 edge kinds (DependsOn, Extends, Cites,
/// References, Targets) plus two L6 edge kinds (attaches, Connects) into a
/// single flat list so the X-Ray frontend can collapse them in one pass.
///
/// References are included spec→spec when a ref's `file_path` is targeted
/// by another spec (target-coincidence semantics). Targets are included
/// spec→spec the same way. Cites are deduped to one edge per
/// (citing_spec, target_spec) pair — rule-level precision is elided here.
#[derive(SchemaField)]
pub struct XrayEdges;

impl CatalogEntry for XrayEdges {
    type Parent = ();
    type Args = ();
    type Output = Vec<XrayEdgeItem>;
    type GqlOutput = Vec<XrayEdgeItem>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<XrayEdgeItem> {
        // TODO: a dedicated `xray_edges()` facet on Corpus would eliminate the
        // intermediate Vec allocations from `all_deps()`, `all_extends()`,
        // `all_cites()`, `all_refs()`, `all_targets()`, `cross_layer_links()`,
        // and `connections()`. The join logic itself is inherent to the X-ray
        // view; what's avoidable is the 7 full-corpus clones.
        let mut out: Vec<XrayEdgeItem> = Vec::new();

        // DependsOn — spec → spec
        for d in corpus.all_deps() {
            if d.importer_spec_id == d.imported_spec_id {
                continue;
            }
            out.push(XrayEdgeItem {
                from: d.importer_spec_id.as_str().to_string(),
                to: d.imported_spec_id.as_str().to_string(),
                kind: "DependsOn",
            });
        }

        // Extends — spec → spec (child extends parent)
        for e in corpus.all_extends() {
            if e.child_spec_id == e.parent_spec_id {
                continue;
            }
            out.push(XrayEdgeItem {
                from: e.child_spec_id.as_str().to_string(),
                to: e.parent_spec_id.as_str().to_string(),
                kind: "Extends",
            });
        }

        // Cites — spec → spec, deduped to one edge per ordered (citing, target) pair
        let mut cites_seen = std::collections::HashSet::<(String, String)>::new();
        for c in corpus.all_cites() {
            if c.citing_spec_id == c.target_spec_id {
                continue;
            }
            let key = (
                c.citing_spec_id.as_str().to_string(),
                c.target_spec_id.as_str().to_string(),
            );
            if cites_seen.insert(key) {
                out.push(XrayEdgeItem {
                    from: c.citing_spec_id.as_str().to_string(),
                    to: c.target_spec_id.as_str().to_string(),
                    kind: "Cites",
                });
            }
        }

        // References — spec → spec when the ref's file_path is targeted by another spec.
        // Deduped to one edge per ordered (from, to) pair; many specs may emit refs at
        // the same shared file, which would otherwise inflate the edge list quadratically.
        let mut refs_seen = std::collections::HashSet::<(String, String)>::new();
        for r in corpus.all_refs() {
            for target_spec in corpus.specs_targeting_file(&r.file_path) {
                if target_spec == r.spec_id.as_str() {
                    continue;
                }
                let key = (r.spec_id.as_str().to_string(), target_spec.clone());
                if refs_seen.insert(key) {
                    out.push(XrayEdgeItem {
                        from: r.spec_id.as_str().to_string(),
                        to: target_spec,
                        kind: "References",
                    });
                }
            }
        }

        // Targets — spec → spec when two specs target the same file (target-coincidence).
        // Deduped to one edge per ordered (from, to) pair; common in shared-target clusters.
        let mut targets_seen = std::collections::HashSet::<(String, String)>::new();
        for t in corpus.all_targets() {
            for other_spec in corpus.specs_targeting_file(&t.file_path) {
                if other_spec == t.spec_id.as_str() {
                    continue;
                }
                let key = (t.spec_id.as_str().to_string(), other_spec.clone());
                if targets_seen.insert(key) {
                    out.push(XrayEdgeItem {
                        from: t.spec_id.as_str().to_string(),
                        to: other_spec,
                        kind: "Targets",
                    });
                }
            }
        }

        // attaches — spec → component, via cross-layer links
        for link in corpus.cross_layer_links() {
            if let NodeId::Child(ChildNodeId::Component(domain_id, comp_name)) =
                &link.resolved_node_id
            {
                let comp_id = format!("{}/{}", domain_id.as_str(), comp_name);
                out.push(XrayEdgeItem {
                    from: link.importing_spec_id.as_str().to_string(),
                    to: comp_id,
                    kind: "attaches",
                });
            }
        }

        // Connects — component → component (directed per Connection declaration)
        for conn in corpus.connections() {
            let from_id = format!("{}/{}", conn.domain_id.as_str(), conn.from);
            let to_id = format!("{}/{}", conn.domain_id.as_str(), conn.to);
            if from_id == to_id {
                continue;
            }
            out.push(XrayEdgeItem {
                from: from_id,
                to: to_id,
                kind: "Connects",
            });
        }

        out
    }
}
