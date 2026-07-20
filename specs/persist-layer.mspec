spec: persist-layer
title: redb-backed persistence layer with content-addressed snapshot storage and serve daemon wiring
status: active
version: 4
archetype: component

References
  $corpus_from_aggregates @file=store/src/lib.rs
  $entity_trait @file=internal/entity-core/src/lib.rs
  $archtest_dep_graph @file=BUILD.bazel

Targets
  $persist_crate @file=persist/src/lib.rs
  $persist_redb_store @file=persist/src/redb_store.rs
  $persist_store @file=persist/src/store.rs
  $persist_error @file=persist/src/error.rs
  $persist_live @file=persist/src/live.rs
  $entity_core @file=internal/entity-core/src/lib.rs
  $spec_cmd @file=cli/src/spec.rs
  $serve_crate @file=serve/src/lib.rs

Depends on
  data-plane >= 3
  serve-daemon >= 1
  build-topology >= 3

Exports
  persist_crate
  corpus_store_trait
  redb_store
  shared_cache
  read_path
  sync_path
  content_addressed_storage
  entity_core_trait
  hot_reload_poll
  live_corpus_ref
  corpus_handle

Define
  persist_crate:
    | the workspace-private crate at persist/ named mast-persist that owns the redb-backed persistence layer for the corpus ; depends on mast-store , mast-internal-entity-core ,
    | redb , serde , serde_json , thiserror , and tokio ; the crate root carries forbid-unsafe-code per the workspace-wide invariant ; the crate exposes four public modules (error
    | , redb_store , store , live) plus two top-level async functions (read , sync_corpus) , the SharedCache type , and the CorpusHandle type
  corpus_store_trait:
    | the backend-agnostic storage trait CorpusStore in persist/src/store.rs with four async methods (latest_snapshot , load_corpus , snapshot_hashes , write_snapshot) that
    | decouple the read and sync paths from any concrete database ; implementations are Send + Sync so the daemon can serve concurrent requests
  redb_store:
    | the RedbStore struct in persist/src/redb_store.rs that implements CorpusStore over a redb Database wrapped in Arc ; connect takes a filesystem path and creates the database
    | file if missing ; connect_in_memory uses redb InMemoryBackend for tests ; RedbStore derives Clone via Arc-shared Database so the daemon , the poll task , and other read paths
    | share one open handle ; redb takes an exclusive file lock per Database , so the daemon opens the store once at startup and threads a single RedbStore through
    | CorpusHandle::from_db_path and CorpusHandle::spawn_poll ; every sync operation runs inside tokio task spawn_blocking because redb is a synchronous API
  shared_cache:
    | the in-process read-through cache SharedCache wrapping Arc of RwLock of Option of Arc of Corpus Indexed ; created once at startup and shared across all read paths ; get
    | returns the cached Arc without I/O when warm ; set warms the cache after a database load or a successful sync ; invalidate clears the cache to force a cold read on the next
    | access
  read_path:
    | the async function pub async fn read that loads a Corpus from the database without parsing any .mspec files ; returns the cached corpus if the SharedCache is warm ; otherwise
    | queries CorpusStore latest_snapshot and load_corpus , deserialises the aggregate blobs via serde_json , rebuilds Corpus via from_aggregates , warms the cache , and returns
  sync_path:
    | the async function pub async fn sync_corpus that persists a freshly-parsed Corpus into the database ; extracts aggregates via Corpus to_aggregates , compares content hashes
    | against the current snapshot via CorpusStore snapshot_hashes , writes a new snapshot only when at least one hash differs , and warms the SharedCache on success ; the
    | content-hash diff makes sync idempotent -- running it twice with the same corpus is a no-op ; the sole caller is the serve daemon itself -- it invokes sync_corpus on a
    | mutation applied through manager apply and on a cache-refresh re-derive that reconciles the snapshot from the on-disk .mspec files ; the CLI never calls sync_corpus and never
    | opens redb
  content_addressed_storage:
    | the storage model where each aggregate root is serialised to a serde_json blob keyed by its ContentHash in the PAYLOADS table mapping u64 content_hash to blob ; unchanged
    | entities share one blob across snapshots because redb insert is replace and identical hashes carry identical payloads ; the MANIFEST table is the per-snapshot index mapping
    | (snapshot_name , entity_kind_str) to a serde_json encoded Vec of (entity_id , content_hash) sorted by entity_id ; the COMMITS table is an ordered log mapping commit_id to
    | snapshot_name and the COMMIT_IDS table mirrors it as snapshot_name to commit_id for uniqueness checks ; the LINKS table maps snapshot_name to a serde_json blob of Vec of
    | CrossLayerLink ; the META table stores `schema_version` and `next_commit_id` counters
  entity_core_trait:
    | the Entity trait in internal/entity-core providing entity_id and content_hash methods plus the EntityKind discriminant (Spec , Domain , EdgeType) and the ContentHash newtype
    | wrapping a u64 ; the persist crate uses this trait to serialise and diff aggregate roots without knowing their concrete shape
  persist_error:
    | the PersistError thiserror enum with six variants -- Db (redb Error) , Serialize (serde_json Error) , NotFound (String) , Task (String , for spawn_blocking join failures) ,
    | Io (std io Error) , Rebuild (String) ; NotFound is returned when the database has no snapshot and signals the caller to fall back to live parsing ; From impls cover redb
    | DatabaseError , TransactionError , TableError , StorageError , and CommitError so question-mark conversion works at every redb call site
  mast_redb:
    | the redb database file at the repository root named mast.redb created by RedbStore connect when the path follows the default `<root>/mast.redb` pattern ; the file is not
    | committed to version control
  db_first_fallback:
    | the loading strategy where the serve daemon attempts to read the corpus from the redb snapshot first and falls back to live .mspec parsing via Corpus load only when the
    | database does not exist or contains no snapshot ; the daemon re-derives the snapshot from the on-disk .mspec files whenever it detects drift (on POST /invalidate or a
    | poll-detected content-hash divergence) , so the snapshot reconciles to the .mspec files rather than being pushed forward by any CLI write
  corpus_handle:
    | the CorpusHandle type in persist/src/live.rs that encapsulates the shared mutable corpus pointer and the background poll task ; wraps Arc of RwLock of Arc of Corpus Indexed ;
    | exposes four public entry points -- new(corpus) to construct from an in-memory corpus , from_db_path(path , root , specs_dir) which opens a RedbStore , loads the latest
    | snapshot , and returns both the handle and the open store for the caller to thread into spawn_poll , get() to clone the current corpus Arc , and spawn_poll(store , root ,
    | specs_dir , interval) to start the background reload task using the caller-supplied RedbStore ; swap is pub so the manager layer can install a post-mutation corpus without
    | waiting for the poll cadence , and the poll loop inside live.rs is the only other caller ; callers in serve never touch the RwLock or poll interval directly
  hot_reload_poll:
    | the background tokio task spawned via CorpusHandle::spawn_poll at serve startup ; lives entirely in {persist_live} ; calls CorpusStore latest_snapshot every 2 seconds ; when
    | the returned snapshot name differs from the name last loaded , calls mast_persist::read and then CorpusHandle::swap to atomically replace the corpus ; serve is not aware of
    | the poll interval , the snapshot comparison logic , or the RwLock -- all concurrency is encapsulated in {corpus_handle}
  live_corpus_ref:
    | the CorpusHandle value held in AppState ; request handlers call handle.get() to obtain the current corpus Arc for the duration of the request ; the corpus pointer swap in
    | {hot_reload_poll} acquires the write lock only for the Arc replacement , minimising contention ; serve imports CorpusHandle from mast-persist and calls no other persist types

Boundary
  in:
    | the {persist_crate} at persist/ ; the {entity_core_trait} at internal/entity-core/ ; the {corpus_store_trait} and {redb_store} implementation ; the {shared_cache} in-process
    | cache ; the {read_path} and {sync_path} top-level functions ; the {content_addressed_storage} schema (PAYLOADS , MANIFEST , COMMITS , COMMIT_IDS , LINKS , META tables) ; the
    | serve daemon wiring with {db_first_fallback} loading ; the --db flag on mast-server serve accepting a filesystem path to the redb database file ; the build-topology amendment
    | admitting mast-persist as a dependency of mast-serve ; daemon-owned redb writes -- the daemon is the sole owner and only writer of redb , writing it on a mutation applied
    | through manager apply and on a cache-refresh re-derive that reconciles the snapshot from the on-disk .mspec files on POST /invalidate or poll-detected drift ; {corpus_handle}
    | and {hot_reload_poll} enabling zero-restart corpus refresh in the serve daemon
  out:
    | a Postgres or other non-redb CorpusStore implementation (future) ; any CLI write to redb -- the CLI writes only .mspec files and never opens redb , so the retired
    | write-through-on-mutation and the retired mast sync command are out of scope ; multi-process concurrent writers to one redb file (redb permits one Database per file ;
    | cross-process coordination is the operator's responsibility) ; the mast.lock content-pinning pipeline ; backup and compaction strategies for the redb file

Compliance mast-governance
  certified: R1, R2, R3, R4, R5, R6, R8, R9, R11

Invariant I1.read_path_no_parse [active]
  | the {read_path} function never invokes the .mspec parse pipeline ; it loads pre-serialised aggregate blobs from the database and rebuilds Corpus via from_aggregates ; the parse
  | pipeline (Corpus load , file I/O , lexer , parser , lint) is called only from the sync side

Invariant I2.sync_idempotent [active]
  | running {sync_path} twice with an identical corpus produces no new snapshot ; the content-hash diff in corpus_differs compares every aggregate root's ContentHash against the
  | stored snapshot_hashes and skips the write when all match

Invariant I3.store_zero_deps [active]
  the store crate (mast-store) has zero third-party dependencies per data-plane ; persist depends on store , never the reverse ; this spec does not widen store's dependency surface

Invariant I4.atomic_snapshot [active]
  | every write_snapshot call executes within a single redb write transaction ; partial failures roll back the entire transaction so the database never contains a half-written
  | snapshot

Invariant I5.daemon_sole_owner [active]
  | the serve daemon is the sole owner of the redb store and its only writer ; it writes redb in exactly two cases -- (a) a mutation applied through manager apply , which writes
  | the .mspec files and the snapshot under the transact lock , and (b) a cache-refresh re-derive that reconciles the snapshot from the on-disk .mspec files on POST /invalidate or
  | poll-detected drift ; the CLI never opens redb -- it writes only .mspec files ; both daemon write paths go through the same transact lock so no two-writer race occurs inside
  | the daemon

Invariant I6.transport_layer_separation [active]
  | the serve crate imports CorpusHandle from mast-persist and the RedbStore type only at the daemon boundary where {db_first_fallback} threads it into {corpus_handle} ; it never
  | references SharedCache , snapshot names , poll intervals , or RwLock directly ; all concurrency and storage internals are encapsulated in {corpus_handle} ; this invariant is
  | enforced by the archtest serve_no_forbidden_edges constraint

Rule R1 [active $persist_crate $persist_error $archtest_dep_graph]
  Given the mast-spec workspace
  Then the {persist_crate} exists at persist/ with a closed dependency set
    MUST crate_path: the crate root is persist/Cargo.toml with the package name mast-persist and the library entry at persist/src/lib.rs
    MUST forbid_unsafe: the crate root carries `#![forbid(unsafe_code)]` and the prohibition is verified by internal/archtest/tests/forbid_unsafe.rs
    MUST allowed_deps:
      | the crate Cargo.toml declares only mast-store , mast-internal-entity-core , mast-internal-utils , redb , serde , serde_json , thiserror , and tokio ; no other third-party
      | crate is permitted
    MUST error_surface:
      | {persist_error} is a thiserror-derived enum with six variants -- Db wrapping redb Error , Serialize wrapping serde_json Error , NotFound carrying a String , Task carrying a
      | String for spawn_blocking join failures , Io wrapping std io Error , and Rebuild carrying a String for transact-layer rebuild failures
    MUST public_api:
      | the crate re-exports PersistError , RedbStore , CorpusStore , CorpusData , EntityWrite , SnapshotWrite , SharedCache , and CorpusHandle from the crate root ; the two
      | top-level async functions read and sync_corpus are the only entry points for consumers

Rule R2 [active $persist_store]
  Given the {persist_crate}
  Then the {corpus_store_trait} defines a backend-agnostic async storage interface
    MUST trait_shape:
      | CorpusStore is a trait requiring Send + Sync with four async methods -- latest_snapshot returning Result of Option of String , load_corpus taking a snapshot name and
      | returning Result of CorpusData , snapshot_hashes taking a snapshot name and returning Result of HashMap of (EntityKind , String) to u64 , write_snapshot taking a
      | SnapshotWrite and returning Result of ()
    MUST data_shapes:
      | CorpusData carries three Vec of Vec of u8 fields (spec_payloads , domain_payloads , edge_type_payloads) plus a Vec of CrossLayerLink for links ; EntityWrite carries
      | entity_id as String , hash as u64 , and payload as Vec of u8 ; SnapshotWrite carries name as String plus three Vec of EntityWrite fields and a Vec of CrossLayerLink
    MUST backend_agnostic:
      | no SQL , no file path , no redb type appears in the trait or its associated types ; a new backend implementation adds an impl block without touching any caller

Rule R3 [active $persist_redb_store]
  Given a {redb_store} connected to a database path
  Then the {redb_store} implements {corpus_store_trait} over a redb Database with six tables
    MUST connect:
      | RedbStore::connect takes a filesystem path , creates the database file if missing via redb::Database::create , and runs {redb_store} schema initialisation ;
      | connect_in_memory creates a redb InMemoryBackend for tests
    MUST schema_version:
      | the META table stores `schema_version` as a u64 ; connect rejects a database whose stored schema_version differs from the {persist_crate} compile-time SCHEMA_VERSION
      | constant by returning PersistError::NotFound ; the recovery path is to delete the file and re-sync
    MUST schema_payloads:
      | the PAYLOADS table maps a u64 content_hash key to a byte-slice payload value ; redb insert is replace , so writing the same content_hash twice with identical bytes is a
      | no-op deduplication across snapshots
    MUST schema_manifest:
      | the MANIFEST table maps a (snapshot_name , entity_kind_str) tuple key to a byte-slice value holding a serde_json encoded Vec of (entity_id , content_hash) pairs sorted by
      | entity_id ; load_corpus iterates these pairs in stable order
    MUST schema_commits:
      | the COMMITS table maps a monotone u64 commit_id key to a snapshot_name value ; latest_snapshot returns the value of the largest key via redb ReadableTable::last ; the
      | COMMIT_IDS table mirrors COMMITS as snapshot_name -> commit_id so write_snapshot can short-circuit when a snapshot_name is already committed (the redb equivalent of INSERT
      | OR IGNORE)
    MUST schema_links:
      | the LINKS table maps a snapshot_name key to a byte-slice value holding a serde_json encoded Vec of CrossLayerLink ; write_snapshot replaces the blob for a given
      | snapshot_name wholesale
    MUST exclusive_file_lock:
      | redb takes an exclusive OS file lock per Database ; the daemon opens RedbStore once at startup and threads it through {corpus_handle} -- a second connect on the same path
      | returns DatabaseAlreadyOpen and is treated as a misconfiguration
    MUST blocking_executor: every CorpusStore method body wraps its redb work in tokio task spawn_blocking ; a join failure surfaces as PersistError::Task

Rule R4 [active $persist_crate]
  Given a {shared_cache} instance
  Then the cache provides lock-free reads and exclusive writes over an Arc of Corpus Indexed
    MUST type_shape: SharedCache wraps `Arc<RwLock<Option<Arc<Corpus<Indexed>>>>>` ; Clone and Default are derived ; new returns a cold (None) cache
    MUST get_returns_clone: get acquires the read lock and clones the inner Option ; returns the cached Arc when warm , None when cold ; no I/O on the read path
    MUST set_warms: set acquires the write lock and replaces the inner Option with the provided corpus ; callers hold the write lock only for the duration of the pointer swap
    MUST invalidate_clears: invalidate acquires the write lock and sets the inner to None , forcing the next read to go through the cold path

Rule R5 [active $persist_crate]
  Given a cold {shared_cache} and a {corpus_store_trait} implementation with at least one snapshot
  Then {read_path} loads the corpus from the database and warms the cache
    MUST cache_first: if the cache is warm , read returns the cached Arc immediately with no database I/O
    MUST cold_path:
      | if the cache is cold , read calls latest_snapshot ; if no snapshot exists it returns PersistError::NotFound ; otherwise it calls load_corpus , deserialises the three
      | aggregate collections via serde_json::from_slice , rebuilds Corpus via Corpus::from_aggregates , warms the cache , and returns the Arc
    MUST no_parse: the read function never calls Corpus::load , never reads .mspec files from disk , and never invokes the lexer or parser ; per invariant.read_path_no_parse

Rule R6 [active $persist_crate]
  Given a freshly-parsed Corpus Indexed and a {corpus_store_trait} implementation
  Then {sync_path} writes a new snapshot only when content has changed
    MUST extract_aggregates: sync_corpus calls Corpus::to_aggregates to obtain the three aggregate collections and Corpus::cross_layer_links for the link set
    MUST hash_diff:
      | if a current snapshot exists , sync_corpus calls snapshot_hashes and compares every aggregate root's ContentHash ; if all hashes match and the entity count is equal , no
      | write occurs and the corpus is rebuilt from the existing aggregates
    MUST write_on_diff:
      | if any hash differs or the entity count changed , sync_corpus serialises all aggregates via serde_json::to_vec , calls write_snapshot with a SnapshotWrite , and warms the
      | cache with the new corpus
    MUST warm_on_skip:
      | even when the hash diff determines no write is needed , sync_corpus rebuilds the corpus from the current aggregates and warms the SharedCache so subsequent reads are fast

Rule R7 [retired]
  Given the mast sync CLI subcommand is invoked
  Then the command parses the corpus from .mspec files and snapshots it to the database
    MUST parse_first: run_sync calls Corpus::load to parse the corpus from the --root directory ; lint issues are emitted to stderr but do not block the sync
    MUST db_path_default: if no --db flag is passed , the database path defaults to `<root>/mast.redb` where root is the corpus root directory
    MUST db_path_override: if --db is passed , the value is used as the database path verbatim ; the flag accepts a bare filesystem path , no URL scheme
    MUST snapshot_name: the snapshot name is the current Unix epoch timestamp in seconds as a string
    MUST exit_codes: exit 0 on success with a message reporting the spec count ; exit 1 on corpus load failure or database error

Rule R8 [active $serve_crate]
  Given the serve daemon starts up
  When a redb database exists at `<root>/mast.redb` or the --db flag is passed
  Then the daemon loads the corpus from the database snapshot via {read_path} before falling back to live parsing
    MUST db_flag: mast-server serve gains an optional --db flag that accepts a filesystem path to a redb database ; when passed , the daemon opens the file at this path
    MUST auto_detect:
      | when --db is not passed , the daemon opens OR CREATES `<root>/mast.redb` as the corpus store ; the daemon now OWNS redb writes (ADR-009 -- `mast sync` is retired) , so a
      | project no longer needs a hand-created database to enter redb mode -- the file is created on first boot when absent and reconciled from disk
    MUST db_first:
      | when a database connection is established , the daemon calls {read_path} to load the corpus ; if read returns Ok , the daemon uses the loaded corpus and skips Corpus::load
      | entirely
    MUST explicit_db_error:
      | when --db is passed explicitly and {read_path} returns PersistError::NotFound (database has no snapshot) , the daemon returns Error::Db and does not fall back to live
      | parsing ; a pinned --db snapshot is shipped content and the daemon does not re-derive it -- the operator must supply a populated database
    MUST fallback_on_not_found:
      | when the database was auto-detected (--db not passed) and {read_path} returns PersistError::NotFound , the daemon falls back to Corpus::load for live parsing and logs the
      | fallback to stderr
    MUST fallback_on_no_db:
      | with auto-create the daemon always has a `<root>/mast.redb` to reconcile into -- the live-parse path is the boot re-derive that populates it ; the only no-redb fallback is
      | when the file cannot be opened at all , in which case the daemon degrades to a no-poll live corpus per serve-daemon R8 `fail_safe`
    MUST live_corpus_at_startup:
      | the corpus loaded at startup is wrapped in a CorpusHandle via CorpusHandle::new (live-parse case) or returned alongside an open RedbStore from CorpusHandle::from_db_path
      | (DB-loaded case) ; when a RedbStore is available , handle.spawn_poll is called immediately with that same store to start the background reload task -- the redb
      | exclusive-file-lock invariant in R3 forbids a second open
    MUST error_variant:
      | the serve crate Error enum gains a Db variant wrapping mast_persist::PersistError via the thiserror `#[from]` attribute ; the variant maps to cli-api-contract exit code 3
      | (internal error) ; PersistError is a thiserror wrapper so redb types do not appear in the serve error surface

Rule R9 [active $archtest_dep_graph]
  Given the build-topology spec governs allowed import edges
  Then mast-serve gains mast-persist as an allowed dependency
    MUST serve_persist_edge: the serve/Cargo.toml declares `mast-persist = { path = "../persist" }` as a dependency
    MUST archtest_amendment: BUILD.bazel amends the serve_imports_required_edges test to include mast-persist in the allowed set
    MUST no_config_edge:
      | the serve crate MUST NOT depend on mast-config ; the database path reaches the serve crate through its Config struct populated by the CLI dispatch arm , not through a
      | direct mast-config import ; this preserves the existing serve_no_forbidden_edges archtest constraint
    MUST store_unaffected:
      | the store crate (mast-store) gains no new dependency from this change ; persist depends on store , not the reverse ; the store zero-dep invariant is preserved per
      | invariant.store_zero_deps

Rule R10 [retired $spec_cmd]
  Given a CLI spec mutation (spec write , spec create , or spec delete) succeeds in writing the .mspec file to disk
  Then the retired write-through-sync behavior immediately syncs the updated corpus to the database
    MUST parse_and_sync: after the file write , Corpus::load is called on the root to produce a fresh corpus ; the result is passed to sync_corpus with a Unix-epoch snapshot name
    MUST warn_on_failure: if sync_corpus returns an error , a warning is emitted to stderr and the command still exits 0 ; the file write is never rolled back due to a sync failure
    MUST db_path_default: the database path defaults to `<root>/mast.redb` matching the serve daemon auto-detect path ; the sync targets the same file the daemon reads
    MUST idempotent: because sync_corpus compares content hashes , a no-op write (content unchanged) produces no new DB snapshot
    success.write_through:
      | RETIRED per ADR-009 -- the CLI no longer writes redb ; the daemon re-derives the snapshot from disk on POST /invalidate or poll drift , so `mast spec write` plus an
      | /invalidate trigger is the path that makes a running serve daemon reflect the updated corpus

Rule R11 [active $persist_live]
  Given the serve daemon is running with a database connection
  Then {hot_reload_poll} keeps the in-memory corpus current without a daemon restart
    MUST poll_in_persist:
      | the poll loop is implemented in {persist_live} as CorpusHandle::spawn_poll ; serve calls this method once at startup with the already-open RedbStore returned by
      | {corpus_handle}::from_db_path , and never touches the poll interval , snapshot name , SharedCache , or RedbStore internals directly
    MUST shared_store:
      | spawn_poll takes a RedbStore parameter rather than a path so the daemon and the poll task share one open redb Database ; opening a second Database on the same path would
      | fail with DatabaseAlreadyOpen per the redb exclusive file-lock semantics in R3
    MUST poll_interval: the background task ticks every 2 seconds as a backstop for drift the daemon was not explicitly notified of via /invalidate
    MUST disk_primary:
      | the poll compares the corpus content hash against the on-disk .mspec files , which are the primary source of truth , not against a CLI-pushed snapshot name ; the redb
      | snapshot is a derived cache that is authoritative only when its content hash matches disk
    MUST invalidate_trigger:
      | a POST /invalidate forces the same content-hash reconcile as the poll tick rather than waiting for the next 2-second backstop ; the re-derive contract shared by boot , poll
      | , and /invalidate lives in serve-daemon R8 -- this rule references that single home rather than restating it
    MUST reload_on_change: when the disk content hash diverges from the loaded corpus , the task re-derives from disk and calls CorpusHandle::swap to atomically replace the corpus
    MUST contention:
      | the write lock inside CorpusHandle is held only for the Arc pointer swap ; request handlers that called handle.get() before the swap hold a reference to the previous corpus
      | and complete normally
    MUST poll_error_tolerance: a transient database error during polling is logged to stderr and does not terminate the poll loop ; the task continues polling on the next tick
    success.hot_reload:
      | after `mast spec write` updates a .mspec file , a POST /invalidate (or the next 2-second poll backstop) makes a running `mast-server serve` daemon re-derive from disk and
      | reflect the updated corpus in GraphQL responses without a restart
