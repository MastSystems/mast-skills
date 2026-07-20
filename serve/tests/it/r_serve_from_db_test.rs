//! Exercises the DB-first corpus loading path end-to-end.
//!
//! Per `persist-layer` R8 `serve_db_first`: when `--db` points at a
//! synced database, `mast serve` loads the corpus from the redb
//! snapshot instead of re-parsing `.mspec` files. This test verifies
//! that a DB-loaded corpus is queryable over the GraphQL surface with
//! the same response shape as a live-parsed corpus.

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use mast_lang_testutil::{write_file, TempProject};
use mast_persist::{sync_corpus, CorpusHandle, RedbStore, SharedCache};
use mast_serve::{build_router, build_serve_schema};
use tower::ServiceExt;

/// Sync a one-spec corpus to SQLite, read it back via
/// `mast_persist::read`, build a serve router with that corpus, and
/// issue a `{ stats { specCount } }` query. Verifies the DB path
/// produces a valid GraphQL response with `specCount` == 1.
#[tokio::test]
async fn graphql_query_over_db_loaded_corpus() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "specs/alpha.mspec",
        "lang: mast/2\nspec: alpha\nstatus: active\nversion: 1\n",
    );

    // Sync the corpus into an in-memory SQLite store.
    let store = RedbStore::connect_in_memory()
        .await
        .expect("in-memory store connects");
    let cache = SharedCache::new();
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads from temp project");
    sync_corpus(&store, &cache, corpus, "snap-1", "specs")
        .await
        .expect("sync_corpus succeeds");
    cache.invalidate();

    // Read the corpus back from the DB.
    let db_corpus = mast_persist::read(&store, &cache, &proj.path, "specs")
        .await
        .expect("read from DB succeeds");

    // Build a serve router with the DB-loaded corpus.
    let schema = build_serve_schema();
    let router = build_router(schema, CorpusHandle::new(db_corpus), false);

    // Issue a GraphQL query via the standard in-process oneshot pattern.
    let req = Request::builder()
        .method(Method::POST)
        .uri("/graphql")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"query":"{ stats { specCount } }"}"#))
        .expect("request is well-formed");

    let resp = router.oneshot(req).await.expect("router dispatches");
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get(header::CONTENT_TYPE)
            .map(|v| v.to_str().unwrap_or("")),
        Some("application/json"),
        "R3 response_content_type"
    );

    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        json["data"]["stats"]["specCount"], 1,
        "DB-loaded corpus exposes 1 spec: {json}"
    );
}
