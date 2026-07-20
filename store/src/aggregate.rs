use mast_internal_entity_core::{ContentHash, Entity, EntityKind};
use mast_internal_graph_core::{
    CiteData, CiteTargetKind, ComponentData, ComponentTypeData, ConnectionData, DefineData,
    DepData, DomainData, EdgeTypeData, ExtData, InvariantData, RefData, RuleData, SpecData,
    TargetData,
};
use mast_lang_ast::SpecId;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// `serde` `skip_serializing_if` predicate: omit a `u32` field when it is the
/// zero default. Used by [`AggInv::inv_id`] so legacy preamble invariant
/// aggregates keep their pre-mast/3 wire shape.
fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

// ── Spec-level child records ──────────────────────────────────────────────────

/// A single rule within a spec, ready for round-trip serialization.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggRule {
    pub rule_id: u32,
    /// `Lifecycle::as_str()` value.
    pub status: String,
    pub constraint_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normative_prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub normative_prefixes: Vec<String>,
}

/// A cross-spec citation emitted from a `Cites` clause. Covers both rule
/// targets (`spec.R<n>`) and rules-section invariant targets (`spec.I<n>.name`)
/// via the optional `target_invariant_name` discriminator: `None` is a rule
/// cite, `Some(name)` is an invariant cite (mast/3 4c).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggCite {
    pub citing_rule_id: u32,
    pub target_spec_id: SpecId,
    pub target_rule_id: u32,
    /// `Some(name)` for an invariant cite (`spec.I<n>.name`); `None` for a rule
    /// cite. Skipped on the wire for rule cites so existing aggregates stay
    /// byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_invariant_name: Option<String>,
}

/// A `References` entry.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggRef {
    pub symbol: String,
    pub file_path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub method: String,
    #[serde(default)]
    pub anchor_kind: mast_lang_ast::AnchorKind,
}

/// A `Targets` entry.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggTarget {
    pub symbol: String,
    pub file_path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub method: String,
    #[serde(default)]
    pub anchor_kind: mast_lang_ast::AnchorKind,
}

/// A `Depends on` entry.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggDep {
    pub imported_spec_id: SpecId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_version: Option<u32>,
}

/// A `Defines` entry.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggDef {
    pub name: String,
    pub value: String,
    pub exported: bool,
}

/// An invariant entry. Covers both the legacy preamble `Invariants` block
/// (where `inv_id`/`name`/`status` are absent) and mast/3 rules-section
/// `Invariant I<n>[.name] [status]` entries.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggInv {
    pub ordinal: usize,
    pub text: String,
    /// mast/3 invariant number; `0` (default) for legacy preamble entries.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub inv_id: u32,
    /// mast/3 `.name` suffix; absent for bare `I<n>` and preamble entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// mast/3 status chip literal (`active`, `new`, ...); empty for preamble
    /// entries. Stored as the lowercase literal for aggregate round-trip.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub status: String,
}

/// An `extends` clause.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggExt {
    pub parent_spec_id: SpecId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_version: Option<u32>,
}

/// A single entry in a constitution's `Tiers` block.
///
/// Carries the tier name and its raw value string (e.g. `"R*"`, `"R1, R2"`,
/// or `"baseline + R3"`). The raw value is stored verbatim so the resolved
/// rule set can be re-computed by `ingest_from_spec_agg` without re-parsing
/// the source file.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggTier {
    pub name: String,
    pub raw_value: String,
}

// ── Domain-level child records ────────────────────────────────────────────────

/// A component in a `.march` domain's namespace — either locally declared
/// or imported via `uses { component:X } from <domain>`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggComponent {
    pub name: String,
    #[serde(
        default = "default_component_kind",
        skip_serializing_if = "is_generic_kind"
    )]
    pub component_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exposes: Vec<String>,
    /// Home domain for imported components (`uses { component:X } from <domain>`).
    /// `None` means the component is locally declared in this domain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_domain: Option<String>,
}

fn default_component_kind() -> String {
    "component".to_string()
}

fn is_generic_kind(s: &str) -> bool {
    s == "component"
}

/// A connection (edge declaration) in a `.march` domain file.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggConnection {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_type: Option<String>,
}

// ── SpecAggregate ─────────────────────────────────────────────────────────────

/// Aggregate root for a single `.mspec` file.
///
/// All fields are fully serializable (no `#[serde(skip)]`) so the aggregate
/// round-trips losslessly through `serde_json`. This makes `SpecAggregate`
/// the persistence row type: `EntityDao::save` serializes it directly;
/// `EntityDao::get` deserializes it back. No separate DTO layer is needed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpecAggregate {
    pub spec_id: SpecId,
    pub title: String,
    /// `Lifecycle::as_str()` value.
    pub status: String,
    pub version: u32,
    pub file_path: String,
    /// Canonical formatted source, pre-rendered at ingest time.
    pub formatted: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub custom_fields: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub archetype: String,
    /// Constitution spec-ids this spec certifies via a mast/3 `Compliance <C>`
    /// block (block-era counterpart to the legacy `certify-<C>:` header). Sorted
    /// and deduplicated; the round-trip companion of `SpecData::certifies`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub certifies: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<AggRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<AggRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<AggTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deps: Vec<AggDep>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub defines: Vec<AggDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invariants: Vec<AggInv>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<AggExt>,
    /// Flat cite list for O(1) cite index reconstruction in `from_aggregates`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cites: Vec<AggCite>,
    /// Constitution tier entries in document order. Non-empty only for specs
    /// with `kind: constitution` that carry a `Tiers` block. Stored as raw
    /// `(name, value)` pairs so `ingest_from_spec_agg` can re-compute the
    /// resolved rule sets via `resolve_tier_value_rules` without re-parsing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiers: Vec<AggTier>,
}

impl Entity for SpecAggregate {
    type Id = SpecId;
    const KIND: EntityKind = EntityKind::Spec;

    fn entity_id(&self) -> SpecId {
        self.spec_id.clone()
    }

    fn content_hash(&self) -> ContentHash {
        let mut h = DefaultHasher::new();
        self.spec_id.hash(&mut h);
        self.formatted.hash(&mut h);
        ContentHash(h.finish())
    }
}

// ── DomainAggregate ───────────────────────────────────────────────────────────

/// Aggregate root for a single `.march` domain file.
///
/// Fully serializable; used as the persistence row type by `DomainDao`.
/// Per-constitution enforcement record for a domain aggregate.
///
/// Captures the constitution ID, tier name, and the three compliance sets
/// (certified, pending, waived) as sorted `Vec<u32>` rule IDs. This is the
/// serializable round-trip form of `DomainEnforcementRecord` from `Corpus`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggEnforcementRecord {
    pub constitution_id: String,
    pub tier_name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub certified: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waived: Vec<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DomainAggregate {
    pub spec_id: SpecId,
    pub title: String,
    /// `Lifecycle::as_str()` value.
    pub status: String,
    pub version: u32,
    pub file_path: String,
    /// Canonical formatted source, pre-rendered at ingest time.
    pub formatted: String,
    /// Sorted list of `roots:` header values from the `.march` file.
    /// Each value is a directory-prefix string (e.g. `"lang/"`) used by
    /// `Corpus::governance_for` for longest-prefix match. Empty when the
    /// domain declares no `roots:` headers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roots: Vec<String>,
    /// Per-constitution enforcement records for this domain. Empty when the
    /// domain declares no `enforces:` headers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enforcements: Vec<AggEnforcementRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<AggComponent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<AggConnection>,
}

impl Entity for DomainAggregate {
    type Id = SpecId;
    const KIND: EntityKind = EntityKind::Domain;

    fn entity_id(&self) -> SpecId {
        self.spec_id.clone()
    }

    fn content_hash(&self) -> ContentHash {
        let mut h = DefaultHasher::new();
        self.spec_id.hash(&mut h);
        self.formatted.hash(&mut h);
        ContentHash(h.finish())
    }
}

// ── EdgeTypeAggregate ─────────────────────────────────────────────────────────

/// Aggregate root for a single edge-type entry from a `.mtypes` vocabulary.
///
/// Leaf entity — no children. Fully serializable; used as the persistence row
/// type by `EdgeTypeDao`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EdgeTypeAggregate {
    /// Edge-type name — project-global unique identifier.
    pub name: String,
    pub file_path: String,
    /// Key-value attributes declared in the `.mtypes` file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attrs: Vec<(String, String)>,
}

// ── ComponentTypeAggregate ────────────────────────────────────────────────────

/// Aggregate root for a single component-type entry from a `.mtypes` vocabulary.
///
/// Leaf entity — no children. Fully serializable; mirrors `EdgeTypeAggregate`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ComponentTypeAggregate {
    /// Component-type name — project-global unique identifier.
    pub name: String,
    pub file_path: String,
    /// Optional description attribute from the `.mtypes` file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl Entity for EdgeTypeAggregate {
    type Id = String;
    const KIND: EntityKind = EntityKind::EdgeType;

    fn entity_id(&self) -> String {
        self.name.clone()
    }

    fn content_hash(&self) -> ContentHash {
        let mut h = DefaultHasher::new();
        self.name.hash(&mut h);
        self.file_path.hash(&mut h);
        for (k, v) in &self.attrs {
            k.hash(&mut h);
            v.hash(&mut h);
        }
        ContentHash(h.finish())
    }
}

impl Entity for ComponentTypeAggregate {
    type Id = String;
    const KIND: EntityKind = EntityKind::ComponentType;

    fn entity_id(&self) -> String {
        self.name.clone()
    }

    fn content_hash(&self) -> ContentHash {
        let mut h = DefaultHasher::new();
        self.name.hash(&mut h);
        self.file_path.hash(&mut h);
        if let Some(desc) = &self.description {
            desc.hash(&mut h);
        }
        ContentHash(h.finish())
    }
}

// ── Corpus → Aggregate extractors ────────────────────────────────────────────
//
// These convert in-memory corpus record types (already built by the
// ingest_spec/ingest_arch/ingest_vocab pipeline) back into fully-serializable
// aggregate root types. Used by the sync path: `Corpus::load()` builds the
// in-memory corpus; the extractors produce the persistence row types written
// by `SyncTx`.

impl SpecAggregate {
    /// Build from corpus record types. All fields are directly accessible
    /// (including those marked `#[serde(skip)]` in graph-core, which only
    /// affects JSON serialization of the graph-core types, not in-memory use).
    ///
    /// `tiers` carries the document-order tier entries for constitution specs;
    /// pass an empty slice for non-constitution specs.
    #[allow(clippy::too_many_arguments)]
    pub fn from_corpus_records(
        spec: &SpecData,
        rules: &[RuleData],
        refs: &[RefData],
        targets: &[TargetData],
        deps: &[DepData],
        defines: &[DefineData],
        invariants: &[InvariantData],
        extends: Option<&ExtData>,
        cites: &[CiteData],
        tiers: &[AggTier],
    ) -> Self {
        SpecAggregate {
            spec_id: spec.spec_id.clone(),
            title: spec.title.clone(),
            status: spec.status.as_str().to_string(),
            version: spec.version,
            file_path: spec.file_path.clone(),
            formatted: spec.formatted.clone(),
            custom_fields: spec.custom_fields.clone(),
            archetype: spec.archetype.clone(),
            certifies: spec.certifies.clone(),
            rules: rules
                .iter()
                .map(|r| AggRule {
                    rule_id: r.rule_id.get(),
                    status: r.status.as_str().to_string(),
                    constraint_count: r.constraint_count,
                    normative_prefix: r.normative_prefix.clone(),
                    normative_prefixes: r.normative_prefixes.clone(),
                })
                .collect(),
            refs: refs
                .iter()
                .map(|r| AggRef {
                    symbol: r.symbol.clone(),
                    file_path: r.file_path.clone(),
                    method: r.method.clone(),
                    anchor_kind: r.anchor_kind,
                })
                .collect(),
            targets: targets
                .iter()
                .map(|t| AggTarget {
                    symbol: t.symbol.clone(),
                    file_path: t.file_path.clone(),
                    method: t.method.clone(),
                    anchor_kind: t.anchor_kind,
                })
                .collect(),
            deps: deps
                .iter()
                .map(|d| AggDep {
                    imported_spec_id: d.imported_spec_id.clone(),
                    min_version: if d.min_version == 0 {
                        None
                    } else {
                        Some(d.min_version)
                    },
                })
                .collect(),
            defines: defines
                .iter()
                .map(|d| AggDef {
                    name: d.name.clone(),
                    value: d.value.clone(),
                    exported: d.exported,
                })
                .collect(),
            invariants: invariants
                .iter()
                .map(|i| AggInv {
                    ordinal: i.ordinal,
                    text: i.text.clone(),
                    inv_id: i.inv_id,
                    name: i.name.clone(),
                    status: if matches!(i.status, mast_lang_ast::Lifecycle::Unset) {
                        String::new()
                    } else {
                        i.status.as_str().to_string()
                    },
                })
                .collect(),
            extends: extends.map(|e| AggExt {
                parent_spec_id: e.parent_spec_id.clone(),
                min_version: None,
            }),
            cites: cites
                .iter()
                .map(|c| AggCite {
                    citing_rule_id: c.citing_rule_id.get(),
                    target_spec_id: c.target_spec_id.clone(),
                    target_rule_id: c.target_rule_id.get(),
                    target_invariant_name: match &c.target_kind {
                        CiteTargetKind::Rule => None,
                        CiteTargetKind::Invariant { name } => Some(name.clone()),
                    },
                })
                .collect(),
            tiers: tiers.to_vec(),
        }
    }
}

impl DomainAggregate {
    /// Build from corpus record types.
    ///
    /// `uses_components` maps imported component names to their home domain
    /// (from `uses { component:X } from <domain>` AST blocks). These are
    /// appended to the component list with `source_domain` set.
    ///
    /// `roots` carries the sorted `roots:` header values for this domain
    /// (may be empty when no `roots:` headers are declared).
    ///
    /// `enforcements` carries the pre-built enforcement aggregate records
    /// (may be empty when no `enforces:` headers are declared).
    pub fn from_corpus_records(
        domain: &DomainData,
        components: &[ComponentData],
        connections: &[ConnectionData],
        uses_components: &[(String, String)],
        roots: &[String],
        enforcements: Vec<AggEnforcementRecord>,
    ) -> Self {
        let mut agg_components: Vec<AggComponent> = components
            .iter()
            .map(|c| AggComponent {
                name: c.name.clone(),
                component_kind: c.component_kind.clone(),
                extends: c.extends.clone(),
                ports: c.ports.clone(),
                exposes: c.exposes.clone(),
                source_domain: None,
            })
            .collect();
        for (name, source_domain) in uses_components {
            agg_components.push(AggComponent {
                name: name.clone(),
                component_kind: "component".to_string(),
                extends: None,
                ports: Vec::new(),
                exposes: Vec::new(),
                source_domain: Some(source_domain.clone()),
            });
        }
        DomainAggregate {
            spec_id: domain.spec_id.clone(),
            title: domain.title.clone(),
            status: domain.status.as_str().to_string(),
            version: domain.version,
            file_path: domain.file_path.clone(),
            formatted: domain.formatted.clone(),
            roots: roots.to_vec(),
            enforcements,
            components: agg_components,
            connections: connections
                .iter()
                .map(|c| AggConnection {
                    id: c.id.clone(),
                    from: c.from.clone(),
                    to: c.to.clone(),
                    edge_type: c.edge_type.clone(),
                })
                .collect(),
        }
    }
}

impl EdgeTypeAggregate {
    /// Build from a corpus `EdgeTypeData` record.
    pub fn from_corpus_record(et: &EdgeTypeData) -> Self {
        EdgeTypeAggregate {
            name: et.name.clone(),
            file_path: et.file_path.clone(),
            attrs: et.attrs.clone(),
        }
    }
}

impl ComponentTypeAggregate {
    /// Build from a corpus `ComponentTypeData` record.
    pub fn from_corpus_record(ct: &ComponentTypeData) -> Self {
        ComponentTypeAggregate {
            name: ct.name.clone(),
            file_path: ct.file_path.clone(),
            description: ct.description.clone(),
        }
    }
}
