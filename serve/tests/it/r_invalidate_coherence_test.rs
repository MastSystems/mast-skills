//! ADR-009 C1 coherence gate: `POST /invalidate` re-derives the served
//! corpus from the on-disk `.mspec` files.
//!
//! Per `serve-daemon` R8 / `persist-layer` R11 `invalidate_trigger` the
//! daemon is the sole redb owner and the CLI writes only `.mspec` files. So
//! the contract under test is: a `.mspec` change that lands on disk WITHOUT
//! any CLI redb write becomes visible over GraphQL after a `POST /invalidate`
//! — the daemon re-parses disk, swaps the served corpus, and reconciles the
//! snapshot by content.
//!
//! These tests use real backend logic (real lint/parse, real manager
//! transact lock, real `RedbStore`) with no mocks or seeded data.

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use mast_lang_testutil::{write_file, TempProject};
use mast_persist::{
    corpus_hashes, sync_corpus, sync_corpus_ref, CorpusHandle, DiskHashesFn, ReconcileFn,
    RedbStore, SharedCache,
};
use mast_serve::{build_router_full, build_serve_schema};
use std::sync::Arc;
use std::time::Duration;
use tower::ServiceExt;

/// POST a GraphQL document and return the parsed JSON body.
async fn post_graphql(router: &axum::Router, query: &str) -> serde_json::Value {
    let body = serde_json::json!({ "query": query }).to_string();
    let req = Request::builder()
        .method(Method::POST)
        .uri("/graphql")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .expect("request is well-formed");
    let resp = router
        .clone()
        .oneshot(req)
        .await
        .expect("router dispatches");
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).expect("valid json")
}

/// POST `/invalidate` and assert a 200 "ok" acknowledgement.
async fn post_invalidate(router: &axum::Router) {
    let req = Request::builder()
        .method(Method::POST)
        .uri("/invalidate")
        .body(Body::empty())
        .expect("request is well-formed");
    let resp = router
        .clone()
        .oneshot(req)
        .await
        .expect("router dispatches");
    assert_eq!(
        resp.status(),
        StatusCode::OK,
        "POST /invalidate must succeed"
    );
}

/// The key C1 gate: write a NEW `.mspec` file to disk (no CLI redb write),
/// POST `/invalidate`, and assert the daemon serves the NEW corpus over the
/// live GraphQL surface. Exercises the real re-derive through the transact
/// lock and the locked `sync_corpus` snapshot reconcile.
#[tokio::test]
async fn invalidate_rederives_served_corpus_from_disk() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "specs/alpha.mspec",
        "lang: mast/2\nspec: alpha\nstatus: active\nversion: 1\n",
    );

    // Boot state: one spec, synced to a real (in-memory) redb store — the
    // same store the daemon and the /invalidate re-derive share.
    let store = RedbStore::connect_in_memory()
        .await
        .expect("in-memory store connects");
    let cache = SharedCache::new();
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    let boot_arc = sync_corpus(&store, &cache, corpus, "boot", "specs")
        .await
        .expect("boot sync");

    let handle = CorpusHandle::new(boot_arc.clone());
    let repo = mast_manager::Repository::new(boot_arc, proj.path.clone());
    let schema = build_serve_schema();
    // Auto-detect (non-pinned) mode: /invalidate re-derives from disk and
    // reconciles the snapshot.
    let router = build_router_full(
        schema,
        handle,
        Some(repo),
        Some(store),
        false,
        proj.path.clone(),
        false,
    );

    // Before: the daemon serves the boot corpus — 1 spec.
    let before = post_graphql(&router, "{ stats { specCount } }").await;
    assert_eq!(
        before["data"]["stats"]["specCount"], 1,
        "daemon serves the boot corpus (1 spec): {before}"
    );

    // The CLI writes ONLY the .mspec file (no redb write) — simulate by
    // landing a new spec on disk directly.
    write_file(
        &proj.path,
        "specs/beta.mspec",
        "lang: mast/2\nspec: beta\nstatus: active\nversion: 1\n",
    );

    // Without /invalidate the daemon still serves the stale corpus.
    let stale = post_graphql(&router, "{ stats { specCount } }").await;
    assert_eq!(
        stale["data"]["stats"]["specCount"], 1,
        "before /invalidate the served corpus is unchanged: {stale}"
    );

    // Poke the daemon: it must re-derive from disk.
    post_invalidate(&router).await;

    // After: the daemon serves the NEW corpus — 2 specs, including `beta`.
    let after = post_graphql(&router, "{ stats { specCount } }").await;
    assert_eq!(
        after["data"]["stats"]["specCount"], 2,
        "after /invalidate the daemon serves the new corpus (2 specs): {after}"
    );

    let specs = post_graphql(&router, "{ specs { id } }").await;
    let ids: Vec<&str> = specs["data"]["specs"]
        .as_array()
        .expect("specs is an array")
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    assert!(
        ids.contains(&"beta"),
        "the re-derived corpus includes the new `beta` spec: {ids:?}"
    );
}

/// A pinned `--db` daemon (`persist-layer` R8 `operator_override`) treats its
/// snapshot as shipped content: `POST /invalidate` is a no-op and the served
/// corpus does NOT change even when disk does.
#[tokio::test]
async fn invalidate_is_noop_in_pinned_db_mode() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "specs/alpha.mspec",
        "lang: mast/2\nspec: alpha\nstatus: active\nversion: 1\n",
    );

    let store = RedbStore::connect_in_memory()
        .await
        .expect("in-memory store connects");
    let cache = SharedCache::new();
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    let boot_arc = sync_corpus(&store, &cache, corpus, "pinned", "specs")
        .await
        .expect("boot sync");

    let handle = CorpusHandle::new(boot_arc.clone());
    let repo = mast_manager::Repository::new(boot_arc, proj.path.clone());
    let schema = build_serve_schema();
    // pinned = true → /invalidate must not reconcile from disk.
    let router = build_router_full(
        schema,
        handle,
        Some(repo),
        Some(store),
        true,
        proj.path.clone(),
        false,
    );

    // Change disk after boot.
    write_file(
        &proj.path,
        "specs/beta.mspec",
        "lang: mast/2\nspec: beta\nstatus: active\nversion: 1\n",
    );

    post_invalidate(&router).await;

    // Pinned mode ignores the disk change — still 1 spec.
    let after = post_graphql(&router, "{ stats { specCount } }").await;
    assert_eq!(
        after["data"]["stats"]["specCount"], 1,
        "pinned --db mode: /invalidate is a no-op, snapshot is served as-is: {after}"
    );
}

/// `/invalidate` is lock-safe and reconciles the snapshot in the same locked
/// critical section as the served-corpus swap: after the poke, the redb
/// snapshot's spec set MATCHES the served corpus (both include the new spec).
/// This exercises the single-writer-lock contract (`serve-daemon` R8
/// `single_writer_lock`) — the snapshot write and corpus swap are coherent.
#[tokio::test]
async fn invalidate_reconciles_snapshot_to_served_corpus() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "specs/alpha.mspec",
        "lang: mast/2\nspec: alpha\nstatus: active\nversion: 1\n",
    );

    let store = RedbStore::connect_in_memory()
        .await
        .expect("in-memory store connects");
    let cache = SharedCache::new();
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    let boot_arc = sync_corpus(&store, &cache, corpus, "boot", "specs")
        .await
        .expect("boot sync");

    let handle = CorpusHandle::new(boot_arc.clone());
    let repo = mast_manager::Repository::new(boot_arc, proj.path.clone());
    let schema = build_serve_schema();
    let router = build_router_full(
        schema,
        handle,
        Some(repo),
        Some(store.clone()),
        false,
        proj.path.clone(),
        false,
    );

    // Land a new spec on disk, then poke.
    write_file(
        &proj.path,
        "specs/beta.mspec",
        "lang: mast/2\nspec: beta\nstatus: active\nversion: 1\n",
    );
    post_invalidate(&router).await;

    // Served corpus advanced to 2 specs.
    let served = post_graphql(&router, "{ stats { specCount } }").await;
    assert_eq!(
        served["data"]["stats"]["specCount"], 2,
        "served corpus advanced: {served}"
    );

    // The redb snapshot now matches the served corpus: load it back and check
    // the spec set, proving the snapshot was reconciled under the same lock.
    use mast_persist::CorpusStore;
    let latest = store
        .latest_snapshot()
        .await
        .expect("latest_snapshot")
        .expect("a snapshot is committed");
    let hashes = store
        .snapshot_hashes(&latest)
        .await
        .expect("snapshot_hashes");
    let snapshot_ids: Vec<&String> = hashes.keys().map(|(_, id)| id).collect();
    assert!(
        snapshot_ids.iter().any(|id| id.as_str() == "beta")
            && snapshot_ids.iter().any(|id| id.as_str() == "alpha"),
        "snapshot reconciled to the served corpus (alpha + beta): {snapshot_ids:?}"
    );
}

/// Read-only `/invalidate` (no manager `Repository`) still advances the served
/// corpus: with no mutation path to race, the daemon re-parses disk and swaps
/// the `CorpusHandle` directly.
#[tokio::test]
async fn invalidate_advances_served_corpus_in_read_only_mode() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "specs/alpha.mspec",
        "lang: mast/2\nspec: alpha\nstatus: active\nversion: 1\n",
    );

    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    let handle = CorpusHandle::new(Arc::new(corpus));
    let schema = build_serve_schema();
    // repo = None, store = None → read-only live mode.
    let router = build_router_full(schema, handle, None, None, false, proj.path.clone(), false);

    let before = post_graphql(&router, "{ stats { specCount } }").await;
    assert_eq!(before["data"]["stats"]["specCount"], 1, "{before}");

    write_file(
        &proj.path,
        "specs/beta.mspec",
        "lang: mast/2\nspec: beta\nstatus: active\nversion: 1\n",
    );
    post_invalidate(&router).await;

    let after = post_graphql(&router, "{ stats { specCount } }").await;
    assert_eq!(
        after["data"]["stats"]["specCount"], 2,
        "read-only /invalidate advances the served corpus: {after}"
    );
}

/// The §3 poll backstop: an OUT-OF-BAND `.mspec` edit (written directly to
/// disk, with NO `/invalidate` poke) is picked up by the poll's disk-hash
/// drift detection, which re-derives through the same locked reconcile and
/// swaps the served corpus (`persist-layer` R11 `disk_primary` /
/// `reload_on_change`). This is the editor / `git checkout` case.
#[tokio::test]
async fn poll_detects_out_of_band_edit() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "specs/alpha.mspec",
        "lang: mast/2\nspec: alpha\nstatus: active\nversion: 1\n",
    );

    let store = RedbStore::connect_in_memory()
        .await
        .expect("in-memory store connects");
    let cache = SharedCache::new();
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    let boot_arc = sync_corpus(&store, &cache, corpus, "boot", "specs")
        .await
        .expect("boot sync");

    let handle = CorpusHandle::new(boot_arc.clone());
    let repo = mast_manager::Repository::new(boot_arc, proj.path.clone());
    let schema = build_serve_schema();
    let router = build_router_full(
        schema,
        handle.clone(),
        Some(repo.clone()),
        Some(store.clone()),
        false,
        proj.path.clone(),
        false,
    );

    // Wire the poll drift hooks exactly as the production daemon does, but
    // using public APIs (the production `spawn_drift_poll` is crate-private).
    let disk_root = proj.path.clone();
    let disk_hashes: DiskHashesFn = Arc::new(move || {
        let (corpus, _) = crate::load_corpus(&disk_root).ok()?;
        Some(corpus_hashes(&corpus))
    });
    let reconcile_handle = handle.clone();
    let reconcile_repo = repo.clone();
    let reconcile_store = store.clone();
    let reconcile: ReconcileFn = Arc::new(move || {
        let store = reconcile_store.clone();
        let new_corpus = reconcile_repo
            .reconcile_from_disk(move |corpus: &mast_store::Corpus<mast_store::Indexed>| {
                let specs_dir = corpus.specs_dir().to_string();
                let cache = SharedCache::new();
                let name = format!(
                    "drift-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_nanos()
                );
                tokio::runtime::Handle::current()
                    .block_on(sync_corpus_ref(&store, &cache, corpus, name, &specs_dir))
            })
            .map_err(|e| e.to_string())?;
        reconcile_handle.swap(new_corpus);
        Ok(())
    });

    handle.spawn_poll(
        store.clone(),
        proj.path.clone(),
        "specs".to_string(),
        Duration::from_millis(10),
        Some(disk_hashes),
        Some(reconcile),
    );

    // Before any edit: 1 spec.
    let before = post_graphql(&router, "{ stats { specCount } }").await;
    assert_eq!(before["data"]["stats"]["specCount"], 1, "{before}");

    // Out-of-band edit: write a new spec directly, NO /invalidate poke.
    write_file(
        &proj.path,
        "specs/beta.mspec",
        "lang: mast/2\nspec: beta\nstatus: active\nversion: 1\n",
    );

    // The poll (10 ms cadence) must detect the disk-hash drift and re-derive.
    let mut advanced = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let now = post_graphql(&router, "{ stats { specCount } }").await;
        if now["data"]["stats"]["specCount"] == 2 {
            advanced = true;
            break;
        }
    }
    assert!(
        advanced,
        "the poll picked up the out-of-band edit without /invalidate"
    );
}
