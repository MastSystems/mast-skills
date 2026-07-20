//! Consolidated integration-test entry point for `mast-serve`.
fn load_corpus(root: &str) -> Result<(mast_store::Corpus, Vec<mast_store::LoadIssue>), String> {
    let (graph, issues, root_str, specs_dir_str) =
        mast_lint::load_corpus_inputs(root).map_err(|e| e.to_string())?;
    Ok((
        mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str),
        issues,
    ))
}

#[path = "it/r_asset_embed_test.rs"]
mod r_asset_embed_test;
#[path = "it/r_graphql_handler_test.rs"]
mod r_graphql_handler_test;
#[path = "it/r_hot_reload_test.rs"]
mod r_hot_reload_test;
#[path = "it/r_idle_lifecycle_test.rs"]
mod r_idle_lifecycle_test;
#[path = "it/r_invalidate_coherence_test.rs"]
mod r_invalidate_coherence_test;
#[path = "it/r_mutation_cas_test.rs"]
mod r_mutation_cas_test;
#[path = "it/r_mutation_kind_test.rs"]
mod r_mutation_kind_test;
#[path = "it/r_mutation_patch_test.rs"]
mod r_mutation_patch_test;
#[path = "it/r_serve_from_db_test.rs"]
mod r_serve_from_db_test;
#[path = "it/r_stale_snapshot_test.rs"]
mod r_stale_snapshot_test;
