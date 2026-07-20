spec: manager-transact
title: Transactional atomicity: transact method, validation-inside-lock, rollback, projection rebuild
status: active
version: 2

uses { component:PersistLayer } from persist
uses { component:ManagerApply } from manager
uses { component:Corpus } from store
uses { component:Check } from lint

Targets
  $corpus_repo @file=persist/src/transact.rs#CorpusRepo
  $transact_method @file=persist/src/transact.rs#CorpusRepo::transact
  $projection_state @file=persist/src/transact.rs#ProjectionState
  $transact_error @file=persist/src/error.rs#TransactError
  $apply_fn @file=manager/src/apply.rs#apply
  $write_lock @file=internal/utils/src/fs.rs#lock_spec_writes
  $pipeline_tail @file=manager/core/src/pipeline.rs#pipeline_tail
  $content_fingerprint @file=internal/utils/src/lib.rs#content_fingerprint
  $baseline_mismatch @file=manager/core/src/pipeline.rs#BaselineMismatch

Depends on
  manager-layer >= 1
  persist-layer >= 1
  data-plane >= 3
  lint-check >= 1

Define
  transact_method:
    | the method on CorpusRepo that executes validate-then-persist as one indivisible operation ; accepts a Mutation value , a validate callback , and a rebuild callback ; both
    | callbacks are provided by the manager layer which depends on lint ; the persistence layer never imports lint and only provides the atomicity envelope (Mutex plus disk write
    | plus DB sync plus projection swap) ; CorpusRepo and the transact method are provided by the persist-layer crate
  validate_callback:
    | the pre-write validation callback passed to {transact_method} by the manager ; typed as FnOnce accepting a reference to Mutation and a reference to Corpus Indexed and
    | returning Result of Vec of Finding where Ok carries warnings and Err carries blocking findings ; the callback is composed by the manager from per-file lint , evolution
    | constraints , and org policies
  rebuild_callback:
    | the post-write corpus rebuild callback passed to {transact_method} by the manager ; typed as FnOnce accepting a root path string slice and returning a tuple of Corpus Indexed
    | and Vec of Finding ; the callback invokes lint load internally but the persistence layer is unaware of this because it receives only the opaque closure
  transact_ok:
    | the success return type of {transact_method} carrying the new corpus Arc at version N+1 and a warnings Vec of Finding containing any non-error findings from validation and
    | rebuild
  transact_error:
    | the error enum returned by {transact_method} with at least three variants -- Rejected carrying a Vec of Finding when validation or post-write linker errors block the mutation
    | , Io wrapping a std io Error from disk operations , and Persist wrapping a database error from the redb sync step
  projection_state:
    | the Mutex-guarded interior state of CorpusRepo containing the current Corpus Arc , the repository root path , the current version counter , and the DB connection ; all
    | pipeline stages (validate , write , rebuild , DB sync , projection swap) execute under this single lock
  prior_content:
    | the byte buffer captured by {transact_method} before overwriting a spec file on disk ; used to restore the file if the post-write rebuild produces linker errors ; for a
    | create mutation where no prior file exists the prior content is None and rollback removes the newly created file
  atomic_write:
    | the disk write primitive used by {transact_method} that writes the mutation bytes to the target file path ; the write itself is not journaled but is paired with
    | {prior_content} capture to enable rollback on post-write failure
  version_counter:
    | the monotonically increasing integer inside {projection_state} that tracks the projection generation ; incremented by one on every successful {transact_method} completion ;
    | sequential callers always observe the latest version because the Mutex serializes all access
  validation_chain:
    | the ordered sequence of checks composed by the manager and passed to {transact_method} as the {validate_callback} ; the chain runs per-file lint , evolution constraints , and
    | org policies against a consistent snapshot inside the critical section , eliminating TOCTOU gaps
  layer_invariant:
    | the architectural rule that the persistence crate never imports the lint crate ; the manager (which depends on both lint and persistence) provides the {validate_callback} and
    | {rebuild_callback} closures so that validation logic reaches the transaction without a direct import edge from persistence to lint ; this matches the existing codebase
    | pattern where cli sync calls lint load and passes the result to persist sync_corpus
  concurrency_model:
    | the serialization strategy for {transact_method} ; in single-process mode (CLI) a Mutex of {projection_state} serializes the entire pipeline ; in future multi-process mode
    | (server) an optimistic DB version check with retry on conflict supplements the Mutex ; {projection_state} replaces the SharedCache from persist-layer for the CLI write path
    | because writes require exclusive Mutex access ; CorpusHandle (if present in the serve-daemon) remains the read-optimized path using RwLock for concurrent readers ; these are
    | separate paths and not layered

Boundary
  in:
    | the {transact_method} signature and its three parameters (Mutation , {validate_callback} , {rebuild_callback}) ; the {transact_ok} and {transact_error} return types ; the
    | Mutex-based {concurrency_model} for single-process serialization ; the six-step pipeline inside the critical section (consistent read , validate , disk write , rebuild , DB
    | sync , projection swap) ; the {prior_content} capture and filesystem rollback on post-write linker errors ; the {version_counter} monotonic increment ; the {layer_invariant}
    | forbidding persistence from importing lint ; the {validation_chain} composition by the manager ; the error handling table (validation failure , IO error , linker errors after
    | write , DB write failure)
  out:
    | the concrete validation phases composed into the {validate_callback} which are owned by manager-layer ; the lint load implementation used inside the {rebuild_callback} which
    | is owned by lint-check ; the redb storage internals and SharedCache which are owned by persist-layer ; the Corpus data model and facet methods which are owned by data-plane ;
    | batch transaction semantics which are deferred to a future version ; multi-process optimistic version checking which is deferred

Compliance mast-governance
  certified: yes

Invariant I1.validation_inside_lock [active]
  | the {validate_callback} executes inside the Mutex critical section against a consistent snapshot at version N ; there is no gap between reading the corpus state and writing the
  | mutation where another mutation could interleave

Invariant I2.no_toctou [active]
  | because validation and persistence both execute under the same Mutex guard , evolution constraints (rule status ratchet , version monotonicity , status transitions) cannot be
  | violated by interleaving mutations ; the corpus snapshot passed to the {validate_callback} is guaranteed to be current

Invariant I3.rollback_on_linker_error [active]
  | if the post-write rebuild via {rebuild_callback} produces any error-severity finding , {transact_method} restores the prior file content (or removes the file for creates) and
  | returns Rejected without updating the projection or the database

Invariant I4.projection_consistent [active]
  | the in-memory projection is updated only on full success ; on any failure path (validation , IO , linker , DB) the projection remains at version N and subsequent reads see the
  | pre-mutation state

Invariant I5.persist_never_imports_lint [active]
  | the persistence crate has no dependency edge to the lint crate ; validation and rebuild logic reaches the transaction only through the {validate_callback} and
  | {rebuild_callback} closures provided by the manager ; this is enforced by build-topology and internal archtest

Invariant I6.sequential_freshness [active]
  | every sequential mutation that acquires the Mutex observes the projection left by the previous successful mutation at version N+1 ; no stale-read window exists between release
  | of the lock and the next acquisition

Rule R1 [active $transact_method]
  Given the persistence layer provides a transact method on CorpusRepo
  Then {transact_method} MUST accept a Mutation value , a validate callback , and a rebuild callback as its three parameters
    MUST mutation_param: the first parameter is a Mutation value representing the spec change to apply (create , update , or delete)
    MUST validate_param:
      | the second parameter is the {validate_callback} typed as FnOnce accepting a reference to Mutation and a reference to Corpus Indexed and returning Result of Vec of Finding
    MUST rebuild_param: the third parameter is the {rebuild_callback} typed as FnOnce accepting a root path string slice and returning a tuple of Corpus Indexed and Vec of Finding
    MUST generic_bounds: the callback parameters are generic with trait bounds so the persistence layer accepts any closure without knowing the concrete validation or rebuild logic

Rule R2 [active $corpus_repo]
  Given the persistence layer accepts validation and rebuild callbacks
  Then the persistence crate MUST NOT import the lint crate per {layer_invariant}
    MUST no_lint_dep: the Cargo.toml of the persistence crate does not list mast-lint or any lint sub-crate as a dependency
    MUST callback_only: all validation and rebuild logic enters {transact_method} exclusively through the {validate_callback} and {rebuild_callback} closures provided by the caller
    MUST archtest_enforced: the build-topology archtest verifies that no import edge exists from the persistence crate to the lint crate

Rule R3 [active $transact_method]
  Given the manager composes the validate callback
  Then the {validate_callback} MUST receive a reference to the Mutation and a reference to Corpus Indexed representing a consistent snapshot at version N
    MUST mutation_ref: the callback receives a shared reference to the Mutation so it can inspect the proposed change without consuming it
    MUST corpus_ref:
      | the callback receives a shared reference to the Corpus Indexed that the Mutex guard currently holds , providing a consistent snapshot for evolution constraint checks
    MUST inside_lock: the callback executes inside the Mutex critical section per invariant.validation_inside_lock so the snapshot cannot become stale between read and write

Rule R4 [active $transact_method]
  Given the manager composes the rebuild callback
  Then the {rebuild_callback} MUST receive the repository root path and return a new Corpus plus any findings
    MUST root_param: the callback receives a string slice of the repository root path so it can invoke lint load over the full spec tree
    MUST return_corpus: the callback returns a Corpus Indexed value representing the rebuilt state after the disk write
    MUST return_findings:
      | the callback returns a Vec of Finding alongside the Corpus so {transact_method} can inspect for error-severity linker findings and decide whether to rollback

Rule R5 [active $transact_error]
  Given {transact_method} completes successfully or fails
  Then {transact_method} MUST return {transact_ok} on success or {transact_error} on failure
    MUST ok_corpus: {transact_ok} carries the new Corpus Arc at version N+1 so the caller can use the updated projection immediately
    MUST ok_warnings: {transact_ok} carries a Vec of Finding containing any non-error findings accumulated during validation and rebuild
    MUST err_rejected: {transact_error} Rejected carries the Vec of Finding that caused the abort so the caller can display diagnostics
    MUST err_io: {transact_error} Io wraps a std io Error from disk write or rollback failures
    MUST err_persist: {transact_error} Persist wraps the database error from the redb sync step

Rule R6 [active $projection_state]
  Given {transact_method} manages concurrent access to the projection
  Then a Mutex of {projection_state} MUST serialize the entire pipeline
    MUST single_lock:
      | {transact_method} acquires the Mutex once at entry and holds it through all six steps (consistent read , validate , disk write , rebuild , DB sync , projection swap)
    MUST no_release_mid_pipeline: the lock is not released between validation and disk write or between disk write and rebuild ; the entire pipeline is one critical section
    MUST unwrap_poison:
      | if the Mutex is poisoned (a prior holder panicked) , {transact_method} propagates the panic rather than silently proceeding with potentially inconsistent state

Rule R7 [active $transact_method]
  Given the Mutex serializes all mutations
  Then validation MUST run inside the critical section with no TOCTOU gap per invariant.no_toctou
    MUST consistent_read: the {validate_callback} reads the Corpus at version N from the locked {projection_state} ; no other mutation can modify this snapshot
    MUST evolution_sound:
      | evolution constraints (rule status ratchet , version monotonicity , status transitions) compare against the locked snapshot and are guaranteed to see the latest state
    MUST sequential_correctness:
      | two mutations submitted in sequence always produce the same result as if they were serialized ; the second mutation sees the first mutation's result at version N+1

Rule R8 [active $transact_method]
  Given the pipeline executes inside the lock
  Then disk write , rebuild , DB sync , and projection swap MUST all occur within the same critical section
    MUST disk_write_locked: the spec file is written to disk while the lock is held so no concurrent reader can observe a partial write followed by a stale projection
    MUST rebuild_locked:
      | the {rebuild_callback} runs under the lock so the rebuilt Corpus reflects the just-written file and no concurrent mutation can interleave between write and rebuild
    MUST db_sync_locked: the redb sync executes under the lock so the database snapshot matches the in-memory projection at the same version
    MUST swap_locked: the projection Arc is swapped to the rebuilt Corpus under the lock so the next Mutex acquirer observes version N+1

Rule R9 [active $projection_state]
  Given sequential mutations acquire the same Mutex
  Then each mutation MUST see the projection left by the previous successful mutation per invariant.sequential_freshness
    MUST version_visible: after a successful {transact_method} call increments {version_counter} to N+1 , the next caller that acquires the Mutex observes a Corpus at version N+1
    MUST no_stale_window: there is no window between lock release and re-acquisition where a caller could observe a version older than the latest committed version
    MUST monotonic_version: the {version_counter} is strictly monotonically increasing and is never decremented or reset during the lifetime of the CorpusRepo

Rule R10 [active $transact_method]
  Given {transact_method} prepares to write a spec file to disk
  Then {prior_content} MUST be captured before the write so the file can be restored on failure
    MUST read_existing: for an update mutation , {transact_method} reads the current file bytes into {prior_content} as a populated Option before overwriting
    MUST none_for_create: for a create mutation where the file does not yet exist , {prior_content} is None ; rollback will remove the newly created file
    MUST before_write: the prior content capture occurs strictly before the {atomic_write} call so no data is lost if the write succeeds but a later step fails

Rule R11 [active $transact_method]
  Given the post-write rebuild produces error-severity findings
  Then {transact_method} MUST rollback the filesystem change and return Rejected per invariant.rollback_on_linker_error
    MUST restore_prior: when {prior_content} holds prior bytes , those bytes are written back to the file path via {atomic_write} , restoring the pre-mutation state
    MUST remove_created: when {prior_content} is None (create mutation) , the newly created file is removed from disk
    MUST return_findings: the error-severity findings from the rebuild are returned as TransactError Rejected so the caller can display them
    MUST no_db_write: the redb sync step is skipped entirely when rollback occurs ; the database retains its pre-mutation snapshot

Rule R12 [active $transact_method]
  Given any failure occurs during {transact_method}
  Then the projection MUST NOT be updated and MUST remain at version N per invariant.projection_consistent
    MUST no_swap_on_validate_fail: if the {validate_callback} returns Err , the projection Arc is not replaced and {version_counter} is not incremented
    MUST no_swap_on_io_fail: if the disk write or rollback write fails with an IO error , the projection Arc is not replaced
    MUST no_swap_on_linker_fail: if the rebuild produces error-severity findings and rollback succeeds , the projection Arc is not replaced
    MUST no_swap_on_db_fail: if the DB sync fails , the projection Arc is not replaced ; the file may remain on disk with updated content but the in-memory state is unchanged

Rule R13 [active $transact_method]
  Given a successful disk write has occurred
  Then a full corpus rebuild via the {rebuild_callback} MUST run before the projection is swapped
    MUST full_rebuild: the {rebuild_callback} performs a complete lint load over the repository root , not an incremental patch of the previous Corpus
    MUST no_incremental:
      | no incremental update path exists because Corpus is immutable by invariant per data-plane invariant.no_writeback ; the entire Corpus is rebuilt from the spec files on disk
    MUST cross_spec_resolution: the full rebuild re-runs the linker so that cross-spec references , dependency resolution , and target validation reflect the just-written mutation

Rule R14 [active $corpus_repo]
  Given the Corpus is immutable by data-plane invariant
  Then there MUST be no incremental update path for the projection ; every write triggers a full rebuild
    MUST immutable_corpus: the Corpus type exposes no mutation API per data-plane invariant.no_writeback ; a new Corpus must be constructed from scratch after every write
    MUST one_change_invalidates:
      | one changed spec can invalidate cross-spec resolution (dependency edges , target validation , define exports) so incremental patching is unsound without a full linker pass
    MUST perf_budget:
      | the full rebuild completes within the existing performance budget of less than 500 milliseconds for the full corpus ; the budget is validated by the bench harness

Rule R15 [active $apply_fn]
  Given the rebuild callback is provided by the manager
  Then the persistence layer MUST NOT call lint load or any lint function directly
    MUST callback_indirection:
      | the persistence layer invokes the {rebuild_callback} closure without knowing what function it wraps ; the manager provides the closure that calls lint load
    MUST no_lint_import: the persistence crate does not appear in the lint crate's reverse dependency set ; the separation is verified by build-topology and archtest
    MUST matches_existing_pattern: this callback-based design matches the existing codebase pattern where cli sync calls lint load and passes the result to persist sync_corpus

Rule R16 [active $transact_method]
  Given the {validate_callback} returns Err indicating validation failure
  Then {transact_method} MUST release the lock and return without writing to disk
    MUST no_write: no disk write occurs when validation fails ; the spec file on disk is unchanged
    MUST no_rebuild: the {rebuild_callback} is not invoked because no file was written
    MUST no_db_write: no redb sync occurs because no new corpus was built
    MUST lock_released: the Mutex guard is dropped (either explicitly or via scope exit) so subsequent mutations can proceed
    MUST findings_returned: the findings from the failed validation are returned as TransactError Rejected

Rule R17 [active $transact_method]
  Given an IO error occurs during the disk write
  Then {transact_method} MUST release the lock and return without updating the DB or projection
    MUST no_db_write: no redb sync occurs because the file write did not complete successfully
    MUST no_projection_swap: the in-memory Corpus remains at version N
    MUST io_error_returned: the IO error is wrapped in TransactError Io and returned to the caller
    MUST lock_released: the Mutex guard is dropped so subsequent mutations can proceed

Rule R18 [active $transact_method]
  Given the DB sync fails after a successful disk write and rebuild
  Then the file remains on disk with updated content but the projection is NOT updated
    MUST file_persisted: the updated spec file stays on disk because the write and rebuild both succeeded ; rolling back the file at this point would discard a valid write
    MUST no_projection_swap: the in-memory Corpus remains at version N because the DB sync failure means the persistent store is inconsistent with the file system
    MUST next_sync_reconciles:
      | the next successful sync operation (whether via a subsequent {transact_method} call) reconciles the database with the files on disk
    MUST db_error_returned: the database error is wrapped in TransactError Persist and returned to the caller

Rule R19 [active $corpus_repo]
  Given the persistence crate's dependency set is governed by build-topology
  Then the persistence crate MUST NOT import the lint crate and this constraint MUST be enforced by build-topology and archtest per invariant.persist_never_imports_lint
    MUST no_cargo_dep: the persistence crate Cargo.toml does not list mast-lint as a dependency
    MUST archtest_edge: the dep_graph archtest at internal/archtest/tests/dep_graph.rs verifies no import edge from persistence to lint exists
    MUST topology_rule: the build-topology spec includes the prohibition of a persistence-to-lint edge in its allowed-edge catalog
    MUST callback_design: the {transact_method} callback signature is the mechanism that makes this separation possible without sacrificing validation-inside-lock semantics

Rule R20 [pending]
  Given the MutationKind (Create , Update , Delete) determines rollback semantics
  Then MutationKind MUST be resolved inside the Mutex by checking corpus state
    MUST three_variants: MutationKind has Create , Update , and Delete variants
    MUST create_rollback: Create means prior_content is None and rollback removes the newly created file
    MUST update_rollback: Update means prior_content holds bytes and rollback restores them
    MUST resolved_inside_lock: Create-vs-Update is determined by corpus.spec(id).is_some() inside the critical section ; this is an O(1) HashMap lookup
    MUST no_toctou: resolving inside the Mutex eliminates the gap between existence check and write

Rule R21 [pending]
  Given the ChannelDispatcher crosses a task boundary between submit and consumer
  Then the consumer MUST capture the ambient Context at submit time and re-establish it before processing
    MUST capture_at_submit: the ChannelDispatcher submit function calls op_core::current() to clone the Context and sends it alongside the operation through the channel
    MUST rescope_in_consumer: the consumer loop calls op_core::scope(captured_ctx) before calling the manager pipeline for each operation
    MUST context_available_in_pipeline: after re-scoping , all code in the manager pipeline can call op_core::current() and receive the original caller Context

Rule R23.compare-and-swap [active $content_fingerprint $baseline_mismatch]
  Given a caller presents a base fingerprint alongside write content
  When the on-disk content fingerprint differs from the presented value
  Then the write MUST be rejected without side effects via the BaselineMismatch error , evaluated inside the write lock
    MUST fingerprint_fn: the fingerprint is FNV-1a 64-bit over the content bytes rendered as lowercase hex , computed by {content_fingerprint}
    MUST missing_file: a fingerprinted write against a missing file is a mismatch , never a match against empty input
    MUST opt_in: a write without a base fingerprint retains last-writer-wins behavior
    MUST one_message_shape: the daemon and in-process paths surface the same mismatch message text
    success.pinned_vector: `content_fingerprint(b"hello")` returns `a430d84680aabd0b`

Rule R22.cross-process-write-lock [active $write_lock $pipeline_tail]
  Given two mast processes mutate spec files under the same repository root
  Then every spec-file write critical section MUST hold the advisory file lock at `.mast/write.lock` , acquired via `lock_spec_writes` using std File lock semantics
    MUST scope:
      | the lock is held from before the prior-content read through the write , post-write check , and any rollback , making the read-prior write rollback sequence one atomic unit
      | against other processes
    MUST lock_ordering: where an in-process Mutex also guards the path , the Mutex is acquired first and the file lock second , never the reverse
    MUST blocking: contended writers block on the lock rather than failing
    MUST NOT lock_file_deletion: the lock file is never deleted , because deletion races re-introduce the lost-update window
    success.lock_present: after a write through the pipeline , `.mast/write.lock` exists under the repository root
