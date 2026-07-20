//! Consolidated integration-test entry point for `mast-schema`.
fn load_corpus(root: &str) -> Result<(mast_store::Corpus, Vec<mast_store::LoadIssue>), String> {
    let (graph, issues, root_str, specs_dir_str) =
        mast_lint::load_corpus_inputs(root).map_err(|e| e.to_string())?;
    Ok((
        mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str),
        issues,
    ))
}

#[path = "it/catalog_registry_totality.rs"]
mod catalog_registry_totality;
#[path = "it/graphql_golden.rs"]
mod graphql_golden;
#[path = "it/no_generic_args.rs"]
mod no_generic_args;
#[path = "it/no_hand_written_object_outside_carveouts.rs"]
mod no_hand_written_object_outside_carveouts;
#[path = "it/r_cost_and_depth_limits.rs"]
mod r_cost_and_depth_limits;
#[path = "it/r_governance_resolvers.rs"]
mod r_governance_resolvers;
#[path = "it/r_lintfmt_resolvers.rs"]
mod r_lintfmt_resolvers;
#[path = "it/r_resolver_completeness.rs"]
mod r_resolver_completeness;
#[path = "it/schema_graphql_drift.rs"]
mod schema_graphql_drift;
