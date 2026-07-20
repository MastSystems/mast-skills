#![forbid(unsafe_code)]

//! Stats / aggregate types projected from `Corpus::stats`.

use async_graphql::SimpleObject;
use mast_store::CorpusStats;

#[derive(SimpleObject, Clone, Debug)]
pub struct StatusCount {
    pub status: String,
    pub count: u32,
}

#[derive(SimpleObject, Clone, Debug)]
pub struct Stats {
    pub spec_count: u32,
    pub rule_count: u32,
    pub ref_count: u32,
    pub target_count: u32,
    pub dep_count: u32,
    pub def_count: u32,
    pub inv_count: u32,
    pub specs_by_status: Vec<StatusCount>,
    pub rules_by_status: Vec<StatusCount>,
    pub governance_constitutions: u32,
    pub governance_governed_specs: u32,
    pub governance_governed_specs_raw: u32,
    pub governance_certified: u32,
    pub governance_pending: u32,
    pub governance_waived: u32,
}

impl Stats {
    pub fn from_corpus_stats(s: CorpusStats, gov: GovernanceStats) -> Self {
        let specs_by_status = histogram(&s.specs_by_status);
        let rules_by_status = histogram(&s.rules_by_status);
        Stats {
            spec_count: s.spec_count as u32,
            rule_count: s.rule_count as u32,
            ref_count: s.ref_count as u32,
            target_count: s.target_count as u32,
            dep_count: s.dep_count as u32,
            def_count: s.def_count as u32,
            inv_count: s.inv_count as u32,
            specs_by_status,
            rules_by_status,
            governance_constitutions: gov.constitutions,
            governance_governed_specs: gov.governed_specs,
            governance_governed_specs_raw: gov.governed_specs_raw,
            governance_certified: gov.certified,
            governance_pending: gov.pending,
            governance_waived: gov.waived,
        }
    }
}

#[derive(Default)]
pub struct GovernanceStats {
    pub constitutions: u32,
    pub governed_specs: u32,
    pub governed_specs_raw: u32,
    pub certified: u32,
    pub pending: u32,
    pub waived: u32,
}

fn histogram(m: &std::collections::HashMap<mast_store::Lifecycle, usize>) -> Vec<StatusCount> {
    let mut entries: Vec<(String, u32)> = m
        .iter()
        .map(|(k, v)| (k.as_str().to_string(), *v as u32))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries
        .into_iter()
        .map(|(status, count)| StatusCount { status, count })
        .collect()
}
