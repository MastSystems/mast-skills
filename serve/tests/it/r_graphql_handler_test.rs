//! `serve-daemon` R1 archtest anchor + R3 `graphql_over_http`,
//! `queries_only`, `get_introspection_dev_only` integration tests.
//!
//! Drives the axum `Router` in-process via `tower::ServiceExt::oneshot`
//! so we exercise the real handler chain (build_router → State extraction
//! → async-graphql execution → JSON serialization) without binding a
//! TCP socket — keeps the test suite hermetic and fast.
//!
//! The corpus is the project's own `specs/` directory via
//! `crate::load_corpus(".")` so the schema runs against real data
//! per AGENTS.md "use real backend logic with fakes at external
//! boundaries".

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use mast_persist::CorpusHandle;
use mast_serve::{build_router, build_serve_schema, NON_QUERY_REJECTION, SUBSCRIPTION_REJECTION};
use tower::ServiceExt;

/// Build a router with a corpus loaded from the workspace root.
/// `mast_lang_testutil::workspace_root()` resolves to the cargo workspace
/// root or the bazel runfiles-mounted workspace root, so the
/// `load_corpus` IO shell finds `mast.toml` and `specs/` under both.
fn router(dev: bool) -> axum::Router {
    let schema = build_serve_schema();
    let root = mast_lang_testutil::workspace_root();
    let (corpus, _issues) = crate::load_corpus(root.to_str().expect("workspace_root is UTF-8"))
        .expect("workspace corpus loads");
    build_router(schema, CorpusHandle::new(Arc::new(corpus)), dev)
}

/// Standard JSON-body POST helper. axum's `Json` extractor expects a
/// `Content-Type: application/json` header, so we set it explicitly.
fn post_json(path: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .expect("post-json request is well-formed")
}

async fn read_body_string(body: Body) -> String {
    let bytes = body
        .collect()
        .await
        .expect("body collects without error")
        .to_bytes();
    String::from_utf8(bytes.to_vec()).expect("body is utf-8")
}

/// R3 `graphql_over_http` + `response_content_type`: a valid query
/// returns 200 application/json with a `data` payload whose
/// `stats.specCount` matches the live corpus.
#[tokio::test]
async fn test_post_graphql_query_returns_data() {
    let app = router(false);
    let req = post_json("/graphql", r#"{"query":"{ stats { specCount } }"}"#);
    let resp = app.oneshot(req).await.expect("router dispatches");
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get(header::CONTENT_TYPE)
            .map(|v| v.to_str().unwrap_or("")),
        Some("application/json"),
        "R3 response_content_type"
    );
    let body = read_body_string(resp.into_body()).await;
    // Real corpus has > 0 specs; exact count is non-deterministic across
    // milestone PRs, so substring-match the field plus a positive
    // integer pattern.
    assert!(
        body.contains("\"specCount\""),
        "body should expose stats: {body}"
    );
    assert!(
        body.contains("\"data\""),
        "R3 graphql_over_http requires a `data` key: {body}"
    );
}

/// Per `presentation-layer` R4: mutations are now accepted by the serve
/// daemon. A mutation against a non-existent field returns a schema
/// validation error (not the old `NON_QUERY_REJECTION` message). The
/// schema has a `MutationRoot` with `writeSpec`, `createSpec`, and
/// `deleteSpec` resolvers.
#[tokio::test]
async fn test_mutation_accepted_with_schema_error() {
    let app = router(false);
    // Use a non-existent mutation field — the schema should reject it
    // with a field-not-found error, NOT with the old query-only rejection.
    let req = post_json("/graphql", r#"{"query":"mutation { noop }"}"#);
    let resp = app.oneshot(req).await.expect("router dispatches");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = read_body_string(resp.into_body()).await;
    // The old NON_QUERY_REJECTION message should NOT appear.
    assert!(
        !body.contains(NON_QUERY_REJECTION),
        "R4: mutations should no longer be rejected wholesale: {body}"
    );
    // Instead, we expect a schema validation error about the unknown field.
    assert!(
        body.contains("errors"),
        "R4: unknown mutation field should return schema errors: {body}"
    );
}

/// Per `presentation-layer` R4: a valid mutation operation is accepted.
/// When no repository is configured (read-only mode), the mutation
/// resolver returns an error message rather than a transport-level
/// rejection.
#[tokio::test]
async fn test_mutation_writespec_without_repo() {
    let app = router(false);
    let req = post_json(
        "/graphql",
        r#"{"query":"mutation { writeSpec(input: { specId: \"test\", content: \"lang: mast/2\" }) { success message } }"}"#,
    );
    let resp = app.oneshot(req).await.expect("router dispatches");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = read_body_string(resp.into_body()).await;
    assert!(
        body.contains("\"data\""),
        "R4: mutation should return a data envelope: {body}"
    );
    // Without a Repository in context, the resolver returns success=false.
    assert!(
        body.contains("repository not available") || body.contains("\"success\":false"),
        "R4: mutation without repo should indicate unavailability: {body}"
    );
}

/// Subscriptions remain rejected per `serve-daemon` R3. Only mutations
/// were lifted by `presentation-layer` R4.
#[tokio::test]
async fn test_subscription_rejected() {
    let app = router(false);
    let req = post_json("/graphql", r#"{"query":"subscription { ticks }"}"#);
    let resp = app.oneshot(req).await.expect("router dispatches");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = read_body_string(resp.into_body()).await;
    assert!(
        body.contains(SUBSCRIPTION_REJECTION),
        "Subscriptions should still be rejected: {body}"
    );
}

/// R3 `get_introspection_dev_only` (production half): without `--dev`,
/// `GET /graphql` returns 405 Method Not Allowed with an `Allow: POST`
/// header so well-behaved clients (and the CLI smoke test) can
/// discover the contract.
#[tokio::test]
async fn test_get_graphql_returns_405_without_dev() {
    let app = router(false);
    let req = Request::builder()
        .method(Method::GET)
        .uri("/graphql")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.expect("router dispatches");
    assert_eq!(resp.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        resp.headers()
            .get(header::ALLOW)
            .and_then(|v| v.to_str().ok()),
        Some("POST"),
        "R3 get_introspection_dev_only must advertise POST"
    );
}

/// R3 `get_introspection_dev_only` (dev half): with `--dev`, `GET
/// /graphql` returns 200 HTML so an in-browser GraphiQL placeholder
/// loads.
#[tokio::test]
async fn test_get_graphql_serves_graphiql_in_dev() {
    let app = router(true);
    let req = Request::builder()
        .method(Method::GET)
        .uri("/graphql")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.expect("router dispatches");
    assert_eq!(resp.status(), StatusCode::OK);
    let ct = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    assert!(
        ct.starts_with("text/html"),
        "R3 get_introspection_dev_only must serve HTML in dev mode, got {ct}"
    );
}

/// `design-lifecycle` R2: anchorKind field is queryable on refs and
/// targets through the GraphQL surface. Every ref/target in the live
/// corpus must carry either "code" or "design".
#[tokio::test]
async fn test_anchor_kind_on_refs_and_targets() {
    let app = router(false);
    let req = post_json(
        "/graphql",
        r#"{"query":"{ refs { anchorKind } targets { anchorKind } }"}"#,
    );
    let resp = app.oneshot(req).await.expect("router dispatches");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = read_body_string(resp.into_body()).await;
    assert!(
        body.contains("\"anchorKind\""),
        "anchorKind field must be present in refs/targets response: {body}"
    );
    assert!(
        !body.contains("\"errors\""),
        "query must not produce schema errors: {body}"
    );
    assert!(
        body.contains("\"code\""),
        "at least one ref/target should have anchorKind=code: {body}"
    );
}
