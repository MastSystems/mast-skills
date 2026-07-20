//! Exercises the hot-reload path end-to-end via `CorpusHandle::spawn_poll`:
//! writes a second snapshot to a file-based redb database, starts the poll
//! task with a short interval, sleeps briefly in real time, and verifies
//! the router returns updated data without a restart.
//!
//! Per `persist-layer` R11: the poll loop lives in `mast-persist` and is
//! the only path that calls `CorpusHandle::swap` (pub(crate)). Serve tests
//! observe the effect through the router's GraphQL response.

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use mast_lang_testutil::{write_file, TempProject};
use mast_persist::{sync_corpus, CorpusHandle, SharedCache};
use mast_serve::{build_router, build_serve_schema};
use std::path::PathBuf;
use tokio::time::Duration;
use tower::ServiceExt;

#[tokio::test]
async fn hot_reload_via_spawn_poll_is_visible_to_next_request() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "specs/alpha.mspec",
        "lang: mast/2\nspec: alpha\nstatus: active\nversion: 1\n",
    );

    let db_path: PathBuf = format!("{}/mast.redb", proj.path).into();

    // Open the store once and reuse it for both syncs and the poll task;
    // redb takes an exclusive file lock so a second open on the same path
    // would fail.
    let (handle, store) = {
        // First, sync the initial corpus into the file DB.
        let (corpus1, _) = crate::load_corpus(&proj.path).expect("load");
        let (handle, store) = match CorpusHandle::from_db_path(&db_path, &proj.path, "specs").await
        {
            Ok(Some(pair)) => pair,
            Ok(None) => {
                // Empty DB — create it, sync, then re-load.
                let store = mast_persist::RedbStore::connect(&db_path)
                    .await
                    .expect("store");
                let cache = SharedCache::new();
                sync_corpus(&store, &cache, corpus1, "snap-1", "specs")
                    .await
                    .expect("sync");
                let handle = CorpusHandle::new(cache.get().expect("cache warmed"));
                (handle, store)
            }
            Err(e) => panic!("from_db_path: {e}"),
        };
        (handle, store)
    };

    let schema = build_serve_schema();
    let router = build_router(schema, handle.clone(), false);

    // Query 1 — one spec.
    let resp1 = graphql_query(router.clone(), "{ stats { specCount } }").await;
    let json1: serde_json::Value = serde_json::from_slice(&resp1).unwrap();
    assert_eq!(
        json1["data"]["stats"]["specCount"], 1,
        "before reload: {json1}"
    );

    // Add a second spec and write a new snapshot through the same store.
    write_file(
        &proj.path,
        "specs/beta.mspec",
        "lang: mast/2\nspec: beta\nstatus: active\nversion: 1\n",
    );
    let (corpus2, _) = crate::load_corpus(&proj.path).expect("load 2");
    let cache2 = SharedCache::new();
    sync_corpus(&store, &cache2, corpus2, "snap-2", "specs")
        .await
        .expect("sync 2");

    // Start the poll with a short interval so the test doesn't have to wait
    // the full 2 s production cadence. The poll task takes the same store
    // — cloning is cheap (inner Arc<Database>).
    // Snapshot-name fast path only (no drift hooks): this test commits a new
    // snapshot name via a sibling `sync_corpus`, so the poll detects the name
    // change. The disk-hash drift path is exercised by the coherence test.
    handle.spawn_poll(
        store.clone(),
        proj.path.clone(),
        "specs".to_string(),
        Duration::from_millis(10),
        None,
        None,
    );

    // Sleep long enough for the poll task to detect the new snapshot and
    // call swap. 200 ms >> the 10 ms interval and the redb read cost.
    tokio::time::sleep(Duration::from_millis(200)).await;

    // Query 2 — same router handle, now sees two specs.
    let resp2 = graphql_query(router, "{ stats { specCount } }").await;
    let json2: serde_json::Value = serde_json::from_slice(&resp2).unwrap();
    assert_eq!(
        json2["data"]["stats"]["specCount"], 2,
        "after reload: {json2}"
    );
}

async fn graphql_query(router: axum::Router, query: &str) -> Vec<u8> {
    let body = serde_json::json!({"query": query}).to_string();
    let req = Request::builder()
        .method(Method::POST)
        .uri("/graphql")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap();
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    resp.into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec()
}
