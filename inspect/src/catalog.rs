//! Typed catalog entries surfacing `mast-inspect` projections to both the
//! in-process CLI dispatcher and the GraphQL schema, per `data-plane` v3 R22
//! `canonical_lives_in_inspect`.
//!
//! Each `pub struct` in this module implements
//! [`mast_internal_catalog_core::CatalogEntry`] whose `read` body delegates to
//! a projection function in the parent `mast_inspect` module — never to a
//! `mast_store::Corpus` facet directly. The Pending entry's `read` body
//! walks every spec via [`Corpus::all_specs`] and accumulates the per-spec
//! [`crate::pending`] projection (which filters `rule_id == 0` and sorts
//! by `rule_id` ascending within each spec). The walking order matches
//! [`Corpus::all_specs`]'s lex-sorted spec iteration, giving a deterministic
//! `(spec_id, rule_id)` total ordering per `data-plane` v3 R22
//! `no_caller_visible_break`.
//!
//! Per `data-plane` v3 R22 `store_helper_private`, the legacy
//! `Corpus::pending_rules` helper is now `pub(crate)` inside `mast-store`;
//! this catalog entry is the sole public Pending surface and is the only
//! consumer of the cross-crate `mast_inspect::pending` projection that
//! routes traffic into the store via that demoted facet.
//!
//! Per `projection-schema` v4 `parity_compile_enforced`, every `pub struct`
//! here carries `#[derive(SchemaField)]` from
//! `mast-internal-catalog-macros`; the trait bound enforces a matching
//! `CatalogEntry` impl at compile time.

use mast_internal_catalog_core::CatalogEntry;
use mast_internal_catalog_macros::SchemaField;
// `SpecRecord` is the `mast-store` public alias for `SpecData` per the
// `data-plane` v3 R10 `type_aliases_not_wrappers` carve-out — the underlying
// type lives in `mast-internal-graph-core`, which `mast-inspect` is forbidden
// to import directly, so the alias re-exported through `mast-store` is the
// sanctioned reach. `RuleRecord` is the analogous alias for the `RuleData`
// graph-core record consumed by `PendingHydrated::Output`.
use mast_store::{Corpus, RuleRecord, SpecRecord};

use crate::{InboundData, ScopeEntry};

// The lightweight `Pending` catalog entry (`Vec<PendingRule>`) was retired
// under `cli-schema-client` R1 `schema_is_read_api`: the CLI's
// `mast list pending` and the schema's `Query.pendingRules` field both
// route through [`PendingHydrated`] (below) because the hydrated `Rule`
// projection carries every field the consumers need plus the same
// `(spec_id, rule_id)` identity. Re-adding a lightweight entry is
// permitted once a consumer needs only the ID pairs without the heavier
// per-rule payload — at that point this entry should land alongside its
// matching `Query.*` schema field per the spec's
// `invariant.catalog_registry_totality`.

/// Catalog entry for `Spec.inbound` — the five-field inbound-relationship
/// projection (depended-on-by, extended-by, shares-targets, referenced-by,
/// cited-by) per `projection-schema` v4 R13 `inbound_entry`.
///
/// Parent-bound (`Parent = SpecData`); no arguments. Delegates to the
/// pure-function [`crate::inbound`] projection over the `Corpus`, which
/// composes `direct_importers`, `descendants_within(_, 1)`,
/// `targets_by_spec`, `specs_targeting_file`, `specs_by_file`, and
/// `cites_to_spec` into a single aggregate.
///
/// Per `data-plane` v3 R22 `canonical_lives_in_inspect`, this catalog
/// entry is the canonical Inbound surface. The CLI's
/// `cli/src/spec.rs::build_inbound_data` parallel implementation is
/// scheduled for deletion under Wave 2 task 2G; until then both paths
/// produce structurally identical output because they delegate to the
/// same [`crate::inbound`] helper here, share the same `InboundData`
/// public type re-exported from `mast-inspect`, and walk the corpus
/// through the same facet methods.
#[derive(SchemaField)]
pub struct Inbound;

impl CatalogEntry for Inbound {
    type Parent = SpecRecord;
    type Args = ();
    type Output = InboundData;
    type GqlOutput = InboundData;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, parent: &SpecRecord, _args: &()) -> InboundData {
        crate::inbound(parent.spec_id.as_str(), corpus)
    }
}

/// Catalog entry for `Query.pendingRules` re-hydrated as full `RuleRecord`
/// values — the corpus-aware projection that backs the GraphQL `Rule`
/// wrapper surface per `data-plane` v3 R22 `graphql_consumes_catalog_entry`.
///
/// Root-level (`Parent = ()`) and no arguments (`Args = ()`). The body
/// invokes the raw [`Pending`] catalog entry to enumerate every pending
/// `(spec_id, rule_id)` pair (lex-sorted by `(spec_id, rule_id)`) and
/// re-hydrates each pair into a full [`RuleRecord`] via
/// [`Corpus::rules_by_spec`], preserving the same total ordering.
///
/// Why a hydrated variant exists alongside [`Pending`]: the CLI's
/// `mast list pending` subcommand consumes the raw `PendingRule`
/// projection (only `spec_id` and `rule_id` are rendered in the text
/// surface), but the GraphQL `pendingRules` field projects every
/// `Rule.{status,cites,citedBy,...}` resolver — those resolvers require a
/// full `RuleRecord` as the wrapped parent value. Routing the schema
/// resolver through this hydrated entry collapses the hand-written
/// re-hydration logic in `schema/src/query.rs` per
/// `projection-schema` v4 `invariant.schema_is_derived_shell`.
///
/// The two-entry split (raw vs. hydrated) is deliberate per
/// `data-plane` v3 R22 `canonical_lives_in_inspect`: a single Pending
/// projection at the inspect layer that returns `Vec<PendingRule>` keeps
/// the CLI byte-shape unchanged; the hydrated variant is purely a wider
/// projection that re-uses the raw entry as its prefix walk. Wave 3 may
/// retire [`Pending`] in favor of `PendingHydrated.into_iter().map(|r|
/// PendingRule { spec_id, rule_id }).collect()` once both consumers are
/// verified to produce equivalent output.
#[derive(SchemaField)]
pub struct PendingHydrated;

impl CatalogEntry for PendingHydrated {
    type Parent = ();
    type Args = ();
    type Output = Vec<RuleRecord>;
    type GqlOutput = Vec<RuleRecord>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), _args: &()) -> Vec<RuleRecord> {
        // Inlined the former `<Pending as CatalogEntry>::read` body — the
        // lightweight `Pending` entry was retired with `cli-schema-client`
        // R1; this hydrated entry now walks `Corpus::all_specs` directly.
        let mut out: Vec<RuleRecord> = Vec::new();
        for sr in corpus.all_specs() {
            for p in crate::pending(sr.spec_id.as_str(), corpus) {
                if let Some(r) = corpus
                    .rules_by_spec(p.spec_id.as_str())
                    .into_iter()
                    .find(|r| r.rule_id == p.rule_id)
                {
                    out.push(r);
                }
            }
        }
        out
    }
}

/// Seed arguments for the [`Scope`] catalog entry (ADR-009 Lane U / US-scope).
///
/// `root` is the project root path and `files` are the changed file paths
/// (from `git diff` / stdin / `--file`). These are NOT typed identifiers — they
/// are the same seed-shaped argument class as `Query.traverse(spec:)` and
/// `Query.governanceFor(path:)`, so the schema field carrying them is admitted
/// under the `no_generic_args` seed-arg carve-out (the arg names `root`/`files`
/// and their `String` types are on the allowlist). The CLI builds an instance
/// from `--file` flags and stdin; the GraphQL layer builds one from the
/// `scope(root:, files:)` field arguments.
pub struct ScopeArgs {
    pub root: String,
    pub files: Vec<String>,
}

/// Catalog entry for `Query.scope` — the deterministic inspector-scope
/// projection per ADR-009 Lane U / US-scope, backing `mast list scope`.
///
/// Root-level (`Parent = ()`); the seed `(root, files)` ride in
/// [`ScopeArgs`]. The `read` body delegates to the pure
/// [`crate::scope`] projection over the `Corpus`, which matches each changed
/// file to spec-touched (`Corpus::all_specs`) and target-touched
/// (`Corpus::specs_targeting_file`) specs and returns a `SpecId`-sorted,
/// deduplicated `Vec<ScopeEntry>`. Empty `files` yields an empty `Vec`.
///
/// Per `data-plane` v3 R22 `canonical_lives_in_inspect`, this catalog entry is
/// the canonical Scope surface; the CLI and the GraphQL `scope` resolver both
/// route through it so the two transports project byte-identical results.
#[derive(SchemaField)]
pub struct Scope;

impl CatalogEntry for Scope {
    type Parent = ();
    type Args = ScopeArgs;
    type Output = Vec<ScopeEntry>;
    type GqlOutput = Vec<ScopeEntry>;
    type Corpus = Corpus;

    fn read(corpus: &Corpus, _parent: &(), args: &ScopeArgs) -> Vec<ScopeEntry> {
        let files: Vec<&str> = args.files.iter().map(|s| s.as_str()).collect();
        crate::scope(corpus, &args.root, &files)
    }
}
