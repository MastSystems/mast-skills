#![forbid(unsafe_code)]

//! `mast serve` HTTP daemon — the single sanctioned transport for the
//! projection-schema GraphQL surface.
//!
//! Per `specs/serve-daemon.mspec` R1 `crate_path` this crate exposes a
//! single public entry point: [`run`]. The CLI binary dispatches to it
//! from the `mast serve` subcommand without forking a second process per
//! R1 `consumers` / `{single_binary}`.
//!
//! ## Scope (Wave 3 Stage 2)
//!
//! * R1 — crate scaffold with the closed allowed-deps set.
//! * R2 — `mast serve` CLI dispatch (`cli/src/serve.rs`).
//! * R3 — POST `/graphql` handler, shared `Schema` instance, mutation /
//!   subscription rejection, `application/json` response Content-Type,
//!   dev-only GET `/graphql` (introspection / GraphiQL).
//!
//! ## Wave 4
//!
//! * R4 — embedded `web/dist/` assets + SPA fallback (`assets.rs`).
//! * R5 — `--bind` non-loopback warning, `--cors-origin` allowlist /
//!   wildcard rejection, preflight handling (`cors.rs`).
//! * R2 `signal_handling` — SIGINT + SIGTERM with a hard 5-second
//!   drain timeout.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use mast_persist::CorpusHandle;
use mast_store::Corpus;
use tokio::signal::unix::{signal, SignalKind};

pub mod assets;
pub mod cors;
mod handler;
// mutation.rs kept as a tombstone (HARD-1) — no public symbols.
mod mutation;
pub mod write_persist;

pub use cors::{bind_warning_if_non_loopback, build_cors_layer, CorsError};
pub use handler::{
    build_router, build_router_full, build_router_with_repo, build_serve_schema,
    NON_QUERY_REJECTION, SUBSCRIPTION_REJECTION,
};

/// Hard drain timeout per `serve-daemon` R2 `signal_handling`. After
/// this many seconds the process force-exits regardless of pending
/// requests.
pub const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

/// Poll interval for the R9 idle/root watchdog. Bounds how long past
/// its idle deadline (or its root's deletion) a daemon can linger.
pub const WATCHDOG_TICK: Duration = Duration::from_millis(250);

/// Daemon configuration carried by the CLI dispatch arm. The fields
/// mirror the `mast serve` clap flags per R2 `flag_set` so the CLI body
/// can construct a `Config` without an intermediate translation layer.
#[derive(Debug, Clone)]
pub struct Config {
    /// TCP port (R2 `defaults`: 3030). When `socket` is set, TCP
    /// binding is skipped regardless of this value.
    pub port: u16,
    /// Bind address (R2 `defaults`: 127.0.0.1).
    pub bind: String,
    /// Unix socket path. When set, the daemon listens on this socket.
    /// Used by the auto-start path (`--endpoint auto`).
    pub socket: Option<String>,
    /// Spec discovery root (R2 `defaults`: `.`).
    pub root: String,
    /// Path to the redb database file. When set (or auto-detected at
    /// `<root>/mast.redb`), the daemon reads the corpus from the database
    /// snapshot. Falls back to live `.mspec` parsing when no database is
    /// available.
    pub db: Option<String>,
    /// Open a browser tab on startup (R2 `defaults`: false). Wave 4 wires
    /// this up; today the flag is parsed but ignored.
    pub open: bool,
    /// Explicitly allowed Origin header values (`{cors_localhost_only}`).
    /// Wave 4 enforces; today the list is parsed but the daemon serves
    /// same-origin only.
    pub cors_origin: Vec<String>,
    /// Enable GraphiQL on `GET /graphql` per R3 `get_introspection_dev_only`.
    pub dev: bool,
    /// Self-terminate after this long without a served request (R9
    /// `idle_flag`). `None` runs until signalled — the default for an
    /// explicitly started `mast serve`. The auto-start path passes a
    /// non-zero TTL per R9 `auto_start_ttl` so query-spawned daemons
    /// never outlive their usefulness.
    pub idle_timeout: Option<Duration>,
}

impl Config {
    /// Documented defaults per `serve-daemon` R2 `defaults` so call
    /// sites that build `Config` outside the CLI (tests, future
    /// embedders) start from the same baseline.
    pub fn new() -> Self {
        Self {
            port: 3030,
            bind: "127.0.0.1".to_string(),
            socket: None,
            root: ".".to_string(),
            db: None,
            open: false,
            cors_origin: Vec::new(),
            dev: false,
            idle_timeout: None,
        }
    }
}

/// Shared last-activity stamp for the R9 idle watchdog. Touched by the
/// request middleware on every served request (R9 `activity_refresh`);
/// read by [`spawn_watchdog`] each tick.
#[derive(Debug)]
struct IdleState {
    last: std::sync::Mutex<std::time::Instant>,
}

impl IdleState {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            last: std::sync::Mutex::new(std::time::Instant::now()),
        })
    }

    fn touch(&self) {
        *self.last.lock().expect("idle stamp lock") = std::time::Instant::now();
    }

    fn idle_for(&self) -> Duration {
        self.last.lock().expect("idle stamp lock").elapsed()
    }
}

/// Axum middleware: stamp activity before handling (R9 `activity_refresh`).
async fn touch_activity(
    axum::extract::State(idle): axum::extract::State<Arc<IdleState>>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    idle.touch();
    next.run(req).await
}

/// Resolve the root the watchdog stats each tick. A RELATIVE root (the
/// auto-start path passes `--root .`) must be pinned to an absolute
/// path at boot: once the directory is deleted, `stat(".")` still
/// succeeds against the unlinked inode held as the process cwd, so a
/// relative check would never fire (R9 `root_watchdog`).
fn watchdog_root(root: &str) -> String {
    std::fs::canonicalize(root)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| root.to_string())
}

/// R9 idle/root watchdog. Every [`WATCHDOG_TICK`]:
/// * exit when the `--root` directory no longer exists (R9
///   `root_watchdog` — a daemon serving a deleted tree is an orphan);
/// * exit when `idle_timeout` is set and no request arrived within it
///   (R9 `idle_flag`).
///
/// Both exits notify the same shutdown path the signal handler uses, so
/// the socket-file cleanup and `Ok(())` return (exit code 0) are shared
/// with the R2 signal success path (R9 `clean_exit`).
fn spawn_watchdog(
    idle: Arc<IdleState>,
    ttl: Option<Duration>,
    root: String,
    notify: Arc<tokio::sync::Notify>,
) {
    let root = watchdog_root(&root);
    mast_internal_op_core::spawn(async move {
        loop {
            tokio::time::sleep(WATCHDOG_TICK).await;
            if !std::path::Path::new(&root).exists() {
                eprintln!("mast serve: root {root} no longer exists, shutting down...");
                notify.notify_one();
                break;
            }
            if let Some(ttl) = ttl {
                let idle_for = idle.idle_for();
                if idle_for >= ttl {
                    eprintln!(
                        "mast serve: idle for {}s (timeout {}s), shutting down...",
                        idle_for.as_secs(),
                        ttl.as_secs()
                    );
                    notify.notify_one();
                    break;
                }
            }
        }
    });
}

impl Default for Config {
    fn default() -> Self {
        Self::new()
    }
}

/// Top-level error surface for [`run`]. Kept narrow on purpose — the
/// CLI dispatch arm maps each variant to a `cli-api-contract` R7 exit
/// code.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Invalid CLI-passed flag (e.g. unparseable bind address). Maps to
    /// `cli-api-contract` R7 `user_error_path` exit code 1.
    #[error("invalid flag: {0}")]
    UserError(String),
    /// Failed to load the corpus from `--root`. Maps to R7
    /// `internal_path` exit code 3. We carry the formatted message
    /// rather than the typed `mast_config::ConfigError` because `serve`
    /// does not import `mast-config` directly per R1 `allowed_deps`.
    #[error("corpus load failed: {0}")]
    CorpusLoad(String),
    /// `TcpListener::bind` failed (port in use, address unavailable).
    /// Maps to R7 `user_error_path` exit code 1.
    #[error("bind {addr} failed: {source}")]
    Bind {
        addr: SocketAddr,
        #[source]
        source: std::io::Error,
    },
    /// The axum server returned an error mid-flight. Maps to R7
    /// `internal_path` exit code 3.
    #[error("server error: {0}")]
    Serve(#[source] std::io::Error),
    /// `--cors-origin` allowlist rejected per R5 `no_wildcard_cors`
    /// (or the value was not a valid HTTP header). Maps to R7
    /// `user_error_path` exit code 1.
    #[error("cors configuration: {0}")]
    Cors(#[from] CorsError),
    /// Database read failed. Maps to R7 `internal_path` exit code 3.
    #[error("database: {0}")]
    Db(#[from] mast_persist::PersistError),
}

/// Run the daemon to completion (SIGINT / SIGTERM ends the loop). The
/// schema is built once at startup per R3 `shared_schema_instance` and
/// shared across all request handlers via axum's `State` extractor
/// (see [`crate::handler::AppState`]).
///
/// This entry point blocks the caller thread while running an internal
/// `tokio` runtime — the CLI dispatch path is synchronous
/// (`fn run_serve(args) -> i32`). Wave 4 expands the graceful-shutdown
/// surface to honor R2 `signal_handling`'s five-second drain timeout;
/// today we only catch SIGINT and exit cleanly.
pub fn run(config: Config) -> Result<(), Error> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(Error::Serve)?;
    runtime.block_on(run_async(config))
}

async fn run_async(config: Config) -> Result<(), Error> {
    // Build the shared schema first so a corpus-load failure does not
    // strand a bound TCP listener. Uses `build_serve_schema` which
    // includes the MutationRoot per `presentation-layer` R4.
    let schema = build_serve_schema();

    // R5 `no_wildcard_cors` + `cors_origin_flag`: validate the
    // allowlist BEFORE binding the socket so the user-error surface
    // exits 1 quickly without leaving a half-open port.
    let cors_layer = build_cors_layer(&config.cors_origin)?;

    // The CLI body surfaces per-spec lint issues via stderr; the daemon
    // only fails to come up when the mast.toml itself is missing or
    // unreadable. When a redb database is available (explicit --db or
    // auto-detected at <root>/mast.redb) the corpus is read from the
    // snapshot instead of parsed from disk.
    // `spawn_poll` is started inside `load_corpus` so serve never touches
    // `RedbStore` or `SharedCache` directly (invariant.transport_layer_separation).
    let LoadedCorpus {
        handle: corpus,
        store,
        pinned,
        specs_dir,
    } = load_corpus(&config).await?;

    let bind_ip: IpAddr = config
        .bind
        .parse()
        .map_err(|e| Error::UserError(format!("invalid --bind: {e}")))?;

    // R5 `warn_on_non_loopback`: emit the security warning naming
    // `{no_authentication_v1}` BEFORE binding.
    bind_warning_if_non_loopback(bind_ip, std::io::stderr());

    let addr = SocketAddr::new(bind_ip, config.port);

    // Construct the Repository<ReadWrite> for mutation support per
    // `presentation-layer` R4 `mutations_through_manager`. The repo
    // shares the same corpus as the CorpusHandle so both the query and
    // mutation paths see the same initial state.
    let repo = mast_manager::Repository::new(corpus.get(), config.root.clone());

    // Start the background poll task (R11 `poll_in_persist`). It detects
    // disk-hash drift (out-of-band edits that bypass /invalidate) and
    // re-derives through the SAME locked reconcile (R8 `single_writer_lock`).
    // Skipped in pinned `--db` mode (the snapshot is shipped content) and when
    // no redb backs the daemon (nothing to poll).
    if !pinned {
        if let Some(store) = store.clone() {
            spawn_drift_poll(
                corpus.clone(),
                repo.clone(),
                store,
                config.root.clone(),
                specs_dir.clone(),
                Duration::from_secs(2),
            );
        }
    }

    let router_base = build_router_full(
        schema,
        corpus,
        Some(repo),
        store,
        pinned,
        config.root.clone(),
        config.dev,
    );
    let router = match cors_layer {
        Some(layer) => router_base.layer(layer),
        None => router_base,
    };

    // R9 idle-lifecycle: stamp every served request, and run the
    // idle/root watchdog alongside the signal handler. Both feed the
    // same shutdown notification so all exits share the cleanup path.
    let idle = IdleState::new();
    let router = router.layer(axum::middleware::from_fn_with_state(
        Arc::clone(&idle),
        touch_activity,
    ));
    let shutdown = shutdown_signal_flag();
    spawn_watchdog(
        idle,
        config.idle_timeout,
        config.root.clone(),
        Arc::clone(&shutdown),
    );

    if let Some(ref sock_path) = config.socket {
        #[cfg(unix)]
        {
            use tokio::net::UnixListener;

            let sock = std::path::Path::new(sock_path);
            if sock.exists() {
                let _ = std::fs::remove_file(sock);
            }
            let uds = UnixListener::bind(sock).map_err(|e| Error::Bind { addr, source: e })?;
            eprintln!("mast serve: listening on unix:{}", sock_path);

            loop {
                tokio::select! {
                    accepted = uds.accept() => {
                        match accepted {
                            Ok((stream, _addr)) => {
                                let tower_svc = router.clone();
                                mast_internal_op_core::spawn(async move {
                                    let io = hyper_util::rt::TokioIo::new(stream);
                                    let hyper_svc = hyper_util::service::TowerToHyperService::new(tower_svc);
                                    let _ = hyper_util::server::conn::auto::Builder::new(
                                        hyper_util::rt::TokioExecutor::new(),
                                    )
                                    .serve_connection_with_upgrades(io, hyper_svc)
                                    .await;
                                });
                            }
                            Err(e) => {
                                eprintln!("mast serve: accept error: {}", e);
                            }
                        }
                    }
                    () = shutdown.notified() => break,
                }
            }

            let _ = std::fs::remove_file(sock);
        }
        #[cfg(not(unix))]
        {
            let _ = sock_path;
            return Err(Error::UserError(
                "--socket is only supported on Unix platforms".to_string(),
            ));
        }
    } else {
        let listener = tokio::net::TcpListener::bind(&addr)
            .await
            .map_err(|e| Error::Bind { addr, source: e })?;

        let actual_addr = listener.local_addr().unwrap_or(addr);
        eprintln!("mast serve: listening on http://{}", actual_addr);

        // The shared `shutdown` notify resolves on SIGINT/SIGTERM (via
        // `shutdown_signal_flag`) or on an R9 watchdog exit.
        axum::serve(listener, router.into_make_service())
            .with_graceful_shutdown(async move { shutdown.notified().await })
            .await
            .map_err(Error::Serve)?;
    }

    eprintln!("mast serve: shutdown complete");
    Ok(())
}

/// Create a shutdown notification for the Unix-socket accept loop.
fn shutdown_signal_flag() -> Arc<tokio::sync::Notify> {
    let notify = Arc::new(tokio::sync::Notify::new());
    let n = Arc::clone(&notify);
    mast_internal_op_core::spawn(async move {
        let signal_name = wait_for_shutdown_signal().await;
        eprintln!("mast serve: received {signal_name}, shutting down...");
        n.notify_one();
        mast_internal_op_core::spawn(async {
            tokio::time::sleep(DRAIN_TIMEOUT).await;
            eprintln!("mast serve: drain timeout, forcing exit");
            std::process::exit(0);
        });
    });
    notify
}

/// Block until SIGINT or SIGTERM, returning a label for the signal
/// that fired. The unix-only `signal` API requires keeping the
/// `Signal` handle alive for the lifetime of the wait, so we hold both
/// in scope until the `select!` resolves. Fallbacks for installation
/// failure use `tokio::signal::ctrl_c` (which itself maps to SIGINT on
/// unix) so the daemon at minimum honors Ctrl-C even when the unix
/// signal handler refuses to install.
async fn wait_for_shutdown_signal() -> &'static str {
    let mut sigint = match signal(SignalKind::interrupt()) {
        Ok(s) => s,
        Err(_) => {
            let _ = tokio::signal::ctrl_c().await;
            return "SIGINT";
        }
    };
    let mut sigterm = match signal(SignalKind::terminate()) {
        Ok(s) => s,
        Err(_) => {
            let _ = sigint.recv().await;
            return "SIGINT";
        }
    };
    tokio::select! {
        _ = sigint.recv() => "SIGINT",
        _ = sigterm.recv() => "SIGTERM",
    }
}

/// Load the corpus. The on-disk `.mspec` files are the single source of
/// truth on boot (`serve-daemon` R8 `source_of_truth`); the redb is a
/// derived cache, authoritative only when its content matches disk.
///
/// Starts `spawn_poll` internally when a database path is available so the
/// caller (serve) never touches `RedbStore` or `SharedCache` directly
/// (per `invariant.transport_layer_separation`).
///
/// Resolution order:
/// 1. Explicit `config.db` path → `CorpusHandle::from_db_path` (R8
///    `operator_override`: the snapshot is a pin, served as-is, never
///    reconciled from disk); `None` snapshot is a user error.
/// 2. Auto-detect `<root>/mast.redb` → live-parse disk, then reconcile the
///    snapshot by CONTENT (R8 `content_addressed` / `reconcile_on_divergence`):
///    `sync_corpus` overwrites the snapshot when the disk corpus differs
///    and is a no-op when identical. We never compare file mtimes — opening
///    the redb bumps its mtime on every daemon touch, so an mtime check
///    reports a content-stale snapshot as "fresh" forever (the original
///    stale-serve bug). The served corpus is always disk truth.
/// 3. No database present at all → live lint load directly; no poll.
///
/// NOTE: `mast-config` is deliberately not imported here — that edge is
/// forbidden by the archtest (`serve_no_forbidden_edges`).
/// Outcome of [`load_corpus`]: the served corpus handle plus the state the
/// `POST /invalidate` re-derive needs — an optional open `RedbStore` for
/// snapshot reconciliation and the `pinned` flag (explicit `--db` mode is a
/// no-op re-derive per R8 `operator_override`).
struct LoadedCorpus {
    handle: CorpusHandle,
    store: Option<mast_persist::RedbStore>,
    pinned: bool,
    /// The configured specs directory (from the live-parsed corpus or the
    /// pinned-mode tree), threaded into the poll and snapshot paths so
    /// non-default projects reconcile to the correct location.
    specs_dir: String,
}

async fn load_corpus(config: &Config) -> Result<LoadedCorpus, Error> {
    let explicit_db = config.db.is_some();
    // Auto-detect always targets `<root>/mast.redb`. Since the daemon now OWNS
    // redb writes (ADR-009 §3 — `mast sync` is gone), the file is opened OR
    // CREATED when absent; a project no longer needs a hand-created database to
    // enter redb mode (`serve-daemon` R8 `auto_detect`).
    let db_path: std::path::PathBuf = config
        .db
        .clone()
        .map(Into::into)
        .unwrap_or_else(|| std::path::PathBuf::from(format!("{}/mast.redb", config.root)));

    if explicit_db {
        // R8 `operator_override`: an explicit `--db` is a pin. Serve the
        // snapshot as-is; do NOT reconcile it from disk. `pinned` makes
        // `/invalidate` a no-op. The configured specs_dir is recovered from
        // the live tree so the poll re-reads the right path.
        let specs_dir = live_specs_dir(&config.root)?;
        return match CorpusHandle::from_db_path(&db_path, &config.root, &specs_dir).await {
            Ok(Some((handle, store))) => {
                eprintln!(
                    "mast serve: loaded pinned corpus from {}",
                    db_path.display()
                );
                Ok(LoadedCorpus {
                    handle,
                    store: Some(store),
                    pinned: true,
                    specs_dir,
                })
            }
            Ok(None) => Err(Error::Db(mast_persist::PersistError::NotFound(
                "database has no snapshot — a pinned --db must be populated".into(),
            ))),
            Err(e) => Err(e.into()),
        };
    }

    // Auto-detect path. Disk is the source of truth: live-parse, then
    // reconcile the snapshot by content. `sync_corpus` diffs the disk
    // corpus against the stored snapshot via content hashes and writes
    // only on divergence (R8 `content_addressed` / `reconcile_on_divergence`);
    // the returned Arc is the disk corpus, so the daemon never serves
    // content the disk no longer has. If the redb cannot even be opened we
    // degrade to a no-poll live corpus (R8 `fail_safe`).
    let store = match mast_persist::RedbStore::connect(&db_path).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "mast serve: snapshot at {} unusable ({e}); serving live disk corpus",
                db_path.display()
            );
            let (corpus, _issues) =
                load_live_corpus(&config.root).map_err(|err| Error::CorpusLoad(err.to_string()))?;
            let specs_dir = corpus.specs_dir().to_string();
            return Ok(LoadedCorpus {
                handle: CorpusHandle::new(Arc::new(corpus)),
                store: None,
                pinned: false,
                specs_dir,
            });
        }
    };
    let (corpus, _issues) =
        load_live_corpus(&config.root).map_err(|e| Error::CorpusLoad(e.to_string()))?;
    // Use the corpus's configured specs_dir (not a hardcoded "specs") so
    // non-default projects get correct snapshot paths.
    let specs_dir = corpus.specs_dir().to_string();
    let cache = mast_persist::SharedCache::new();
    let arc = mast_persist::sync_corpus(&store, &cache, corpus, unique_snapshot_name(), &specs_dir)
        .await?;
    let handle = CorpusHandle::new(arc);
    Ok(LoadedCorpus {
        handle,
        store: Some(store),
        pinned: false,
        specs_dir,
    })
}

/// Recover the configured `specs_dir` by live-parsing the tree. Used by the
/// pinned `--db` path, which loads the corpus from the snapshot (so it never
/// parses disk) but still needs the configured specs directory for the poll
/// and snapshot paths.
fn live_specs_dir(root: &str) -> Result<String, Error> {
    let (corpus, _issues) = load_live_corpus(root).map_err(Error::CorpusLoad)?;
    Ok(corpus.specs_dir().to_string())
}

/// Spawn the background drift poll for the auto-detect (non-pinned) path.
///
/// Builds the two hooks `CorpusHandle::spawn_poll` needs and threads them in:
///
/// * `disk_hashes` — re-parse the working tree and fingerprint it via
///   `mast_persist::corpus_hashes`, keyed identically to the snapshot's stored
///   hashes so the poll can diff disk vs. snapshot (R11 `disk_primary`);
/// * `reconcile` — run the SAME locked reconcile `/invalidate` uses
///   (`repo.reconcile_from_disk(redb_sync)`), then swap the served corpus
///   (R8 `single_writer_lock`).
///
/// The loop itself (cadence, snapshot-name fast path, RwLock encapsulation)
/// stays in `mast-persist` per R11 `poll_in_persist`; only the parse and the
/// manager-lock re-derive — both above the persist boundary — are threaded in.
fn spawn_drift_poll(
    handle: CorpusHandle,
    repo: mast_manager::Repository,
    store: mast_persist::RedbStore,
    root: String,
    specs_dir: String,
    poll_interval: Duration,
) {
    let disk_root = root.clone();
    let disk_hashes: mast_persist::DiskHashesFn = Arc::new(move || {
        let (corpus, _issues) = load_live_corpus(&disk_root).ok()?;
        Some(mast_persist::corpus_hashes(&corpus))
    });

    let reconcile_handle = handle.clone();
    let reconcile_repo = repo.clone();
    let reconcile_store = store.clone();
    let reconcile: mast_persist::ReconcileFn = Arc::new(move || {
        let new_corpus = reconcile_repo
            .reconcile_from_disk(redb_sync(reconcile_store.clone()))
            .map_err(|e| e.to_string())?;
        reconcile_handle.swap(new_corpus);
        Ok(())
    });

    handle.spawn_poll(
        store,
        root,
        specs_dir,
        poll_interval,
        Some(disk_hashes),
        Some(reconcile),
    );
}

/// A unique, monotonic snapshot name for a reconcile write.
///
/// Uses nanosecond resolution plus a process-global counter so two
/// reconciles in the same wall-clock second never collide on the name. A
/// colliding name is treated by `RedbStore::write_snapshot` as
/// already-committed (no new commit), which would hide the change from the
/// poll's snapshot-name fast path — hence the extra entropy.
fn unique_snapshot_name() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("reconcile-{nanos}-{seq}")
}

/// Build the snapshot-sync closure threaded into the manager's locked
/// reconcile (`CorpusRepo::reconcile`). It writes the reconciled snapshot
/// from the freshly-parsed corpus through `sync_corpus` — which diffs by
/// content (`corpus_differs`) and is a no-op when disk matches the stored
/// snapshot — using the corpus's configured `specs_dir` so non-default
/// projects get correct snapshot paths. When no redb backs the daemon the
/// caller passes [`no_sync`] instead.
///
/// The closure runs INSIDE the transact lock (after the re-parse, before the
/// served-corpus swap) so the snapshot write and the corpus swap form one
/// critical section (`serve-daemon` R8 `single_writer_lock`). `sync_corpus`
/// is async; the reconcile runs on a `spawn_blocking` thread, so we drive it
/// on the current runtime handle via `block_on`.
pub(crate) fn redb_sync(
    store: mast_persist::RedbStore,
) -> impl FnOnce(&mast_store::Corpus<mast_store::Indexed>) -> Result<(), mast_persist::PersistError>
{
    move |corpus| {
        let specs_dir = corpus.specs_dir().to_string();
        let cache = mast_persist::SharedCache::new();
        let name = unique_snapshot_name();
        // `reconcile_from_disk` runs on a `spawn_blocking` thread (or the poll
        // task), so we drive the async `sync_corpus_ref` on the current runtime
        // handle. `Handle::block_on` is valid from a blocking-pool thread.
        let handle = tokio::runtime::Handle::current();
        handle.block_on(mast_persist::sync_corpus_ref(
            &store, &cache, corpus, name, &specs_dir,
        ))
    }
}

/// The no-op snapshot-sync used in live-only mode (no redb to update). The
/// served-corpus swap inside the reconcile is the whole re-derive.
pub(crate) fn no_sync(
    _corpus: &mast_store::Corpus<mast_store::Indexed>,
) -> Result<(), mast_persist::PersistError> {
    Ok(())
}

/// Test-only wrapper that exposes `load_corpus` to integration tests.
///
/// Named `load_corpus_for_test` (not `load_corpus`) so it is clear at
/// call sites that this is the T2.C test seam rather than the production
/// code path. Used by `tests/it/r_stale_snapshot_test.rs`.
pub async fn load_corpus_for_test(config: &Config) -> Result<CorpusHandle, Error> {
    load_corpus(config).await.map(|l| l.handle)
}

pub(crate) fn load_live_corpus(root: &str) -> Result<(Corpus, Vec<mast_store::LoadIssue>), String> {
    let (graph, issues, root_str, specs_dir_str) =
        mast_lint::load_corpus_inputs(root).map_err(|e| e.to_string())?;
    Ok((
        Corpus::from_specs(&graph, &root_str, &specs_dir_str),
        issues,
    ))
}

#[cfg(test)]
mod idle_lifecycle_unit_tests {
    use super::*;

    /// R9 `root_watchdog`: a relative root (auto-start passes `--root .`)
    /// is pinned to an absolute path at boot — `stat(".")` keeps
    /// succeeding against the unlinked cwd inode after deletion, so a
    /// relative check would never fire.
    #[test]
    fn watchdog_root_pins_relative_to_absolute() {
        assert!(std::path::Path::new(&watchdog_root(".")).is_absolute());
    }

    /// A root that cannot be canonicalized falls back to the literal
    /// value — boot-time error surfacing stays with corpus load.
    #[test]
    fn watchdog_root_missing_path_falls_back() {
        assert_eq!(
            watchdog_root("/nonexistent/mast-xyz"),
            "/nonexistent/mast-xyz"
        );
    }

    /// R9 `activity_refresh` primitive: touch resets the idle clock.
    #[test]
    fn idle_state_touch_resets_clock() {
        let idle = IdleState::new();
        std::thread::sleep(Duration::from_millis(30));
        assert!(idle.idle_for() >= Duration::from_millis(25));
        idle.touch();
        assert!(idle.idle_for() < Duration::from_millis(25));
    }
}
