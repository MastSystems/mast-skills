#![forbid(unsafe_code)]

//! Manager layer: sealed Repository access, Manager trait, and the apply
//! validation envelope.
//!
//! # Architecture
//!
//! The manager crate sits at the same architectural level as `mast-cli` and
//! `mast-serve`. It imports downward from `mast-lint`, `mast-persist`,
//! `mast-lang-format`, and `mast-lang-parser` per manager-layer R22.
//!
//! ## Access control (R1-R5)
//!
//! `Repository<A>` is parameterised by a sealed access marker. `ReadOnly`
//! handles expose only read methods. `ReadWrite` handles additionally expose
//! `persist` (pub(crate)) and the one-way `reader()` downgrade. No code
//! outside this crate can call `persist` directly (R10).
//!
//! ## Validation pipeline (R11-R13)
//!
//! `apply()` is the sole mutation entry point. It is a free function — not a
//! trait method — so its pipeline cannot be overridden. The pipeline runs in
//! fixed order: org policies → evolution constraints → business_rules → gate
//! → persist.

pub mod access;
pub mod apply;
pub mod dispatch;
pub mod policy;

// The pure write/patch/pipeline modules live in `mast-manager-core` (ADR-009
// client/server split). Re-export them under their historical paths so
// existing consumers — `mast-serve`, this crate's `apply`, and the manager
// integration tests — keep calling `mast_manager::{patch,pipeline,write}`.
pub use mast_manager_core::{patch, pipeline, write};

pub use access::{ReadOnly, ReadWrite};
pub use apply::Manager;
pub use policy::OrgPolicy;

use access::sealed;
use mast_lang_ast::SpecId;
use mast_lint_export::Result as Finding;
use mast_persist::{CorpusRepo, PersistError};
use mast_store::{Corpus, Indexed};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::Arc;

// ── Repository inner state ────────────────────────────────────────────────────

/// Shared inner state of a [`Repository`].
///
/// Wrapped in `Arc` so `reader()` can clone cheaply (R5 `arc_sharing`).
///
/// The `corpus_repo` is the Mutex-guarded write path introduced by
/// manager-transact R6 (`projection_state`).  All reads go through
/// `corpus_repo.snapshot()` so mutations committed via `transact()` are
/// immediately visible.
struct RepositoryInner {
    /// Workspace root path used for persistence.
    root: String,
    /// Mutex-guarded projection + version counter.
    ///
    /// All mutations go through `corpus_repo.transact(...)` so that:
    /// - Validation runs inside the critical section (no TOCTOU gap).
    /// - Failed rebuilds restore prior bytes on disk.
    /// - The version counter increments only on full success.
    ///
    /// Read methods (`get_spec`, `list_specs`, `corpus`) use
    /// `corpus_repo.snapshot()` to always reflect the latest committed
    /// state.
    ///
    /// manager-transact R1, R6.
    corpus_repo: Arc<CorpusRepo>,
}

// ── Repository<A> ─────────────────────────────────────────────────────────────

/// Access-controlled handle to the spec corpus and persistence layer.
///
/// The type parameter `A` is sealed to `ReadOnly` or `ReadWrite`.
/// External code can never forge a third access level because
/// `sealed::Access` lives in a private module (R1 `sealed_module`).
///
/// The default type parameter is `ReadWrite` (R2 `generic_param`).
///
/// Satisfies manager-layer R2 (`generic_param`, `phantom_data`, `arc_inner`).
pub struct Repository<A: sealed::Access = ReadWrite> {
    inner: Arc<RepositoryInner>,
    _marker: PhantomData<A>,
}

impl<A: sealed::Access> Clone for Repository<A> {
    fn clone(&self) -> Self {
        Repository {
            inner: Arc::clone(&self.inner),
            _marker: PhantomData,
        }
    }
}

// ── Read methods — available on any access level (R3) ────────────────────────

impl<A: sealed::Access> Repository<A> {
    /// Look up a spec by ID.
    ///
    /// Reads through `corpus_repo.snapshot()` so that mutations committed
    /// via `transact()` are immediately visible.
    ///
    /// Satisfies R3 `get_spec`.
    pub fn get_spec(&self, spec_id: &str) -> Option<mast_store::SpecRecord> {
        self.inner.corpus_repo.snapshot().spec_by_id(spec_id)
    }

    /// List all specs in the corpus.
    ///
    /// Reads through `corpus_repo.snapshot()` so that mutations committed
    /// via `transact()` are immediately visible.
    ///
    /// Satisfies R3 `list_specs`.
    pub fn list_specs(&self) -> Vec<mast_store::SpecRecord> {
        self.inner.corpus_repo.snapshot().all_specs()
    }

    /// Return a shared reference to the full indexed corpus.
    ///
    /// Reads through `corpus_repo.snapshot()` so that mutations committed
    /// via `transact()` are immediately visible.
    ///
    /// Satisfies R3 `corpus`. The corpus is read-only by construction
    /// (`data-plane` invariant.no_writeback).
    pub fn corpus(&self) -> Arc<Corpus<Indexed>> {
        self.inner.corpus_repo.snapshot()
    }

    /// Workspace root path.
    pub fn root(&self) -> &str {
        &self.inner.root
    }
}

// ── Write methods — ReadWrite only (R4) ──────────────────────────────────────

impl Repository<ReadWrite> {
    /// Construct a `Repository<ReadWrite>` from a corpus and a root path.
    pub fn new(corpus: Arc<Corpus<Indexed>>, root: impl Into<String>) -> Self {
        let corpus_repo = Arc::new(CorpusRepo::new(corpus));
        Repository {
            inner: Arc::new(RepositoryInner {
                root: root.into(),
                corpus_repo,
            }),
            _marker: PhantomData,
        }
    }

    /// Downgrade to a `Repository<ReadOnly>` by cloning the Arc inner state.
    ///
    /// The downgraded handle shares the same `Arc<RepositoryInner>` as the
    /// original, so reads see the same corpus (R5 `arc_sharing`).
    ///
    /// There is no reverse path from `ReadOnly` to `ReadWrite`
    /// (`invariant.no_upcast`, R5 `no_upcast`).
    ///
    /// Satisfies R5 `reader_method`.
    pub fn reader(&self) -> Repository<ReadOnly> {
        Repository {
            inner: Arc::clone(&self.inner),
            _marker: PhantomData,
        }
    }

    /// Return a shared reference to the `CorpusRepo` so `apply::apply` can
    /// call `transact()`.
    ///
    /// `pub(crate)` — the repo is not exposed to callers outside this crate
    /// (manager-transact R1, R6; manager-layer R4 `pub_crate`).
    pub(crate) fn corpus_repo(&self) -> Arc<CorpusRepo> {
        Arc::clone(&self.inner.corpus_repo)
    }

    /// Re-derive the whole projection from the on-disk `.mspec` files — and,
    /// in the same critical section, reconcile the redb snapshot — under the
    /// same transact lock the single-spec mutation path uses.
    ///
    /// This is the corpus-wide reconcile the serve daemon runs on
    /// `POST /invalidate` and on poll-detected disk drift (`persist-layer` R11
    /// `invalidate_trigger`, `serve-daemon` R8 `single_writer_lock`): it
    /// re-parses the working tree, writes the reconciled snapshot, swaps the
    /// projection, and returns the fresh corpus — all while holding the
    /// `CorpusRepo` mutation lock so no concurrent `apply()` or invalidate
    /// interleaves. The rebuild reuses the same `lint::load_corpus_inputs` +
    /// `Corpus::from_specs` pipeline as the `transact` rebuild callback, so the
    /// daemon never calls lint/parse directly outside this manager boundary.
    ///
    /// `sync` runs INSIDE the lock, after the re-parse and before the
    /// projection swap, so the snapshot is reconciled under the same lock as
    /// the served-corpus swap (`serve-daemon` R8 `single_writer_lock`,
    /// persist-layer I5). The serve daemon supplies a closure that drives
    /// `sync_corpus` against its open `RedbStore`; live-only callers pass a
    /// no-op. A `sync` error aborts the reconcile WITHOUT swapping the served
    /// view (R8 `reconcile_on_divergence`).
    pub fn reconcile_from_disk<S>(&self, sync: S) -> Result<Arc<Corpus<Indexed>>, ManagerError>
    where
        S: FnOnce(&Corpus<Indexed>) -> Result<(), PersistError>,
    {
        let root = self.inner.root.clone();
        let root_for_rebuild = root.clone();
        self.inner
            .corpus_repo
            .reconcile(
                &root,
                move |_path| {
                    let (graph, _issues, root_str, specs_dir_str) =
                        mast_lint::load_corpus_inputs(&root_for_rebuild)
                            .map_err(|e| mast_persist::TransactError::Rebuild(e.to_string()))?;
                    Ok(Arc::new(Corpus::from_specs(
                        &graph,
                        &root_str,
                        &specs_dir_str,
                    )))
                },
                move |corpus| sync(corpus).map_err(persist_to_transact),
            )
            .map_err(transact_to_manager)
    }

    /// Workspace root path (needed by `apply` to build file paths and
    /// supply to the rebuild callback).
    pub(crate) fn root_str(&self) -> &str {
        &self.inner.root
    }
}

/// Map a `PersistError` from the snapshot-sync callback into a
/// `TransactError` so it can flow back out of `CorpusRepo::reconcile`. The
/// I/O kind is preserved; everything else collapses to `Rebuild` (the
/// reconcile has no separate "snapshot" variant).
fn persist_to_transact(e: PersistError) -> mast_persist::TransactError {
    match e {
        PersistError::Io(io) => mast_persist::TransactError::Io(io),
        other => mast_persist::TransactError::Rebuild(other.to_string()),
    }
}

/// Map a reconcile `TransactError` back into a `ManagerError`, preserving the
/// I/O kind rather than flattening every variant to `Rebuild`
/// (`manager-layer` R10 — the error kind survives the boundary).
fn transact_to_manager(e: mast_persist::TransactError) -> ManagerError {
    let persist = match e {
        mast_persist::TransactError::Io(io) => PersistError::Io(io),
        mast_persist::TransactError::Rebuild(msg) => PersistError::Rebuild(msg),
        mast_persist::TransactError::Rejected(msg) => PersistError::Rebuild(msg),
    };
    ManagerError::Persist(persist)
}

// ── Mutation ──────────────────────────────────────────────────────────────────

/// A proposed change to a spec entity.
///
/// `E` is the entity type the owning manager operates on. This struct carries
/// enough metadata for evolution constraints and org policies to validate the
/// change, plus optional payload fields for the actual write.
///
/// The `as_erased()` method returns a type-erased [`Mutation`] suitable for
/// passing to `OrgPolicy::check` which is generic over entity types.
#[derive(Debug, Clone)]
pub struct Mutation<E = ()> {
    /// Target spec ID.
    pub spec_id: SpecId,
    /// Proposed version (None = no version change).
    pub version: Option<u32>,
    /// Proposed lifecycle status (None = no status change).
    pub status: Option<mast_lang_ast::Lifecycle>,
    /// Rule IDs that will remain after this mutation. `None` means no
    /// structural change to the rule set. `Some(ids)` means the mutation
    /// is a full replacement and only these rule IDs survive.
    pub retained_rule_ids: Option<Vec<u32>>,
    /// The proposed file content as a formatted spec string (None = metadata-only).
    pub content: Option<String>,
    /// Optional compare-and-swap fingerprint (FNV-1a 64-bit hex).
    ///
    /// When `Some`, the write is rejected with a
    /// `TransactError::Rejected` if the on-disk content fingerprint
    /// does not match at write time (validated inside the Mutex lock —
    /// manager-transact A3). `None` means last-writer-wins.
    pub base_fingerprint: Option<String>,
    /// The entity payload (opaque to the envelope; used only by
    /// `Manager::business_rules`).
    pub entity: Option<E>,
    /// Run the cross-spec linker over the corpus after persisting and roll the
    /// write back if it introduces any error-severity finding. Mirrors the
    /// in-process `spec write --lint` (`pipeline_tail` `run_link`) path; only
    /// meaningful for content mutations. `false` = last-writer-wins.
    pub run_link: bool,
    /// Preview-only flag (manager-layer R26 `dry_run_seam`). When `true`,
    /// `apply` runs the full validation pipeline up to and including the
    /// error-severity gate, then returns the would-be result
    /// ([`MutationOutcome::DryRun`]) — the canonical bytes that would land, the
    /// accumulated findings, and the current on-disk fingerprint (the CAS token
    /// for the follow-up real write) — WITHOUT calling `transact`. No bytes
    /// land and the served corpus is left untouched.
    pub dry_run: bool,
    /// Additional metadata for org policies.
    pub metadata: HashMap<String, String>,
}

impl<E> Mutation<E> {
    /// Construct a minimal mutation for a spec.
    pub fn new(spec_id: impl Into<String>) -> Self {
        Mutation {
            spec_id: SpecId::new(spec_id),
            version: None,
            status: None,
            retained_rule_ids: None,
            content: None,
            base_fingerprint: None,
            entity: None,
            run_link: false,
            dry_run: false,
            metadata: HashMap::new(),
        }
    }

    /// Erase the entity type for use with `OrgPolicy::check`.
    pub fn as_erased(&self) -> Mutation<()> {
        Mutation {
            spec_id: self.spec_id.clone(),
            version: self.version,
            status: self.status.clone(),
            retained_rule_ids: self.retained_rule_ids.clone(),
            content: self.content.clone(),
            base_fingerprint: self.base_fingerprint.clone(),
            entity: None,
            run_link: self.run_link,
            dry_run: self.dry_run,
            metadata: self.metadata.clone(),
        }
    }
}

// ── MutationOutcome ────────────────────────────────────────────────────────────

/// The result of a successful `apply` call.
///
/// `Applied` means the mutation passed validation and was persisted.
/// Validation failures are returned as `Err(ManagerError::ValidationFailed)`.
///
/// Satisfies manager-layer R9 `mutation_outcome`.
pub enum MutationOutcome {
    /// Mutation applied. Non-error findings pass through.
    Applied { findings: Vec<Finding> },

    /// Preview result from a dry run (`Mutation::dry_run == true`,
    /// manager-layer R26 `dry_run_seam`). The mutation passed the
    /// error-severity gate but was deliberately NOT persisted.
    ///
    /// - `canonical` — the exact bytes that would have landed on disk
    ///   (canonically formatted for `.mspec`; the raw content for kinds the
    ///   content pipeline does not yet format; `None` for metadata-only
    ///   mutations that carry no file content).
    /// - `findings` — all non-error findings accumulated across the three
    ///   validation phases (errors abort at the gate before this point).
    /// - `base_fingerprint` — the current on-disk fingerprint of the target
    ///   spec, to be supplied as the compare-and-swap token on the follow-up
    ///   real write. `None` when the target does not yet exist on disk.
    DryRun {
        canonical: Option<String>,
        findings: Vec<Finding>,
        base_fingerprint: Option<String>,
    },
}

// ── ManagerError ──────────────────────────────────────────────────────────────

/// Errors returned by `apply`.
///
/// Satisfies manager-layer R9 `manager_error`, R10 `persist_error_propagation`.
#[derive(thiserror::Error, Debug)]
pub enum ManagerError {
    /// The validation gate blocked persistence.
    #[error("validation failed: {message}")]
    ValidationFailed {
        /// First blocking error, used as the error display.
        message: String,
        /// All findings (errors + warnings) from all three validation phases.
        findings: Vec<Finding>,
    },

    /// Compare-and-swap fingerprint mismatch — the spec was modified
    /// between the read that produced the fingerprint and this write.
    ///
    /// The display mirrors `PipelineError::BaselineMismatch` so both
    /// daemon and in-process paths surface the same text (A3 exact-match
    /// convention).
    #[error("baseline mismatch -- spec changed since read (expected {expected}, found {found})")]
    BaselineMismatch { expected: String, found: String },

    /// The persistence layer returned an error.
    #[error("persist error: {0}")]
    Persist(#[from] PersistError),
}

// ── Public apply wrapper (re-export to align with spec surface) ───────────────

/// Apply a mutation through the full validation pipeline.
///
/// This is a thin wrapper around [`apply::apply`] that exposes the canonical
/// function signature from the crate root. See `apply::apply` for the full
/// contract.
///
/// Satisfies manager-layer R9 (`free_function`, `not_overridable`).
pub async fn apply<M>(
    repo: &Repository<ReadWrite>,
    mutation: Mutation<M::Entity>,
    manager: &M,
    policies: &[Box<dyn OrgPolicy>],
) -> Result<MutationOutcome, ManagerError>
where
    M: Manager,
{
    apply::apply(repo, mutation, manager, policies).await
}
