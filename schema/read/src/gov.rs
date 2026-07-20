#![forbid(unsafe_code)]

//! Governance GraphQL object types projected from `Corpus` governance facets.
//!
//! Per `projection-schema` R2, every type here has a 1:1 correspondence with
//! a `Corpus` facet method. The two root fields (`constitutions`,
//! `domainGovernance`) live on [`QueryRootGovernance`] in `query.rs`.
//!
//! ## Types
//!
//! * [`ConstitutionTier`] — a single tier entry in a constitution's `Tiers`
//!   block, carrying the tier name and the number of rules it resolves to.
//! * [`Constitution`] — a spec with `kind: constitution`, projected from
//!   `Corpus::constitutions` + `Corpus::tier_names_for` +
//!   `Corpus::tier_rule_set`.
//! * [`DomainGovernance`] — compliance summary for all specs governed by a
//!   constitution, projected from the single `Corpus::constitution_compliance`
//!   rollup facet (per-rule classification, not mere block presence).

use std::collections::HashSet;

use async_graphql::SimpleObject;
use mast_internal_graph_core::SpecData;
use mast_store::{DomainEnforcementRecord, SpecId};

// ─── ConstitutionTier ─────────────────────────────────────────────────────────

/// A single named tier in a constitution's `Tiers` block, with the count of
/// rules the tier resolves to. Projected from `Corpus::tier_names_for` and
/// `Corpus::tier_rule_set`.
#[derive(SimpleObject, Clone, Debug)]
pub struct ConstitutionTier {
    /// Tier name as declared in the `Tiers` block (e.g. `"baseline"`,
    /// `"extended"`).
    pub name: String,
    /// Number of rule IDs resolved for this tier. Additive syntax
    /// (`baseline + R13`) and wildcards (`R*`) are resolved at corpus ingest
    /// time, so this count reflects the fully expanded set. Equal to
    /// `rules.len()`.
    pub rule_count: i32,
    /// Zero-based position of this tier within the constitution's `Tiers`
    /// block, in document order. Backs the `describe constitution` tier total
    /// order (gov-constitution). Non-null: every tier has a definite position.
    pub position: i32,
    /// The fully-resolved, sorted rule-id set for this tier (the same set
    /// `Corpus::tier_rule_set` returns, of which `rule_count` is the
    /// cardinality). Non-null list; empty for a tier that resolves to no
    /// rules.
    pub rules: Vec<i32>,
}

// ─── DomainComplianceEntry ──────────────────────────────────────────────────────

/// One row of a constitution's enforcing-domains compliance table, projected
/// from the [`mast_store::catalog::ConstitutionEnforcingDomains`] catalog entry.
/// Backs `Constitution.enforcingDomains` and the `mast describe constitution`
/// compliance table (ADR-009 Lane U / US-C).
#[derive(SimpleObject, Clone, Debug)]
pub struct DomainComplianceEntry {
    /// The enforcing domain's spec ID.
    pub domain: String,
    /// The tier name this domain enforces against.
    pub tier: String,
    /// `{certified}/{total}` cell — the count of tier rules this domain has
    /// certified over the tier's total rule count.
    pub certified: String,
    /// Count of tier rules neither certified nor waived.
    pub pending: i32,
    /// Count of tier rules waived.
    pub waived: i32,
    /// Precomputed compliance status label (`CERTIFIED` /
    /// `CERTIFIED WITH WAIVERS` / `CERTIFYING (n%)`).
    pub status: String,
}

impl From<mast_store::catalog::DomainComplianceRow> for DomainComplianceEntry {
    fn from(r: mast_store::catalog::DomainComplianceRow) -> Self {
        DomainComplianceEntry {
            certified: format!("{}/{}", r.certified_count, r.tier_total),
            domain: r.domain,
            tier: r.tier,
            pending: r.pending_count as i32,
            waived: r.waived_count as i32,
            status: r.status,
        }
    }
}

// ─── Constitution ─────────────────────────────────────────────────────────────

/// A spec with `kind: constitution` in the corpus. Projected from
/// `Corpus::constitutions`. The `tiers` list is populated via
/// `Corpus::tier_names_for` + `Corpus::tier_rule_set` so callers do not need
/// a separate tiers query.
#[derive(SimpleObject, Clone, Debug)]
pub struct Constitution {
    /// The spec ID of this constitution (e.g. `"gov-constitution"`).
    pub id: String,
    /// Title of the constitution spec.
    pub title: String,
    /// Version of the constitution spec.
    pub version: i32,
    /// Lifecycle status string (e.g. `"active"`, `"pending"`). Matches the
    /// `Lifecycle::as_str()` value used elsewhere in the schema.
    pub status: String,
    /// Tier entries in document order, as declared in the `Tiers` block.
    /// Empty when the constitution has no `Tiers` block.
    pub tiers: Vec<ConstitutionTier>,
    /// Number of governed specs certified for this constitution.
    pub certified_count: i32,
    /// Number of governed specs pending for this constitution.
    pub pending_count: i32,
    /// Number of governed specs unclaimed (no compliance declaration).
    pub unclaimed_count: i32,
    /// Total number of governed specs for this constitution.
    pub governed_count: i32,
    /// Per-domain compliance table over the domains enforcing this
    /// constitution, in lex domain-id order. Projected from the
    /// `ConstitutionEnforcingDomains` catalog entry. Backs the
    /// `mast describe constitution` compliance table (ADR-009 Lane U / US-C).
    pub enforcing_domains: Vec<DomainComplianceEntry>,
    /// Count of domains in the corpus that do NOT enforce this constitution
    /// (`total_domains - enforcing_domains.len()`). Backs the
    /// `Unenforced domains:` line of `describe constitution`.
    pub unenforced_domains: i32,
}

impl Constitution {
    /// Project a [`SpecData`] for a constitution spec into the GraphQL
    /// [`Constitution`] object. The `tier_names` and `tier_rule_set` data
    /// come from `Corpus` facet methods called before projection.
    ///
    /// `tier_entries` is a document-order `Vec` of `(tier_name, rule_ids)`
    /// pairs produced by the resolver from `Corpus::tier_names_for` and
    /// `Corpus::tier_rule_set` (the rule-id `Vec` already sorted). The tier's
    /// zero-based `position` is its index in this document-order vec.
    pub fn from_spec_data(
        data: &SpecData,
        tier_entries: Vec<(String, Vec<i32>)>,
        compliance: (i32, i32, i32, i32),
        enforcing_domains: Vec<DomainComplianceEntry>,
        unenforced_domains: i32,
    ) -> Self {
        Constitution {
            id: data.spec_id.as_str().to_string(),
            title: data.title.clone(),
            version: data.version as i32,
            status: data.status.as_str().to_string(),
            tiers: tier_entries
                .into_iter()
                .enumerate()
                .map(|(position, (name, rules))| ConstitutionTier {
                    name,
                    rule_count: rules.len() as i32,
                    position: position as i32,
                    rules,
                })
                .collect(),
            certified_count: compliance.0,
            pending_count: compliance.1,
            unclaimed_count: compliance.2,
            governed_count: compliance.3,
            enforcing_domains,
            unenforced_domains,
        }
    }
}

// ─── DomainGovernance ─────────────────────────────────────────────────────────

/// Compliance summary for all specs governed by a constitution. Projected from
/// `Corpus::governed_specs_for`. Each count reflects the number of governed
/// specs whose highest-priority compliance declaration matches that variant:
///
/// * `certified_count` — specs that certify via a mast/3 `Compliance <id>`
///   block OR a legacy `certify-<id>:` header.
/// * `pending_count` — specs with `pending-<id>:` but no certification.
/// * `waived_count` — specs with `waive-<id>:` but no certify or pending.
/// * `unclaimed_count` — governed specs with none of the above declarations.
#[derive(SimpleObject, Clone, Debug)]
pub struct DomainGovernance {
    /// The constitution spec ID this summary is scoped to.
    pub constitution_id: String,
    /// Number of governed specs that have declared full certification (a
    /// mast/3 `Compliance <id>` block or a legacy `certify-<id>:` header).
    pub certified_count: i32,
    /// Number of governed specs that have a `pending-<id>:` declaration.
    pub pending_count: i32,
    /// Number of governed specs that have a `waive-<id>:` declaration.
    pub waived_count: i32,
    /// Number of governed specs with no compliance declaration for this
    /// constitution.
    pub unclaimed_count: i32,
}

impl DomainGovernance {
    /// Build a [`DomainGovernance`] summary from the single
    /// [`mast_store::Corpus::constitution_compliance`] rollup facet. Each
    /// governed spec is bucketed by the per-rule classification ladder (see the
    /// facet docs) rather than by mere `Compliance`-block presence:
    ///
    /// * `certified_count` — specs that fully certify every tier rule.
    /// * `pending_count` — specs partially certified (some tier rules certified,
    ///   some not) — the rollup's `certifying` bucket.
    /// * `waived_count` — always 0: a spec is never bucketed "waived" at the
    ///   spec level; rule-instance waivers do not make a governed spec waived.
    /// * `unclaimed_count` — specs with no tier rule certified.
    pub fn from_rollup(constitution_id: &SpecId, rollup: &mast_store::ComplianceRollup) -> Self {
        DomainGovernance {
            constitution_id: constitution_id.as_str().to_string(),
            certified_count: rollup.certified as i32,
            pending_count: rollup.certifying as i32,
            waived_count: 0,
            unclaimed_count: rollup.unclaimed as i32,
        }
    }
}

// R2 new types

#[derive(SimpleObject, Clone, Debug)]
pub struct EnforcementEntry {
    pub constitution_id: String,
    pub tier_name: String,
    pub certified: i32,
    pub pending: i32,
    pub waived: i32,
    pub status: String,
    /// Sorted in-tier rule IDs certified for this enforcement. Backs the
    /// `mast describe governance` text renderer's `Certified: R… (n/total)`
    /// line so the daemon path reproduces the in-process bytes exactly.
    pub certified_rules: Vec<i32>,
    /// Sorted in-tier rule IDs pending (neither certified nor waived).
    pub pending_rules: Vec<i32>,
    /// Sorted in-tier rule IDs waived.
    pub waived_rules: Vec<i32>,
    /// Total distinct rules in the enforced tier (the denominator on the
    /// `Certified:` line).
    pub tier_total: i32,
}

#[derive(SimpleObject, Clone, Debug)]
pub struct DomainGovernanceDetail {
    pub domain_id: String,
    pub march_file: String,
    pub roots: Vec<String>,
    pub enforcements: Vec<EnforcementEntry>,
    pub unenforced_active_constitutions: Vec<String>,
    pub governed_spec_count: i32,
}

#[derive(SimpleObject, Clone, Debug)]
pub struct GovernanceForEnforcement {
    pub constitution_id: String,
    pub tier_name: String,
    pub rule_range: String,
}

#[derive(SimpleObject, Clone, Debug)]
pub struct GovernanceForResult {
    pub file: String,
    pub domain: Option<String>,
    pub march_file: Option<String>,
    pub root: Option<String>,
    pub enforced_constitutions: Vec<GovernanceForEnforcement>,
}

pub fn file_ref_path(file_ref: &str) -> &str {
    let path = file_ref.strip_prefix("@file=").unwrap_or(file_ref);
    let path = if let Some(idx) = path.find('#') {
        &path[..idx]
    } else {
        path
    };
    let path = if let Some(idx) = path.find(':') {
        &path[..idx]
    } else {
        path
    };
    let mut path = path;
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    if path == "." {
        ""
    } else {
        path
    }
}

pub fn format_rule_ids_set(ids: &HashSet<u32>) -> String {
    let mut sorted: Vec<u32> = ids.iter().copied().collect();
    sorted.sort_unstable();
    if sorted.is_empty() {
        return String::new();
    }
    if sorted.len() > 1 {
        let min = *sorted.first().unwrap();
        let max = *sorted.last().unwrap();
        if (max - min + 1) as usize == sorted.len() {
            return format!("R{}-R{}", min, max);
        }
    }
    sorted
        .iter()
        .map(|id| format!("R{}", id))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn compliance_label_from_record(
    tier_rules: &HashSet<u32>,
    record: &DomainEnforcementRecord,
) -> String {
    if tier_rules.is_empty() {
        return "CERTIFYING (0%)".to_string();
    }
    let total = tier_rules.len();
    let cs: HashSet<u32> = record.certified.iter_u32().collect();
    let ws: HashSet<u32> = record.waived.iter_u32().collect();
    let cc = tier_rules.iter().filter(|r| cs.contains(r)).count();
    let wc = tier_rules.iter().filter(|r| ws.contains(r)).count();
    let pc = tier_rules
        .iter()
        .filter(|r| !cs.contains(r) && !ws.contains(r))
        .count();
    if pc == 0 && wc == 0 {
        "CERTIFIED".to_string()
    } else if pc == 0 && wc > 0 {
        "CERTIFIED WITH WAIVERS".to_string()
    } else {
        format!("CERTIFYING ({}%)", (cc * 100) / total)
    }
}
