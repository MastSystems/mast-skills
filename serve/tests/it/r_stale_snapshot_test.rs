//! T2.C: stale snapshot fallback tests.
//!
//! RED: when `mast.redb` is auto-detected and any discovered spec file is
//! newer than the DB, `load_corpus` must fall back to live parsing and NOT
//! serve the stale snapshot.
//!
//! GREEN: when the DB is newer than all specs, the snapshot is served.
//!
//! Tests call `mast_serve::load_corpus_for_test` (pub(crate) wrapper
//! exposed by T2.C) and inspect the returned corpus's spec content.

use mast_lang_testutil::{write_file, TempProject};
use mast_persist::{sync_corpus, RedbStore, SharedCache};
use std::time::{Duration, SystemTime};

/// Stage a minimal root, build a redb snapshot, then advance one spec
/// file's mtime beyond the DB's mtime.  Assert `load_corpus_for_test`
/// returns a corpus that reflects the NEW disk content (not the stale
/// snapshot).
#[tokio::test]
async fn stale_redb_falls_back_to_live_parse() {
    let proj = TempProject::new();
    // Stage a spec at version 1 (this will be in the snapshot).
    write_file(
        &proj.path,
        "stale-spec.mspec",
        "spec: stale-spec\ntitle: Stale\nstatus: pending\nversion: 1\n",
    );

    // Build a mast.redb snapshot for the current state.
    let db_path = std::path::PathBuf::from(&proj.path).join("mast.redb");
    let store = RedbStore::connect(&db_path).await.expect("redb connect");
    let cache = SharedCache::new();
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    sync_corpus(&store, &cache, corpus, "snap-1", ".")
        .await
        .expect("sync");
    // Close the store to release the lock (important for reconnect).
    drop(store);

    // Now update the spec file to version 2 on disk.
    write_file(
        &proj.path,
        "stale-spec.mspec",
        "spec: stale-spec\ntitle: Stale Updated\nstatus: pending\nversion: 2\n",
    );

    // Advance the spec file's mtime to be strictly after the DB's mtime.
    // The DB was just written; the spec was just written too so they may
    // have the same timestamp. Advance the spec by 2 seconds to be sure.
    let spec_path = std::path::PathBuf::from(&proj.path).join("stale-spec.mspec");
    let later = SystemTime::now() + Duration::from_secs(2);
    let spec_file = std::fs::OpenOptions::new()
        .write(true)
        .open(&spec_path)
        .expect("open spec for mtime update");
    spec_file.set_modified(later).expect("set_modified");
    drop(spec_file);

    // Call the testable load_corpus wrapper.
    let config = mast_serve::Config {
        root: proj.path.clone(),
        db: None, // auto-detect (mast.redb exists)
        ..mast_serve::Config::new()
    };
    let handle = mast_serve::load_corpus_for_test(&config)
        .await
        .expect("load_corpus_for_test succeeds");

    // The returned corpus must reflect the DISK content (version 2 title).
    let corpus = handle.get();
    let spec = corpus
        .spec_by_id("stale-spec")
        .expect("stale-spec must be in corpus");
    assert_eq!(
        spec.version, 2,
        "corpus must reflect disk version 2, not snapshot version 1"
    );
}

/// When `mast.redb` is newer than all discovered spec files, the snapshot
/// IS served (no unnecessary live parse).
#[tokio::test]
async fn fresh_redb_snapshot_is_used() {
    let proj = TempProject::new();
    // Stage a spec.
    write_file(
        &proj.path,
        "fresh-spec.mspec",
        "spec: fresh-spec\ntitle: Fresh\nstatus: pending\nversion: 1\n",
    );

    // Wait 1 second to ensure DB timestamp is clearly after spec.
    tokio::time::sleep(Duration::from_millis(1100)).await;

    // Build a mast.redb snapshot.
    let db_path = std::path::PathBuf::from(&proj.path).join("mast.redb");
    let store = RedbStore::connect(&db_path).await.expect("redb connect");
    let cache = SharedCache::new();
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    sync_corpus(&store, &cache, corpus, "snap-1", ".")
        .await
        .expect("sync");
    drop(store);

    // DB is now newer than the spec. load_corpus must use the snapshot.
    let config = mast_serve::Config {
        root: proj.path.clone(),
        db: None,
        ..mast_serve::Config::new()
    };
    let handle = mast_serve::load_corpus_for_test(&config)
        .await
        .expect("load_corpus_for_test succeeds");

    // The snapshot corpus should contain fresh-spec.
    let corpus = handle.get();
    assert!(
        corpus.spec_by_id("fresh-spec").is_some(),
        "fresh snapshot must contain fresh-spec"
    );
}

/// serve-daemon R8 (amended) `content_addressed` + `reconcile_on_divergence`:
/// the exact production bug. A snapshot whose CONTENT is stale but whose
/// file mtime is NEWER than the specs (because opening the redb bumps its
/// mtime on every daemon touch) must NOT be served. Content, not mtime,
/// decides staleness — so the daemon serves disk truth and reconciles.
///
/// RED before the fix: mtime-based `snapshot_is_stale` sees DB newer than
/// specs, declares "fresh", and serves the stale v1 snapshot.
#[tokio::test]
async fn content_stale_but_db_mtime_newer_serves_disk_truth() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "drift-spec.mspec",
        "spec: drift-spec\ntitle: Drift\nstatus: pending\nversion: 1\n",
    );

    // Build a v1 snapshot.
    let db_path = std::path::PathBuf::from(&proj.path).join("mast.redb");
    let store = RedbStore::connect(&db_path).await.expect("redb connect");
    let cache = SharedCache::new();
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    sync_corpus(&store, &cache, corpus, "snap-1", ".")
        .await
        .expect("sync");
    drop(store);

    // Edit the spec to v2 on disk...
    write_file(
        &proj.path,
        "drift-spec.mspec",
        "spec: drift-spec\ntitle: Drift Updated\nstatus: pending\nversion: 2\n",
    );

    // ...but make the DB look NEWER than the spec (the production defeater:
    // a daemon touched the redb after the spec was edited). Old mtime logic
    // would call this "fresh" and serve the stale v1.
    let spec_path = std::path::PathBuf::from(&proj.path).join("drift-spec.mspec");
    let past = SystemTime::now() - Duration::from_secs(10);
    std::fs::OpenOptions::new()
        .write(true)
        .open(&spec_path)
        .expect("open spec")
        .set_modified(past)
        .expect("backdate spec mtime");
    let future = SystemTime::now() + Duration::from_secs(10);
    std::fs::OpenOptions::new()
        .write(true)
        .open(&db_path)
        .expect("open db")
        .set_modified(future)
        .expect("advance db mtime");

    let config = mast_serve::Config {
        root: proj.path.clone(),
        db: None, // auto-detect
        ..mast_serve::Config::new()
    };
    let handle = mast_serve::load_corpus_for_test(&config)
        .await
        .expect("load_corpus_for_test succeeds");

    let corpus = handle.get();
    let spec = corpus
        .spec_by_id("drift-spec")
        .expect("drift-spec must be in corpus");
    assert_eq!(
        spec.version, 2,
        "content decides staleness: must serve disk v2 even though the DB mtime is newer"
    );
}

/// R8 `operator_override`: an explicit `--db` is a pin — reconciliation
/// must NOT overwrite it from disk; the snapshot is served as-is.
#[tokio::test]
async fn explicit_db_pins_snapshot_without_reconcile() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "pin-spec.mspec",
        "spec: pin-spec\ntitle: Pin\nstatus: pending\nversion: 1\n",
    );
    let db_path = std::path::PathBuf::from(&proj.path).join("pinned.redb");
    let store = RedbStore::connect(&db_path).await.expect("redb connect");
    let cache = SharedCache::new();
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    sync_corpus(&store, &cache, corpus, "snap-1", ".")
        .await
        .expect("sync");
    drop(store);

    // Disk drifts to v2, but the operator pinned the v1 db explicitly.
    write_file(
        &proj.path,
        "pin-spec.mspec",
        "spec: pin-spec\ntitle: Pin Updated\nstatus: pending\nversion: 2\n",
    );

    let config = mast_serve::Config {
        root: proj.path.clone(),
        db: Some(db_path.to_string_lossy().into_owned()),
        ..mast_serve::Config::new()
    };
    let handle = mast_serve::load_corpus_for_test(&config)
        .await
        .expect("load_corpus_for_test succeeds");

    let corpus = handle.get();
    let spec = corpus
        .spec_by_id("pin-spec")
        .expect("pin-spec must be in corpus");
    assert_eq!(
        spec.version, 1,
        "explicit --db is a pin: serve the snapshot as-is, do not reconcile from disk"
    );
}
