//! Integration tests for governance GraphQL resolvers.
//!
//! Exercises `Query.constitutions` and `Query.domainGovernance` against the
//! project's own `specs/` corpus, which carries the `mast-governance`
//! constitution with three tiers (baseline, standard, extended) and
//! `certify-mast-governance:` headers on governed specs.

use std::sync::Arc;

use mast_schema::{build_schema, execute_sync};
use mast_store::Corpus;

/// Build a `Corpus` over the project's own `specs/` directory.
fn project_corpus() -> Arc<Corpus> {
    let project_root = mast_lang_testutil::workspace_root();
    let (corpus, _issues) =
        crate::load_corpus(project_root.to_str().expect("project root path is UTF-8"))
            .expect("load project corpus");
    Arc::new(corpus)
}

/// Execute `query` against `corpus` under a fresh schema, asserting no
/// resolver errors, and return the JSON `data` payload.
fn run_query(corpus: Arc<Corpus>, query: &str) -> serde_json::Value {
    let schema = build_schema();
    let resp = execute_sync(&schema, corpus, query);
    assert!(
        resp.errors.is_empty(),
        "query resolver errors: {:?}",
        resp.errors
    );
    resp.data.into_json().expect("response data is JSON")
}

/// `Query.constitutions` returns at least one constitution (`mast-governance`)
/// with three tiers whose rule counts are non-zero and monotonically
/// non-decreasing (baseline <= standard <= extended).
#[test]
fn constitutions_returns_mast_governance_with_tiers() {
    let corpus = project_corpus();
    let data = run_query(
        corpus,
        r#"{ constitutions { id status tiers { name ruleCount } } }"#,
    );
    let constitutions = data["constitutions"]
        .as_array()
        .expect("constitutions is array");
    assert!(
        !constitutions.is_empty(),
        "expected at least one constitution in the project corpus"
    );

    let gov = constitutions
        .iter()
        .find(|c| c["id"].as_str() == Some("mast-governance"))
        .expect("mast-governance constitution must exist in the corpus");

    assert_eq!(
        gov["status"].as_str(),
        Some("active"),
        "mast-governance must have active status"
    );

    let tiers = gov["tiers"].as_array().expect("tiers is array");
    assert!(
        tiers.len() >= 2,
        "mast-governance must declare at least two tiers; got {}",
        tiers.len()
    );

    // Verify rule counts are positive and monotonically non-decreasing
    let mut prev_count = 0i64;
    for tier in tiers {
        let name = tier["name"].as_str().expect("tier name is string");
        let count = tier["ruleCount"].as_i64().expect("ruleCount is an integer");
        assert!(
            count > 0,
            "tier `{name}` must have ruleCount > 0, got {count}"
        );
        assert!(
            count >= prev_count,
            "tier `{name}` ruleCount ({count}) must be >= previous tier ({prev_count})"
        );
        prev_count = count;
    }
}

#[test]
fn constitution_compliance_returns_certified_specs() {
    let corpus = project_corpus();
    let data = run_query(
        corpus,
        r#"{ constitutionCompliance(constitutionId: "mast-governance") { constitutionId certifiedCount } }"#,
    );
    let gov = &data["constitutionCompliance"];
    assert!(!gov.is_null());
    assert_eq!(gov["constitutionId"].as_str(), Some("mast-governance"));
    assert!(gov["certifiedCount"].as_i64().unwrap_or(0) > 0);
}

#[test]
fn constitution_compliance_returns_null_for_unknown() {
    let corpus = project_corpus();
    let data = run_query(
        corpus,
        r#"{ constitutionCompliance(constitutionId: "nonexistent") { constitutionId } }"#,
    );
    assert!(data["constitutionCompliance"].is_null());
}

#[test]
fn constitutions_include_title_and_version() {
    let corpus = project_corpus();
    let data = run_query(corpus, r#"{ constitutions { id title version status } }"#);
    let arr = data["constitutions"].as_array().expect("array");
    let gov = arr
        .iter()
        .find(|c| c["id"].as_str() == Some("mast-governance"))
        .expect("mast-governance");
    assert!(gov["title"].as_str().is_some_and(|t| !t.is_empty()));
    assert!(gov["version"].as_i64().is_some_and(|v| v >= 1));
}

#[test]
fn governance_types_declared_in_sdl() {
    let schema = build_schema();
    let sdl = mast_schema::schema_sdl(&schema);
    assert!(sdl.contains("constitutions: [Constitution!]!"));
    assert!(
        sdl.contains("constitutionCompliance(constitutionId: String!): DomainGovernance"),
        "SDL:\n{sdl}"
    );
    assert!(
        sdl.contains("domainGovernanceDetail(domainId: String!): DomainGovernanceDetail"),
        "SDL:\n{sdl}"
    );
    assert!(
        sdl.contains("governanceFor(path: String!): GovernanceForResult!"),
        "SDL:\n{sdl}"
    );
}
