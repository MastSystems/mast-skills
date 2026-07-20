#![forbid(unsafe_code)]

//! Read-only data plane over the mast spec corpus.
//!
//! The data plane contract is defined in `specs/data-plane.mspec`.
//!
//! Pre-`corpus-graph-unification`, `Corpus` held seven per-record `Vec`
//! slices and a wide spread of per-spec and per-kind `HashMap` indices.
//! Under `specs/corpus-graph-unification.mspec` R8-R11 the storage layout
//! pivots onto a single typed-graph: a `Vec<Node>` plus a `Vec<Edge>` from
//! `mast-internal-graph-core` together with `by_kind` / `edge_by_kind`
//! `HashMap<…, Vec<usize>>` indices, `out_adj` / `in_adj` adjacency maps,
//! and a `node_by_id` lookup. The previous per-record fields and per-spec
//! maps become projections over those indices computed at query time.
//!
//! The public surface is unchanged. Every existing typed wrapper method
//! (`all_specs`, `rules_by_spec`, `ancestors`, …) keeps its name and
//! return shape. Source-compat is preserved by `type SpecRecord = SpecData`
//! aliases per the `record_type_aliases` clause; the JSON wire shape is
//! byte-identical because the payload data structs are field-for-field
//! copies of yesterday's record types (`invariant.serde_byte_parity`).
//!
//! All graph traversal flows through a single private `walk` engine
//! (`invariant.one_walk_engine`) declared `pub(crate)`. Public traversal
//! wrappers (`ancestors`, `descendants`, `importers`, …) are thin
//! delegations into `walk` per R9's wrapper_size constraint.

pub use mast_store_export::*;

use mast_internal_graph_core as graph;
use mast_lang_ast::{
    file_ref_path, is_core_header_key, CiteTarget, ComplianceAttr, ComplianceBlock, MspecCert,
    RuleId, RuleIdSet, RuleSegment, SpecFile, SpecKind, TierValue, NORMATIVE_PREFIXES,
};
use mast_lang_format::render_segments;
use mast_lint_export as lint_types;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;

use graph::{
    CiteData, DefineData, DepData, Edge, EdgeKind, EdgePayload, ExposeData, ExtData, FileRefData,
    InvariantData, L6EdgeKind, L6EdgePayload, L6NodePayload, L7EdgeKind, L7EdgePayload,
    L7NodePayload, Layer, MspecComplianceState, Node, NodeKind, NodePayload, Pos, RefData,
    RuleData, SpecData, TargetData,
};
// `CiteTargetKind` is re-exported via `pub use mast_store_export::*`; using the
// re-exported name avoids a hidden_glob_reexports shadow.

pub mod catalog;

pub mod aggregate;

// ─── Governance enums ─────────────────────────────────────────────────────────

/// Compliance status for a specific rule of a spec against a constitution.
///
/// Returned by [`Corpus::compliance_state`]. This is an alias to the shared
/// [`mast_lang_ast::ComplianceState`] ADT so the data plane, the lint linker
/// verify phase, and the schema resolvers all classify per-rule compliance
/// against ONE total enum + ONE priority ladder
/// (`waived > certified > pending > unclaimed`). The path `store::ComplianceKind`
/// is retained to avoid churn at the many existing call sites.
pub type ComplianceKind = mast_lang_ast::ComplianceState;

/// Per-constitution compliance rollup returned by
/// [`Corpus::constitution_compliance`].
///
/// Carries both the per-SPEC bucket counts (`certified` / `certifying` /
/// `unclaimed`, summing to `governed`) and the per-RULE-INSTANCE tallies
/// (`certified_rules` / `pending_rules` / `waived_rules`). The spec buckets back
/// the `mast list constitutions` columns and the GraphQL `constitutions` /
/// `constitutionCompliance` resolvers; the rule-instance tallies back the
/// `mast describe stats` / GraphQL `governanceStats` summary. See
/// [`Corpus::constitution_compliance`] for the classification ladder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ComplianceRollup {
    /// Total governed specs (specs certifying this constitution).
    pub governed: usize,
    /// Specs with full certification (every tier rule certified or waived).
    pub certified: usize,
    /// Specs partially certified (some rules certified, some not).
    pub certifying: usize,
    /// Specs with no rule certified (or the constitution declares no tier rules).
    pub unclaimed: usize,
    /// Certified (governed-spec × distinct-tier-rule) instances.
    pub certified_rules: usize,
    /// Pending (explicitly declared) rule instances. Unclaimed rules are NOT
    /// counted here, matching the pre-unification stats summary.
    pub pending_rules: usize,
    /// Waived rule instances.
    pub waived_rules: usize,
}

/// Corpus-wide governance aggregate returned by [`Corpus::governance_stats`].
///
/// Sums the per-constitution [`ComplianceRollup`] rule-instance tallies across
/// EVERY constitution in the corpus, plus a deduplicated count of distinct
/// governed specs (a spec governed by multiple constitutions counts once in
/// `governed_specs` but once-per-constitution in `governed_specs_raw`). This is
/// the single computation site for the `mast describe stats` governance summary
/// and the GraphQL `governanceStats` resolver (`data-plane` single-home rule).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GovernanceStats {
    /// Number of `kind: constitution` specs in the corpus.
    pub constitutions: usize,
    /// Distinct governed specs across all constitutions (deduplicated).
    pub governed_specs: usize,
    /// Sum of each constitution's `governed` count (a spec under N
    /// constitutions contributes N).
    pub governed_specs_raw: usize,
    /// Sum of `certified_rules` across all constitutions.
    pub certified: usize,
    /// Sum of `pending_rules` across all constitutions.
    pub pending: usize,
    /// Sum of `waived_rules` across all constitutions.
    pub waived: usize,
}

/// Per-constitution compliance record for a domain (`.march` file).
///
/// Built from the domain's `enforces:` and `certify-*`/`pending-*`/`waive-*`
/// compliance-block entries at ingest time. The three [`RuleIdSet`] fields
/// carry sorted, deduped rule IDs — one representation for the cross-layer
/// "set of rule ids" concept (shared with `lang_ast::RuleIdSets` and the
/// lint-layer governance index). `RuleIdSet::Serialize` emits the same sorted
/// JSON array of numbers the prior `Vec<u32>` did.
#[derive(Debug, Clone, Serialize)]
pub struct DomainEnforcementRecord {
    pub constitution_id: String,
    pub tier_name: String,
    /// Rule IDs with a `certify-` declaration.
    pub certified: RuleIdSet,
    /// Rule IDs without certify/waive (computed as tier_rules - certified - waived).
    pub pending: RuleIdSet,
    /// Rule IDs with a `waive-` declaration.
    pub waived: RuleIdSet,
}

// ─── Corpus ───────────────────────────────────────────────────────────────────

/// Central read-only handle over the spec corpus.
///
/// **Typestate:** the phase parameter `S` defaults to [`Indexed`].
///
/// **R8 storage layout (corpus-graph-unification):** the primary storage is
/// a `Vec<Node>` plus a `Vec<Edge>` from `mast-internal-graph-core`. Per-kind
/// browse, per-spec, and adjacency queries are projections over the
/// `by_kind` / `edge_by_kind` HashMap-of-index-Vecs and the `out_adj` /
/// `in_adj` adjacency maps. The Vec values of every index are sorted at
/// construction time per `{deterministic_iteration}` so walk-engine output
/// is reproducible across processes.
#[derive(Debug)]
pub struct Corpus<S = Indexed> {
    root: String,
    specs_dir: String,

    // Primary typed-graph storage (R8).
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    cross_layer_links: Vec<CrossLayerLink>,

    // Count of `Severity::Error` linker findings carried by the source
    // `SpecGraph` at construction time. Read projections consult this via
    // `link_error_count()` to warn (on stderr, exit still 0) that the corpus
    // is link-broken and their output may materialize unresolved endpoints.
    // Populated in `from_specs`; `from_aggregates` leaves it 0 (persisted rows
    // come from an already-validated corpus).
    link_error_count: usize,

    // Per-kind indices into `nodes` / `edges`. Values are sorted by index at
    // construction time per {deterministic_iteration}.
    by_kind: HashMap<NodeKind, Vec<usize>>,
    edge_by_kind: HashMap<EdgeKind, Vec<usize>>,

    // Adjacency maps: NodeId -> indices into `edges`. Values are sorted by
    // edge index at construction time per {deterministic_iteration}.
    out_adj: HashMap<NodeId, Vec<usize>>,
    in_adj: HashMap<NodeId, Vec<usize>>,

    // Single-node lookup: NodeId -> index into `nodes`.
    node_by_id: HashMap<NodeId, usize>,

    // File indices (values are spec IDs). Retained from pre-refactor shape
    // per {retained_indices}.
    file_index: HashMap<String, Vec<SpecId>>,
    target_file_index: HashMap<String, Vec<SpecId>>,
    sorted_file_paths: Vec<String>,

    // Symbol indices (values are spec IDs). Retained per {retained_indices}.
    symbol_index: HashMap<String, Vec<SpecId>>,
    sorted_symbols: Vec<String>,

    // Citation index: placeholder name → "specID:R<n>" rule identifiers.
    citation_index: HashMap<String, Vec<String>>,

    // Cites clause indices (R11 of cites spec): citing/cited rule keyed maps.
    cites_by_rule_idx: HashMap<String, Vec<CiteRecord>>,
    rule_cited_by_idx: HashMap<String, Vec<CiteRecord>>,

    // Corpus-wide sorted cite list (cites R19/R20).
    all_cites_sorted: Vec<CiteRecord>,

    // Per-spec child node index: (SpecId, NodeKind) -> Vec<usize> into `nodes`.
    // Enables O(1) per-spec lookups for rules, defines, invariants, etc.
    spec_children: HashMap<(SpecId, NodeKind), Vec<usize>>,

    // Components grouped by domain: domain SpecId -> Vec<usize> into `nodes`.
    // Enables O(1) per-domain component lookups.
    components_by_domain_idx: HashMap<SpecId, Vec<usize>>,

    // Cites grouped by citing spec: SpecId -> Vec<CiteRecord>.
    cites_from_spec_idx: HashMap<SpecId, Vec<CiteRecord>>,
    // Cites grouped by target spec: SpecId -> Vec<CiteRecord>.
    cites_to_spec_idx: HashMap<SpecId, Vec<CiteRecord>>,

    // Connections by component: (domain SpecId, component name) -> Vec<usize>
    // into `edges` (Connects edge indices). Enables O(1) connection lookups per
    // component via the ConnectionData's `from` and `to` fields.
    connections_by_component: HashMap<(SpecId, String), Vec<usize>>,

    // Constitution tier index: constitution SpecId -> tier name -> resolved rule IDs.
    // Populated at ingest time for specs with `kind: constitution` that have a
    // Tiers block. Enables O(1) `tier_rule_set` queries without re-parsing the
    // source file per the data-layer invariant from `cli-schema-client` R1.
    constitution_tiers: HashMap<SpecId, HashMap<String, HashSet<u32>>>,

    // Constitution tier raw values: constitution SpecId -> document-order Vec of
    // (tier_name, raw_value). Preserved for the aggregate round-trip path
    // (`to_aggregates` / `from_aggregates`) so `ingest_from_spec_agg` can
    // re-compute resolved rule sets without re-parsing the formatted text.
    constitution_tiers_raw: HashMap<SpecId, Vec<(String, String)>>,

    // Precomputed stats.
    corpus_stats: CorpusStats,

    // Domain roots index: domain SpecId -> sorted Vec of `roots:` prefix values
    // declared in that domain's `.march` file. Populated at ingest time in
    // `ingest_arch` / `ingest_from_domain_agg`. Enables O(domains * roots)
    // `governance_for` queries via longest-prefix match without re-reading files.
    domain_roots: HashMap<SpecId, Vec<String>>,

    // Domain `uses` index: importing domain SpecId -> sorted, deduplicated Vec
    // of the `uses { component:X } from <domain>` imports it declares. Populated
    // at ingest time in `ingest_arch` (from `mf.uses`) and `ingest_from_domain_agg`
    // (from imported components carrying `source_domain`). Backs `domain_imports`
    // / `domain_importers` so every projection reads the *declared* cross-domain
    // relationship directly instead of reconstructing it from Exposes edges.
    domain_uses: HashMap<SpecId, Vec<DomainImport>>,

    // Domain enforcement index: domain SpecId -> Vec of per-constitution
    // enforcement records. Populated at ingest time from `enforces:` and
    // `certify-*`/`pending-*`/`waive-*` headers in `.march` files. Enables
    // the CLI `describe governance` family to read compliance data from the
    // data plane instead of building a `GovernanceIndex` from the lint layer.
    domain_enforcements: HashMap<SpecId, Vec<DomainEnforcementRecord>>,

    // Vocab file index: vocab SpecId -> (file_path, formatted_text).
    // Populated at ingest time in `ingest_vocab`. Enables `vocab_file_by_id`
    // so `persist_mtypes` in both backends can resolve a `.mtypes` file by its
    // `spec:` id without falling through `spec_by_id` (which indexes only
    // `.mspec` NodeId::spec nodes — BUGFIX-1).
    vocab_file_index: HashMap<SpecId, (String, String)>,

    /// Phase marker — zero-sized at runtime.
    _phase: PhantomData<S>,
}

impl Default for Corpus<Empty> {
    fn default() -> Self {
        Corpus {
            root: String::new(),
            specs_dir: String::new(),
            nodes: Vec::new(),
            edges: Vec::new(),
            cross_layer_links: Vec::new(),
            link_error_count: 0,
            by_kind: HashMap::new(),
            edge_by_kind: HashMap::new(),
            out_adj: HashMap::new(),
            in_adj: HashMap::new(),
            node_by_id: HashMap::new(),
            file_index: HashMap::new(),
            target_file_index: HashMap::new(),
            sorted_file_paths: Vec::new(),
            symbol_index: HashMap::new(),
            sorted_symbols: Vec::new(),
            citation_index: HashMap::new(),
            cites_by_rule_idx: HashMap::new(),
            rule_cited_by_idx: HashMap::new(),
            all_cites_sorted: Vec::new(),
            spec_children: HashMap::new(),
            components_by_domain_idx: HashMap::new(),
            cites_from_spec_idx: HashMap::new(),
            cites_to_spec_idx: HashMap::new(),
            connections_by_component: HashMap::new(),
            constitution_tiers: HashMap::new(),
            constitution_tiers_raw: HashMap::new(),
            corpus_stats: CorpusStats::default(),
            domain_roots: HashMap::new(),
            domain_uses: HashMap::new(),
            domain_enforcements: HashMap::new(),
            vocab_file_index: HashMap::new(),
            _phase: PhantomData,
        }
    }
}

/// An L6 `Connects` edge with both endpoints resolved to their home domain.
///
/// [`ConnectionData`] (surfaced by [`Corpus::connections`]) carries the raw
/// `from`/`to` component names exactly as written in one `.march` file, scoped
/// to that file's `domain_id`. When an endpoint is imported via
/// `uses { component:X } from <domain>`, the raw name does not say which domain
/// owns it, and a name that no declaration resolves (a dangling edge) reads as
/// if it were a local component of the declaring domain.
///
/// `ResolvedConnection` closes that gap: it reads the resolved endpoint
/// `NodeId`s off the typed-graph `Connects` edge — the *same* edge
/// `mast graph … --edge connects` walks — so `from_domain`/`to_domain` name the
/// declaring home of each endpoint, and `from_resolved`/`to_resolved` report
/// whether a `Component` node actually exists there. An unresolved endpoint
/// (`*_resolved == false`) is a phantom: analytics must not count it as a real
/// component. This keeps cross-spec analytics consistent with graph traversal
/// per the data-plane invariant that all cross-spec queries read through
/// `Corpus`.
#[derive(Clone, Debug)]
pub struct ResolvedConnection {
    /// The domain whose `.march` file declared this edge.
    pub declaring_domain: SpecId,
    /// The edge id (e.g. `e1`).
    pub id: String,
    /// Home domain of the `from` endpoint (its declaring domain, after
    /// resolving `uses` imports).
    pub from_domain: SpecId,
    /// Component name of the `from` endpoint.
    pub from_component: String,
    /// Whether a `Component` node exists at `(from_domain, from_component)`.
    pub from_resolved: bool,
    /// Home domain of the `to` endpoint.
    pub to_domain: SpecId,
    /// Component name of the `to` endpoint.
    pub to_component: String,
    /// Whether a `Component` node exists at `(to_domain, to_component)`.
    pub to_resolved: bool,
    /// The declared edge type, if any.
    pub edge_type: Option<String>,
}

// ─── Phase-agnostic accessors ────────────────────────────────────────────────

impl<S> Corpus<S> {
    pub fn root(&self) -> &str {
        &self.root
    }

    pub fn specs_dir(&self) -> &str {
        &self.specs_dir
    }

    /// Number of `Severity::Error` linker findings carried by the `SpecGraph`
    /// this corpus was built from. `0` means the corpus linked cleanly.
    ///
    /// Read projections (`mast graph`, `mast list components|connections|
    /// patterns`) consult this to emit a stderr warning that their output may
    /// materialize unresolved endpoints — an edge can name a component that no
    /// declaration resolves, and the walk/pattern layer will surface it. The
    /// count is a cheap by-product of construction, not a re-link.
    pub fn link_error_count(&self) -> usize {
        self.link_error_count
    }

    fn cast_phase<T>(self) -> Corpus<T> {
        Corpus {
            root: self.root,
            specs_dir: self.specs_dir,
            nodes: self.nodes,
            edges: self.edges,
            cross_layer_links: self.cross_layer_links,
            link_error_count: self.link_error_count,
            by_kind: self.by_kind,
            edge_by_kind: self.edge_by_kind,
            out_adj: self.out_adj,
            in_adj: self.in_adj,
            node_by_id: self.node_by_id,
            file_index: self.file_index,
            target_file_index: self.target_file_index,
            sorted_file_paths: self.sorted_file_paths,
            symbol_index: self.symbol_index,
            sorted_symbols: self.sorted_symbols,
            citation_index: self.citation_index,
            cites_by_rule_idx: self.cites_by_rule_idx,
            rule_cited_by_idx: self.rule_cited_by_idx,
            all_cites_sorted: self.all_cites_sorted,
            spec_children: self.spec_children,
            components_by_domain_idx: self.components_by_domain_idx,
            cites_from_spec_idx: self.cites_from_spec_idx,
            cites_to_spec_idx: self.cites_to_spec_idx,
            connections_by_component: self.connections_by_component,
            constitution_tiers: self.constitution_tiers,
            constitution_tiers_raw: self.constitution_tiers_raw,
            corpus_stats: self.corpus_stats,
            domain_roots: self.domain_roots,
            domain_uses: self.domain_uses,
            domain_enforcements: self.domain_enforcements,
            vocab_file_index: self.vocab_file_index,
            _phase: PhantomData,
        }
    }
}

impl Corpus<Empty> {
    /// Zero-state constructor.
    pub fn new() -> Corpus<Empty> {
        Corpus::<Empty>::default()
    }
}

impl Corpus<Indexed> {
    /// Pure constructor — builds a Corpus from a pre-resolved `SpecGraph`.
    /// No filesystem access; total over `(graph, root, specs_dir)`.
    pub fn from_specs(
        graph: &lint_types::SpecGraph,
        root: &str,
        specs_dir: &str,
    ) -> Corpus<Indexed> {
        let mut c: Corpus<Empty> = Corpus {
            root: root.to_string(),
            specs_dir: specs_dir.to_string(),
            ..Corpus::<Empty>::default()
        };

        // Process specs in sorted-by-ID order for deterministic index building.
        // Go's `store/load.go:60-65` lex-sorts (slices.Sort over keys(graph.Specs))
        // even though `lint.LinkPure` already exposes a topological `graph.Order`
        // — the Go comment "topological (then sorted by ID for determinism)" is
        // misleading. Substituting `graph.order` here would replace alphabetical
        // with topological iteration and BREAK byte parity on every index built
        // downstream. Documented inline so future audits don't re-flag this.
        let mut spec_ids: Vec<SpecId> = graph.specs.keys().cloned().collect();
        spec_ids.sort();

        for id in &spec_ids {
            let mspec = match graph.specs.get(id) {
                Some(ls) => ls,
                None => continue,
            };
            // Wave B1.6 (`corpus-graph-unification` R22): the linker graph
            // exposes per-kind registries; the `specs` map is L7-only by
            // typing. L6 archs and L5 vocabs are projected separately below
            // (`lang-march` R13 `l6_ingestion_source`).
            ingest_spec(&mut c, id, &mspec.sf, mspec.path.as_str());
        }

        // L6: project every Arch<Linked> into Domain/Component/Connection
        // nodes plus Connects/Exposes edges per lang-march R13. We collect
        // an alias→domain_id map per arch so the cross-domain `expose:`
        // resolution can name the correct Component NodeId.
        let mut arch_ids: Vec<SpecId> = graph.archs.keys().cloned().collect();
        arch_ids.sort();
        for id in &arch_ids {
            if let Some(arch) = graph.archs.get(id) {
                ingest_arch(&mut c, arch);
            }
        }

        // L5: project every Vocab<Linked>'s EdgeType declarations per
        // lang-march R13 `edge_type_emission`. EdgeType names are
        // project-global (no domain context) per R9 `one_per_project`.
        let mut vocab_ids: Vec<SpecId> = graph.vocabs.keys().cloned().collect();
        vocab_ids.sort();
        for id in &vocab_ids {
            if let Some(vocab) = graph.vocabs.get(id) {
                ingest_vocab(&mut c, vocab);
            }
        }

        // Cross-layer links: project resolved L7→L6 links from the linker
        // per lang-march R13 `cross_layer_link_projection`. Entries whose
        // `importing_spec_id` is a known Arch id are NOT projected here —
        // they're already covered by `ingest_arch`'s Exposes edges (intra-
        // layer per corpus-graph-unification `invariant.intra_layer_edges_only`).
        project_cross_layer_links(&mut c, graph);

        // Record how many error-severity linker findings the source graph
        // carried. Read projections use this to warn that unresolved endpoints
        // may leak into their output (e.g. an edge naming an undeclared
        // component). Only `Error` severity is counted — warnings do not imply
        // a phantom endpoint.
        c.link_error_count = graph
            .errors
            .iter()
            .filter(|e| e.severity == lint_types::Severity::Error)
            .count();

        // Phase transition Empty → Loaded → Indexed.
        let mut c: Corpus<Loaded> = c.cast_phase();

        sort_indices(&mut c);
        c.sorted_file_paths = sorted_map_keys(&c.file_index);
        c.sorted_symbols = sorted_map_keys(&c.symbol_index);
        c.corpus_stats = compute_stats(&c);

        c.cast_phase()
    }

    /// Pure constructor — builds a Corpus from pre-built aggregate records.
    ///
    /// Intended for the persistence layer: load `SpecAggregate`,
    /// `DomainAggregate`, and `EdgeTypeAggregate` rows from the database and
    /// reconstruct a fully-indexed `Corpus<Indexed>` without re-parsing any
    /// `.mspec` files.
    ///
    /// `cross_layer_links` carries pre-resolved L7→L6 cross-layer links (spec
    /// specs that `attached_to:` or reference L6 components). L6→L6 cross-
    /// domain Exposes edges are reconstructed from `DomainAggregate.components`
    /// using the same links (filtered by domain id).
    pub fn from_aggregates(
        specs: Vec<aggregate::SpecAggregate>,
        domains: Vec<aggregate::DomainAggregate>,
        edge_types: Vec<aggregate::EdgeTypeAggregate>,
        cross_layer_links: Vec<CrossLayerLink>,
        root: &str,
        specs_dir: &str,
    ) -> Corpus<Indexed> {
        let mut c: Corpus<Empty> = Corpus {
            root: root.to_string(),
            specs_dir: specs_dir.to_string(),
            ..Corpus::<Empty>::default()
        };

        // Build alias→(target_domain_id, target_component_name) map per
        // importing domain id. Two sources:
        //   1. cross_layer_links — cross-domain expose targets from the linker
        //   2. aggregate components with source_domain — imported components
        //      needed to reconstruct connects/composes targets
        let mut cross_domain_map: HashMap<SpecId, HashMap<String, (SpecId, String)>> =
            HashMap::new();
        for link in &cross_layer_links {
            if let NodeId::Child(ChildNodeId::Component(target_domain, target_name)) =
                &link.resolved_node_id
            {
                cross_domain_map
                    .entry(link.importing_spec_id.clone())
                    .or_default()
                    .insert(
                        link.alias.clone(),
                        (target_domain.clone(), target_name.clone()),
                    );
            }
        }
        for agg in &domains {
            for comp in &agg.components {
                if let Some(ref src) = comp.source_domain {
                    cross_domain_map
                        .entry(agg.spec_id.clone())
                        .or_default()
                        .insert(comp.name.clone(), (SpecId::new(src), comp.name.clone()));
                }
            }
        }

        // Collect domain ids so we can distinguish L7→L6 from L6→L6 links.
        let domain_ids: HashSet<SpecId> = domains.iter().map(|a| a.spec_id.clone()).collect();

        // Ingest in sorted order for deterministic index building (mirrors the
        // lex-sort in from_specs — see the comment there about byte parity).
        let mut specs_sorted = specs;
        specs_sorted.sort_by(|a, b| a.spec_id.cmp(&b.spec_id));
        for agg in &specs_sorted {
            ingest_from_spec_agg(&mut c, agg);
        }

        let mut domains_sorted = domains;
        domains_sorted.sort_by(|a, b| a.spec_id.cmp(&b.spec_id));
        for agg in &domains_sorted {
            let cross = cross_domain_map
                .get(&agg.spec_id)
                .cloned()
                .unwrap_or_default();
            ingest_from_domain_agg(&mut c, agg, &cross);
        }

        let mut edge_types_sorted = edge_types;
        edge_types_sorted.sort_by(|a, b| a.name.cmp(&b.name));
        for agg in &edge_types_sorted {
            ingest_from_edge_type_agg(&mut c, agg);
        }

        // Store L7→L6 cross-layer links (L6→L6 Exposes edges are already
        // emitted by ingest_from_domain_agg; skip those whose importing id
        // is a domain to avoid double-counting).
        for link in cross_layer_links {
            if !domain_ids.contains(&link.importing_spec_id) {
                c.cross_layer_links.push(link);
            }
        }

        // Phase transition Empty → Loaded → Indexed (same finalizer as from_specs).
        let mut c: Corpus<Loaded> = c.cast_phase();
        sort_indices(&mut c);
        c.sorted_file_paths = sorted_map_keys(&c.file_index);
        c.sorted_symbols = sorted_map_keys(&c.symbol_index);
        c.corpus_stats = compute_stats(&c);
        c.cast_phase()
    }

    // ─── Generic facet dispatchers (M18) ─────────────────────────────────────

    pub fn specs(&self, sel: &FacetSel) -> Vec<SpecRecord> {
        match sel {
            FacetSel::All => self.all_specs(),
            FacetSel::BySpec(id) => self.spec_by_id(id.as_str()).into_iter().collect(),
            FacetSel::ByStatus(s) => self.specs_by_status_typed(s),
            FacetSel::ByFile(p) => {
                let ids = self.specs_by_file(p);
                ids.iter().filter_map(|id| self.spec_by_id(id)).collect()
            }
            FacetSel::ByFilePrefix(p) => {
                let ids = self.specs_by_file_prefix(p);
                ids.iter().filter_map(|id| self.spec_by_id(id)).collect()
            }
            FacetSel::Search(q) => self.search_specs(q),
            FacetSel::ByName(_) => unreachable_or_empty("FacetSel::ByName for specs"),
        }
    }

    pub fn rules(&self, sel: &FacetSel) -> Vec<RuleRecord> {
        match sel {
            FacetSel::All => self.all_rules(),
            FacetSel::BySpec(id) => self.rules_by_spec(id.as_str()),
            FacetSel::ByStatus(s) => self.rules_by_status_typed(s),
            _ => unreachable_or_empty("unsupported FacetSel for rules"),
        }
    }

    pub fn refs(&self, sel: &FacetSel) -> Vec<RefRecord> {
        match sel {
            FacetSel::All => self.all_refs(),
            FacetSel::BySpec(id) => self.refs_by_spec(id.as_str()),
            FacetSel::Search(q) => self.search_refs(q),
            _ => unreachable_or_empty("unsupported FacetSel for refs"),
        }
    }

    pub fn targets(&self, sel: &FacetSel) -> Vec<TargetRecord> {
        match sel {
            FacetSel::All => self.all_targets(),
            FacetSel::BySpec(id) => self.targets_by_spec(id.as_str()),
            FacetSel::Search(q) => self.search_targets(q),
            _ => unreachable_or_empty("unsupported FacetSel for targets"),
        }
    }

    pub fn deps(&self, sel: &FacetSel) -> Vec<DepRecord> {
        match sel {
            FacetSel::All => self.all_deps(),
            FacetSel::BySpec(id) => self.deps_by_spec(id.as_str()),
            _ => unreachable_or_empty("unsupported FacetSel for deps"),
        }
    }

    pub fn defines(&self, sel: &FacetSel) -> Vec<DefRecord> {
        match sel {
            FacetSel::All => self.all_defs(),
            FacetSel::BySpec(id) => self.defs_by_spec(id.as_str()),
            FacetSel::ByName(n) => self.defs_by_name(n.as_str()),
            FacetSel::Search(q) => self.search_defs(q),
            _ => unreachable_or_empty("unsupported FacetSel for defines"),
        }
    }

    pub fn invariants(&self, sel: &FacetSel) -> Vec<InvRecord> {
        match sel {
            FacetSel::All => self.all_invs(),
            FacetSel::BySpec(id) => self.invs_by_spec(id.as_str()),
            _ => unreachable_or_empty("unsupported FacetSel for invariants"),
        }
    }

    pub fn extends(&self, sel: &FacetSel) -> Vec<ExtRecord> {
        match sel {
            FacetSel::All => self.all_extends(),
            FacetSel::BySpec(id) => self.extends_by_spec(id.as_str()),
            _ => unreachable_or_empty("unsupported FacetSel for extends"),
        }
    }

    // ─── Browse methods: list all records of a given entity kind ─────────────
    //
    // Each method projects from the `by_kind` index over the primary `nodes`
    // / `edges` Vec. SpecData counts are trusted from the payload populated
    // at ingestion (`ingest_spec`) per R11 spec_data_counts_derivation.

    pub fn all_specs(&self) -> Vec<SpecRecord> {
        self.by_kind
            .get(&NodeKind::Spec)
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.nodes.get(i))
                    .filter_map(|n| self.materialize_spec_data_from_node(n))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn all_rules(&self) -> Vec<RuleRecord> {
        collect_node_payloads(
            &self.nodes,
            self.by_kind.get(&NodeKind::Rule),
            |p| match p {
                NodePayload::L7(L7NodePayload::Rule(r)) => Some(r.clone()),
                _ => None,
            },
        )
    }

    pub fn all_refs(&self) -> Vec<RefRecord> {
        self.edge_by_kind
            .get(&EdgeKind::L7(L7EdgeKind::References))
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.edges.get(i))
                    .filter_map(edge_to_ref_data)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn all_targets(&self) -> Vec<TargetRecord> {
        self.edge_by_kind
            .get(&EdgeKind::L7(L7EdgeKind::Targets))
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.edges.get(i))
                    .filter_map(edge_to_target_data)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn all_deps(&self) -> Vec<DepRecord> {
        collect_edge_payloads(
            &self.edges,
            self.edge_by_kind.get(&EdgeKind::L7(L7EdgeKind::DependsOn)),
            |p| match p {
                EdgePayload::L7(L7EdgePayload::DependsOn(d)) => Some(d.clone()),
                _ => None,
            },
        )
    }

    pub fn all_defs(&self) -> Vec<DefRecord> {
        collect_node_payloads(
            &self.nodes,
            self.by_kind.get(&NodeKind::Define),
            |p| match p {
                NodePayload::L7(L7NodePayload::Define(d)) => Some(d.clone()),
                _ => None,
            },
        )
    }

    pub fn all_invs(&self) -> Vec<InvRecord> {
        collect_node_payloads(
            &self.nodes,
            self.by_kind.get(&NodeKind::Invariant),
            |p| match p {
                NodePayload::L7(L7NodePayload::Invariant(i)) => Some(i.clone()),
                _ => None,
            },
        )
    }

    pub fn all_extends(&self) -> Vec<ExtRecord> {
        collect_edge_payloads(
            &self.edges,
            self.edge_by_kind.get(&EdgeKind::L7(L7EdgeKind::Extends)),
            |p| match p {
                EdgePayload::L7(L7EdgePayload::Extends(e)) => Some(e.clone()),
                _ => None,
            },
        )
    }

    // ─── Single-entity lookups ─────────────────────────────────────────────

    pub fn spec_by_id(&self, spec_id: &str) -> Option<SpecRecord> {
        let id = NodeId::spec(SpecId::new(spec_id));
        let idx = *self.node_by_id.get(&id)?;
        let node = self.nodes.get(idx)?;
        self.materialize_spec_data_from_node(node)
    }

    // ─── Per-spec filtered methods ───────────────────────────────────────────
    //
    // Each method enumerates `out_adj[Spec(id)]` (for edge-shaped projections)
    // or filters `by_kind` (for node-shaped projections) and projects the
    // payload back to the typed return shape.

    pub fn rules_by_spec(&self, spec_id: &str) -> Vec<RuleRecord> {
        self.nodes_for_spec_kind(spec_id, NodeKind::Rule, |p| match p {
            NodePayload::L7(L7NodePayload::Rule(r)) => Some(r.clone()),
            _ => None,
        })
    }

    pub fn refs_by_spec(&self, spec_id: &str) -> Vec<RefRecord> {
        let node_id = NodeId::spec(SpecId::new(spec_id));
        self.out_adj
            .get(&node_id)
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.edges.get(i))
                    .filter(|e| e.kind == EdgeKind::L7(L7EdgeKind::References))
                    .filter_map(edge_to_ref_data)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn targets_by_spec(&self, spec_id: &str) -> Vec<TargetRecord> {
        let node_id = NodeId::spec(SpecId::new(spec_id));
        self.out_adj
            .get(&node_id)
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.edges.get(i))
                    .filter(|e| e.kind == EdgeKind::L7(L7EdgeKind::Targets))
                    .filter_map(edge_to_target_data)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn deps_by_spec(&self, spec_id: &str) -> Vec<DepRecord> {
        self.edges_for_spec_outbound(spec_id, EdgeKind::L7(L7EdgeKind::DependsOn), |p| match p {
            EdgePayload::L7(L7EdgePayload::DependsOn(d)) => Some(d.clone()),
            _ => None,
        })
    }

    pub fn defs_by_spec(&self, spec_id: &str) -> Vec<DefRecord> {
        self.nodes_for_spec_kind(spec_id, NodeKind::Define, |p| match p {
            NodePayload::L7(L7NodePayload::Define(d)) => Some(d.clone()),
            _ => None,
        })
    }

    pub fn defs_by_name(&self, name: &str) -> Vec<DefRecord> {
        let mut out: Vec<DefRecord> = self
            .by_kind
            .get(&NodeKind::Define)
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.nodes.get(i))
                    .filter_map(|n| match &n.payload {
                        NodePayload::L7(L7NodePayload::Define(d)) if d.name == name => {
                            Some(d.clone())
                        }
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by(|a, b| a.spec_id.cmp(&b.spec_id));
        out
    }

    pub fn invs_by_spec(&self, spec_id: &str) -> Vec<InvRecord> {
        self.nodes_for_spec_kind(spec_id, NodeKind::Invariant, |p| match p {
            NodePayload::L7(L7NodePayload::Invariant(i)) => Some(i.clone()),
            _ => None,
        })
    }

    pub fn extends_by_spec(&self, spec_id: &str) -> Vec<ExtRecord> {
        // Each Extends edge has from=child, to=parent — so out_adj[spec] only
        // contains the edges where spec is the child, and in_adj[spec] only
        // the edges where spec is the parent. The two index slices are
        // disjoint by construction, so no edge-index dedup is needed.
        let id = SpecId::new(spec_id);
        let node_id = NodeId::spec(id.clone());
        let mut out: Vec<ExtRecord> = Vec::new();
        for adj in [self.out_adj.get(&node_id), self.in_adj.get(&node_id)]
            .into_iter()
            .flatten()
        {
            for &eidx in adj {
                if let Some(e) = self.edges.get(eidx) {
                    if e.kind == EdgeKind::L7(L7EdgeKind::Extends) {
                        if let EdgePayload::L7(L7EdgePayload::Extends(payload)) = &e.payload {
                            if payload.child_spec_id == id || payload.parent_spec_id == id {
                                out.push(payload.clone());
                            }
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| {
            a.child_spec_id
                .cmp(&b.child_spec_id)
                .then(a.parent_spec_id.cmp(&b.parent_spec_id))
        });
        out
    }

    /// Returns rule identifiers (e.g. "specID:R1") whose Given/When/Then segments
    /// contain the given placeholder name.
    pub fn cited_by(&self, name: &str) -> Vec<String> {
        clone_string_or_empty(self.citation_index.get(name))
    }

    pub fn cites_by_rule(&self, spec_id: &str, rule_id: u32) -> Vec<CiteRecord> {
        let key = format!("{}.R{}", spec_id, rule_id);
        clone_or_empty(self.cites_by_rule_idx.get(&key))
    }

    pub fn rule_cited_by(&self, spec_id: &str, rule_id: u32) -> Vec<CiteRecord> {
        let key = format!("{}.R{}", spec_id, rule_id);
        clone_or_empty(self.rule_cited_by_idx.get(&key))
    }

    /// Every cite pointing at the rules-section invariant `spec.I<n>.name`
    /// (mast/3 4c). Keyed identically to the ingest path's invariant key, so
    /// invariant cites are first-class alongside rule cites and never collide
    /// with the `spec.R<n>` rule namespace. Returns a fresh `Vec` per
    /// `invariant.fresh_slices`; empty for unknown invariants.
    pub fn invariant_cited_by(&self, spec_id: &str, inv_id: u32, name: &str) -> Vec<CiteRecord> {
        let key = format!("{}.I{}.{}", spec_id, inv_id, name);
        clone_or_empty(self.rule_cited_by_idx.get(&key))
    }

    // ─── Citation graph traversal (cites R18) ─────────────────────────────────
    //
    // Both wrappers iterate the rules of `spec_id` and delegate each per-rule
    // walk to the single {walk_engine} over EdgeKind::L7(L7EdgeKind::Cites), then union the
    // results (excluding the original seed rules) and emit "spec.R<n>" labels.

    pub fn cites_outbound(&self, spec_id: &str, depth: i32) -> Vec<String> {
        self.cites_walk(spec_id, Direction::Outbound, depth)
    }

    pub fn cites_inbound(&self, spec_id: &str, depth: i32) -> Vec<String> {
        self.cites_walk(spec_id, Direction::Inbound, depth)
    }

    // ─── Citation list facets (cites R19/R20) ─────────────────────────────────

    pub fn all_cites(&self) -> Vec<CiteRecord> {
        self.all_cites_sorted.clone()
    }

    pub fn cites_from_spec(&self, spec_id: &str) -> Vec<CiteRecord> {
        self.cites_from_spec_idx
            .get(spec_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn cites_to_spec(&self, spec_id: &str) -> Vec<CiteRecord> {
        self.cites_to_spec_idx
            .get(spec_id)
            .cloned()
            .unwrap_or_default()
    }

    // ─── File index queries ──────────────────────────────────────────────────

    pub fn specs_by_file(&self, path: &str) -> Vec<String> {
        let path = file_ref_path(path);
        clone_specids_to_strings(self.file_index.get(path))
    }

    pub fn specs_targeting_file(&self, path: &str) -> Vec<String> {
        let path = file_ref_path(path);
        clone_specids_to_strings(self.target_file_index.get(path))
    }

    pub fn specs_by_file_prefix(&self, prefix: &str) -> Vec<String> {
        let prefix = file_ref_path(prefix);
        spec_ids_by_prefix(&self.sorted_file_paths, prefix, &self.file_index)
    }

    // ─── Symbol index queries ────────────────────────────────────────────────

    pub fn specs_by_symbol(&self, symbol: &str) -> Vec<String> {
        clone_specids_to_strings(self.symbol_index.get(symbol))
    }

    pub fn specs_by_symbol_prefix(&self, prefix: &str) -> Vec<String> {
        spec_ids_by_prefix(&self.sorted_symbols, prefix, &self.symbol_index)
    }

    // ─── Lifecycle queries ───────────────────────────────────────────────────

    pub fn specs_by_status(&self, status: &str) -> Vec<SpecRecord> {
        let key = Lifecycle::from_literal(status);
        self.specs_by_status_typed(&key)
    }

    pub fn specs_by_status_typed(&self, status: &Lifecycle) -> Vec<SpecRecord> {
        self.filter_and_sort_nodes(
            NodeKind::Spec,
            |p| match p {
                NodePayload::L7(L7NodePayload::Spec(s)) if &s.status == status => Some(s.clone()),
                _ => None,
            },
            |a, b| a.spec_id.cmp(&b.spec_id),
        )
    }

    pub fn rules_by_status(&self, status: &str) -> Vec<RuleRecord> {
        let key = Lifecycle::from_literal(status);
        self.rules_by_status_typed(&key)
    }

    pub fn rules_by_status_typed(&self, status: &Lifecycle) -> Vec<RuleRecord> {
        self.filter_and_sort_nodes(
            NodeKind::Rule,
            |p| match p {
                NodePayload::L7(L7NodePayload::Rule(r)) if &r.status == status => Some(r.clone()),
                _ => None,
            },
            |a, b| a.spec_id.cmp(&b.spec_id).then(a.rule_id.cmp(&b.rule_id)),
        )
    }

    // ─── Custom field queries ────────────────────────────────────────────────

    pub fn specs_by_custom_field(&self, key: &str, value: &str) -> Vec<SpecRecord> {
        collect_node_payloads(
            &self.nodes,
            self.by_kind.get(&NodeKind::Spec),
            |p| match p {
                NodePayload::L7(L7NodePayload::Spec(s)) => s
                    .custom_fields
                    .get(key)
                    .filter(|raw| raw.split(',').any(|elem| elem.trim() == value))
                    .map(|_| s.clone()),
                _ => None,
            },
        )
    }

    // ─── Governance facets ────────────────────────────────────────────────────
    //
    // All cross-spec governance analytics must flow through `Corpus` facet
    // methods per `specs/core.mspec` (`invariant.all_analytics_through_corpus`).

    /// Returns all specs with `kind: constitution` in the corpus, sorted by spec ID.
    ///
    /// A spec is a constitution when its `kind:` extension header carries the
    /// value `"constitution"` (case-sensitive, per `SpecKind::from_spec`). Specs
    /// without a `kind:` header or with any other kind value are excluded.
    ///
    /// Returns a fresh `Vec` per `invariant.fresh_slices`.
    pub fn constitutions(&self) -> Vec<SpecRecord> {
        self.filter_and_sort_nodes(
            NodeKind::Spec,
            |p| match p {
                NodePayload::L7(L7NodePayload::Spec(s))
                    if s.custom_fields.get("kind").map(|v| v.trim()) == Some("constitution") =>
                {
                    Some(s.clone())
                }
                _ => None,
            },
            |a, b| a.spec_id.cmp(&b.spec_id),
        )
    }

    /// Returns all `.mspec` specs that declare a compliance entry referencing
    /// the given constitution ID.
    ///
    /// A spec is governed by constitution `C` when it carries a `Compliance C`
    /// block (projected at ingest into `SpecData::certifies` — both the
    /// `MspecCertification` and `MarchEnforcement` arms register the
    /// constitution). The legacy `certify-`/`pending-`/`waive-` extension-header
    /// path for `.mspec` files was retired with the mast/2 → mast/3 migration;
    /// `.mspec` certification now flows exclusively through the block.
    ///
    /// Returns a fresh sorted `Vec` per `invariant.fresh_slices`.
    pub fn governed_specs_for(&self, constitution_id: &SpecId) -> Vec<SpecRecord> {
        let cid = constitution_id.as_str();
        self.filter_and_sort_nodes(
            NodeKind::Spec,
            |p| match p {
                NodePayload::L7(L7NodePayload::Spec(s)) if s.certifies.iter().any(|c| c == cid) => {
                    Some(s.clone())
                }
                _ => None,
            },
            |a, b| a.spec_id.cmp(&b.spec_id),
        )
    }

    /// Returns the set of rule IDs contained in the named tier of the given
    /// constitution, or `None` if the constitution does not exist or the tier
    /// name is not declared in that constitution's `Tiers` block.
    ///
    /// The tier rules are pre-computed at corpus ingest time via
    /// `resolve_tier_value_rules` for specs with `kind: constitution`. The
    /// additive tier syntax (`baseline + R13, R14`) and the wildcard (`R*`)
    /// are resolved during ingestion, so this query is O(1).
    ///
    /// Returns `None` for unknown constitution IDs or unknown tier names.
    /// Returns `Some(HashSet::new())` for a tier that is declared but has no
    /// rules (empty tier value).
    pub fn tier_rule_set(&self, constitution_id: &SpecId, tier_name: &str) -> Option<HashSet<u32>> {
        self.constitution_tiers
            .get(constitution_id)?
            .get(tier_name)
            .cloned()
    }

    /// Returns the governing domain for a file at `path`, determined by
    /// longest-prefix match on the `roots:` headers of all `.march` domain
    /// files in the corpus.
    ///
    /// Among all domains whose `roots:` value is a byte-wise string prefix
    /// of `path`, returns the one with the longest matching prefix.
    /// If two different domains have identical `roots:` values (ambiguous),
    /// returns `None`. If no domain's `roots:` is a prefix of `path`,
    /// returns `None`.
    ///
    /// Per `gov-domain-enforcement` R2 `prefix_semantics`: the match is a
    /// byte-wise string prefix comparison. A domain declaring `roots: lang/`
    /// covers `lang/parser/src/lib.rs` but not `language/foo.rs`.
    ///
    /// Returns `None` for an empty corpus or when no domain claims the path.
    /// Returns `Some(DomainData)` for the unique longest-prefix match.
    pub fn governance_for(&self, path: &str) -> Option<DomainData> {
        let mut best_domain: Option<(&SpecId, usize)> = None; // (domain_id, prefix_len)
        let mut ambiguous = false;

        for (domain_id, roots) in &self.domain_roots {
            for root_prefix in roots {
                if !path.starts_with(root_prefix.as_str()) {
                    continue;
                }
                let plen = root_prefix.len();
                match best_domain {
                    None => {
                        best_domain = Some((domain_id, plen));
                        ambiguous = false;
                    }
                    Some((prev_id, prev_len)) => {
                        if plen > prev_len {
                            best_domain = Some((domain_id, plen));
                            ambiguous = false;
                        } else if plen == prev_len {
                            // Two domains claim the same prefix length — ambiguous
                            // only when they are different domains (identical prefix
                            // in two different `.march` files = the `inspector.march`
                            // duplicate case).
                            if prev_id != domain_id {
                                ambiguous = true;
                            }
                        }
                        // plen < prev_len: current domain is less specific, skip
                    }
                }
            }
        }

        if ambiguous {
            return None;
        }
        let (winner_id, _) = best_domain?;
        self.domain_by_id(winner_id.as_str())
    }

    /// Returns the `roots:` prefixes declared in the domain's `.march` file.
    /// Returns a fresh `Vec` per `invariant.fresh_slices`; empty for unknown domains.
    pub fn domain_roots_for(&self, domain_id: &SpecId) -> Vec<String> {
        self.domain_roots
            .get(domain_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Returns the `uses { component:X } from <domain>` imports this domain
    /// declares, sorted by `(source_domain, component)`. Returns a fresh `Vec`
    /// per `invariant.fresh_slices`; empty for unknown domains or domains with
    /// no `uses` clauses. This surfaces the *declared* cross-domain relationship
    /// directly rather than reconstructing it from resolved Exposes/Connects
    /// edges (`lang-march` R14).
    pub fn domain_imports(&self, domain_id: &SpecId) -> Vec<DomainImport> {
        self.domain_uses.get(domain_id).cloned().unwrap_or_default()
    }

    /// Returns the domains that import one of `domain_id`'s components via a
    /// `uses { component:X } from <domain_id>` clause — the reverse of
    /// [`Corpus::domain_imports`]. Sorted by `(importer_domain, component)`.
    /// Returns a fresh `Vec` per `invariant.fresh_slices`; empty for unknown
    /// domains or domains nobody imports from.
    pub fn domain_importers(&self, domain_id: &SpecId) -> Vec<DomainImporter> {
        let mut out: Vec<DomainImporter> = Vec::new();
        for (importer, imports) in &self.domain_uses {
            for imp in imports {
                if &imp.source_domain == domain_id {
                    out.push(DomainImporter {
                        importer_domain: importer.clone(),
                        component: imp.component.clone(),
                    });
                }
            }
        }
        out.sort_by(|a, b| {
            a.importer_domain
                .cmp(&b.importer_domain)
                .then_with(|| a.component.cmp(&b.component))
        });
        out
    }

    /// Returns the enforcement records for a domain — which constitutions it
    /// enforces, at which tiers, and the compliance state per tier.
    /// Returns a fresh `Vec` per `invariant.fresh_slices`; empty for unknown domains.
    pub fn domain_enforcements_for(&self, domain_id: &SpecId) -> Vec<DomainEnforcementRecord> {
        self.domain_enforcements
            .get(domain_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Returns `(domain_id, tier_name)` pairs for all domains that declare
    /// `enforces: <constitution_id>[<tier>]`. Sorted for determinism.
    pub fn domains_enforcing(&self, constitution_id: &SpecId) -> Vec<(String, String)> {
        let cid = constitution_id.as_str();
        let mut result: Vec<(String, String)> = self
            .domain_enforcements
            .iter()
            .flat_map(|(did, records)| {
                records
                    .iter()
                    .filter(|r| r.constitution_id == cid)
                    .map(move |r| (did.as_str().to_string(), r.tier_name.clone()))
            })
            .collect();
        result.sort();
        result
    }

    /// Returns the 0-based ordinal position of `tier_name` within the given
    /// constitution's tier total-order.
    ///
    /// Returns `Some(0)` for the first declared tier, `Some(1)` for the
    /// second, etc. Returns `None` if the constitution ID is unknown in the
    /// corpus, if the constitution has no `Tiers` block, or if `tier_name`
    /// is not declared in that constitution.
    ///
    /// The position is derived from `constitution_tiers_raw` which preserves
    /// document order of tier declarations per the ingest-time round-trip
    /// contract (`to_aggregates` / `from_aggregates`).
    pub fn tier_position(&self, constitution_id: &SpecId, tier_name: &str) -> Option<usize> {
        let raw = self.constitution_tiers_raw.get(constitution_id)?;
        raw.iter().position(|(name, _)| name == tier_name)
    }

    /// Returns the tier names of the given constitution in document order.
    ///
    /// Reads from `constitution_tiers_raw` to preserve the declaration order
    /// of the `Tiers` block in the source file. Returns an empty `Vec` for
    /// unknown constitution IDs or constitutions without a `Tiers` block.
    ///
    /// Returns a fresh `Vec` per `invariant.fresh_slices`.
    pub fn tier_names_for(&self, constitution_id: &SpecId) -> Vec<String> {
        self.constitution_tiers_raw
            .get(constitution_id)
            .map(|pairs| pairs.iter().map(|(name, _)| name.clone()).collect())
            .unwrap_or_default()
    }

    /// Returns the compliance status of a specific rule for a given spec
    /// against a given constitution.
    ///
    /// Derived from the spec's mast/3 `Compliance <C>` blocks (the
    /// `MspecCertification` form), projected at ingest into
    /// `SpecData::{certifies, mspec_compliance}`:
    ///
    /// - `certified: yes` (`MspecCert::All`) records the constitution in
    ///   `certifies` but contributes no per-rule entry — it certifies every
    ///   rule unconditionally.
    /// - `certified:/pending:/waive:` (`MspecCert::PerRule`) records the per-rule
    ///   sets in `mspec_compliance`.
    ///
    /// Priority order for `rule_id`:
    /// 1. `certified: yes` present for the constitution → `Certified`
    ///    (rule_id not inspected).
    /// 2. `rule_id` in the per-rule `certified` set → `Certified`.
    /// 3. `rule_id` in the per-rule `pending` set → `Pending`.
    /// 4. `rule_id` in the per-rule `waived` set → `Waived`.
    /// 5. Otherwise `Unclaimed`.
    ///
    /// Returns `Unclaimed` for unknown spec IDs or constitution IDs.
    pub fn compliance_state(
        &self,
        spec_id: &SpecId,
        constitution_id: &SpecId,
        rule_id: u32,
    ) -> ComplianceKind {
        let cid = constitution_id.as_str();
        let spec = match self.spec_by_id(spec_id.as_str()) {
            Some(s) => s,
            None => return ComplianceKind::Unclaimed,
        };
        // Per-rule states from a `MspecCert::PerRule` block, if any.
        let per_rule = spec.mspec_compliance.get(cid);
        // `certified: yes` (`All`) certifies every rule: the constitution is in
        // `certifies` but has no per-rule entry. A per-rule block certifies only
        // the listed rules, so the `All` shorthand is "in certifies AND not a
        // per-rule block".
        let certifies_all = per_rule.is_none() && spec.certifies.iter().any(|c| c == cid);
        let empty = RuleIdSet::default();
        let (certified, pending, waived) = match per_rule {
            Some(state) => (&state.certified, &state.pending, &state.waived),
            None => (&empty, &empty, &empty),
        };
        // Single shared per-rule priority ladder
        // (waived > certified(all|set) > pending > unclaimed).
        mast_lang_ast::ComplianceState::derive(
            RuleId::new(rule_id),
            certifies_all,
            certified,
            pending,
            waived,
        )
    }

    /// Per-constitution compliance rollup: the SINGLE source of truth for the
    /// "for each governed spec, classify every tier rule, bucket the spec"
    /// aggregate that the `mast list constitutions` / `mast describe stats`
    /// governance summary and the GraphQL `constitutions` /
    /// `constitutionCompliance` resolvers all consume.
    ///
    /// Each governed spec is classified by examining the DISTINCT rule IDs
    /// across all of the constitution's tiers via [`Corpus::compliance_state`]
    /// and bucketed per `gov-cli` R2/R6:
    ///
    /// - **certified** — every tier rule is `Certified` or `Waived` (no
    ///   `Pending`/`Unclaimed`); this is "full certification", including the
    ///   "certified with waivers" case.
    /// - **certifying** — at least one rule is `Certified` and at least one is
    ///   `Pending`/`Unclaimed` (partial certification).
    /// - **unclaimed** — no rule is `Certified` (or the constitution declares no
    ///   tier rules).
    ///
    /// The rollup also carries the per-rule-INSTANCE tallies (`certified`,
    /// `pending`, `waived` summed over governed-spec × distinct-tier-rule) that
    /// the `describe stats` governance summary surfaces. `Unclaimed` rule
    /// instances are not counted in any of the three tallies, matching the
    /// pre-unification `compute_governance_stats` behavior.
    ///
    /// Returns an all-zero rollup (with `governed == 0`) for unknown or draft
    /// constitutions and for constitutions no spec is governed by.
    pub fn constitution_compliance(&self, constitution_id: &SpecId) -> ComplianceRollup {
        let governed = self.governed_specs_for(constitution_id);
        // Distinct tier rules across every tier of the constitution.
        let tier_names = self.tier_names_for(constitution_id);
        let mut tier_rules: Vec<u32> = Vec::new();
        for tn in &tier_names {
            if let Some(rules) = self.tier_rule_set(constitution_id, tn) {
                tier_rules.extend(rules);
            }
        }
        tier_rules.sort_unstable();
        tier_rules.dedup();

        let mut rollup = ComplianceRollup {
            governed: governed.len(),
            ..ComplianceRollup::default()
        };

        for gov_spec in &governed {
            let mut spec_certified = 0usize;
            let mut spec_pending = 0usize; // pending OR unclaimed (not-yet-certified)
            for &rule_id in &tier_rules {
                match self.compliance_state(&gov_spec.spec_id, constitution_id, rule_id) {
                    ComplianceKind::Certified => {
                        rollup.certified_rules += 1;
                        spec_certified += 1;
                    }
                    ComplianceKind::Pending => {
                        rollup.pending_rules += 1;
                        spec_pending += 1;
                    }
                    ComplianceKind::Waived => {
                        rollup.waived_rules += 1;
                        // waived is neither certified nor pending for bucketing
                    }
                    ComplianceKind::Unclaimed => {
                        // not counted in any rule-instance tally (parity with
                        // the pre-unification stats summary), but it does block
                        // "full certification" for the spec bucket.
                        spec_pending += 1;
                    }
                }
            }

            if tier_rules.is_empty() {
                rollup.unclaimed += 1;
            } else if spec_pending == 0 {
                rollup.certified += 1;
            } else if spec_certified > 0 {
                rollup.certifying += 1;
            } else {
                rollup.unclaimed += 1;
            }
        }

        rollup
    }

    /// Corpus-wide governance aggregate: sums the per-constitution
    /// [`ComplianceRollup`] rule-instance tallies across every constitution and
    /// deduplicates governed specs. This is the single computation site backing
    /// the `mast describe stats` governance summary and the GraphQL
    /// `governanceStats` resolver (`data-plane` single-home rule) — callers MUST
    /// NOT re-derive the sum.
    pub fn governance_stats(&self) -> GovernanceStats {
        let constitutions = self.constitutions();
        let mut stats = GovernanceStats {
            constitutions: constitutions.len(),
            ..GovernanceStats::default()
        };
        let mut unique_governed = std::collections::HashSet::<String>::new();
        for c_spec in &constitutions {
            let rollup = self.constitution_compliance(&c_spec.spec_id);
            stats.governed_specs_raw += rollup.governed;
            stats.certified += rollup.certified_rules;
            stats.pending += rollup.pending_rules;
            stats.waived += rollup.waived_rules;
            for gov_spec in self.governed_specs_for(&c_spec.spec_id) {
                unique_governed.insert(gov_spec.spec_id.as_str().to_string());
            }
        }
        stats.governed_specs = unique_governed.len();
        stats
    }

    // ─── Graph traversal (R9 walk engine wrappers) ───────────────────────────

    /// Returns the ordered chain of ancestor spec IDs from immediate parent to root.
    pub fn ancestors(&self, spec_id: &str) -> Vec<String> {
        let id = NodeId::spec(SpecId::new(spec_id));
        ancestor_chain(&id, &self.out_adj, &self.edges)
    }

    /// Returns sorted spec IDs that directly or transitively extend the given spec.
    pub fn descendants(&self, spec_id: &str) -> Vec<String> {
        self.walk_specs(
            spec_id,
            EdgeKind::L7(L7EdgeKind::Extends),
            Direction::Inbound,
            None,
        )
    }

    /// Returns sorted spec IDs that directly or transitively depend on the given spec.
    pub fn importers(&self, spec_id: &str) -> Vec<String> {
        self.walk_specs(
            spec_id,
            EdgeKind::L7(L7EdgeKind::DependsOn),
            Direction::Inbound,
            None,
        )
    }

    /// Returns sorted spec IDs that the given spec directly or transitively imports.
    pub fn importees(&self, spec_id: &str) -> Vec<String> {
        self.walk_specs(
            spec_id,
            EdgeKind::L7(L7EdgeKind::DependsOn),
            Direction::Outbound,
            None,
        )
    }

    pub fn direct_importers(&self, spec_id: &str) -> Vec<String> {
        self.walk_specs(
            spec_id,
            EdgeKind::L7(L7EdgeKind::DependsOn),
            Direction::Inbound,
            Some(1),
        )
    }

    pub fn direct_importees(&self, spec_id: &str) -> Vec<String> {
        self.walk_specs(
            spec_id,
            EdgeKind::L7(L7EdgeKind::DependsOn),
            Direction::Outbound,
            Some(1),
        )
    }

    /// Returns importees reachable within at most max_depth hops. max_depth <= 0 returns empty.
    pub fn importees_within(&self, spec_id: &str, max_depth: i32) -> Vec<String> {
        self.walk_specs(
            spec_id,
            EdgeKind::L7(L7EdgeKind::DependsOn),
            Direction::Outbound,
            depth_from_i32(max_depth),
        )
    }

    /// Returns importers reachable within at most max_depth hops. max_depth <= 0 returns empty.
    pub fn importers_within(&self, spec_id: &str, max_depth: i32) -> Vec<String> {
        self.walk_specs(
            spec_id,
            EdgeKind::L7(L7EdgeKind::DependsOn),
            Direction::Inbound,
            depth_from_i32(max_depth),
        )
    }

    /// Returns descendants reachable within at most max_depth hops. max_depth <= 0 returns empty.
    pub fn descendants_within(&self, spec_id: &str, max_depth: i32) -> Vec<String> {
        self.walk_specs(
            spec_id,
            EdgeKind::L7(L7EdgeKind::Extends),
            Direction::Inbound,
            depth_from_i32(max_depth),
        )
    }

    /// Returns ancestors reachable within at most max_depth hops. max_depth <= 0 returns empty.
    pub fn ancestors_within(&self, spec_id: &str, max_depth: i32) -> Vec<String> {
        if max_depth <= 0 {
            return Vec::new();
        }
        let id = NodeId::spec(SpecId::new(spec_id));
        let mut chain = ancestor_chain(&id, &self.out_adj, &self.edges);
        chain.truncate(max_depth as usize);
        chain
    }

    /// Returns the transitive closure of `Depends on` and `extends` edges out
    /// of `spec_id`, projected to `SpecRecord`s whose status is not `Active`.
    /// An empty result means every transitive dependency and parent is
    /// `Active` and the spec is ready to be implemented. Status filtering
    /// happens here at the facet boundary so the schema resolver and CLI
    /// client stay pass-through per `projection-schema` R2 `blocked_by_semantics`.
    pub fn blocking_specs(&self, spec_id: &str) -> Vec<SpecRecord> {
        let start = NodeId::spec(SpecId::new(spec_id));
        let reachable = self.walk(
            &[start],
            &[
                EdgeKind::L7(L7EdgeKind::DependsOn),
                EdgeKind::L7(L7EdgeKind::Extends),
            ],
            Direction::Outbound,
            None,
        );
        // `walk` sorts by `compare_node_ids` (Spec→Spec orders by SpecId
        // string), and `filter_map`/`filter` preserve order, so the
        // resulting Vec is already sorted by `spec_id` — no trailing sort.
        reachable
            .iter()
            .filter_map(|nid| match nid {
                NodeId::Root(RootNodeId::Spec(s)) => self.spec_by_id(s.as_str()),
                _ => None,
            })
            .filter(|r| !matches!(r.status, Lifecycle::Active))
            .collect()
    }

    // ─── Text search ─────────────────────────────────────────────────────────

    pub fn search_specs(&self, query: &str) -> Vec<SpecRecord> {
        let q = query.to_lowercase();
        self.filter_and_sort_nodes(
            NodeKind::Spec,
            |p| match p {
                NodePayload::L7(L7NodePayload::Spec(s))
                    if s.spec_id.as_str().to_lowercase().contains(&q)
                        || s.title.to_lowercase().contains(&q) =>
                {
                    Some(s.clone())
                }
                _ => None,
            },
            |a, b| a.spec_id.cmp(&b.spec_id),
        )
    }

    pub fn search_defs(&self, query: &str) -> Vec<DefRecord> {
        let q = query.to_lowercase();
        self.filter_and_sort_nodes(
            NodeKind::Define,
            |p| match p {
                NodePayload::L7(L7NodePayload::Define(d))
                    if d.name.to_lowercase().contains(&q)
                        || d.value.to_lowercase().contains(&q) =>
                {
                    Some(d.clone())
                }
                _ => None,
            },
            |a, b| a.spec_id.cmp(&b.spec_id).then(a.name.cmp(&b.name)),
        )
    }

    pub fn search_refs(&self, query: &str) -> Vec<RefRecord> {
        let q = query.to_lowercase();
        let mut out: Vec<RefRecord> = self
            .edge_by_kind
            .get(&EdgeKind::L7(L7EdgeKind::References))
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.edges.get(i))
                    .filter_map(edge_to_ref_data)
                    .filter(|r| r.symbol.to_lowercase().contains(&q))
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by(|a, b| a.spec_id.cmp(&b.spec_id).then(a.symbol.cmp(&b.symbol)));
        out
    }

    pub fn search_targets(&self, query: &str) -> Vec<TargetRecord> {
        let q = query.to_lowercase();
        let mut out: Vec<TargetRecord> = self
            .edge_by_kind
            .get(&EdgeKind::L7(L7EdgeKind::Targets))
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.edges.get(i))
                    .filter_map(edge_to_target_data)
                    .filter(|t| t.symbol.to_lowercase().contains(&q))
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by(|a, b| a.spec_id.cmp(&b.spec_id).then(a.symbol.cmp(&b.symbol)));
        out
    }

    // ─── L6 facets (lang-march R13) ──────────────────────────────────────────
    //
    // Every facet projects from the `by_kind` index over the primary
    // `nodes` Vec, returning a fresh `Vec` per `invariant.fresh_slices`.
    // Sort order is established once in `sort_indices`; these methods
    // never re-sort.

    /// L6 domains in the corpus, sorted by domain id.
    pub fn domains(&self) -> Vec<DomainData> {
        collect_node_payloads(
            &self.nodes,
            self.by_kind.get(&NodeKind::Domain),
            |p| match p {
                NodePayload::L6(L6NodePayload::Domain(d)) => Some(d.clone()),
                _ => None,
            },
        )
    }

    /// L6 components in the corpus, sorted by `(domain_id, name)`.
    pub fn components(&self) -> Vec<ComponentData> {
        collect_node_payloads(
            &self.nodes,
            self.by_kind.get(&NodeKind::Component),
            |p| match p {
                NodePayload::L6(L6NodePayload::Component(c)) => Some(c.clone()),
                _ => None,
            },
        )
    }

    /// L6 components belonging to one domain, sorted by name.
    pub fn components_by_domain(&self, domain: &SpecId) -> Vec<ComponentData> {
        self.components_by_domain_idx
            .get(domain)
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.nodes.get(i))
                    .filter_map(|n| match &n.payload {
                        NodePayload::L6(L6NodePayload::Component(c)) => Some(c.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// L6 connections (edge declarations) in the corpus, sorted by
    /// `(domain_id, edge_id)`.
    pub fn connections(&self) -> Vec<ConnectionData> {
        collect_node_payloads(
            &self.nodes,
            self.by_kind.get(&NodeKind::Connection),
            |p| match p {
                NodePayload::L6(L6NodePayload::Connection(c)) => Some(c.clone()),
                _ => None,
            },
        )
    }

    /// L6 `Connects` edges with both endpoints resolved to their home domain,
    /// sorted by `(declaring_domain, id)`.
    ///
    /// Where [`connections`](Self::connections) returns the raw per-file
    /// `from`/`to` names scoped to the declaring domain, this reads the
    /// *resolved* endpoint `NodeId`s off the typed-graph `Connects` edge (the
    /// same edge [`connected_components`](Self::connected_components) walks),
    /// so imported endpoints carry their true home domain and dangling
    /// endpoints are flagged (`*_resolved == false`). Cross-spec analytics
    /// (e.g. `mast_inspect::patterns`) must use this — not `connections` — so
    /// they agree with `mast graph` and never mint a phantom endpoint as a real
    /// domain component.
    pub fn resolved_connections(&self) -> Vec<ResolvedConnection> {
        let idxs = match self.edge_by_kind.get(&EdgeKind::L6(L6EdgeKind::Connects)) {
            Some(v) => v,
            None => return Vec::new(),
        };
        let mut out: Vec<ResolvedConnection> = Vec::new();
        for &i in idxs {
            let Some(edge) = self.edges.get(i) else {
                continue;
            };
            let EdgePayload::L6(L6EdgePayload::Connects(conn)) = &edge.payload else {
                continue;
            };
            // Both endpoints are `NodeId::component(home_domain, name)` after
            // `ingest_arch`'s `uses`-aware resolution — the resolved form.
            let (from_domain, from_component) = match &edge.from {
                NodeId::Child(ChildNodeId::Component(d, n)) => (d.clone(), n.clone()),
                _ => continue,
            };
            let (to_domain, to_component) = match &edge.to {
                NodeId::Child(ChildNodeId::Component(d, n)) => (d.clone(), n.clone()),
                _ => continue,
            };
            let from_resolved = self.node_by_id.contains_key(&NodeId::component(
                from_domain.clone(),
                from_component.clone(),
            ));
            let to_resolved = self
                .node_by_id
                .contains_key(&NodeId::component(to_domain.clone(), to_component.clone()));
            out.push(ResolvedConnection {
                declaring_domain: conn.domain_id.clone(),
                id: conn.id.clone(),
                from_domain,
                from_component,
                from_resolved,
                to_domain,
                to_component,
                to_resolved,
                edge_type: conn.edge_type.clone(),
            });
        }
        out.sort_unstable_by(|a, b| {
            a.declaring_domain
                .cmp(&b.declaring_domain)
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }

    /// L6 edge-types declared by the project's `.mtypes` file(s), sorted
    /// by name.
    pub fn edge_types(&self) -> Vec<EdgeTypeData> {
        collect_node_payloads(
            &self.nodes,
            self.by_kind.get(&NodeKind::EdgeType),
            |p| match p {
                NodePayload::L6(L6NodePayload::EdgeType(e)) => Some(e.clone()),
                _ => None,
            },
        )
    }

    pub fn component_types(&self) -> Vec<ComponentTypeData> {
        collect_node_payloads(
            &self.nodes,
            self.by_kind.get(&NodeKind::ComponentType),
            |p| match p {
                NodePayload::L6(L6NodePayload::ComponentType(c)) => Some(c.clone()),
                _ => None,
            },
        )
    }

    /// O(1) single-domain lookup via `node_by_id`. Returns `None` for
    /// unknown domain IDs per `invariant.unknown_id_safe`.
    pub fn domain_by_id(&self, domain_id: &str) -> Option<DomainData> {
        let id = NodeId::domain(SpecId::new(domain_id));
        let idx = *self.node_by_id.get(&id)?;
        let node = self.nodes.get(idx)?;
        match &node.payload {
            NodePayload::L6(L6NodePayload::Domain(d)) => Some(d.clone()),
            _ => None,
        }
    }

    /// O(1) vocab (`.mtypes`) file-info lookup by `spec:` id.
    ///
    /// Returns `(file_path, formatted_text)` for the `.mtypes` file whose
    /// `spec:` header matches `vocab_id`. Returns `None` for unknown ids
    /// per `invariant.unknown_id_safe`.
    ///
    /// **Why a separate index?** Vocab files are ingested as individual
    /// `EdgeType` / `ComponentType` nodes (project-global, no domain
    /// context) with no single "vocab root" node in the typed graph.
    /// `spec_by_id` indexes only `.mspec` nodes (`NodeId::spec`), so
    /// `persist_mtypes` cannot use it to resolve the `.mtypes` file path.
    /// `vocab_file_index` is populated by `ingest_vocab` at corpus-build
    /// time to close this gap (BUGFIX-1).
    pub fn vocab_file_by_id(&self, vocab_id: &str) -> Option<(String, String)> {
        self.vocab_file_index.get(&SpecId::new(vocab_id)).cloned()
    }

    /// O(1) single-component lookup via `node_by_id`. Returns `None` for
    /// unknown `(domain_id, name)` pairs per `invariant.unknown_id_safe`.
    pub fn component_by_id(&self, domain_id: &str, name: &str) -> Option<ComponentData> {
        let id = NodeId::component(SpecId::new(domain_id), name.to_string());
        let idx = *self.node_by_id.get(&id)?;
        let node = self.nodes.get(idx)?;
        match &node.payload {
            NodePayload::L6(L6NodePayload::Component(c)) => Some(c.clone()),
            _ => None,
        }
    }

    /// O(1) edge-type lookup by name. Returns `None` for unknown names
    /// per `invariant.unknown_id_safe`.
    pub fn edge_type_by_name(&self, name: &str) -> Option<EdgeTypeData> {
        let id = NodeId::edge_type(name.to_string());
        let idx = *self.node_by_id.get(&id)?;
        let node = self.nodes.get(idx)?;
        match &node.payload {
            NodePayload::L6(L6NodePayload::EdgeType(e)) => Some(e.clone()),
            _ => None,
        }
    }

    /// L6 connections touching a specific component (both `from` and `to`
    /// endpoints), sorted by edge index. Returns `Vec::new()` for unknown
    /// components per `invariant.unknown_id_safe`.
    pub fn connections_for_component(&self, domain_id: &str, name: &str) -> Vec<ConnectionData> {
        self.connections_by_component
            .get(&(SpecId::new(domain_id), name.to_string()))
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.edges.get(i))
                    .filter_map(|e| match &e.payload {
                        EdgePayload::L6(L6EdgePayload::Connects(c)) => Some(c.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Returns the (sorted) `NodeId`s reachable from `starts` via the
    /// requested `kinds` in `direction`, optionally bounded by `depth`.
    /// Public wrapper over the single private `walk` engine so callers
    /// (and tests) can exercise L6 edge traversal without going through
    /// the kind-specific helpers above.
    pub fn walk_nodes(
        &self,
        starts: &[NodeId],
        kinds: &[EdgeKind],
        direction: Direction,
        depth: Option<usize>,
    ) -> Vec<NodeId> {
        self.walk(starts, kinds, direction, depth)
    }

    /// L6 walk wrapper: returns the components reachable from `start` via
    /// `EdgeKind::L6(L6EdgeKind::Connects)` in the requested direction.
    /// Mirrors the L7 `descendants` / `importers` shape on the L6 surface.
    pub fn connected_components(
        &self,
        domain: &SpecId,
        component: &str,
        direction: Direction,
        depth: Option<usize>,
    ) -> Vec<NodeId> {
        let start = NodeId::component(domain.clone(), component.to_string());
        self.walk(
            &[start],
            &[EdgeKind::L6(L6EdgeKind::Connects)],
            direction,
            depth,
        )
    }

    /// L6 `Composes`-edge walk wrapper. Returns the components reachable
    /// from `(domain, component)` via `EdgeKind::L6(L6EdgeKind::Composes)`
    /// in `direction`, bounded by `depth`.
    pub fn composes_components(
        &self,
        domain: &SpecId,
        component: &str,
        direction: Direction,
        depth: Option<usize>,
    ) -> Vec<NodeId> {
        let start = NodeId::component(domain.clone(), component.to_string());
        self.walk(
            &[start],
            &[EdgeKind::L6(L6EdgeKind::Composes)],
            direction,
            depth,
        )
    }

    /// L6 `Exposes`-edge walk wrapper. Returns the components reachable
    /// from `(domain, component)` via `EdgeKind::L6(L6EdgeKind::Exposes)`
    /// in `direction`, bounded by `depth`.
    pub fn exposed_components(
        &self,
        domain: &SpecId,
        component: &str,
        direction: Direction,
        depth: Option<usize>,
    ) -> Vec<NodeId> {
        let start = NodeId::component(domain.clone(), component.to_string());
        self.walk(
            &[start],
            &[EdgeKind::L6(L6EdgeKind::Exposes)],
            direction,
            depth,
        )
    }

    /// Resolved cross-layer / cross-domain references projected from the
    /// linker. Wave B3 populates this Vec per lang-march R13
    /// `cross_layer_link_projection`. Fresh clone per
    /// `invariant.fresh_slices`.
    pub fn cross_layer_links(&self) -> Vec<CrossLayerLink> {
        self.cross_layer_links.clone()
    }

    // ─── Aggregate extraction (sync path) ────────────────────────────────────

    /// Extract every entity in the corpus as aggregate root types suitable
    /// for persistence. Used by the sync path: call `Corpus::load()` to build
    /// the in-memory corpus, then call `to_aggregates()` to get the three
    /// collections written to SQLite via `SyncTx`.
    ///
    /// Returns `(specs, domains, edge_types)`. Cross-layer links are fetched
    /// separately via `self.cross_layer_links()`.
    pub fn to_aggregates(
        &self,
    ) -> (
        Vec<aggregate::SpecAggregate>,
        Vec<aggregate::DomainAggregate>,
        Vec<aggregate::EdgeTypeAggregate>,
    ) {
        let specs = self
            .all_specs()
            .into_iter()
            .map(|spec| {
                let id = spec.spec_id.as_str();
                let rules = self.rules_by_spec(id);
                let refs = self.refs_by_spec(id);
                let targets = self.targets_by_spec(id);
                let deps = self.deps_by_spec(id);
                let defines = self.defs_by_spec(id);
                let invariants = self.invs_by_spec(id);
                // `extends_by_spec` returns edges where this spec is the child
                // OR the parent (it powers `mast query extends <id>`, which is
                // bidirectional). A spec's own `extends` aggregate field is its
                // *outbound* parent edge only — the one where it is the child.
                // Filtering on `child_spec_id` prevents a parent spec from
                // picking up an inbound edge and recording itself as its own
                // parent, which on `from_aggregates` round-trip would
                // materialise a phantom self-extends edge (corrupting the
                // daemon-served corpus's extends graph).
                let extends = self
                    .extends_by_spec(id)
                    .into_iter()
                    .find(|e| e.child_spec_id.as_str() == id);
                let cites = self.cites_from_spec(id);
                // Emit tier entries in stable order for constitution specs.
                // The constitution_tiers index stores tier name → resolved rules
                // but does NOT preserve document order, so we re-derive it from
                // the ingest order by sorting tier names as they appeared. Since
                // we only store resolved sets (not raw values), we keep the raw
                // tier value strings separately in an auxiliary ingest-order vec.
                // For `to_aggregates` we reconstruct from the raw stored tiers.
                let tiers: Vec<aggregate::AggTier> = self
                    .constitution_tiers_raw
                    .get(&spec.spec_id)
                    .map(|raw| {
                        raw.iter()
                            .map(|(name, value)| aggregate::AggTier {
                                name: name.clone(),
                                raw_value: value.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                aggregate::SpecAggregate::from_corpus_records(
                    &spec,
                    &rules,
                    &refs,
                    &targets,
                    &deps,
                    &defines,
                    &invariants,
                    extends.as_ref(),
                    &cites,
                    &tiers,
                )
            })
            .collect();

        let mut uses_by_domain: HashMap<SpecId, Vec<(String, String)>> = HashMap::new();
        for edge in &self.edges {
            if edge.kind != EdgeKind::L6(L6EdgeKind::Connects) {
                continue;
            }
            if let EdgePayload::L6(L6EdgePayload::Connects(ref cd)) = edge.payload {
                for nid in [&edge.from, &edge.to] {
                    if let NodeId::Child(ChildNodeId::Component(d, n)) = nid {
                        if *d != cd.domain_id {
                            uses_by_domain
                                .entry(cd.domain_id.clone())
                                .or_default()
                                .push((n.clone(), d.as_str().to_string()));
                        }
                    }
                }
            }
        }
        for v in uses_by_domain.values_mut() {
            v.sort();
            v.dedup();
        }

        let domains = self
            .domains()
            .into_iter()
            .map(|domain| {
                let components = self.components_by_domain(&domain.spec_id);
                let connections = self
                    .connections()
                    .into_iter()
                    .filter(|c| c.domain_id == domain.spec_id)
                    .collect::<Vec<_>>();
                let uses = uses_by_domain
                    .get(&domain.spec_id)
                    .map(|v| v.as_slice())
                    .unwrap_or(&[]);
                let roots = self
                    .domain_roots
                    .get(&domain.spec_id)
                    .map(|v| v.as_slice())
                    .unwrap_or(&[]);
                let enforcements: Vec<aggregate::AggEnforcementRecord> = self
                    .domain_enforcements
                    .get(&domain.spec_id)
                    .map(|recs| {
                        recs.iter()
                            .map(|r| aggregate::AggEnforcementRecord {
                                constitution_id: r.constitution_id.clone(),
                                tier_name: r.tier_name.clone(),
                                certified: r.certified.iter_u32().collect(),
                                pending: r.pending.iter_u32().collect(),
                                waived: r.waived.iter_u32().collect(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                aggregate::DomainAggregate::from_corpus_records(
                    &domain,
                    &components,
                    &connections,
                    uses,
                    roots,
                    enforcements,
                )
            })
            .collect();

        let edge_types = self
            .edge_types()
            .into_iter()
            .map(|et| aggregate::EdgeTypeAggregate::from_corpus_record(&et))
            .collect();

        (specs, domains, edge_types)
    }

    // ─── Stats ───────────────────────────────────────────────────────────────

    pub fn stats(&self) -> CorpusStats {
        CorpusStats {
            spec_count: self.corpus_stats.spec_count,
            specs_by_status: self.corpus_stats.specs_by_status.clone(),
            rule_count: self.corpus_stats.rule_count,
            rules_by_status: self.corpus_stats.rules_by_status.clone(),
            ref_count: self.corpus_stats.ref_count,
            target_count: self.corpus_stats.target_count,
            dep_count: self.corpus_stats.dep_count,
            def_count: self.corpus_stats.def_count,
            inv_count: self.corpus_stats.inv_count,
        }
    }

    // ─── Walk engine (R9) ────────────────────────────────────────────────────
    //
    // The single private breadth-first traversal function over the typed
    // edges. Public traversal wrappers above (`ancestors`, `descendants`,
    // `importers`, …) delegate here per `{walk_engine}` /
    // `invariant.one_walk_engine`.

    /// Multi-seed iterative BFS over the typed graph: all `starts` are
    /// pre-marked visited so revisits across seeds collapse to a single
    /// traversal (single-source callers pass a one-element slice).
    ///
    /// Walks edges of the requested `kinds` in `direction`, optionally bounded
    /// by `depth`. `depth = Some(0)` returns an empty `Vec`. An absent `depth`
    /// means unbounded traversal. Unknown starts (not in `node_by_id`) are
    /// dropped from the seed set per `invariant.unknown_id_safe`. The walk
    /// consumes the pre-sorted `out_adj` / `in_adj` slices so iteration order
    /// is reproducible. Returns NodeIds sorted by natural key per
    /// `invariant.deterministic_order_preserved`.
    pub(crate) fn walk(
        &self,
        starts: &[NodeId],
        kinds: &[EdgeKind],
        direction: Direction,
        depth: Option<usize>,
    ) -> Vec<NodeId> {
        if depth == Some(0) {
            return Vec::new();
        }
        let adj = match direction {
            Direction::Outbound => &self.out_adj,
            Direction::Inbound => &self.in_adj,
        };
        // Pre-marking every known seed as visited collapses N independent
        // single-source BFS sweeps over a cross-citing rule graph into one
        // O(seeds + nodes + edges) pass — without this, callers like
        // cites_walk would revisit shared interior nodes once per seed.
        let mut visited: HashSet<NodeId> = HashSet::new();
        // Queue carries (node_id, hops_from_start).
        let mut queue: Vec<(NodeId, usize)> = Vec::new();
        for start in starts {
            if !self.node_by_id.contains_key(start) {
                continue;
            }
            if visited.insert(start.clone()) {
                queue.push((start.clone(), 0));
            }
        }
        let mut result: Vec<NodeId> = Vec::new();
        let mut head: usize = 0;
        while head < queue.len() {
            // Borrow the queue slot rather than cloning the (NodeId, hops)
            // pair on every step — `NodeId` owns a `SpecId` String inside.
            // The adjacency lookup releases the borrow before we mutate
            // `queue` below, so this side-steps an O(walk-size) clone.
            let hops = queue[head].1;
            head += 1;
            if let Some(limit) = depth {
                if hops >= limit {
                    continue;
                }
            }
            let eidxs: &[usize] = match adj.get(&queue[head - 1].0) {
                Some(v) => v.as_slice(),
                None => continue,
            };
            for &eidx in eidxs {
                let edge = match self.edges.get(eidx) {
                    Some(e) => e,
                    None => continue,
                };
                if !kinds.contains(&edge.kind) {
                    continue;
                }
                let next = match direction {
                    Direction::Outbound => &edge.to,
                    Direction::Inbound => &edge.from,
                };
                if !visited.contains(next) {
                    visited.insert(next.clone());
                    result.push(next.clone());
                    queue.push((next.clone(), hops + 1));
                }
            }
        }
        sort_node_ids(&mut result);
        result
    }

    // ─── Private projection helpers ──────────────────────────────────────────

    fn nodes_for_spec_kind<R, F>(&self, spec_id: &str, kind: NodeKind, project: F) -> Vec<R>
    where
        F: Fn(&NodePayload) -> Option<R>,
    {
        let id = SpecId::new(spec_id);
        self.spec_children
            .get(&(id, kind))
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.nodes.get(i))
                    .filter_map(|n| project(&n.payload))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn edges_for_spec_outbound<R, F>(&self, spec_id: &str, kind: EdgeKind, project: F) -> Vec<R>
    where
        F: Fn(&EdgePayload) -> Option<R>,
    {
        let node_id = NodeId::spec(SpecId::new(spec_id));
        self.out_adj
            .get(&node_id)
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.edges.get(i))
                    .filter(|e| e.kind == kind)
                    .filter_map(|e| project(&e.payload))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Project + filter the `by_kind` index for one `NodeKind` into a sorted
    /// Vec via a payload-shaped match closure. Underpins `search_specs`,
    /// `search_defs`, `specs_by_status_typed`, and `rules_by_status_typed` —
    /// the previous per-method scan loops differed only in the match arm and
    /// sort key.
    fn filter_and_sort_nodes<R, F, C>(&self, kind: NodeKind, project: F, cmp: C) -> Vec<R>
    where
        F: Fn(&NodePayload) -> Option<R>,
        C: FnMut(&R, &R) -> std::cmp::Ordering,
    {
        let mut out = collect_node_payloads(&self.nodes, self.by_kind.get(&kind), project);
        out.sort_by(cmp);
        out
    }

    /// Five-line-or-shorter wrapper helper used by the public spec-shaped
    /// traversal entry points (`descendants`, `importers`, `importees`,
    /// `direct_*`, `*_within`). Constructs the starting `NodeId::Spec`,
    /// delegates to the single {walk_engine}, and projects NodeId::Spec
    /// results back to a sorted `Vec<String>` of spec IDs.
    fn walk_specs(
        &self,
        spec_id: &str,
        kind: EdgeKind,
        direction: Direction,
        depth: Option<usize>,
    ) -> Vec<String> {
        let start = NodeId::spec(SpecId::new(spec_id));
        node_ids_to_spec_strings(&self.walk(&[start], &[kind], direction, depth))
    }

    /// Helper for cites_outbound/cites_inbound: builds one multi-seed
    /// traversal over the spec's rule nodes, then projects reachable Rule
    /// node IDs (minus the original seeds) into sorted "spec.R<n>" labels
    /// per the cites R18 contract. Multi-seed pre-marking collapses what
    /// used to be N independent BFS sweeps into one O(nodes + edges) pass.
    fn cites_walk(&self, spec_id: &str, direction: Direction, depth: i32) -> Vec<String> {
        let rules = self.rules_by_spec(spec_id);
        let seeds: Vec<NodeId> = rules
            .iter()
            .map(|r| NodeId::rule(SpecId::new(spec_id), r.rule_id.get()))
            .collect();
        let seed_set: HashSet<NodeId> = seeds.iter().cloned().collect();
        let limit = if depth <= 0 {
            None
        } else {
            Some(depth as usize)
        };
        let mut out: Vec<String> = self
            .walk(&seeds, &[EdgeKind::L7(L7EdgeKind::Cites)], direction, limit)
            .into_iter()
            .filter(|nid| !seed_set.contains(nid))
            .filter_map(|nid| match nid {
                NodeId::Child(ChildNodeId::Rule(s, r)) => Some(format!("{}.R{}", s.as_str(), r)),
                _ => None,
            })
            .collect();
        out.sort();
        out
    }

    /// Clone the `SpecData` payload out of a `Spec` node. Counts are
    /// authoritative as populated at ingestion time from the underlying
    /// `SpecFile` lengths (see `ingest_spec`); the previous implementation
    /// re-scanned `by_kind`/`out_adj` on every spec read which is O(N) per
    /// lookup and shows up on every Spec-shaped query path.
    fn materialize_spec_data_from_node(&self, node: &Node) -> Option<SpecRecord> {
        match &node.payload {
            NodePayload::L7(L7NodePayload::Spec(s)) => Some(s.clone()),
            _ => None,
        }
    }
}

// ─── Internal helpers: ingestion ─────────────────────────────────────────────

/// Project a spec's mast/3 `Compliance <C>` blocks into the sorted, deduplicated
/// list of constitution spec-ids the spec certifies.
///
/// Both block variants certify their named constitution: an `.mspec`
/// `MspecCertification` (any `certified:` value — `yes` or an explicit rule
/// list) and a `.march` `MarchEnforcement` (a domain that binds a tier). The
/// presence of the block itself is the certification signal; per-rule detail is
/// surfaced separately by `compliance_state`. The legacy `certify-<C>:`
/// extension header path (still used by un-migrated `.march` files) is read
/// independently from `custom_fields` — `governed_specs_for` unions both.
fn certifies_from_compliance(blocks: &[ComplianceBlock]) -> Vec<String> {
    let mut out: Vec<String> = blocks
        .iter()
        .map(|b| b.constitution.clone())
        .filter(|c| !c.is_empty())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Project per-rule `.mspec` compliance states from `MspecCert::PerRule`
/// `Compliance` blocks into a `constitution_id -> MspecComplianceState` map.
///
/// Only the `PerRule` arm contributes — `certified: yes` (`MspecCert::All`)
/// certifies every rule and declares no per-rule pending/waive. `.march`
/// `MarchEnforcement` blocks are ignored (their per-rule states flow through the
/// domain-enforcement path, not the per-spec `compliance_state`). Rule-id sets
/// are sorted and deduplicated for deterministic lookup.
fn mspec_compliance_from_blocks(
    blocks: &[ComplianceBlock],
) -> HashMap<String, MspecComplianceState> {
    // Stage `RuleId`s per constitution across blocks, then seal each set through
    // `RuleIdSet::new` (which sorts+dedups) once at the end. `RuleId` is carried
    // throughout — no `u32` lowering before the single constructor.
    #[derive(Default)]
    struct Acc {
        certified: Vec<RuleId>,
        pending: Vec<RuleId>,
        waived: Vec<RuleId>,
    }
    let mut acc: HashMap<String, Acc> = HashMap::new();
    for block in blocks {
        if block.constitution.is_empty() {
            continue;
        }
        let ComplianceAttr::MspecCertification(MspecCert::PerRule {
            certified,
            pending,
            waived,
        }) = &block.attr
        else {
            continue;
        };
        let entry = acc.entry(block.constitution.clone()).or_default();
        entry.certified.extend(certified.iter().copied());
        entry.pending.extend(pending.iter().copied());
        entry.waived.extend(waived.iter().map(|(r, _)| *r));
    }
    acc.into_iter()
        .map(|(cid, a)| {
            (
                cid,
                MspecComplianceState {
                    certified: RuleIdSet::new(a.certified),
                    pending: RuleIdSet::new(a.pending),
                    waived: RuleIdSet::new(a.waived),
                },
            )
        })
        .collect()
}

fn ingest_spec(c: &mut Corpus<Empty>, id: &SpecId, sf: &SpecFile, file_path: &str) {
    let spec_pos = Pos::default();

    // SpecData payload (count fields populated from the SpecFile lengths;
    // query-time projection trusts these values per
    // `materialize_spec_data_from_node`, so every ingestion path MUST keep
    // them in lock-step with the underlying entity collections to preserve
    // serde byte parity).
    let custom_fields: HashMap<String, String> = sf
        .header_fields
        .iter()
        .filter(|hf| !is_core_header_key(&hf.key))
        .map(|hf| (hf.key.clone(), hf.value.clone()))
        .collect();

    // Per `projection-schema` R2 `spec_type`, `archetype` is a first-class
    // extension header surfaced on the schema-side `Spec.archetype` resolver.
    // We promote it out of `custom_fields` to a dedicated field so the
    // resolver returns a real value without re-walking the map. Empty string
    // when the header is absent.
    let archetype = custom_fields.get("archetype").cloned().unwrap_or_default();

    // Project mast/3 `Compliance <C>` blocks into the governance data plane.
    // The corpus is mid-migration: `.mspec` files now use indented `Compliance`
    // blocks (`certified: yes` / `certified: R1, R2`) while `.march` files still
    // carry legacy `certify-<C>:` headers (read separately via `custom_fields`).
    // `governed_specs_for` unions both sources, so a spec that certifies a
    // constitution via *either* form counts as a certifier. Both block variants
    // certify their constitution: `MspecCertification` (any `certified:` value)
    // and `MarchEnforcement` (a `.march` domain that binds a tier). Sorted and
    // deduplicated for deterministic, fresh-vec output.
    let certifies = certifies_from_compliance(&sf.compliance);

    // Project per-rule `.mspec` compliance states from the `MspecCert::PerRule`
    // blocks (`certified: R1 / pending: R2 / waive: R3 because "..."`). This is
    // the block-derived replacement for the legacy `pending-<C>:` / `waive-<C>:`
    // extension headers that `compliance_state` used to read from `custom_fields`.
    let mspec_compliance = Box::new(mspec_compliance_from_blocks(&sf.compliance));

    // Canonical formatted source text. Pre-rendered at ingest time so the
    // `mast spec read` query path never re-reads the file or re-runs the
    // formatter — the strict data-layer invariant from `cli-schema-client`
    // R1 `schema_is_read_api`.
    let formatted = mast_lang_format::format_spec(sf);

    let spec_data = SpecData {
        spec_id: id.clone(),
        title: sf.spec_title.clone(),
        status: sf.status.clone(),
        version: sf.version.unwrap_or(0),
        file_path: file_path.to_string(),
        rule_count: sf.rules.len(),
        ref_count: sf.references.len(),
        target_count: sf.targets.len(),
        extends_id: sf
            .extends
            .as_ref()
            .map(|c| c.spec_id.clone())
            .unwrap_or_default(),
        dep_count: sf.deps.len(),
        def_count: sf.defines.len(),
        inv_count: sf.invariant_entries.len(),
        custom_fields,
        archetype,
        certifies,
        formatted,
        mspec_compliance,
    };

    let spec_node_id = NodeId::spec(id.clone());
    push_node(
        c,
        Node {
            id: spec_node_id.clone(),
            layer: Layer::L7Spec,
            pos: spec_pos.clone(),
            file_path: file_path.to_string(),
            payload: NodePayload::L7(L7NodePayload::Spec(spec_data)),
        },
    );

    // Constitution tier index: pre-compute resolved rule sets for specs with
    // `kind: constitution` that carry a Tiers block. This lets `tier_rule_set`
    // answer O(1) without re-reading the source file or re-running the formatter
    // per `cli-schema-client` R1 `schema_is_read_api`.
    //
    // Two parallel indices are maintained:
    //   - `constitution_tiers`: name → resolved HashSet<u32> for O(1) lookup
    //   - `constitution_tiers_raw`: document-order Vec<(name, raw_value)> for
    //     the aggregate round-trip path (`to_aggregates`/`from_aggregates`)
    if SpecKind::from_spec(&sf.header_fields) == SpecKind::Constitution {
        if let Some(tiers_block) = &sf.tiers {
            let all_rule_ids: HashSet<u32> = sf.rules.iter().map(|r| r.rule_id.get()).collect();
            let mut tier_map: HashMap<String, HashSet<u32>> = HashMap::new();
            let mut tier_raw: Vec<(String, String)> = Vec::new();
            let mut preceding: Vec<(String, HashSet<u32>)> = Vec::new();
            for te in &tiers_block.entries {
                let resolved = resolve_tier_value_structured(&te.value, &preceding, &all_rule_ids);
                preceding.push((te.name.clone(), resolved.clone()));
                tier_raw.push((te.name.clone(), te.value.to_source_string()));
                tier_map.insert(te.name.clone(), resolved);
            }
            c.constitution_tiers.insert(id.clone(), tier_map);
            c.constitution_tiers_raw.insert(id.clone(), tier_raw);
        }
    }

    // Rules + their citations.
    for rule in &sf.rules {
        let (normative_prefixes, normative_prefix) = rule_normative_prefixes_and_prefix(rule);
        let rr = RuleData {
            rule_id: rule.rule_id,
            spec_id: id.clone(),
            status: rule.rule_status.clone(),
            constraint_count: rule.constraints.len(),
            normative_prefix,
            normative_prefixes,
        };
        let rule_node_id = NodeId::rule(id.clone(), rule.rule_id.get());
        push_node(
            c,
            Node {
                id: rule_node_id.clone(),
                layer: Layer::L7Spec,
                pos: spec_pos.clone(),
                file_path: file_path.to_string(),
                payload: NodePayload::L7(L7NodePayload::Rule(rr)),
            },
        );

        let rule_label = format!("{}:R{}", id, rule.rule_id);
        collect_citations(&rule.given, &rule_label, &mut c.citation_index);
        collect_citations(&rule.when, &rule_label, &mut c.citation_index);
        collect_citations(&rule.then, &rule_label, &mut c.citation_index);

        for cite_entry in &rule.cites {
            let target_spec_id = SpecId::from(cite_entry.spec_id.as_str());
            let target_rule_id = RuleId::new(cite_entry.rule_id);
            // Discriminate a rule cite (`spec.R<n>`) from an invariant cite
            // (`spec.I<n>.name`). The invariant variant keys the cite index by
            // `spec.I<n>.name` and skips the rule-node Cites edge so it does
            // not leave a dangling `spec.R<n>` rule edge (mast/3 4c read
            // surface). A bare `spec.I<n>` (name: None) is rejected by the
            // linter (F12); the store tolerates it by indexing under a
            // name-less invariant key.
            let target_kind = match &cite_entry.target {
                CiteTarget::Rule => CiteTargetKind::Rule,
                CiteTarget::Invariant { name } => CiteTargetKind::Invariant {
                    name: name.clone().unwrap_or_default(),
                },
            };
            let record = CiteData {
                citing_spec_id: id.clone(),
                citing_rule_id: rule.rule_id,
                target_spec_id: target_spec_id.clone(),
                target_rule_id,
                target_kind: target_kind.clone(),
                pos: cite_entry.pos.clone(),
            };
            let citing_key = format!("{}.R{}", id, rule.rule_id.get());
            c.cites_by_rule_idx
                .entry(citing_key)
                .or_default()
                .push(record.clone());
            let target_key = cite_target_key(&cite_entry.spec_id, cite_entry.rule_id, &target_kind);
            c.rule_cited_by_idx
                .entry(target_key)
                .or_default()
                .push(record.clone());

            // Cites edge: from citing rule to target rule. Only rule targets
            // get an edge — an invariant target is not a rule node, so emitting
            // a `NodeId::rule` edge for it would leave a dangling `spec.R<n>`
            // entry the citation walk would surface as a phantom rule label.
            // The target Rule node may not exist (cross-spec citation to an
            // unknown rule); the walk engine tolerates dangling targets via the
            // `node_by_id.contains_key(start)` guard for the start, while
            // adjacency entries for unknown targets are harmless because no
            // future lookup will visit them.
            if matches!(target_kind, CiteTargetKind::Rule) {
                let target_node_id = NodeId::rule(target_spec_id, cite_entry.rule_id);
                push_edge(
                    c,
                    Edge {
                        from: rule_node_id.clone(),
                        to: target_node_id,
                        kind: EdgeKind::L7(L7EdgeKind::Cites),
                        layer: Layer::L7Spec,
                        pos: cite_entry.pos.clone(),
                        file_path: file_path.to_string(),
                        payload: EdgePayload::L7(L7EdgePayload::Cites(record)),
                    },
                );
            }
        }
    }

    // References — Spec → FileRef edge. The FileRefPath constructor rejects
    // .mspec/.march/.mtypes paths (lint already surfaced the error); we skip
    // silently here so a lint failure doesn't abort corpus construction.
    for ref_entry in &sf.references {
        let raw_path = file_ref_path(&ref_entry.file_ref).to_string();
        let Ok(frp) = FileRefPath::new(raw_path.clone()) else {
            continue;
        };
        let fileref_node_id = NodeId::file_ref(frp.clone());
        if !c.node_by_id.contains_key(&fileref_node_id) {
            push_node(
                c,
                Node {
                    id: fileref_node_id.clone(),
                    layer: Layer::L7Spec,
                    pos: spec_pos.clone(),
                    file_path: raw_path.clone(),
                    payload: NodePayload::L7(L7NodePayload::FileRef(FileRefData {
                        file_path: raw_path.clone(),
                    })),
                },
            );
        }
        push_edge(
            c,
            Edge {
                from: spec_node_id.clone(),
                to: fileref_node_id,
                kind: EdgeKind::L7(L7EdgeKind::References),
                layer: Layer::L7Spec,
                pos: spec_pos.clone(),
                file_path: file_path.to_string(),
                payload: EdgePayload::L7(L7EdgePayload::References(FileLinkData {
                    symbol: ref_entry.symbol.clone(),
                    method: ref_entry.method.clone(),
                    anchor_kind: ref_entry.anchor_kind,
                })),
            },
        );
        index_append_unique_specid(&mut c.file_index, &raw_path, id.clone());
        index_append_unique_specid(&mut c.symbol_index, &ref_entry.symbol, id.clone());
    }

    // Targets — Spec → FileRef edge (same structure; distinct index entries).
    for tgt in &sf.targets {
        let raw_path = file_ref_path(&tgt.file_ref).to_string();
        let Ok(frp) = FileRefPath::new(raw_path.clone()) else {
            continue;
        };
        let fileref_node_id = NodeId::file_ref(frp.clone());
        if !c.node_by_id.contains_key(&fileref_node_id) {
            push_node(
                c,
                Node {
                    id: fileref_node_id.clone(),
                    layer: Layer::L7Spec,
                    pos: spec_pos.clone(),
                    file_path: raw_path.clone(),
                    payload: NodePayload::L7(L7NodePayload::FileRef(FileRefData {
                        file_path: raw_path.clone(),
                    })),
                },
            );
        }
        push_edge(
            c,
            Edge {
                from: spec_node_id.clone(),
                to: fileref_node_id,
                kind: EdgeKind::L7(L7EdgeKind::Targets),
                layer: Layer::L7Spec,
                pos: spec_pos.clone(),
                file_path: file_path.to_string(),
                payload: EdgePayload::L7(L7EdgePayload::Targets(FileLinkData {
                    symbol: tgt.symbol.clone(),
                    method: tgt.method.clone(),
                    anchor_kind: tgt.anchor_kind,
                })),
            },
        );
        index_append_unique_specid(&mut c.file_index, &raw_path, id.clone());
        index_append_unique_specid(&mut c.target_file_index, &raw_path, id.clone());
        index_append_unique_specid(&mut c.symbol_index, &tgt.symbol, id.clone());
    }

    // Dependencies — edge from importer to imported spec.
    for dep in &sf.deps {
        let dr = DepData {
            importer_spec_id: id.clone(),
            imported_spec_id: dep.spec_id.clone(),
            min_version: dep.min_version,
        };
        push_edge(
            c,
            Edge {
                from: spec_node_id.clone(),
                to: NodeId::spec(dep.spec_id.clone()),
                kind: EdgeKind::L7(L7EdgeKind::DependsOn),
                layer: Layer::L7Spec,
                pos: spec_pos.clone(),
                file_path: file_path.to_string(),
                payload: EdgePayload::L7(L7EdgePayload::DependsOn(dr)),
            },
        );
    }

    // Defines.
    let exported = exported_names(sf);
    for def in &sf.defines {
        let dr = DefineData {
            name: def.name.clone(),
            value: def.value.clone(),
            spec_id: id.clone(),
            exported: exported.contains(&def.name),
            pos: def.pos.clone(),
        };
        push_node(
            c,
            Node {
                id: NodeId::define(id.clone(), def.name.clone()),
                layer: Layer::L7Spec,
                pos: def.pos.clone(),
                file_path: file_path.to_string(),
                payload: NodePayload::L7(L7NodePayload::Define(dr)),
            },
        );
    }

    // Invariants project from the mast/3 rules-section `Invariant I<n>` entries
    // (`sf.invariant_entries`). `NodeId::invariant` keys on the ordinal so
    // `all_invs` / `invs_by_spec` return a stable order.
    for (i, inv) in sf.invariant_entries.iter().enumerate() {
        let ordinal = i;
        let ir = InvariantData {
            ordinal,
            spec_id: id.clone(),
            text: render_segments(&inv.text),
            inv_id: inv.id.n,
            name: inv.id.name.clone(),
            status: inv.status.clone(),
            pos: inv.pos.clone(),
        };
        push_node(
            c,
            Node {
                id: NodeId::invariant(id.clone(), ordinal),
                layer: Layer::L7Spec,
                pos: inv.pos.clone(),
                file_path: file_path.to_string(),
                payload: NodePayload::L7(L7NodePayload::Invariant(ir)),
            },
        );
    }

    // Extends.
    if let Some(clause) = sf.extends.as_ref().filter(|c| !c.spec_id.is_empty()) {
        let er = ExtData {
            child_spec_id: id.clone(),
            parent_spec_id: clause.spec_id.clone(),
        };
        push_edge(
            c,
            Edge {
                from: spec_node_id.clone(),
                to: NodeId::spec(clause.spec_id.clone()),
                kind: EdgeKind::L7(L7EdgeKind::Extends),
                layer: Layer::L7Spec,
                pos: spec_pos.clone(),
                file_path: file_path.to_string(),
                payload: EdgePayload::L7(L7EdgePayload::Extends(er)),
            },
        );
    }
}

// ─── Internal helpers: L6 ingestion (lang-march R13) ─────────────────────────

/// Project an L6 `Arch<Linked>` into the corpus: emits the Domain node,
/// every Component node, every Connection node + Connects edge, and every
/// resolved `expose:` Exposes edge. All emitted Nodes and Edges carry
/// `Layer::L6Arch`. Cross-domain component targets are resolved from the
/// arch's `uses` clauses so `composes`, `connects`, and `exposes` edges
/// point at the imported component's home domain.
fn ingest_arch(c: &mut Corpus<Empty>, arch: &lint_types::Arch<lint_types::Linked>) {
    let domain_id = arch.spec_id.clone();
    let file_path = arch.path.clone();
    let mf = &arch.mf;
    let domain_pos = mf.pos.clone();

    // ── Domain node ─────────────────────────────────────────────────────
    let title = header_value_str(&mf.header_fields, "title").to_string();
    let status = Lifecycle::from_literal(header_value_str(&mf.header_fields, "status"));
    let version: u32 = header_value_str(&mf.header_fields, "version")
        .parse()
        .unwrap_or(0);
    // Canonical formatted source text for this `.march` file. Symmetric
    // with `SpecData.formatted` per the strict data-layer invariant: the
    // formatter runs once at ingest, the schema bridge consumes the
    // string, and no query path re-reads the file from disk.
    let formatted = mast_lang_format::format(&mast_lang_ast::Ast::March(mf.clone()));

    let domain_data = DomainData {
        spec_id: domain_id.clone(),
        title,
        status,
        version,
        file_path: file_path.clone(),
        component_count: mf.components.len(),
        edge_count: mf.edges.len(),
        formatted,
    };
    let domain_node_id = NodeId::domain(domain_id.clone());
    push_node(
        c,
        Node {
            id: domain_node_id.clone(),
            layer: Layer::L6Arch,
            pos: domain_pos.clone(),
            file_path: file_path.clone(),
            payload: NodePayload::L6(L6NodePayload::Domain(domain_data)),
        },
    );

    // ── Domain `uses` index ──────────────────────────────────────────────
    // Record the declared `uses { component:X } from <domain>` imports so
    // `domain_imports` / `domain_importers` can surface them to projections.
    // Only `component:` entries participate in cross-domain component wiring.
    {
        let mut imports: Vec<DomainImport> = mf
            .uses
            .iter()
            .flat_map(|u| {
                let from = SpecId::new(&u.from);
                u.entries.iter().filter_map(move |e| {
                    if e.kind == mast_lang_ast::UsesKind::Component {
                        Some(DomainImport {
                            source_domain: from.clone(),
                            component: e.name.clone(),
                        })
                    } else {
                        None
                    }
                })
            })
            .collect();
        imports.sort_by(|a, b| {
            a.source_domain
                .cmp(&b.source_domain)
                .then_with(|| a.component.cmp(&b.component))
        });
        imports.dedup();
        if !imports.is_empty() {
            c.domain_uses.insert(domain_id.clone(), imports);
        }
    }

    // ── Domain roots index ───────────────────────────────────────────────
    // Collect every `roots:` header value in document order. Multiple
    // `roots:` lines are allowed per gov-domain-enforcement R3
    // `multiple_roots`; `header_value_str` only returns the first, so
    // we walk the full `header_fields` Vec here.
    {
        let mut roots: Vec<String> = mf
            .header_fields
            .iter()
            .filter(|hf| hf.key == "roots")
            .map(|hf| hf.value.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
        if !roots.is_empty() {
            roots.sort();
            c.domain_roots.insert(domain_id.clone(), roots);
        }
    }

    // ── Domain enforcement records ──────────────────────────────────────
    // Build enforcement records from the mast/3 `Compliance <C>` block
    // (`mf.compliance`, the `MarchEnforcement` variant) — the same source the
    // lint-layer GovernanceIndex reads. The legacy `enforces:` /
    // `certify-/pending-/waive-` header sourcing was removed in the corpus
    // migration. At ingest time, `constitution_tiers` is already populated (L7
    // specs are processed first in sorted order), enabling pending derivation.
    {
        let mut records: Vec<DomainEnforcementRecord> = Vec::new();
        for block in &mf.compliance {
            let Some(view) = block.as_march_enforcement() else {
                continue;
            };
            let constitution_id = view.constitution_id.to_string();
            let tier_name = view.tier.to_string();
            let const_id = SpecId::new(&constitution_id);

            // Single shared block → rule-id-set projection (lang-ast). `RuleId`
            // is carried through; lower to `u32` only for the local set algebra.
            let sets = view.rule_id_sets();
            let certified: HashSet<u32> = sets.certified.iter_u32().collect();
            let pending_explicit: HashSet<u32> = sets.pending.iter_u32().collect();
            let waived: HashSet<u32> = sets.waived.iter_u32().collect();

            // Compute pending = tier_rules - certified - waived when no explicit
            // pending was declared, consistent with GovernanceIndex behavior.
            let tier_rules: HashSet<u32> = c
                .constitution_tiers
                .get(&const_id)
                .and_then(|tm| tm.get(tier_name.as_str()))
                .cloned()
                .unwrap_or_default();
            let effective_pending: HashSet<u32> = if pending_explicit.is_empty() {
                tier_rules
                    .iter()
                    .filter(|r| !certified.contains(r) && !waived.contains(r))
                    .copied()
                    .collect()
            } else {
                pending_explicit
            };

            // `RuleIdSet::new` sorts+dedups, so the wire array stays sorted.
            records.push(DomainEnforcementRecord {
                constitution_id,
                tier_name,
                certified: certified.into_iter().collect(),
                pending: effective_pending.into_iter().collect(),
                waived: waived.into_iter().collect(),
            });
        }
        if !records.is_empty() {
            c.domain_enforcements.insert(domain_id.clone(), records);
        }
    }

    // ── Component nodes ─────────────────────────────────────────────────
    for component in &mf.components {
        let comp_data = ComponentData {
            domain_id: domain_id.clone(),
            name: component.name.clone(),
            component_kind: component.component_kind.as_str().to_string(),
            extends: component.extends.clone(),
            ports: component.ports.clone(),
            exposes: component.exposes.clone(),
            file_path: file_path.clone(),
        };
        push_node(
            c,
            Node {
                id: NodeId::component(domain_id.clone(), component.name.clone()),
                layer: Layer::L6Arch,
                pos: component.pos.clone(),
                file_path: file_path.clone(),
                payload: NodePayload::L6(L6NodePayload::Component(comp_data)),
            },
        );
    }

    // Build imported-component-name → (target_domain, target_component_name)
    // directly from the AST uses blocks. Shared by Composes, Connects, and
    // Exposes emission so imported targets resolve to their home domain.
    let cross_domain_target: HashMap<String, (SpecId, String)> = mf
        .uses
        .iter()
        .flat_map(|u| {
            let from = SpecId::new(&u.from);
            u.entries.iter().filter_map(move |e| {
                if e.kind == mast_lang_ast::UsesKind::Component {
                    Some((e.name.clone(), (from.clone(), e.name.clone())))
                } else {
                    None
                }
            })
        })
        .collect();

    let local_components: HashSet<String> = mf.components.iter().map(|c| c.name.clone()).collect();

    let resolve_target = |name: &str| -> (SpecId, String) {
        cross_domain_target
            .get(name)
            .map(|(d, c)| (d.clone(), c.clone()))
            .unwrap_or_else(|| (domain_id.clone(), name.to_string()))
    };

    // Emit Composes edges for each component with a composes: attribute.
    for component in &mf.components {
        for composed_ref in &component.composes {
            let composed_name = composed_ref.as_str();
            let exists_locally = mf.components.iter().any(|c| c.name == composed_name);
            let imported = mf.uses.iter().any(|u| {
                u.entries.iter().any(|e| {
                    e.kind == mast_lang_ast::UsesKind::Component && e.name == composed_name
                })
            });
            if exists_locally || imported {
                let composes_data = ComposesData {
                    domain_id: domain_id.clone(),
                    composing_component: component.name.clone(),
                    composed_component: composed_name.to_string(),
                    file_path: file_path.clone(),
                };
                let (to_domain, to_comp) = resolve_target(composed_name);
                push_edge(
                    c,
                    Edge {
                        from: NodeId::component(domain_id.clone(), component.name.clone()),
                        to: NodeId::component(to_domain, to_comp),
                        kind: EdgeKind::L6(L6EdgeKind::Composes),
                        layer: Layer::L6Arch,
                        pos: component.pos.clone(),
                        file_path: file_path.clone(),
                        payload: EdgePayload::L6(L6EdgePayload::Composes(composes_data)),
                    },
                );
            }
        }
    }

    // ── Connection nodes + Connects edges ──────────────────────────────
    for edge_decl in &mf.edges {
        let conn_data = ConnectionData {
            domain_id: domain_id.clone(),
            id: edge_decl.id.clone(),
            from: edge_decl.from.clone(),
            to: edge_decl.to.clone(),
            edge_type: edge_decl.edge_type.clone(),
            file_path: file_path.clone(),
            debt: edge_decl
                .debt
                .iter()
                .map(|d| ConnectionDebt {
                    kind: d.kind.as_str().to_string(),
                    status: d.status.as_str().to_string(),
                })
                .collect(),
            has_reason: edge_decl.reason.is_some(),
        };
        push_node(
            c,
            Node {
                id: NodeId::connection(domain_id.clone(), edge_decl.id.clone()),
                layer: Layer::L6Arch,
                pos: edge_decl.pos.clone(),
                file_path: file_path.clone(),
                payload: NodePayload::L6(L6NodePayload::Connection(conn_data.clone())),
            },
        );
        let (from_domain, from_comp) = resolve_target(&edge_decl.from);
        let (to_domain, to_comp) = resolve_target(&edge_decl.to);
        push_edge(
            c,
            Edge {
                from: NodeId::component(from_domain, from_comp),
                to: NodeId::component(to_domain, to_comp),
                kind: EdgeKind::L6(L6EdgeKind::Connects),
                layer: Layer::L6Arch,
                pos: edge_decl.pos.clone(),
                file_path: file_path.clone(),
                payload: EdgePayload::L6(L6EdgePayload::Connects(conn_data)),
            },
        );
    }

    // ── Exposes edges ───────────────────────────────────────────────────
    //
    // Two cases per R13 `exposes_emission`:
    //   1. Local same-domain: `expose: OtherComponent.port` where
    //      OtherComponent is in `mf.components`.
    //   2. Cross-domain: `expose: ImportedComponent.port` where the first
    //      segment matches a `uses { component:X, ... } from <domain>`
    //      entry; Wave B2's resolver has materialized a `CrossLayerLink`
    //      whose `alias` IS the imported component name and whose
    //      `target_kind = Component(target_domain, ImportedComponent)`.
    //
    // Unresolved cross-domain entries (flagged by Wave B2 as
    // `uses/*` findings or undeclared-import errors) produce no Edge here.

    for component in &mf.components {
        for raw in &component.exposes {
            let segments: Vec<&str> = raw.split('.').collect();
            if segments.iter().any(|s| s.is_empty()) || segments.is_empty() {
                continue;
            }
            // Cross-domain: first segment names an imported component.
            if let Some((target_domain, target_comp)) = cross_domain_target.get(segments[0]) {
                if segments.len() >= 2 {
                    let port = segments.get(1).map(|s| s.to_string()).unwrap_or_default();
                    push_edge(
                        c,
                        Edge {
                            from: NodeId::component(domain_id.clone(), component.name.clone()),
                            to: NodeId::component(target_domain.clone(), target_comp.clone()),
                            kind: EdgeKind::L6(L6EdgeKind::Exposes),
                            layer: Layer::L6Arch,
                            pos: component.pos.clone(),
                            file_path: file_path.clone(),
                            payload: EdgePayload::L6(L6EdgePayload::Exposes(ExposeData {
                                domain_id: target_domain.clone(),
                                component: target_comp.clone(),
                                port,
                                file_path: file_path.clone(),
                            })),
                        },
                    );
                }
                continue;
            }
            // Local same-domain: `expose: OtherComponent.port`.
            if segments.len() >= 2 {
                let comp_name = segments[0].to_string();
                let port_name = segments[1].to_string();
                if local_components.contains(&comp_name) {
                    let target_comp = mf.components.iter().find(|c| c.name == comp_name);
                    let port_known = target_comp
                        .map(|t| t.ports.iter().any(|p| p == &port_name))
                        .unwrap_or(false);
                    if port_known {
                        push_edge(
                            c,
                            Edge {
                                from: NodeId::component(domain_id.clone(), component.name.clone()),
                                to: NodeId::component(domain_id.clone(), comp_name.clone()),
                                kind: EdgeKind::L6(L6EdgeKind::Exposes),
                                layer: Layer::L6Arch,
                                pos: component.pos.clone(),
                                file_path: file_path.clone(),
                                payload: EdgePayload::L6(L6EdgePayload::Exposes(ExposeData {
                                    domain_id: domain_id.clone(),
                                    component: comp_name,
                                    port: port_name,
                                    file_path: file_path.clone(),
                                })),
                            },
                        );
                    }
                }
            }
        }
    }
}

/// Project an L5 `Vocab<Linked>` into the corpus: emits one EdgeType node
/// per `EdgeTypeDecl` in the vocab's `.mtypes` file. EdgeType ids are
/// project-global (no domain context).
fn ingest_vocab(c: &mut Corpus<Empty>, vocab: &lint_types::Vocab<lint_types::Linked>) {
    let file_path = vocab.path.clone();

    // ── Vocab file index (BUGFIX-1) ──────────────────────────────────────────
    // Record (file_path, formatted_text) keyed by vocab spec_id so that
    // `vocab_file_by_id` can resolve a `.mtypes` file by id without going
    // through `spec_by_id` (which indexes only `.mspec` NodeId::spec nodes).
    let formatted = mast_lang_format::format(&mast_lang_ast::Ast::MarchTypes(vocab.mf.clone()));
    c.vocab_file_index
        .insert(vocab.spec_id.clone(), (file_path.clone(), formatted));

    for et in &vocab.mf.edge_types {
        let payload = EdgeTypeData {
            name: et.name.clone(),
            attrs: et.attrs.clone(),
            file_path: file_path.clone(),
        };
        push_node(
            c,
            Node {
                id: NodeId::edge_type(et.name.clone()),
                layer: Layer::L6Arch,
                pos: et.pos.clone(),
                file_path: file_path.clone(),
                payload: NodePayload::L6(L6NodePayload::EdgeType(payload)),
            },
        );
    }
    for ct in &vocab.mf.component_types {
        let description = ct
            .attrs
            .iter()
            .find(|(k, _)| k == "description")
            .map(|(_, v)| v.clone());
        let payload = ComponentTypeData {
            name: ct.name.as_str().to_string(),
            description,
            file_path: file_path.clone(),
        };
        push_node(
            c,
            Node {
                id: NodeId::component_type(ct.name.as_str().to_string()),
                layer: Layer::L6Arch,
                pos: ct.pos.clone(),
                file_path: file_path.clone(),
                payload: NodePayload::L6(L6NodePayload::ComponentType(payload)),
            },
        );
    }
}

// ─── Internal helpers: aggregate ingestion (from_aggregates) ─────────────────

/// Build the corpus graph nodes and edges from a `SpecAggregate`.
/// Mirrors `ingest_spec` but takes pre-built aggregate data instead of AST.
/// `citation_index` (inline placeholder citations) is NOT reconstructed here
/// because the rule text segments are not stored in the aggregate.
fn ingest_from_spec_agg(c: &mut Corpus<Empty>, agg: &aggregate::SpecAggregate) {
    let id = &agg.spec_id;
    let file_path = &agg.file_path;
    let pos = Pos::default();

    let spec_data = SpecData {
        spec_id: id.clone(),
        title: agg.title.clone(),
        status: Lifecycle::from_literal(&agg.status),
        version: agg.version,
        file_path: file_path.clone(),
        rule_count: agg.rules.len(),
        ref_count: agg.refs.len(),
        target_count: agg.targets.len(),
        extends_id: agg
            .extends
            .as_ref()
            .map(|e| e.parent_spec_id.clone())
            .unwrap_or_default(),
        dep_count: agg.deps.len(),
        def_count: agg.defines.len(),
        inv_count: agg.invariants.len(),
        custom_fields: agg.custom_fields.clone(),
        archetype: agg.archetype.clone(),
        certifies: agg.certifies.clone(),
        formatted: agg.formatted.clone(),
        // The persistence aggregate does not yet carry per-rule `.mspec`
        // compliance states; the DB-reconstruction path leaves this empty until
        // `SpecAggregate` is extended (no corpus `.mspec` declares pending/waive
        // today, so the projection is latent). The live `from_specs` path
        // populates it from `MspecCert::PerRule` blocks.
        mspec_compliance: Box::new(HashMap::new()),
    };

    let spec_node_id = NodeId::spec(id.clone());
    push_node(
        c,
        Node {
            id: spec_node_id.clone(),
            layer: Layer::L7Spec,
            pos: pos.clone(),
            file_path: file_path.clone(),
            payload: NodePayload::L7(L7NodePayload::Spec(spec_data)),
        },
    );

    // Rules.
    for rule in &agg.rules {
        let rule_id = RuleId::new(rule.rule_id);
        let rr = RuleData {
            rule_id,
            spec_id: id.clone(),
            status: Lifecycle::from_literal(&rule.status),
            constraint_count: rule.constraint_count,
            normative_prefix: rule.normative_prefix.clone(),
            normative_prefixes: rule.normative_prefixes.clone(),
        };
        let rule_node_id = NodeId::rule(id.clone(), rule.rule_id);
        push_node(
            c,
            Node {
                id: rule_node_id,
                layer: Layer::L7Spec,
                pos: pos.clone(),
                file_path: file_path.clone(),
                payload: NodePayload::L7(L7NodePayload::Rule(rr)),
            },
        );
    }

    // Cite records and edges (from flat top-level cites list). Mirrors the
    // `ingest_spec` path: invariant cites (`target_invariant_name: Some`) key
    // under `spec.I<n>.name` and skip the rule-node edge (mast/3 4c).
    for cite in &agg.cites {
        let target_spec_id = cite.target_spec_id.clone();
        let target_rule_id = RuleId::new(cite.target_rule_id);
        let citing_rule_id = RuleId::new(cite.citing_rule_id);
        let target_kind = match &cite.target_invariant_name {
            None => CiteTargetKind::Rule,
            Some(name) => CiteTargetKind::Invariant { name: name.clone() },
        };
        let record = CiteData {
            citing_spec_id: id.clone(),
            citing_rule_id,
            target_spec_id: target_spec_id.clone(),
            target_rule_id,
            target_kind: target_kind.clone(),
            pos: pos.clone(),
        };
        let citing_key = format!("{}.R{}", id, cite.citing_rule_id);
        c.cites_by_rule_idx
            .entry(citing_key)
            .or_default()
            .push(record.clone());
        let target_key = cite_target_key(
            cite.target_spec_id.as_str(),
            cite.target_rule_id,
            &target_kind,
        );
        c.rule_cited_by_idx
            .entry(target_key)
            .or_default()
            .push(record.clone());

        if matches!(target_kind, CiteTargetKind::Rule) {
            let citing_node_id = NodeId::rule(id.clone(), cite.citing_rule_id);
            let target_node_id = NodeId::rule(target_spec_id, cite.target_rule_id);
            push_edge(
                c,
                Edge {
                    from: citing_node_id,
                    to: target_node_id,
                    kind: EdgeKind::L7(L7EdgeKind::Cites),
                    layer: Layer::L7Spec,
                    pos: pos.clone(),
                    file_path: file_path.clone(),
                    payload: EdgePayload::L7(L7EdgePayload::Cites(record)),
                },
            );
        }
    }

    // References — Spec → FileRef edges.
    for rf_agg in &agg.refs {
        let Ok(frp) = FileRefPath::new(rf_agg.file_path.clone()) else {
            continue;
        };
        let fileref_node_id = NodeId::file_ref(frp);
        if !c.node_by_id.contains_key(&fileref_node_id) {
            push_node(
                c,
                Node {
                    id: fileref_node_id.clone(),
                    layer: Layer::L7Spec,
                    pos: pos.clone(),
                    file_path: rf_agg.file_path.clone(),
                    payload: NodePayload::L7(L7NodePayload::FileRef(FileRefData {
                        file_path: rf_agg.file_path.clone(),
                    })),
                },
            );
        }
        push_edge(
            c,
            Edge {
                from: spec_node_id.clone(),
                to: fileref_node_id,
                kind: EdgeKind::L7(L7EdgeKind::References),
                layer: Layer::L7Spec,
                pos: pos.clone(),
                file_path: file_path.clone(),
                payload: EdgePayload::L7(L7EdgePayload::References(FileLinkData {
                    symbol: rf_agg.symbol.clone(),
                    method: rf_agg.method.clone(),
                    anchor_kind: rf_agg.anchor_kind,
                })),
            },
        );
        index_append_unique_specid(&mut c.file_index, &rf_agg.file_path, id.clone());
        index_append_unique_specid(&mut c.symbol_index, &rf_agg.symbol, id.clone());
    }

    // Targets — Spec → FileRef edges.
    for tgt in &agg.targets {
        let Ok(frp) = FileRefPath::new(tgt.file_path.clone()) else {
            continue;
        };
        let fileref_node_id = NodeId::file_ref(frp);
        if !c.node_by_id.contains_key(&fileref_node_id) {
            push_node(
                c,
                Node {
                    id: fileref_node_id.clone(),
                    layer: Layer::L7Spec,
                    pos: pos.clone(),
                    file_path: tgt.file_path.clone(),
                    payload: NodePayload::L7(L7NodePayload::FileRef(FileRefData {
                        file_path: tgt.file_path.clone(),
                    })),
                },
            );
        }
        push_edge(
            c,
            Edge {
                from: spec_node_id.clone(),
                to: fileref_node_id,
                kind: EdgeKind::L7(L7EdgeKind::Targets),
                layer: Layer::L7Spec,
                pos: pos.clone(),
                file_path: file_path.clone(),
                payload: EdgePayload::L7(L7EdgePayload::Targets(FileLinkData {
                    symbol: tgt.symbol.clone(),
                    method: tgt.method.clone(),
                    anchor_kind: tgt.anchor_kind,
                })),
            },
        );
        index_append_unique_specid(&mut c.file_index, &tgt.file_path, id.clone());
        index_append_unique_specid(&mut c.target_file_index, &tgt.file_path, id.clone());
        index_append_unique_specid(&mut c.symbol_index, &tgt.symbol, id.clone());
    }

    // Dependencies.
    for dep in &agg.deps {
        let dr = DepData {
            importer_spec_id: id.clone(),
            imported_spec_id: dep.imported_spec_id.clone(),
            min_version: dep.min_version.unwrap_or(0),
        };
        push_edge(
            c,
            Edge {
                from: spec_node_id.clone(),
                to: NodeId::spec(dep.imported_spec_id.clone()),
                kind: EdgeKind::L7(L7EdgeKind::DependsOn),
                layer: Layer::L7Spec,
                pos: pos.clone(),
                file_path: file_path.clone(),
                payload: EdgePayload::L7(L7EdgePayload::DependsOn(dr)),
            },
        );
    }

    // Defines.
    for def in &agg.defines {
        let dr = DefineData {
            name: def.name.clone(),
            value: def.value.clone(),
            spec_id: id.clone(),
            exported: def.exported,
            pos: pos.clone(),
        };
        push_node(
            c,
            Node {
                id: NodeId::define(id.clone(), def.name.clone()),
                layer: Layer::L7Spec,
                pos: pos.clone(),
                file_path: file_path.clone(),
                payload: NodePayload::L7(L7NodePayload::Define(dr)),
            },
        );
    }

    // Invariants.
    for inv in &agg.invariants {
        let ir = InvariantData {
            ordinal: inv.ordinal,
            spec_id: id.clone(),
            text: inv.text.clone(),
            inv_id: inv.inv_id,
            name: inv.name.clone(),
            status: if inv.status.is_empty() {
                Lifecycle::Unset
            } else {
                Lifecycle::from_literal(&inv.status)
            },
            pos: pos.clone(),
        };
        push_node(
            c,
            Node {
                id: NodeId::invariant(id.clone(), inv.ordinal),
                layer: Layer::L7Spec,
                pos: pos.clone(),
                file_path: file_path.clone(),
                payload: NodePayload::L7(L7NodePayload::Invariant(ir)),
            },
        );
    }

    // Extends edge.
    if let Some(ext) = &agg.extends {
        let er = ExtData {
            child_spec_id: id.clone(),
            parent_spec_id: ext.parent_spec_id.clone(),
        };
        push_edge(
            c,
            Edge {
                from: spec_node_id.clone(),
                to: NodeId::spec(ext.parent_spec_id.clone()),
                kind: EdgeKind::L7(L7EdgeKind::Extends),
                layer: Layer::L7Spec,
                pos: pos.clone(),
                file_path: file_path.clone(),
                payload: EdgePayload::L7(L7EdgePayload::Extends(er)),
            },
        );
    }

    // Constitution tier index: reconstruct from the aggregate's tier entries.
    // Non-empty only for constitution specs that carried a Tiers block.
    if !agg.tiers.is_empty() {
        let all_rule_ids: HashSet<u32> = agg.rules.iter().map(|r| r.rule_id).collect();
        let mut tier_map: HashMap<String, HashSet<u32>> = HashMap::new();
        let mut tier_raw: Vec<(String, String)> = Vec::new();
        let mut preceding: Vec<(String, HashSet<u32>)> = Vec::new();
        for at in &agg.tiers {
            let resolved = resolve_tier_value_rules(&at.raw_value, &preceding, &all_rule_ids);
            preceding.push((at.name.clone(), resolved.clone()));
            tier_raw.push((at.name.clone(), at.raw_value.clone()));
            tier_map.insert(at.name.clone(), resolved);
        }
        c.constitution_tiers.insert(id.clone(), tier_map);
        c.constitution_tiers_raw.insert(id.clone(), tier_raw);
    }
}

/// Build corpus nodes and edges from a `DomainAggregate`.
/// Mirrors `ingest_arch` but takes pre-built aggregate data.
/// `cross_domain` maps alias→(target_domain_id, target_component_name) for
/// cross-domain Exposes edge resolution.
fn ingest_from_domain_agg(
    c: &mut Corpus<Empty>,
    agg: &aggregate::DomainAggregate,
    cross_domain: &HashMap<String, (SpecId, String)>,
) {
    let domain_id = &agg.spec_id;
    let file_path = &agg.file_path;
    let pos = Pos::default();

    let domain_data = DomainData {
        spec_id: domain_id.clone(),
        title: agg.title.clone(),
        status: Lifecycle::from_literal(&agg.status),
        version: agg.version,
        file_path: file_path.clone(),
        component_count: agg.components.len(),
        edge_count: agg.connections.len(),
        formatted: agg.formatted.clone(),
    };
    let domain_node_id = NodeId::domain(domain_id.clone());
    push_node(
        c,
        Node {
            id: domain_node_id.clone(),
            layer: Layer::L6Arch,
            pos: pos.clone(),
            file_path: file_path.clone(),
            payload: NodePayload::L6(L6NodePayload::Domain(domain_data)),
        },
    );

    // Domain roots index: reconstruct from the aggregate's `roots` field.
    if !agg.roots.is_empty() {
        c.domain_roots.insert(domain_id.clone(), agg.roots.clone());
    }

    // Domain `uses` index: reconstruct from imported components (those carrying
    // a `source_domain`). Mirrors the live `ingest_arch` path so round-tripped
    // corpora expose the same `domain_imports` / `domain_importers` relationship.
    {
        let mut imports: Vec<DomainImport> = agg
            .components
            .iter()
            .filter_map(|comp| {
                comp.source_domain.as_ref().map(|src| DomainImport {
                    source_domain: SpecId::new(src),
                    component: comp.name.clone(),
                })
            })
            .collect();
        imports.sort_by(|a, b| {
            a.source_domain
                .cmp(&b.source_domain)
                .then_with(|| a.component.cmp(&b.component))
        });
        imports.dedup();
        if !imports.is_empty() {
            c.domain_uses.insert(domain_id.clone(), imports);
        }
    }

    // Enforcement records: reconstruct from aggregate data.
    if !agg.enforcements.is_empty() {
        let records: Vec<DomainEnforcementRecord> = agg
            .enforcements
            .iter()
            .map(|r| DomainEnforcementRecord {
                constitution_id: r.constitution_id.clone(),
                tier_name: r.tier_name.clone(),
                certified: r.certified.iter().copied().collect(),
                pending: r.pending.iter().copied().collect(),
                waived: r.waived.iter().copied().collect(),
            })
            .collect();
        c.domain_enforcements.insert(domain_id.clone(), records);
    }

    // Component nodes — imported components are aggregate-only helpers for
    // cross-domain resolution and keep their graph nodes in the source domain.
    for comp in agg.components.iter().filter(|c| c.source_domain.is_none()) {
        let comp_data = ComponentData {
            domain_id: domain_id.clone(),
            name: comp.name.clone(),
            component_kind: comp.component_kind.clone(),
            extends: comp.extends.clone(),
            ports: comp.ports.clone(),
            exposes: comp.exposes.clone(),
            file_path: file_path.clone(),
        };
        push_node(
            c,
            Node {
                id: NodeId::component(domain_id.clone(), comp.name.clone()),
                layer: Layer::L6Arch,
                pos: pos.clone(),
                file_path: file_path.clone(),
                payload: NodePayload::L6(L6NodePayload::Component(comp_data)),
            },
        );
    }

    // Connection nodes + Connects edges.
    let resolve_target = |name: &str| -> (SpecId, String) {
        cross_domain
            .get(name)
            .map(|(d, c)| (d.clone(), c.clone()))
            .unwrap_or_else(|| (domain_id.clone(), name.to_string()))
    };
    for conn in &agg.connections {
        let conn_data = ConnectionData {
            domain_id: domain_id.clone(),
            id: conn.id.clone(),
            from: conn.from.clone(),
            to: conn.to.clone(),
            edge_type: conn.edge_type.clone(),
            file_path: file_path.clone(),
            // The persistence aggregate (`AggConnection`) does not yet carry
            // edge-debt; the live `from_specs`/`ingest_arch` path projects it
            // from `EdgeDecl.debt`. Default here keeps the round-trip building.
            debt: Vec::new(),
            has_reason: false,
        };
        push_node(
            c,
            Node {
                id: NodeId::connection(domain_id.clone(), conn.id.clone()),
                layer: Layer::L6Arch,
                pos: pos.clone(),
                file_path: file_path.clone(),
                payload: NodePayload::L6(L6NodePayload::Connection(conn_data.clone())),
            },
        );
        let (from_domain, from_comp) = resolve_target(&conn.from);
        let (to_domain, to_comp) = resolve_target(&conn.to);
        push_edge(
            c,
            Edge {
                from: NodeId::component(from_domain, from_comp),
                to: NodeId::component(to_domain, to_comp),
                kind: EdgeKind::L6(L6EdgeKind::Connects),
                layer: Layer::L6Arch,
                pos: pos.clone(),
                file_path: file_path.clone(),
                payload: EdgePayload::L6(L6EdgePayload::Connects(conn_data)),
            },
        );
    }

    // Exposes edges — same two-case logic as ingest_arch.
    let local_components: HashSet<String> = agg.components.iter().map(|c| c.name.clone()).collect();

    for comp in &agg.components {
        for raw in &comp.exposes {
            let segments: Vec<&str> = raw.split('.').collect();
            if segments.iter().any(|s| s.is_empty()) || segments.is_empty() {
                continue;
            }
            if let Some((target_domain, target_comp)) = cross_domain.get(segments[0]) {
                if segments.len() >= 2 {
                    let port = segments.get(1).map(|s| s.to_string()).unwrap_or_default();
                    push_edge(
                        c,
                        Edge {
                            from: NodeId::component(domain_id.clone(), comp.name.clone()),
                            to: NodeId::component(target_domain.clone(), target_comp.clone()),
                            kind: EdgeKind::L6(L6EdgeKind::Exposes),
                            layer: Layer::L6Arch,
                            pos: pos.clone(),
                            file_path: file_path.clone(),
                            payload: EdgePayload::L6(L6EdgePayload::Exposes(ExposeData {
                                domain_id: target_domain.clone(),
                                component: target_comp.clone(),
                                port,
                                file_path: file_path.clone(),
                            })),
                        },
                    );
                }
                continue;
            }
            if segments.len() >= 2 {
                let comp_name = segments[0].to_string();
                let port_name = segments[1].to_string();
                if local_components.contains(&comp_name) {
                    let target_comp = agg.components.iter().find(|c| c.name == comp_name);
                    let port_known = target_comp
                        .map(|t| t.ports.iter().any(|p| p == &port_name))
                        .unwrap_or(false);
                    if port_known {
                        push_edge(
                            c,
                            Edge {
                                from: NodeId::component(domain_id.clone(), comp.name.clone()),
                                to: NodeId::component(domain_id.clone(), comp_name.clone()),
                                kind: EdgeKind::L6(L6EdgeKind::Exposes),
                                layer: Layer::L6Arch,
                                pos: pos.clone(),
                                file_path: file_path.clone(),
                                payload: EdgePayload::L6(L6EdgePayload::Exposes(ExposeData {
                                    domain_id: domain_id.clone(),
                                    component: comp_name,
                                    port: port_name,
                                    file_path: file_path.clone(),
                                })),
                            },
                        );
                    }
                }
            }
        }
    }
}

/// Build the corpus EdgeType node from an `EdgeTypeAggregate`.
/// Mirrors `ingest_vocab` for a single edge-type entry.
fn ingest_from_edge_type_agg(c: &mut Corpus<Empty>, agg: &aggregate::EdgeTypeAggregate) {
    let payload = EdgeTypeData {
        name: agg.name.clone(),
        attrs: agg.attrs.clone(),
        file_path: agg.file_path.clone(),
    };
    push_node(
        c,
        Node {
            id: NodeId::edge_type(agg.name.clone()),
            layer: Layer::L6Arch,
            pos: Pos::default(),
            file_path: agg.file_path.clone(),
            payload: NodePayload::L6(L6NodePayload::EdgeType(payload)),
        },
    );
}

/// Project resolved cross-layer / cross-domain references from the linker
/// per lang-march R13 `cross_layer_link_projection`. Only entries whose
/// `importing_spec_id` is an L7 (.mspec) spec id are projected here —
/// entries with an Arch (.march) id are intra-layer Exposes edges and
/// have already been emitted by `ingest_arch`.
fn project_cross_layer_links(c: &mut Corpus<Empty>, graph: &lint_types::SpecGraph) {
    let arch_ids: HashSet<&SpecId> = graph.archs.keys().collect();
    for link in &graph.cross_layer_links {
        if arch_ids.contains(&link.importing_spec_id) {
            // Cross-domain (L6→L6) — already a primary Edge per R13.
            continue;
        }
        let resolved_node_id = match &link.target_kind {
            lint_types::CrossLayerTargetKind::Component(domain_id, name) => {
                NodeId::component(domain_id.clone(), name.clone())
            }
            lint_types::CrossLayerTargetKind::Connection(domain_id, edge_id) => {
                NodeId::connection(domain_id.clone(), edge_id.clone())
            }
            lint_types::CrossLayerTargetKind::Domain(domain_id) => {
                NodeId::domain(domain_id.clone())
            }
            lint_types::CrossLayerTargetKind::EdgeType(_vocab_id, name) => {
                NodeId::edge_type(name.clone())
            }
        };
        c.cross_layer_links.push(CrossLayerLink {
            importing_spec_id: link.importing_spec_id.clone(),
            alias: link.alias.clone(),
            dotted_path: link.dotted_path.clone(),
            resolved_node_id,
            pos: link.pos.clone(),
            file_path: graph
                .specs
                .get(&link.importing_spec_id)
                .map(|s| s.path.clone())
                .unwrap_or_default(),
        });
    }
}

/// Lookup the value of a header field by key. Returns `""` when the key
/// is absent — mirrors `mast_lint::header_value` but exposed locally to
/// avoid a new public surface on `mast-lint`.
fn header_value_str<'a>(fields: &'a [mast_lang_ast::HeaderField], key: &str) -> &'a str {
    fields
        .iter()
        .find(|hf| hf.key == key)
        .map(|hf| hf.value.as_str())
        .unwrap_or("")
}

fn push_node(c: &mut Corpus<Empty>, node: Node) {
    let idx = c.nodes.len();
    let kind = node.id.kind();
    let id = node.id.clone();

    // Populate spec_children index for child nodes.
    if let Some(owner) = node.id.owner() {
        c.spec_children
            .entry((owner.clone(), kind))
            .or_default()
            .push(idx);
    }

    // Populate components_by_domain_idx for Component nodes.
    if kind == NodeKind::Component {
        if let NodeId::Child(ChildNodeId::Component(domain_id, _)) = &node.id {
            c.components_by_domain_idx
                .entry(domain_id.clone())
                .or_default()
                .push(idx);
        }
    }

    c.nodes.push(node);
    c.by_kind.entry(kind).or_default().push(idx);
    c.node_by_id.insert(id, idx);
}

fn push_edge(c: &mut Corpus<Empty>, edge: Edge) {
    let idx = c.edges.len();
    let kind = edge.kind;
    let from = edge.from.clone();
    let to = edge.to.clone();

    // Populate connections_by_component for Connects edges — index both
    // endpoints so `connections_for_component` returns all connections
    // touching a given component.
    if kind == EdgeKind::L6(L6EdgeKind::Connects) {
        if let NodeId::Child(ChildNodeId::Component(domain_id, name)) = &edge.from {
            c.connections_by_component
                .entry((domain_id.clone(), name.clone()))
                .or_default()
                .push(idx);
        }
        if let NodeId::Child(ChildNodeId::Component(domain_id, name)) = &edge.to {
            // Avoid double-push when from == to (self-loop).
            if edge.from != edge.to {
                c.connections_by_component
                    .entry((domain_id.clone(), name.clone()))
                    .or_default()
                    .push(idx);
            }
        }
    }

    c.edges.push(edge);
    c.edge_by_kind.entry(kind).or_default().push(idx);
    c.out_adj.entry(from).or_default().push(idx);
    c.in_adj.entry(to).or_default().push(idx);
}

fn exported_names(sf: &SpecFile) -> HashSet<String> {
    if sf.exports_pos.is_none() {
        sf.defines.iter().map(|d| d.name.clone()).collect()
    } else {
        sf.exports.iter().map(|e| e.name.clone()).collect()
    }
}

/// Project the normative-prefix chip set and the rule-wide normative prefix
/// from a parsed `Rule`. The first element is the distinct list of
/// normative prefixes used by this rule's constraints, in the canonical
/// longest-first order from `NORMATIVE_PREFIXES` (`MUST NOT`, `MUST`,
/// `SHOULD NOT`, `SHOULD`, `MAY`). The rule-wide prefix is `Some(p)`
/// when every constraint with a non-empty normative carries the same
/// prefix `p` and the rule has at least one such constraint; otherwise
/// `None`. Constraints with an empty `normative` field are skipped —
/// they neither contribute a prefix nor force the rule-wide prefix to
/// `None`. Surfaced through the schema-side `Rule.normativePrefix` and
/// `Rule.normativePrefixes` resolvers per `projection-schema` R2
/// `rule_type` (Wave 2 chips-semantics carryforward: the field was
/// previously named `Rule.chips`, which is now reserved for lifecycle
/// markers per `lint-per-file-chips`).
fn rule_normative_prefixes_and_prefix(rule: &mast_lang_ast::Rule) -> (Vec<String>, Option<String>) {
    let mut seen: HashSet<&str> = HashSet::new();
    for c in &rule.constraints {
        if !c.normative.is_empty() {
            seen.insert(c.normative.as_str());
        }
    }
    if seen.is_empty() {
        return (Vec::new(), None);
    }
    // Emit prefixes in the canonical longest-first ordering to keep the
    // wire shape deterministic across runs and matching the parser's
    // prefix-matching order.
    let prefixes: Vec<String> = NORMATIVE_PREFIXES
        .iter()
        .filter(|p| seen.contains(**p))
        .map(|p| (*p).to_string())
        .collect();
    let normative_prefix = if prefixes.len() == 1 {
        Some(prefixes[0].clone())
    } else {
        None
    };
    (prefixes, normative_prefix)
}

/// The `rule_cited_by_idx` target key for a cite. Rule targets key as
/// `spec.R<n>`; invariant targets key as `spec.I<n>.name` (mast/3 4c) so they
/// never collide with the rule namespace. A name-less invariant (linter-
/// rejected F12) keys as `spec.I<n>.` with an empty trailing segment, matching
/// the `invariant_cited_by` lookup for an empty name.
fn cite_target_key(spec_id: &str, rule_id: u32, kind: &CiteTargetKind) -> String {
    match kind {
        CiteTargetKind::Rule => format!("{}.R{}", spec_id, rule_id),
        CiteTargetKind::Invariant { name } => format!("{}.I{}.{}", spec_id, rule_id, name),
    }
}

fn collect_citations(
    segs: &[RuleSegment],
    rule_label: &str,
    idx: &mut HashMap<String, Vec<String>>,
) {
    for seg in segs {
        if let RuleSegment::Placeholder { name, .. } = seg {
            index_append_unique_str(idx, name, rule_label.to_string());
        }
    }
}

fn index_append_unique_str(idx: &mut HashMap<String, Vec<String>>, key: &str, value: String) {
    let v = idx.entry(key.to_string()).or_default();
    if !v.contains(&value) {
        v.push(value);
    }
}

fn index_append_unique_specid(idx: &mut HashMap<String, Vec<SpecId>>, key: &str, value: SpecId) {
    let v = idx.entry(key.to_string()).or_default();
    if !v.contains(&value) {
        v.push(value);
    }
}

// ─── Governance tier resolution helpers ──────────────────────────────────────
//
// Two resolution paths:
//   1. `resolve_tier_value_structured` — used by `ingest_spec` when the AST
//      carries a structured `TierValue` enum (direct parse path).
//   2. `resolve_tier_value_rules` — used by `ingest_from_spec_agg` which
//      reconstructs from the aggregate's raw `(name, value_string)` pairs.
// Both are local to `store/` to avoid any import from `mast-lint` (zero-deps
// invariant per `store/AGENTS.md`).

/// Resolve a structured `TierValue` from the AST into the set of rule IDs it
/// represents. Used during `ingest_spec` where the AST is available.
fn resolve_tier_value_structured(
    value: &TierValue,
    preceding: &[(String, HashSet<u32>)],
    all_spec_rule_ids: &HashSet<u32>,
) -> HashSet<u32> {
    match value {
        TierValue::Wildcard => all_spec_rule_ids.clone(),
        TierValue::RuleList(ids) => ids.iter().copied().collect(),
        TierValue::Additive {
            base_tier,
            extra_rules,
        } => {
            let mut base: HashSet<u32> = preceding
                .iter()
                .find(|(name, _)| name == base_tier)
                .map(|(_, rules)| rules.clone())
                .unwrap_or_default();
            base.extend(extra_rules.iter().copied());
            base
        }
    }
}

/// Resolve a raw tier-value string from an aggregate's stored `(name, value)`
/// pairs into the set of rule IDs it represents. Used by `ingest_from_spec_agg`
/// which does not have the structured AST available.
///
/// Three supported forms (mirrors gov-constitution R5 / R12 mini-grammar):
/// - `R*` — wildcard: expands to all rule IDs declared in the constitution spec.
/// - `<tier_ref> + R1, R2, R3` — additive: accumulates from the named prior
///   tier's resolved set then adds the listed rule IDs.
/// - `R1, R2, R3` — explicit list of rule IDs.
fn resolve_tier_value_rules(
    value: &str,
    preceding: &[(String, HashSet<u32>)],
    all_spec_rule_ids: &HashSet<u32>,
) -> HashSet<u32> {
    let v = value.trim();
    if v == "R*" {
        return all_spec_rule_ids.clone();
    }
    if let Some(plus_pos) = v.find('+') {
        let tier_ref = v[..plus_pos].trim();
        let rule_part = v[plus_pos + 1..].trim();
        let mut base: HashSet<u32> = preceding
            .iter()
            .find(|(name, _)| name == tier_ref)
            .map(|(_, rules)| rules.clone())
            .unwrap_or_default();
        base.extend(resolve_rule_id_list(rule_part));
        return base;
    }
    resolve_rule_id_list(v)
}

/// Parse a comma-separated list of `R<n>` rule IDs into a `HashSet<u32>`.
/// Non-conforming tokens are silently skipped (the per-file linter catches them).
fn resolve_rule_id_list(value: &str) -> HashSet<u32> {
    value
        .split(',')
        .filter_map(|part| {
            let t = part.trim();
            let digits = t.strip_prefix('R')?;
            digits.parse::<u32>().ok()
        })
        .collect()
}

/// Reconstruct a [`RefData`] record from a `References` edge.
/// Returns `None` if the edge structure is not a valid `Spec → FileRef`
/// References edge (which would be a corpus invariant violation).
fn edge_to_ref_data(edge: &Edge) -> Option<RefData> {
    let spec_id = match &edge.from {
        NodeId::Root(RootNodeId::Spec(id)) => id.clone(),
        _ => return None,
    };
    let file_path = match &edge.to {
        NodeId::Root(RootNodeId::FileRef(p)) => p.as_str().to_string(),
        _ => return None,
    };
    match &edge.payload {
        EdgePayload::L7(L7EdgePayload::References(d)) => Some(RefData {
            spec_id,
            symbol: d.symbol.clone(),
            file_path,
            method: d.method.clone(),
            anchor_kind: d.anchor_kind,
        }),
        _ => None,
    }
}

/// Reconstruct a [`TargetData`] record from a `Targets` edge.
fn edge_to_target_data(edge: &Edge) -> Option<TargetData> {
    let spec_id = match &edge.from {
        NodeId::Root(RootNodeId::Spec(id)) => id.clone(),
        _ => return None,
    };
    let file_path = match &edge.to {
        NodeId::Root(RootNodeId::FileRef(p)) => p.as_str().to_string(),
        _ => return None,
    };
    match &edge.payload {
        EdgePayload::L7(L7EdgePayload::Targets(d)) => Some(TargetData {
            spec_id,
            symbol: d.symbol.clone(),
            file_path,
            method: d.method.clone(),
            anchor_kind: d.anchor_kind,
        }),
        _ => None,
    }
}

// ─── Internal helpers: sort + stats ──────────────────────────────────────────

fn sort_indices(c: &mut Corpus<Loaded>) {
    // Sort by_kind index slices by the natural key of each NodeKind.
    for idxs in c.by_kind.values_mut() {
        idxs.sort_by(|&a, &b| compare_node_idx_by_natural_key(&c.nodes, a, b));
    }
    // Sort edge_by_kind index slices by the natural key of each EdgeKind.
    for idxs in c.edge_by_kind.values_mut() {
        idxs.sort_by(|&a, &b| compare_edge_idx_by_natural_key(&c.edges, a, b));
    }
    // Sort out_adj / in_adj slices by edge index so iteration is deterministic.
    // The edge index ordering already reflects spec-id sorted ingestion order.
    for v in c.out_adj.values_mut() {
        v.sort();
    }
    for v in c.in_adj.values_mut() {
        v.sort();
    }

    // Sort retained string-key indices.
    for v in c.file_index.values_mut() {
        v.sort();
    }
    for v in c.target_file_index.values_mut() {
        v.sort();
    }
    for v in c.symbol_index.values_mut() {
        v.sort();
    }
    for v in c.citation_index.values_mut() {
        v.sort();
    }

    // Sort cite indices by their established natural keys.
    for v in c.cites_by_rule_idx.values_mut() {
        v.sort_by(|a, b| {
            a.target_spec_id
                .cmp(&b.target_spec_id)
                .then(a.target_rule_id.cmp(&b.target_rule_id))
        });
    }
    for v in c.rule_cited_by_idx.values_mut() {
        v.sort_by(|a, b| {
            a.citing_spec_id
                .cmp(&b.citing_spec_id)
                .then(a.citing_rule_id.cmp(&b.citing_rule_id))
        });
    }

    // Build corpus-wide sorted cite list.
    c.all_cites_sorted = c
        .cites_by_rule_idx
        .values()
        .flat_map(|v| v.iter().cloned())
        .collect();
    c.all_cites_sorted.sort_by(|a, b| {
        a.citing_spec_id
            .cmp(&b.citing_spec_id)
            .then(a.citing_rule_id.cmp(&b.citing_rule_id))
            .then(a.target_spec_id.cmp(&b.target_spec_id))
            .then(a.target_rule_id.cmp(&b.target_rule_id))
    });

    // Build per-spec cite indices from the sorted all_cites_sorted list.
    for cite in &c.all_cites_sorted {
        c.cites_from_spec_idx
            .entry(cite.citing_spec_id.clone())
            .or_default()
            .push(cite.clone());
        c.cites_to_spec_idx
            .entry(cite.target_spec_id.clone())
            .or_default()
            .push(cite.clone());
    }

    // Sort spec_children index slices by natural node key.
    for idxs in c.spec_children.values_mut() {
        idxs.sort_by(|&a, &b| compare_node_idx_by_natural_key(&c.nodes, a, b));
    }

    // Sort components_by_domain_idx slices by natural node key.
    for idxs in c.components_by_domain_idx.values_mut() {
        idxs.sort_by(|&a, &b| compare_node_idx_by_natural_key(&c.nodes, a, b));
    }

    // Sort connections_by_component slices by edge index for deterministic order.
    for v in c.connections_by_component.values_mut() {
        v.sort();
    }
}

fn compare_node_idx_by_natural_key(nodes: &[Node], a: usize, b: usize) -> std::cmp::Ordering {
    let na = match nodes.get(a) {
        Some(n) => n,
        None => return std::cmp::Ordering::Equal,
    };
    let nb = match nodes.get(b) {
        Some(n) => n,
        None => return std::cmp::Ordering::Equal,
    };
    compare_node_ids(&na.id, &nb.id)
}

fn compare_edge_idx_by_natural_key(edges: &[Edge], a: usize, b: usize) -> std::cmp::Ordering {
    let ea = match edges.get(a) {
        Some(e) => e,
        None => return std::cmp::Ordering::Equal,
    };
    let eb = match edges.get(b) {
        Some(e) => e,
        None => return std::cmp::Ordering::Equal,
    };
    // Edge sort: by (kind-specific natural key) which is approximated here by
    // payload-specific keys to preserve pre-refactor sort orders.
    match (&ea.payload, &eb.payload) {
        (
            EdgePayload::L7(L7EdgePayload::References(ra)),
            EdgePayload::L7(L7EdgePayload::References(rb)),
        ) => {
            // spec_id lives in edge.from (Spec node), not the payload.
            let sa = spec_id_from_node_id(&ea.from);
            let sb = spec_id_from_node_id(&eb.from);
            sa.cmp(sb).then(ra.symbol.cmp(&rb.symbol))
        }
        (
            EdgePayload::L7(L7EdgePayload::Targets(ta)),
            EdgePayload::L7(L7EdgePayload::Targets(tb)),
        ) => {
            let sa = spec_id_from_node_id(&ea.from);
            let sb = spec_id_from_node_id(&eb.from);
            sa.cmp(sb).then(ta.symbol.cmp(&tb.symbol))
        }
        (
            EdgePayload::L7(L7EdgePayload::DependsOn(da)),
            EdgePayload::L7(L7EdgePayload::DependsOn(db)),
        ) => da
            .importer_spec_id
            .cmp(&db.importer_spec_id)
            .then(da.imported_spec_id.cmp(&db.imported_spec_id)),
        (
            EdgePayload::L7(L7EdgePayload::Extends(xa)),
            EdgePayload::L7(L7EdgePayload::Extends(xb)),
        ) => xa
            .child_spec_id
            .cmp(&xb.child_spec_id)
            .then(xa.parent_spec_id.cmp(&xb.parent_spec_id)),
        (EdgePayload::L7(L7EdgePayload::Cites(ca)), EdgePayload::L7(L7EdgePayload::Cites(cb))) => {
            ca.citing_spec_id
                .cmp(&cb.citing_spec_id)
                .then(ca.citing_rule_id.cmp(&cb.citing_rule_id))
                .then(ca.target_spec_id.cmp(&cb.target_spec_id))
                .then(ca.target_rule_id.cmp(&cb.target_rule_id))
        }
        (
            EdgePayload::L6(L6EdgePayload::Connects(a)),
            EdgePayload::L6(L6EdgePayload::Connects(b)),
        ) => a.domain_id.cmp(&b.domain_id).then(a.id.cmp(&b.id)),
        (
            EdgePayload::L6(L6EdgePayload::Exposes(a)),
            EdgePayload::L6(L6EdgePayload::Exposes(b)),
        ) => a
            .domain_id
            .cmp(&b.domain_id)
            .then(a.component.cmp(&b.component))
            .then(a.port.cmp(&b.port)),
        _ => std::cmp::Ordering::Equal,
    }
}

fn compare_node_ids(a: &NodeId, b: &NodeId) -> std::cmp::Ordering {
    // Every caller sorts within a single NodeKind: `compare_node_idx_by_natural_key`
    // operates on one `by_kind` bucket at a time, and `sort_node_ids` only sees
    // the output of `walk()` — which follows a single `EdgeKind` whose endpoint
    // node kinds are themselves fixed (Cites: Rule→Rule, Extends/DependsOn:
    // Spec→Spec, References/Targets: Spec→FileRef, L6 Connects/Exposes:
    // Component→Component). So cross-kind pairs never reach this function.
    use ChildNodeId as C;
    use RootNodeId as R;
    match (a, b) {
        // L7 ────────────────────────────────────────────────────────────
        (NodeId::Root(R::Spec(x)), NodeId::Root(R::Spec(y))) => x.cmp(y),
        (NodeId::Child(C::Rule(s1, r1)), NodeId::Child(C::Rule(s2, r2))) => {
            s1.cmp(s2).then(r1.cmp(r2))
        }
        (NodeId::Child(C::Define(s1, n1)), NodeId::Child(C::Define(s2, n2))) => {
            s1.cmp(s2).then(n1.cmp(n2))
        }
        (NodeId::Child(C::Invariant(s1, o1)), NodeId::Child(C::Invariant(s2, o2))) => {
            s1.cmp(s2).then(o1.cmp(o2))
        }
        // L6 ────────────────────────────────────────────────────────────
        (NodeId::Root(R::Domain(x)), NodeId::Root(R::Domain(y))) => x.cmp(y),
        (NodeId::Child(C::Component(d1, n1)), NodeId::Child(C::Component(d2, n2))) => {
            d1.cmp(d2).then(n1.cmp(n2))
        }
        (NodeId::Child(C::Connection(d1, e1)), NodeId::Child(C::Connection(d2, e2))) => {
            d1.cmp(d2).then(e1.cmp(e2))
        }
        // Root (no parent) ───────────────────────────────────────────────
        (NodeId::Root(R::EdgeType(a)), NodeId::Root(R::EdgeType(b))) => a.cmp(b),
        (NodeId::Root(R::ComponentType(a)), NodeId::Root(R::ComponentType(b))) => a.cmp(b),
        (NodeId::Root(R::FileRef(a)), NodeId::Root(R::FileRef(b))) => a.as_str().cmp(b.as_str()),
        _ => unreachable!("compare_node_ids called with mixed-kind NodeIds"),
    }
}

fn sort_node_ids(v: &mut [NodeId]) {
    v.sort_by(compare_node_ids);
}

fn spec_id_from_node_id(id: &NodeId) -> &SpecId {
    match id {
        NodeId::Root(RootNodeId::Spec(s)) => s,
        _ => unreachable!("expected Spec node id in file-link edge from field"),
    }
}

fn sorted_map_keys<V>(m: &HashMap<String, V>) -> Vec<String> {
    mast_internal_utils::sort::sorted_keys(m)
}

fn compute_stats<S>(c: &Corpus<S>) -> CorpusStats {
    let mut specs_by_status: HashMap<Lifecycle, usize> = HashMap::new();
    let mut rules_by_status: HashMap<Lifecycle, usize> = HashMap::new();

    if let Some(idxs) = c.by_kind.get(&NodeKind::Spec) {
        for &i in idxs {
            if let Some(Node {
                payload: NodePayload::L7(L7NodePayload::Spec(s)),
                ..
            }) = c.nodes.get(i)
            {
                if !matches!(s.status, Lifecycle::Unset) {
                    *specs_by_status.entry(s.status.clone()).or_insert(0) += 1;
                }
            }
        }
    }
    if let Some(idxs) = c.by_kind.get(&NodeKind::Rule) {
        for &i in idxs {
            if let Some(Node {
                payload: NodePayload::L7(L7NodePayload::Rule(r)),
                ..
            }) = c.nodes.get(i)
            {
                if !matches!(r.status, Lifecycle::Unset) {
                    *rules_by_status.entry(r.status.clone()).or_insert(0) += 1;
                }
            }
        }
    }

    CorpusStats {
        spec_count: c.by_kind.get(&NodeKind::Spec).map(|v| v.len()).unwrap_or(0),
        specs_by_status,
        rule_count: c.by_kind.get(&NodeKind::Rule).map(|v| v.len()).unwrap_or(0),
        rules_by_status,
        ref_count: c
            .edge_by_kind
            .get(&EdgeKind::L7(L7EdgeKind::References))
            .map(|v| v.len())
            .unwrap_or(0),
        target_count: c
            .edge_by_kind
            .get(&EdgeKind::L7(L7EdgeKind::Targets))
            .map(|v| v.len())
            .unwrap_or(0),
        dep_count: c
            .edge_by_kind
            .get(&EdgeKind::L7(L7EdgeKind::DependsOn))
            .map(|v| v.len())
            .unwrap_or(0),
        def_count: c
            .by_kind
            .get(&NodeKind::Define)
            .map(|v| v.len())
            .unwrap_or(0),
        inv_count: c
            .by_kind
            .get(&NodeKind::Invariant)
            .map(|v| v.len())
            .unwrap_or(0),
    }
}

fn clone_or_empty<T: Clone>(v: Option<&Vec<T>>) -> Vec<T> {
    match v {
        Some(s) => s.clone(),
        None => Vec::new(),
    }
}

fn unreachable_or_empty<T>(ctx: &str) -> Vec<T> {
    debug_assert!(false, "FacetSel dispatch: {}", ctx);
    let _ = ctx;
    Vec::new()
}

fn clone_string_or_empty(v: Option<&Vec<String>>) -> Vec<String> {
    match v {
        Some(s) => s.clone(),
        None => Vec::new(),
    }
}

fn clone_specids_to_strings(v: Option<&Vec<SpecId>>) -> Vec<String> {
    match v {
        Some(s) => s.iter().map(|id| id.as_str().to_string()).collect(),
        None => Vec::new(),
    }
}

fn collect_node_payloads<R, F>(nodes: &[Node], idxs: Option<&Vec<usize>>, project: F) -> Vec<R>
where
    F: Fn(&NodePayload) -> Option<R>,
{
    idxs.map(|v| {
        v.iter()
            .filter_map(|&i| nodes.get(i))
            .filter_map(|n| project(&n.payload))
            .collect()
    })
    .unwrap_or_default()
}

fn collect_edge_payloads<R, F>(edges: &[Edge], idxs: Option<&Vec<usize>>, project: F) -> Vec<R>
where
    F: Fn(&EdgePayload) -> Option<R>,
{
    idxs.map(|v| {
        v.iter()
            .filter_map(|&i| edges.get(i))
            .filter_map(|e| project(&e.payload))
            .collect()
    })
    .unwrap_or_default()
}

fn node_ids_to_spec_strings(ids: &[NodeId]) -> Vec<String> {
    let mut out: Vec<String> = ids
        .iter()
        .filter_map(|id| match id {
            NodeId::Root(RootNodeId::Spec(s)) => Some(s.as_str().to_string()),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

fn depth_from_i32(d: i32) -> Option<usize> {
    if d <= 0 {
        Some(0)
    } else {
        Some(d as usize)
    }
}

fn ancestor_chain(
    start: &NodeId,
    out_adj: &HashMap<NodeId, Vec<usize>>,
    edges: &[Edge],
) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    let mut visited: HashSet<NodeId> = HashSet::new();
    visited.insert(start.clone());
    let mut current = start.clone();
    loop {
        let next = out_adj.get(&current).and_then(|idxs| {
            idxs.iter()
                .filter_map(|&i| edges.get(i))
                .find(|e| e.kind == EdgeKind::L7(L7EdgeKind::Extends))
                .map(|e| e.to.clone())
        });
        match next {
            Some(NodeId::Root(RootNodeId::Spec(parent_id)))
                if visited.insert(NodeId::spec(parent_id.clone())) =>
            {
                result.push(parent_id.as_str().to_string());
                current = NodeId::spec(parent_id);
            }
            _ => break,
        }
    }
    result
}

fn spec_ids_by_prefix(
    sorted_keys: &[String],
    prefix: &str,
    idx: &HashMap<String, Vec<SpecId>>,
) -> Vec<String> {
    let start = sorted_keys.partition_point(|k| k.as_str() < prefix);
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for key in &sorted_keys[start..] {
        if !key.starts_with(prefix) {
            break;
        }
        if let Some(ids) = idx.get(key) {
            for id in ids {
                if seen.insert(id.as_str().to_string()) {
                    result.push(id.as_str().to_string());
                }
            }
        }
    }
    result.sort();
    result
}
