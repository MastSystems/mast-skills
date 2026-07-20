//! Build-time enforcement of `projection-schema` v5 R10 `cost_and_depth_limits`.
//!
//! Every constructed `Schema` instance MUST configure async-graphql's depth
//! and complexity limits with the documented defaults: `max_depth = 16`
//! and `max_complexity = 10_000`. The limits apply uniformly to in-process
//! CLI invocations and HTTP-served queries — the in-process path MUST NOT
//! bypass them. A query that exceeds either limit MUST be rejected before
//! any resolver runs.
//!
//! The three checks in this file mirror the `MUST verified` constraint on
//! R10: (1) a query whose depth and complexity are both within the
//! configured defaults executes successfully and reports no errors;
//! (2) a query whose nesting depth exceeds the configured `max_depth` is
//! rejected with the depth-limit error before any resolver runs; (3) a
//! query whose computed complexity exceeds the configured `max_complexity`
//! is rejected with the complexity-limit error before any resolver runs.
//!
//! The over-limit cases use [`build_schema_with_limits`] at tight caps
//! (depth = 4, complexity = 12) per R10 `limits_tunable_at_constructor`.
//! The validator fires identically at any tunable limit, so a query that
//! is barely past depth 4 / complexity 12 proves the same gate as a query
//! that is barely past depth 16 / complexity 10_000 — at a fraction of the
//! parse cost. Earlier iterations sized the over-complexity test at 10_500
//! aliased fields (~280 KB query string) and dominated the test gate
//! (~7 min, MastSystems/mast-skills#55) because async-graphql tokenizes and
//! allocates an AST node per selection before the validator runs.

use std::sync::Arc;

use mast_lang_testutil::TempProject;
use mast_schema::{build_schema, build_schema_with_limits, execute_sync};
use mast_store::Corpus;

/// Construct an empty corpus over a fresh temp directory. The limit checks
/// validate the schema's depth/complexity gates BEFORE resolver execution,
/// so the corpus content is irrelevant — an empty one keeps the test fast
/// and free of project-corpus drift.
fn empty_corpus() -> Arc<Corpus> {
    let project = TempProject::new();
    let (corpus, _issues) = crate::load_corpus(&project.path).expect("empty corpus loads");
    Arc::new(corpus)
}

/// Sanity-check: a small query within the configured limits (depth and
/// complexity well under 16 / 10_000) executes successfully. Pins the
/// expectation that the documented defaults leave room for realistic
/// queries.
#[test]
fn within_limits_query_executes_successfully() {
    let schema = build_schema();
    let resp = execute_sync(&schema, empty_corpus(), "{ stats { specCount } }");
    assert!(
        resp.errors.is_empty(),
        "in-limits query must execute without errors; got: {:?}",
        resp.errors
    );
    // And the data is populated (the resolver actually ran).
    let data = resp.data.into_json().expect("response data is JSON");
    assert!(
        data["stats"]["specCount"].is_number(),
        "stats.specCount should be a number, got: {:?}",
        data
    );
}

/// A query whose nesting depth exceeds the configured `max_depth` MUST be
/// rejected before any resolver runs. We build the schema at a tight cap
/// (`max_depth = 4`) via [`build_schema_with_limits`] per R10
/// `limits_tunable_at_constructor`, then issue a query whose nesting depth
/// sits just past that cap. The cross-layer pair
/// `Spec.attachedComponents -> Component.attachedFromSpecs` alternates
/// between L7 and L6 indefinitely and contributes two levels of nesting
/// per repeat; three repeats yields depth ~6 plus outer wrappers,
/// comfortably exceeding 4. Testing the gate at depth 4 proves the same
/// validator behaviour as testing at depth 16 — the production default —
/// without forcing async-graphql to parse a deeper document.
#[test]
fn over_depth_query_is_rejected_before_resolution() {
    let schema = build_schema_with_limits(4, 10_000);
    let mut deep_query = String::from("{ spec(args: { id: \"core\" }) {");
    let pairs = 3;
    for _ in 0..pairs {
        deep_query.push_str(" attachedComponents { attachedFromSpecs {");
    }
    deep_query.push_str(" id");
    for _ in 0..pairs {
        deep_query.push_str(" } }");
    }
    deep_query.push_str(" } }");

    let resp = execute_sync(&schema, empty_corpus(), &deep_query);
    assert!(
        !resp.errors.is_empty(),
        "over-depth query MUST be rejected; got no errors and data: {:?}",
        resp.data
    );
    let msg = resp.errors[0].message.as_str();
    assert!(
        msg.to_ascii_lowercase().contains("nested too deep")
            || msg.to_ascii_lowercase().contains("depth"),
        "expected depth-limit error message; got: {msg:?}"
    );
}

/// A query whose computed complexity exceeds the configured `max_complexity`
/// MUST be rejected before any resolver runs. We build the schema at a
/// tight cap (`max_complexity = 12`) via [`build_schema_with_limits`] per
/// R10 `limits_tunable_at_constructor`, then issue 14 aliased root fields.
/// async-graphql's default complexity is "1 per field", so 14 aliases
/// comfortably exceed 12. The validator fires identically at any tunable
/// limit; testing at 12 pins the same gate as testing at 10_000 — the
/// production default — without forcing async-graphql to tokenize a
/// ~280 KB document and allocate 10_500 AST nodes (the regression captured
/// in MastSystems/mast-skills#55).
#[test]
fn over_complexity_query_is_rejected_before_resolution() {
    let schema = build_schema_with_limits(16, 12);
    let mut q = String::from("{");
    for i in 0..14 {
        q.push_str(&format!(" a{i}: stats {{ specCount }}"));
    }
    q.push_str(" }");
    let resp = execute_sync(&schema, empty_corpus(), &q);
    assert!(
        !resp.errors.is_empty(),
        "over-complexity query MUST be rejected; got no errors and data: {:?}",
        resp.data
    );
    let msg = resp.errors[0].message.as_str();
    assert!(
        msg.to_ascii_lowercase().contains("complex")
            || msg.to_ascii_lowercase().contains("complexity"),
        "expected complexity-limit error message; got: {msg:?}"
    );
}
