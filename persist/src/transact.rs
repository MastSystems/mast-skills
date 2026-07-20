//! Transactional atomicity envelope for spec mutations.
//!
//! [`CorpusRepo`] holds a `Mutex`-guarded [`ProjectionState`] that serialises
//! every write.  [`CorpusRepo::transact`] executes the five-step pipeline
//! (consistent-read → validate → disk-write → rebuild → projection-swap)
//! inside the critical section so that:
//!
//! * Validation never observes a stale corpus snapshot (no TOCTOU gap).
//! * A rebuild failure automatically restores the prior file bytes on disk.
//! * The version counter increments only on full success.
//!
//! **Layer invariant**: this module has zero imports from `mast-lint` or any
//! `mast-lang-*` crate.  Validation and rebuild logic reach the transaction
//! exclusively through the `validate` and `rebuild` callbacks supplied by the
//! caller (manager layer).  This is enforced by `internal/archtest` and the
//! `build-topology` spec (manager-transact R2, R15, R19).
//!
//! Implements manager-transact R1-R21.

use crate::error::TransactError;
use mast_store::{Corpus, Indexed};
use std::path::Path;
use std::sync::{Arc, Mutex};

// ── MutationKind ─────────────────────────────────────────────────────────────

/// Discriminant for the kind of spec mutation, resolved inside the Mutex
/// critical section by checking corpus state.
///
/// manager-transact R20:
/// - `Create` — spec does not exist in the corpus; `prior_content` is `None`;
///   rollback removes the newly created file.
/// - `Update` — spec exists in the corpus; `prior_content` holds the prior
///   file bytes; rollback restores them.
/// - `Delete` — spec exists and is being removed.
///
/// The resolution uses `corpus.spec_by_id(id).is_some()` — an O(1) HashMap
/// lookup — inside the Mutex, eliminating any TOCTOU gap between the
/// existence check and the write (R20 `resolved_inside_lock`, `no_toctou`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationKind {
    /// The spec does not exist in the corpus. Rollback removes the file.
    Create,
    /// The spec exists in the corpus. Rollback restores prior bytes.
    Update,
    /// The spec is being deleted.
    Delete,
}

// ── ProjectionState ───────────────────────────────────────────────────────────

/// The Mutex-guarded interior of a [`CorpusRepo`].
///
/// All five pipeline stages execute while a `MutexGuard<ProjectionState>` is
/// held (manager-transact R6 `single_lock`, R8 `swap_locked`).
///
/// manager-transact R6, R9, R12.
pub struct ProjectionState {
    /// Current in-memory corpus at `version`.
    pub corpus: Arc<Corpus<Indexed>>,
    /// Monotonically increasing generation counter.
    ///
    /// Incremented once per successful [`CorpusRepo::transact`] call
    /// (manager-transact R9 `monotonic_version`).
    pub version: u64,
}

// ── CorpusRepo ────────────────────────────────────────────────────────────────

/// Mutex-serialised, version-tracked handle to the in-memory corpus
/// projection.
///
/// Satisfies manager-transact R1 (transact method on CorpusRepo),
/// R6 (Mutex-guarded projection state).
pub struct CorpusRepo {
    state: Mutex<ProjectionState>,
}

impl CorpusRepo {
    /// Construct a new `CorpusRepo` with the given initial corpus.
    ///
    /// The version counter starts at `0`.  The first successful
    /// [`transact`](Self::transact) call will set it to `1`.
    pub fn new(corpus: Arc<Corpus<Indexed>>) -> Self {
        Self {
            state: Mutex::new(ProjectionState { corpus, version: 0 }),
        }
    }

    /// Read the current corpus without performing any mutation.
    ///
    /// Acquires and immediately releases the lock; the returned `Arc` shares
    /// ownership with the projection.
    pub fn snapshot(&self) -> Arc<Corpus<Indexed>> {
        Arc::clone(&self.state.lock().unwrap().corpus)
    }

    /// Re-derive the whole projection from the on-disk `.mspec` files — and,
    /// in the same critical section, reconcile the redb snapshot — under the
    /// same transact lock the mutation path uses.
    ///
    /// This is the corpus-wide counterpart to [`transact`](Self::transact):
    /// where `transact` writes one spec and rebuilds, `reconcile` re-parses
    /// the entire working tree, writes the reconciled snapshot, and swaps the
    /// projection. It exists for the daemon's `POST /invalidate` re-derive and
    /// poll-detected drift (`persist-layer` R11 `invalidate_trigger`,
    /// `serve-daemon` R8 `single_writer_lock`), which must reconcile the served
    /// corpus AND its snapshot to disk without racing a concurrent single-spec
    /// mutation or invalidate.
    ///
    /// The mutation `Mutex` is held for the whole pipeline (no other writer
    /// may swap the projection or write a snapshot meanwhile) and the
    /// cross-process file write lock is taken in the same order as `transact`
    /// (Mutex first, then file lock — manager-transact A3) so the two write
    /// paths never deadlock or interleave. The version counter increments on
    /// success so observers see the re-derive as a new generation.
    ///
    /// Critical-section order (R8 `single_writer_lock`, persist-layer I5):
    /// 1. lock the projection mutex + cross-process file lock,
    /// 2. `rebuild` re-parses the working tree from `root`,
    /// 3. `sync` writes the reconciled snapshot from the fresh corpus,
    /// 4. only THEN is the in-memory projection swapped.
    ///
    /// Step 4 follows step 3 so that on a snapshot-write failure the served
    /// view is left unchanged — the caller's `500` genuinely means "did not
    /// advance" (R8 `reconcile_on_divergence`). On a rebuild or sync failure
    /// the prior projection is intact and the error is returned.
    ///
    /// `sync` receives the freshly-parsed corpus; when no redb backs the
    /// daemon (live-only mode) the caller passes a no-op closure.
    pub fn reconcile<R, S>(
        &self,
        root: &str,
        rebuild: R,
        sync: S,
    ) -> Result<Arc<Corpus<Indexed>>, TransactError>
    where
        R: FnOnce(&Path) -> Result<Arc<Corpus<Indexed>>, TransactError>,
        S: FnOnce(&Corpus<Indexed>) -> Result<(), TransactError>,
    {
        let mut guard = self.state.lock().unwrap();

        // Same lock ordering as `transact`: in-process Mutex first (above),
        // then the cross-process file write lock (manager-transact A3). The
        // passed `root` is the tree being re-parsed; lock the same tree so the
        // file write lock guards the re-parse and the snapshot write together.
        let _write_lock = mast_internal_utils::fs::lock_spec_writes(Path::new(root))
            .map_err(TransactError::Io)?;

        let new_corpus = rebuild(Path::new(root))?;
        // Write the reconciled snapshot BEFORE swapping the served projection,
        // so a snapshot failure leaves the served view unchanged.
        sync(&new_corpus)?;
        guard.corpus = Arc::clone(&new_corpus);
        guard.version += 1;
        Ok(new_corpus)
    }

    /// Return the current version counter.
    pub fn version(&self) -> u64 {
        self.state.lock().unwrap().version
    }

    /// Execute a validate-then-persist transaction.
    ///
    /// # Five-step pipeline (all inside one `MutexGuard`)
    ///
    /// 1. **Consistent read + resolve MutationKind** — the locked projection
    ///    corpus is used to determine whether this is a Create or Update via
    ///    `corpus.spec_by_id(spec_id).is_some()` (R20 `resolved_inside_lock`).
    ///    Prior file bytes are captured for rollback (R10).  Then `validate`
    ///    is called with the corpus snapshot.
    /// 2. **Validate** — `validate(&prior_bytes, &corpus)` → `Ok(new_bytes)`
    ///    or `Err(TransactError::Rejected)`.  If validation fails, no disk
    ///    write occurs and the lock is released (R16).
    /// 3. **Disk write** — `new_bytes` are atomically written to `path` (R8
    ///    `disk_write_locked`).
    /// 4. **Rebuild** — `rebuild(path)` rebuilds the corpus from disk (R13).
    ///    If rebuild fails, prior bytes are restored and `Rebuild` is
    ///    returned (R11).  A rollback I/O failure is appended to the error
    ///    message so the caller can distinguish clean vs. dirty rollbacks.
    /// 5. **Projection swap + version increment** — the Arc and counter are
    ///    updated atomically (R8 `swap_locked`, R9 `version_visible`).
    ///
    /// # Type parameters
    ///
    /// * `V` — validate callback: `FnOnce(&[u8], &Corpus<Indexed>) ->
    ///   Result<Vec<u8>, TransactError>`.  The first argument is the current
    ///   file bytes (empty slice when the file does not yet exist).
    /// * `R` — rebuild callback: `FnOnce(&Path) -> Result<Arc<Corpus<Indexed>>,
    ///   TransactError>`.
    ///
    /// manager-transact R1-R21.
    pub fn transact<V, R>(
        &self,
        path: &Path,
        spec_id: &str,
        validate: V,
        rebuild: R,
    ) -> Result<Arc<Corpus<Indexed>>, TransactError>
    where
        V: FnOnce(&[u8], &Corpus<Indexed>) -> Result<Vec<u8>, TransactError>,
        R: FnOnce(&Path) -> Result<Arc<Corpus<Indexed>>, TransactError>,
    {
        // Acquire the lock for the entire pipeline (R6 `single_lock`,
        // R6 `no_release_mid_pipeline`).
        //
        // `unwrap()` propagates a Mutex poison panic rather than silently
        // continuing with potentially inconsistent state (R6 `unwrap_poison`).
        let mut guard = self.state.lock().unwrap();

        // Lock ordering: in-process Mutex FIRST (above), then file lock.
        // Never acquire the file lock before the Mutex — that ordering prevents
        // deadlock between this path and the pipeline_tail path in manager
        // (manager-transact A3).  Acquire AFTER the Mutex and BEFORE the
        // prior-bytes capture so that read-prior → write → rollback is an
        // atomic unit against other OS processes.
        let _write_lock =
            mast_internal_utils::fs::lock_spec_writes(std::path::Path::new(guard.corpus.root()))
                .map_err(TransactError::Io)?;

        // ── Step 1: Resolve MutationKind inside the lock (R20) ───────────────
        //
        // Use corpus state (not filesystem state) to determine Create vs.
        // Update.  `spec_by_id` is an O(1) HashMap lookup (R20
        // `resolved_inside_lock`).  Resolving inside the Mutex eliminates the
        // TOCTOU gap between existence check and write (R20 `no_toctou`).
        let mutation_kind = if guard.corpus.spec_by_id(spec_id).is_some() {
            MutationKind::Update
        } else {
            MutationKind::Create
        };

        // ── Step 1b: Capture prior content (R10) ─────────────────────────────
        //
        // Read prior bytes for rollback capture (R10 `before_write`).
        // For a create mutation the file may not exist yet → treat as empty.
        //
        // R20 `create_rollback`: Create means prior_content is None.
        // R20 `update_rollback`: Update means prior_content holds bytes.
        let prior_bytes: Option<Vec<u8>> = match mutation_kind {
            MutationKind::Create => {
                // Even for Create, try to read existing bytes in case the
                // file exists on disk but not in the corpus (edge case).
                match std::fs::read(path) {
                    Ok(b) => Some(b),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                    Err(e) => return Err(TransactError::Io(e)),
                }
            }
            MutationKind::Update => match std::fs::read(path) {
                Ok(b) => Some(b),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(TransactError::Io(e)),
            },
            MutationKind::Delete => match std::fs::read(path) {
                Ok(b) => Some(b),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(TransactError::Io(e)),
            },
        };

        let validate_input: &[u8] = prior_bytes.as_deref().unwrap_or(&[]);

        // Run the validate callback inside the lock (R7 `consistent_read`,
        // R3 `inside_lock`).  On failure: no disk write, no DB write, no
        // projection swap (R16, R12 `no_swap_on_validate_fail`).
        let new_bytes = validate(validate_input, &guard.corpus)?;

        // ── Step 3: Disk write (R8 `disk_write_locked`, R10 `read_existing`) ─
        //
        // Atomic write: write to a temp sibling, fsync, then rename — never
        // leaves a partial file on crash.
        mast_internal_utils::fs::atomic_write(path, &new_bytes).map_err(|e| {
            // IO error during write: no projection swap (R17, R12
            // `no_swap_on_io_fail`).
            TransactError::Io(e)
        })?;

        // ── Step 4: Rebuild (R13, R14) ───────────────────────────────────────
        //
        // Full corpus rebuild under the lock (R8 `rebuild_locked`).
        // On failure: rollback the file, return Rebuild (R11).
        let new_corpus = match rebuild(path) {
            Ok(c) => c,
            Err(e) => {
                // Rollback: use MutationKind to decide behavior (R20).
                // - Create (prior_bytes None): remove the file (R20 `create_rollback`).
                // - Update (prior_bytes Some): restore prior bytes (R20 `update_rollback`).
                let rollback_err = match (&mutation_kind, &prior_bytes) {
                    (MutationKind::Create, None) => std::fs::remove_file(path).err(),
                    (_, Some(prior)) => mast_internal_utils::fs::atomic_write(path, prior).err(),
                    (_, None) => std::fs::remove_file(path).err(),
                };
                // Wrap the rebuild error for the caller.  If the rollback
                // also failed, append it so the caller can distinguish a
                // clean rollback from a dirty filesystem state.
                // R11 `return_findings`, R12 `no_swap_on_linker_fail`.
                let msg = e.to_string();
                let msg = match rollback_err {
                    Some(rb_err) => format!("{msg}; rollback failed: {rb_err}"),
                    None => msg,
                };
                return Err(TransactError::Rebuild(msg));
            }
        };

        // ── Step 5: Projection swap + version increment (R8, R9) ─────────────
        //
        // Projection updated only on full success (R12 `no_swap_on_*`).
        guard.corpus = new_corpus;
        guard.version += 1;

        Ok(Arc::clone(&guard.corpus))
    }
}
