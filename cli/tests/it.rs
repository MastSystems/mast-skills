//! Consolidated integration-test entry point for `mast-cli`.
//!
//! Each topic file under `tests/it/` was previously its own test
//! binary; collapsing them removes N×M linker cost. The topic files
//! themselves keep their existing `#[path]`-based aggregation of
//! per-rule subfiles under `tests/it/<topic>/`.
fn load_corpus(root: &str) -> Result<(mast_store::Corpus, Vec<mast_store::LoadIssue>), String> {
    let (graph, issues, root_str, specs_dir_str) =
        mast_lint::load_corpus_inputs(root).map_err(|e| e.to_string())?;
    Ok((
        mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str),
        issues,
    ))
}

#[path = "it/cli_api_contract.rs"]
mod cli_api_contract;
#[path = "it/cli_lang_march.rs"]
mod cli_lang_march;
#[path = "it/cli_query.rs"]
mod cli_query;
#[path = "it/cli_spec.rs"]
mod cli_spec;
#[path = "it/dep_topology.rs"]
mod dep_topology;
#[path = "it/diagnostic_surface.rs"]
mod diagnostic_surface;
#[path = "it/doctor.rs"]
mod doctor;
#[path = "it/doctor_catalog.rs"]
mod doctor_catalog;
#[path = "it/example_ledger.rs"]
mod example_ledger;
#[path = "it/explain.rs"]
mod explain;
#[path = "it/gov_cli.rs"]
mod gov_cli;
#[path = "it/link_broken_projections.rs"]
mod link_broken_projections;
#[path = "it/prose_width_drift.rs"]
mod prose_width_drift;
