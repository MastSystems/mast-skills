//! Consolidated integration-test entry point for `mast-store`.
fn load_corpus(root: &str) -> Result<(mast_store::Corpus, Vec<mast_store::LoadIssue>), String> {
    let (graph, issues, root_str, specs_dir_str) =
        mast_lint::load_corpus_inputs(root).map_err(|e| e.to_string())?;
    Ok((
        mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str),
        issues,
    ))
}

#[path = "it/blocking_specs_test.rs"]
mod blocking_specs_test;
#[path = "it/corpus_plumbing_test.rs"]
mod corpus_plumbing_test;
#[path = "it/corpus_test.rs"]
mod corpus_test;
#[path = "it/gov_facets2_test.rs"]
mod gov_facets2_test;
#[path = "it/gov_facets_test.rs"]
mod gov_facets_test;
#[path = "it/l6_ingestion_test.rs"]
mod l6_ingestion_test;
#[path = "it/resolved_connections_test.rs"]
mod resolved_connections_test;
#[path = "it/traverse_test.rs"]
mod traverse_test;
