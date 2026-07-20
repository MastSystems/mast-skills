//! T2.A resolver-level tests: `createSpec` with kind=march/mtypes and
//! `deleteSpec` extension-aware path resolution.
//!
//! RED: create with kind march must produce a `.march` file, not `.mspec`.
//! RED: delete of a .march spec must remove the `.march` file.
//!
//! These tests use `build_router_with_repo` so that the mutation context
//! carries both a `Repository` and a `CorpusHandle`.
//!
//! Note: `TempProject::new()` sets `specs_dir = "."` — spec files are
//! created directly in the project root, not in a `specs/` subdirectory.

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use mast_lang_testutil::{write_file, TempProject};
use mast_persist::CorpusHandle;
use mast_serve::{build_router_full, build_serve_schema};
use std::sync::Arc;
use tower::ServiceExt;

/// Build a router with a repo pointing at the temp project.
///
/// Uses `build_router_full` with `proj.path` as the `root` so that
/// `graphql_post` injects `RedbPersistBackend` with the correct working
/// directory (matching the pattern in `r_mutation_patch_test.rs`).
/// `build_router_with_repo` always passes `"."` which resolves to the
/// workspace root in tests — wrong for isolated `TempProject` fixtures.
fn router_with_repo(proj: &TempProject) -> axum::Router {
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    let corpus = Arc::new(corpus);
    let corpus_handle = CorpusHandle::new(corpus.clone());
    let repo = mast_manager::Repository::new(corpus, proj.path.clone());
    let schema = build_serve_schema();
    build_router_full(
        schema,
        corpus_handle,
        Some(repo),
        None,
        false,
        proj.path.clone(),
        false,
    )
}

/// POST a GraphQL mutation and return the response body as a string.
async fn post_mutation(router: axum::Router, query: &str) -> String {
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

/// T2.A RED-then-green: createSpec with kind=march must create a `.march`
/// file (not a phantom `.mspec`).
///
/// TempProject uses `specs_dir = "."` so the file appears directly in
/// the project root.
#[tokio::test]
async fn create_spec_with_kind_march_creates_march_file() {
    let proj = TempProject::new();
    let router = router_with_repo(&proj);

    let body = post_mutation(
        router,
        r#"mutation {
            createSpec(input: {
                specId: "demo-arch",
                title: "Demo arch",
                status: "new",
                kind: "march"
            }) { success message }
        }"#,
    )
    .await;

    let json: serde_json::Value = serde_json::from_str(&body).expect("valid json");
    assert!(
        json["data"]["createSpec"]["success"]
            .as_bool()
            .unwrap_or(false),
        "createSpec with kind=march should succeed: {body}"
    );

    // The .march file must exist (specs_dir = "." → file is at proj root).
    let march_path = std::path::PathBuf::from(&proj.path).join("demo-arch.march");
    assert!(
        march_path.exists(),
        "demo-arch.march must exist after create with kind=march; dir listing: {:?}",
        std::fs::read_dir(&proj.path).ok().map(|d| d
            .filter_map(|e| e.ok())
            .map(|e| e.file_name())
            .collect::<Vec<_>>())
    );

    // No phantom .mspec must exist.
    let mspec_path = std::path::PathBuf::from(&proj.path).join("demo-arch.mspec");
    assert!(
        !mspec_path.exists(),
        "phantom demo-arch.mspec must NOT exist"
    );
}

/// T2.A: deleteSpec of a .march spec must remove the `.march` file (not
/// try to remove a phantom `.mspec`).
#[tokio::test]
async fn delete_spec_removes_march_file_by_real_extension() {
    let proj = TempProject::new();
    // Stage a .march file directly in specs_dir (= ".").
    write_file(
        &proj.path,
        "arch-one.march",
        "spec: arch-one\ntitle: Arch One\nstatus: pending\nversion: 1\n\nComponents\n\nEdges\n",
    );

    let router = router_with_repo(&proj);

    let body = post_mutation(
        router,
        r#"mutation {
            deleteSpec(input: { specId: "arch-one" }) { success message }
        }"#,
    )
    .await;

    let json: serde_json::Value = serde_json::from_str(&body).expect("valid json");
    assert!(
        json["data"]["deleteSpec"]["success"]
            .as_bool()
            .unwrap_or(false),
        "deleteSpec of a .march spec should succeed: {body}"
    );

    // The .march file must be gone.
    let march_path = std::path::PathBuf::from(&proj.path).join("arch-one.march");
    assert!(
        !march_path.exists(),
        "arch-one.march must be removed after deleteSpec"
    );
}

/// T2.A: unknown kind string returns an error, not a panic.
#[tokio::test]
async fn create_spec_with_unknown_kind_returns_error() {
    let proj = TempProject::new();
    let router = router_with_repo(&proj);

    let body = post_mutation(
        router,
        r#"mutation {
            createSpec(input: {
                specId: "demo-bad",
                title: "Demo bad",
                kind: "yaml"
            }) { success message }
        }"#,
    )
    .await;

    let json: serde_json::Value = serde_json::from_str(&body).expect("valid json");
    assert!(
        !json["data"]["createSpec"]["success"]
            .as_bool()
            .unwrap_or(true),
        "createSpec with unknown kind should fail: {body}"
    );
    let msg = json["data"]["createSpec"]["message"]
        .as_str()
        .unwrap_or_default();
    assert!(
        msg.contains("unknown kind"),
        "error message should mention 'unknown kind': {body}"
    );
}
