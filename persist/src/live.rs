//! Hot-reload handle: encapsulates the shared corpus pointer and the
//! background poll task that swaps it when a new DB snapshot lands.
//!
//! Per `persist-layer` R11 `poll_in_persist`: serve never touches the
//! `RwLock`, the poll interval, `RedbStore`, or `SharedCache` directly —
//! all of that is hidden behind [`CorpusHandle`].

use crate::{read, CorpusStore, RedbStore, SharedCache};
use mast_internal_entity_core::EntityKind;
use mast_store::{Corpus, Indexed};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};
use tokio::task::JoinHandle;
use tokio::time::{interval, Duration};

/// Disk-drift detection hook for the poll loop. Returns the content hashes of
/// the on-disk `.mspec` corpus, keyed the same way as
/// [`CorpusStore::snapshot_hashes`]. The serve crate supplies this (it owns
/// the lint/parse edge); `persist` never parses `.mspec` files itself
/// (`persist-layer` R11 `poll_in_persist` keeps the loop here, but the parse
/// stays above the persist boundary). `None` signals a transient parse error
/// — the poll tolerates it and retries next tick (R11 `poll_error_tolerance`).
pub type DiskHashesFn = Arc<dyn Fn() -> Option<HashMap<(EntityKind, String), u64>> + Send + Sync>;

/// Re-derive hook for the poll loop. Runs the SAME locked reconcile the
/// `POST /invalidate` path uses (manager `reconcile_from_disk` under the
/// transact lock) and swaps the served corpus, so a poll-detected drift and a
/// concurrent mutation cannot two-writer-race (`serve-daemon` R8
/// `single_writer_lock`). Returns `Ok(())` on a successful re-derive.
pub type ReconcileFn = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

/// Shared mutable pointer to the live corpus plus the machinery to swap
/// it on a new snapshot without restarting the daemon.
///
/// `get` is the only public read path — handlers call it once per request
/// and hold the returned `Arc` for the duration. `swap` is `pub(crate)`:
/// only the poll loop inside this module (or `mast-persist` unit tests)
/// may replace the corpus.
#[derive(Clone)]
pub struct CorpusHandle {
    inner: Arc<RwLock<Arc<Corpus<Indexed>>>>,
}

impl CorpusHandle {
    /// Wrap an initial corpus.
    pub fn new(corpus: Arc<Corpus<Indexed>>) -> Self {
        Self {
            inner: Arc::new(RwLock::new(corpus)),
        }
    }

    /// Open the database at `path`, load the corpus from the latest
    /// snapshot, and return the handle plus the open store. Returns
    /// `Ok(None)` when the database exists but has no snapshot yet (caller
    /// may fall back to live parsing).
    ///
    /// The store is returned to the caller because redb takes an exclusive
    /// file lock — a second `RedbStore::connect` on the same path would
    /// fail. The caller passes this same store into `spawn_poll` so the
    /// daemon, the poll task, and any other read path all share one
    /// `Arc<Database>`.
    pub async fn from_db_path(
        path: impl AsRef<Path>,
        root: &str,
        specs_dir: &str,
    ) -> Result<Option<(Self, RedbStore)>, crate::PersistError> {
        let store = RedbStore::connect(path).await?;
        let cache = SharedCache::new();
        match read(&store, &cache, root, specs_dir).await {
            Ok(corpus) => Ok(Some((Self::new(corpus), store))),
            Err(crate::PersistError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Clone the current corpus pointer. Handlers hold the `Arc` for the
    /// duration of a request; a concurrent swap on the write side is safe.
    pub fn get(&self) -> Arc<Corpus<Indexed>> {
        self.inner.read().unwrap().clone()
    }

    /// Replace the corpus pointer. The write lock is held only for the
    /// duration of the pointer swap, keeping contention minimal.
    ///
    /// `pub` visibility per `presentation-layer` R4 `corpus_swap_immediate`:
    /// the serve daemon calls `swap` after a successful manager mutation so
    /// subsequent GraphQL queries reflect the change without waiting for the
    /// hot-reload poll.
    pub fn swap(&self, corpus: Arc<Corpus<Indexed>>) {
        *self.inner.write().unwrap() = corpus;
    }

    /// Spawn the background poll task that keeps the corpus current.
    ///
    /// Takes an already-opened `RedbStore` rather than a path because redb
    /// permits only one `Database` open per file. The caller (typically
    /// the value returned by `from_db_path`) passes the same store the
    /// daemon's read path is using.
    ///
    /// Each `poll_interval` tick the task detects drift in two ways
    /// (`persist-layer` R11 `disk_primary` / `reload_on_change`):
    ///
    /// 1. **Disk-hash drift (primary).** When `disk_hashes` and `reconcile`
    ///    are supplied, the task compares the on-disk `.mspec` content hashes
    ///    against the live snapshot's `snapshot_hashes`. On divergence it runs
    ///    the `reconcile` hook — the SAME locked reconcile `POST /invalidate`
    ///    uses — which re-derives from disk under the transact lock and swaps
    ///    the served corpus. This catches out-of-band edits (editor,
    ///    `git checkout`) that bypass `/invalidate`.
    /// 2. **Snapshot-name change (fast path).** When the committed snapshot
    ///    name changes (e.g. a sibling sync), the task invalidates the cache,
    ///    re-reads from the DB, and calls [`swap`]. This is the only path used
    ///    when the drift hooks are absent (live-only / test callers).
    ///
    /// Transient errors are logged; the loop never exits on failure (R11
    /// `poll_error_tolerance`).
    ///
    /// Production callers pass `Duration::from_secs(2)`. Tests may pass a
    /// shorter interval (e.g. `Duration::from_millis(10)`) to avoid sleeping
    /// for the full 2 s.
    ///
    /// The returned `JoinHandle` can be dropped — the task runs detached.
    pub fn spawn_poll(
        &self,
        store: RedbStore,
        root: String,
        specs_dir: String,
        poll_interval: Duration,
        disk_hashes: Option<DiskHashesFn>,
        reconcile: Option<ReconcileFn>,
    ) -> JoinHandle<()> {
        let handle = self.clone();
        tokio::spawn(async move {
            let cache = SharedCache::new();
            poll_loop(
                handle,
                store,
                cache,
                root,
                specs_dir,
                poll_interval,
                disk_hashes,
                reconcile,
            )
            .await;
        })
    }
}

#[allow(clippy::too_many_arguments)]
async fn poll_loop(
    handle: CorpusHandle,
    store: RedbStore,
    cache: SharedCache,
    root: String,
    specs_dir: String,
    poll_interval: Duration,
    disk_hashes: Option<DiskHashesFn>,
    reconcile: Option<ReconcileFn>,
) {
    let mut ticker = interval(poll_interval);
    let mut last_snap: Option<String> = None;

    loop {
        ticker.tick().await;

        let current: Option<String> = match store.latest_snapshot().await {
            Ok(s) => s,
            Err(e) => {
                eprintln!("mast serve: poll error (latest_snapshot): {e}");
                continue;
            }
        };

        // Primary: disk-hash drift. Out-of-band `.mspec` edits that bypass
        // `/invalidate` (editor saves, `git checkout`) change the on-disk
        // content hashes without changing the committed snapshot name, so the
        // name fast path below would miss them (R11 `disk_primary`).
        if let (Some(disk_hashes), Some(reconcile)) = (&disk_hashes, &reconcile) {
            if disk_drifts(&store, current.as_deref(), disk_hashes).await {
                // The `reconcile` hook drives a synchronous, lock-holding
                // re-derive (manager transact lock) that itself blocks on the
                // runtime to write the snapshot — run it on a blocking thread
                // so it never calls `block_on` from within this async task.
                let reconcile = Arc::clone(reconcile);
                let outcome = tokio::task::spawn_blocking(move || reconcile()).await;
                match outcome {
                    Ok(Ok(())) => {
                        // The reconcile wrote a fresh snapshot and swapped the
                        // served corpus; refresh the snapshot-name watermark so
                        // the fast path does not double-fire on it.
                        last_snap = store.latest_snapshot().await.ok().flatten();
                    }
                    Ok(Err(e)) => eprintln!("mast serve: poll error (reconcile): {e}"),
                    Err(e) => eprintln!("mast serve: poll error (reconcile task): {e}"),
                }
                continue;
            }
        }

        // Fast path: snapshot-name change (a sibling sync committed a new
        // name). Absent the drift hooks this is the only detection path.
        if current.as_deref() == last_snap.as_deref() {
            continue;
        }

        // Invalidate the cache so `read` performs a cold DB load instead of
        // returning the already-warm (stale) corpus.
        cache.invalidate();
        match read(&store, &cache, &root, &specs_dir).await {
            Ok(corpus) => {
                handle.swap(corpus);
                last_snap = current;
            }
            Err(e) => {
                eprintln!("mast serve: poll error (read): {e}");
            }
        }
    }
}

/// Whether the on-disk `.mspec` content hashes diverge from the live
/// snapshot's stored hashes. A `None` from `disk_hashes` (transient parse
/// error) is treated as "no drift" so the loop retries next tick rather than
/// churning the corpus on a half-written file.
async fn disk_drifts(
    store: &RedbStore,
    current_snapshot: Option<&str>,
    disk_hashes: &DiskHashesFn,
) -> bool {
    let Some(disk) = disk_hashes() else {
        return false;
    };
    let stored: HashMap<(EntityKind, String), u64> = match current_snapshot {
        Some(name) => match store.snapshot_hashes(name).await {
            Ok(h) => h,
            Err(e) => {
                eprintln!("mast serve: poll error (snapshot_hashes): {e}");
                return false;
            }
        },
        // No snapshot committed yet but disk has content → drift.
        None => return !disk.is_empty(),
    };
    disk != stored
}
