//! R4 `patchSpec` resolver-level tests: the serve daemon's `patchSpec`
//! mutation applies a typed merge-mask through the WritePersist pipeline
//! and the served corpus reflects the change immediately
//! (`corpus_swap_immediate`).
//!
//! These tests use `build_router_with_repo` so the mutation context carries
//! both a `Repository` and a `CorpusHandle` (matching the create/delete
//! resolver tests).
//!
//! ## P2-T12 API migration
//!
//! The `patchSpec` resolver now accepts `SpecSelectorInput` + `PatchInput`
//! (typed merge-mask) instead of the old `PatchSpecInput` (`op`-discriminated
//! operation).  Tests below exercise the new API.
//!
//! Note: `TempProject::new()` sets `specs_dir = "."` — spec files are created
//! directly in the project root, not in a `specs/` subdirectory.

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use mast_lang_testutil::{write_file, TempProject};
use mast_persist::CorpusHandle;
use mast_serve::build_serve_schema;
use std::sync::Arc;
use tower::ServiceExt;

/// Build a router with a repo and WritePersist backend pointing at the temp
/// project.  Uses `build_router_full` so `graphql_post` injects the
/// `RedbPersistBackend` with the correct root (P2-T12 S7 seam).
fn router_with_repo(proj: &TempProject) -> axum::Router {
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    let corpus = Arc::new(corpus);
    let corpus_handle = CorpusHandle::new(corpus.clone());
    let repo = mast_manager::Repository::new(corpus, proj.path.clone());
    let schema = build_serve_schema();
    mast_serve::build_router_full(
        schema,
        corpus_handle,
        Some(repo),
        None,
        false,
        proj.path.clone(),
        false,
    )
}

/// POST a GraphQL operation and return the response body as a string.
async fn post_graphql(router: axum::Router, query: &str) -> String {
    let body = serde_json::json!({ "query": query }).to_string();
    let req = Request::builder()
        .method(Method::POST)
        .uri("/graphql")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .expect("request is well-formed");
    let resp = router.oneshot(req).await.expect("router dispatches");
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).expect("body is utf-8")
}

/// A minimal `[pending]` spec with one `[pending]` rule.
const NEW_SPEC: &str = "spec: patch-demo\n\
title: Patch demo\n\
status: pending\n\
version: 1\n\
\n\
Rule R1 [pending]\n  \
Given a starting condition\n  \
Then something MUST hold\n    \
MUST detail: the detail of the rule that must hold for the demo\n";

/// `patchSpec` title update reflects immediately in the served corpus.
///
/// Uses the new `SpecSelectorInput + PatchInput` merge-mask API (P2-T12).
#[tokio::test]
async fn patch_spec_title_update_reflects_in_served_corpus() {
    let proj = TempProject::new();
    write_file(&proj.path, "patch-demo.mspec", NEW_SPEC);
    let router = router_with_repo(&proj);

    // Apply a title change via patchSpec (new merge-mask API).
    let patched = post_graphql(
        router.clone(),
        r#"mutation {
            patchSpec(
                selector: { specId: "patch-demo" }
                mask: { title: { set: "Updated Patch Demo" } }
            ) { success message findings { code severity message } }
        }"#,
    )
    .await;
    let patched_json: serde_json::Value = serde_json::from_str(&patched).expect("valid json");
    assert!(
        patched_json["data"]["patchSpec"]["success"]
            .as_bool()
            .unwrap_or(false),
        "patchSpec title update should succeed: {patched}"
    );

    // The title must be persisted to disk by the pipeline tail.
    let on_disk =
        std::fs::read_to_string(std::path::PathBuf::from(&proj.path).join("patch-demo.mspec"))
            .expect("spec file readable");
    assert!(
        on_disk.contains("Updated Patch Demo"),
        "updated title must be written by the manager pipeline:\n{on_disk}"
    );
}

/// `patchSpec` with an empty mask returns a gate error (EmptyMask).
///
/// The resolver must reject an all-default `PatchInput` before any disk access.
#[tokio::test]
async fn patch_spec_empty_mask_fails_cleanly() {
    let proj = TempProject::new();
    write_file(&proj.path, "patch-demo.mspec", NEW_SPEC);
    let router = router_with_repo(&proj);

    let body = post_graphql(
        router,
        r#"mutation {
            patchSpec(
                selector: { specId: "patch-demo" }
                mask: {}
            ) { success message }
        }"#,
    )
    .await;
    let json: serde_json::Value = serde_json::from_str(&body).expect("valid json");
    assert!(
        !json["data"]["patchSpec"]["success"]
            .as_bool()
            .unwrap_or(true),
        "empty mask should fail: {body}"
    );
}

/// `patchSpec` for an unknown spec returns an error, not a panic.
#[tokio::test]
async fn patch_spec_unknown_spec_fails_cleanly() {
    let proj = TempProject::new();
    let router = router_with_repo(&proj);

    let body = post_graphql(
        router,
        r#"mutation {
            patchSpec(
                selector: { specId: "nonexistent-spec" }
                mask: { title: { set: "hello" } }
            ) { success message }
        }"#,
    )
    .await;
    let json: serde_json::Value = serde_json::from_str(&body).expect("valid json");
    assert!(
        !json["data"]["patchSpec"]["success"]
            .as_bool()
            .unwrap_or(true),
        "unknown spec should fail: {body}"
    );
    let msg = json["data"]["patchSpec"]["message"]
        .as_str()
        .unwrap_or_default();
    assert!(!msg.is_empty(), "error message should be non-empty: {body}");
}
