#![forbid(unsafe_code)]
//! `mast-schema-write` — `MutationRoot` + mask infrastructure + `WritePersist`.
//!
//! This crate is the ONLY schema sub-crate allowed a `mast-manager*` dep edge
//! (CQRS boundary).
//!
//! ## What lives here
//!
//! - `MutationRoot` — the single GraphQL mutation root (one schema surface,
//!   ADR-016): `patchSpec`, `writeSpec`, `createSpec`, `deleteSpec`.
//! - `WritePersist` — the persist seam trait-object (S7).  Injected per
//!   transport via `.data()`:
//!   * In-process (`cmd/mast`): file `pipeline_tail` backend.
//!   * Daemon (`serve`): redb `transact` backend.
//! - `ReconcileHook` — optional post-mutation hook injected by serve to
//!   refresh the served `CorpusHandle` after a write/create/delete (the
//!   `patchSpec` path reconciles inside `WritePersist::persist`; the new
//!   full-content verbs need a separate hook because they use manager-level
//!   `apply()` which owns the lock).
//! - `mask/` — `FieldUpdate*`, `MaskField<Parent>`, `GateError`, resolvers,
//!   `PatchInput`, `MaskApply`.
//! - `WriteSpecInput`, `CreateSpecInput`, `DeleteSpecInput` — GraphQL input
//!   types for the full-content write verbs (moved here from `schema/mutation`).
//!
//! ## Module progression
//!
//! P2-T6 (`FieldUpdate*` wire types) → P2-T7 (`MaskField<Parent>` + `GateError`)
//! → P2-T8 (scalar/header resolvers) → P2-T9 (`KeyedLeafCollection`, boundary,
//! compliance resolvers, `MaskApply`) → P2-T10 (compliance forward-ratchet gate)
//! → P2-T11 (`apply_all` ordered merger) → P2-T12 (`MutationRoot` wired,
//! `WritePersist` seam S7, `PatchSpecInput`/`build_patch` removed).
//! → HARD-1 (P2-T12b): `writeSpec`/`createSpec`/`deleteSpec` migrated to the
//!   facade; serve's local `MutationRoot` deleted; one schema surface.
//!
//! ## Atomicity (ATOMICITY DECISION — P2-T12)
//!
//! `MutationRoot.patchSpec` applies the mask to the freshly-parsed transient
//! `SpecFile` (moved, not cloned) and only calls `WritePersist::persist`
//! (which runs `pipeline_tail` or `transact`) on `Ok`.  On `Err`, the
//! transient is dropped and nothing persists.  The Write-barrier gate (inside
//! `WritePersist::persist`) aborts before any disk write — this is the single
//! source of atomicity, not an internal rollback inside `apply_all`.

// Allow proc-macro-generated `::mast_schema_write::…` absolute paths to
// resolve when `maskable_field!` is called from within this crate.
// `extern crate self` at the crate root makes the alias visible in all modules.
extern crate self as mast_schema_write;

pub mod mask;

use std::sync::Arc;

use async_graphql::{Context, InputObject, Object};
use mast_manager_core::patch::{MarchFile, MtypesFile, SpecFile};
use mast_schema_export::{Finding, MutationResult};

use crate::mask::apply::MaskApply;
use crate::mask::field::GateError;
use crate::mask::input::{MarchPatchInput, MtypesPatchInput, PatchInput, SpecSelectorInput};

// ─── Batch types (P6-T1) ─────────────────────────────────────────────────────

/// One operation in a `patchBatch` call: a selector identifying the target spec
/// and a mask to apply.
///
/// Multiple `BatchPersistOp`s are applied inside a single transact (all-or-
/// nothing).  The end-state barrier is evaluated after ALL ops; individual
/// intermediate states are not gated (presentation-layer R5, ADR-015 D7).
#[derive(async_graphql::InputObject, Clone)]
pub struct BatchPersistOp {
    /// Identifies the target spec (and optional CAS fingerprint).
    pub selector: SpecSelectorInput,
    /// The merge-mask to apply to the target spec.
    pub mask: PatchInput,
}

/// The outcome of a successful `WritePersist::persist_batch` call.
#[derive(Debug)]
pub enum BatchPersistOutcome {
    /// All ops committed atomically.
    Committed {
        findings: Vec<mast_schema_export::Finding>,
    },
    /// Dry-run: no bytes written; carries per-spec canonical previews +
    /// accumulated findings.
    DryRun {
        /// Per-spec `(spec_id, canonical_text)` previews.
        previews: Vec<(String, String)>,
        findings: Vec<mast_schema_export::Finding>,
    },
}

// ─── Full-content write input types ──────────────────────────────────────────
// These were previously in `schema/src/mutation.rs` (the facade), but live here
// because this is the crate that owns `MutationRoot` and its resolvers (HARD-1).

/// Input for `writeSpec` — full replacement of spec content.
#[derive(InputObject, Clone)]
pub struct WriteSpecInput {
    /// The spec ID to write.
    pub spec_id: String,
    /// The full replacement content (parsed, validated, and formatted by
    /// the manager pipeline).
    pub content: String,
    /// Optional compare-and-swap fingerprint (FNV-1a 64-bit hex).
    ///
    /// When supplied, the write is rejected with a baseline-mismatch error
    /// if the on-disk content does not match this fingerprint at write time.
    /// Absent means last-writer-wins (the previous behaviour).
    pub base_fingerprint: Option<String>,
    /// Run the cross-spec linker after the write and roll it back if the
    /// corpus gains any error-severity finding. Mirrors `spec write --lint`.
    /// Absent or `false` skips the post-write link check (last-writer-wins).
    pub link: Option<bool>,
}

/// Input for `createSpec` — scaffold a new spec from header arguments.
#[derive(InputObject, Clone)]
pub struct CreateSpecInput {
    /// The spec ID for the new spec.
    pub spec_id: String,
    /// The spec title.
    pub title: String,
    /// Optional lifecycle status (defaults to "pending").
    pub status: Option<String>,
    /// Optional spec kind (defaults to "mspec"). One of: mspec, march, mtypes.
    pub kind: Option<String>,
}

/// Input for `deleteSpec` — remove a spec by ID.
#[derive(InputObject, Clone)]
pub struct DeleteSpecInput {
    /// The spec ID to delete.
    pub spec_id: String,
}

// ─── ReconcileHook ────────────────────────────────────────────────────────────

/// Optional post-write reconcile hook injected by transports that manage an
/// in-memory `CorpusHandle` (e.g. the `mast serve` daemon).
///
/// After a successful `writeSpec`, `createSpec`, or `deleteSpec` mutation, the
/// `MutationRoot` calls this hook so the transport can refresh its served
/// corpus view.  When absent (in-process `cmd/mast`), the call is a no-op.
///
/// Injected via `ctx.data::<ReconcileHook>()`.
pub type ReconcileHook = Arc<dyn Fn() -> Result<(), String> + Send + Sync + 'static>;

/// Closure type for the mask-mutation callback passed to [`WritePersist::persist`].
pub type MutateFn<'a> = dyn Fn(&mut SpecFile) -> Result<(), GateError> + 'a;

/// Closure type for the march mask-mutation callback (P5-T3).
pub type MarchMutateFn<'a> = dyn Fn(&mut MarchFile) -> Result<(), GateError> + 'a;

/// Closure type for the mtypes mask-mutation callback (P5-T3).
pub type MtypesMutateFn<'a> = dyn Fn(&mut MtypesFile) -> Result<(), GateError> + 'a;

// ─── WritePersist seam (S7) ───────────────────────────────────────────────────

/// The outcome of a successful `WritePersist::persist` call.
#[derive(Debug)]
pub struct PersistOutcome {
    /// Typed findings from the pipeline (lint warnings, etc.).
    pub findings: Vec<Finding>,
    /// Content fingerprint of the spec AFTER the committed write.
    pub base_fingerprint: Option<String>,
    /// Canonical formatted text (populated only on dry-run, `None` on commit).
    pub canonical: Option<String>,
}

/// Transport-injected persist backend (S7 seam).
///
/// Keeps `MutationRoot` non-generic: the backend is injected as a trait object
/// via `ctx.data::<Arc<dyn WritePersist>>()`.
///
/// Two implementations are expected:
/// - **File backend** (`cmd/mast`): loads the corpus, parses the spec into a
///   fresh transient `SpecFile`, calls `mutate(&mut sf)?`, then runs
///   `pipeline_tail`.  On `Err`, `sf` is dropped before any disk write.
/// - **redb backend** (`serve`): same shape but inside `transact` + corpus
///   `reconcile_after_mutation`.
pub trait WritePersist: Send + Sync {
    /// Load the spec identified by `spec_id`, call `mutate` on the freshly-
    /// parsed transient `SpecFile`, and — on `Ok` — persist the canonical
    /// result.
    ///
    /// The implementation is responsible for:
    /// 1. Loading the spec text and parsing it into a `SpecFile`.
    /// 2. Calling `mutate(&mut sf)` — returns `Err(GateError)` on violation.
    ///    The transient is dropped on `Err`; nothing is written to disk.
    /// 3. On `Ok`: formatting + writing the canonical bytes (pipeline_tail / transact).
    ///    Atomicity is the manager Write-barrier gate + `transact` rollback.
    /// 4. Returning `PersistOutcome` with the post-write fingerprint.
    ///
    /// Returns `Err(String)` for infrastructure errors (load failure, I/O error,
    /// lint error that blocks the write, CAS mismatch).
    fn persist(
        &self,
        spec_id: &str,
        base_fingerprint: Option<&str>,
        dry_run: bool,
        mutate: &MutateFn<'_>,
    ) -> Result<PersistOutcome, PersistError>;

    /// Full-content write: replace a spec's content entirely.
    ///
    /// Parses, validates, formats, and persists `content` as the new canonical
    /// bytes for `spec_id`.  Optional `base_fingerprint` acts as a CAS guard
    /// (rejected if the on-disk content has changed).  When `run_link` is `true`
    /// the cross-spec linker runs after the write.
    ///
    /// Returns the pipeline warnings (non-error findings) on success, or a
    /// structured [`PersistError`] on failure.  A stale-CAS rejection surfaces
    /// as `PersistError::BaselineMismatch { expected, found }` (NOT a flattened
    /// string) so the resolver routes it through `MutationResult::mismatch` and
    /// the CLI emits the cli-api-contract R25 `mismatch_message` via the shared
    /// `render_cas_mismatch` helper — identical wording to the mask/typed-patch
    /// CAS paths (CARD FIX-2).
    fn write_spec(
        &self,
        spec_id: &str,
        content: &str,
        base_fingerprint: Option<&str>,
        run_link: bool,
    ) -> Result<Vec<Finding>, PersistError>;

    /// Create a new spec scaffolded from header arguments.
    ///
    /// `kind` is one of `"mspec"`, `"march"`, `"mtypes"` (defaults to
    /// `"mspec"` when `None`).  `status` defaults to `"pending"` when `None`.
    ///
    /// Returns `Ok(())` on success or a human-readable error string on failure.
    fn create_spec(
        &self,
        spec_id: &str,
        title: &str,
        status: Option<&str>,
        kind: Option<&str>,
    ) -> Result<(), String>;

    /// Delete the spec identified by `spec_id`.
    ///
    /// Returns `Ok(())` on success or a human-readable error string on failure.
    fn delete_spec(&self, spec_id: &str) -> Result<(), String>;

    /// Apply a batch of `(selector, mask)` ops inside ONE transact (all-or-nothing).
    ///
    /// The end-state barrier is evaluated ONCE across the full batch after all
    /// masks are applied (presentation-layer R5, ADR-015 D7).  Intermediate
    /// per-op states are not individually gated — only the end-state matters.
    ///
    /// - If any mask apply fails with a gate error, the whole batch is rejected
    ///   and no bytes land on disk.
    /// - If the end-state has any `Barrier::Write` finding, the whole batch is
    ///   rejected and no bytes land on disk.
    /// - `allow_breaking` relaxes the `Barrier::Link` end-state check (not
    ///   `Barrier::Write` — those always block).
    /// - `dry_run` returns canonical previews + findings without writing.
    ///
    /// Returns `Err(PersistError)` for infrastructure errors (load failure, I/O,
    /// gate error that blocks the batch) or for any validation failure.
    fn persist_batch(
        &self,
        ops: Vec<BatchPersistOp>,
        dry_run: bool,
        allow_breaking: bool,
    ) -> Result<BatchPersistOutcome, PersistError>;

    /// Load the `.march` spec identified by `spec_id`, call `mutate` on the freshly-
    /// parsed transient `MarchFile`, and — on `Ok` — persist the canonical result.
    ///
    /// Same contract as `persist` but operates on the `.march` AST (P5-T3).
    fn persist_march(
        &self,
        spec_id: &str,
        base_fingerprint: Option<&str>,
        dry_run: bool,
        mutate: &MarchMutateFn<'_>,
    ) -> Result<PersistOutcome, PersistError>;

    /// Load the `.mtypes` spec identified by `spec_id`, call `mutate` on the freshly-
    /// parsed transient `MtypesFile`, and — on `Ok` — persist the canonical result.
    ///
    /// Same contract as `persist` but operates on the `.mtypes` AST (P5-T3).
    fn persist_mtypes(
        &self,
        spec_id: &str,
        base_fingerprint: Option<&str>,
        dry_run: bool,
        mutate: &MtypesMutateFn<'_>,
    ) -> Result<PersistOutcome, PersistError>;
}

/// Errors from `WritePersist::persist` that need structured handling in the
/// resolver (CAS mismatch gets special treatment in `MutationResult`).
#[derive(Debug)]
pub enum PersistError {
    /// CAS fingerprint did not match.
    BaselineMismatch { expected: String, found: String },
    /// A typed gate error from the mask layer — carries the full `GateError`
    /// ADT so the `MutationRoot` resolver can project it with the preserved
    /// variant code and entry context (HARD-2: code preservation).
    Gate(GateError),
    /// Per-file lint blocked the write — carries the real typed findings so
    /// the `MutationRoot` resolver can surface them in `MutationResult::failed`
    /// instead of collapsing them to the generic `"lint error"` string
    /// (POLISH-1: lint-gate finding surface).
    Lint(Vec<Finding>),
    /// Any other error (I/O, parse, corpus load, etc.) that does not carry
    /// structured findings.
    Other(String),
}

impl From<String> for PersistError {
    fn from(s: String) -> Self {
        PersistError::Other(s)
    }
}

impl From<GateError> for PersistError {
    fn from(e: GateError) -> Self {
        PersistError::Gate(e)
    }
}

// ─── GateError → Finding projection ──────────────────────────────────────────

/// Project a `GateError` into a typed `Finding`, preserving the variant's
/// stable code and entry context.
///
/// - Uses `Finding::gate_error_with_entry` when `entry_context()` is `Some`.
/// - Uses `Finding::gate_error` otherwise.
///
/// This is the canonical projection path (P2-T12 / HARD-2): no variant should
/// reach the wire as the generic `"gate/write-error"` string.
impl From<GateError> for Finding {
    fn from(e: GateError) -> Self {
        let code = e.code();
        let message = e.to_string();
        match e.entry_context() {
            Some(entry) => Finding::gate_error_with_entry(code, message, entry),
            None => Finding::gate_error(code, message),
        }
    }
}

// ─── MutationRoot ─────────────────────────────────────────────────────────────

/// GraphQL mutation root — the SINGLE facade surface for ALL write operations
/// (ADR-016 "one schema surface").
///
/// Per `presentation-layer` R4 `mutation_handler`: every mutation call routes
/// through `WritePersist` (injected via `ctx.data`), which drives the shared
/// write pipeline — parse → lint → format → persist.
///
/// Per R7 `schema_no_manager` / CQRS: `MutationRoot` is defined here (not in
/// `mast-schema`) because this crate is the sole `mast-manager-core` consumer
/// in the schema tree.  The facade (`mast-schema`) re-exports `MutationRoot` and
/// swaps `EmptyMutation` for it (P2-T12).
///
/// HARD-1 (P2-T12b): `writeSpec`, `createSpec`, `deleteSpec` migrated here
/// from serve's local `MutationRoot`; one schema surface, one error projection.
#[derive(Default)]
pub struct MutationRoot;

#[Object]
impl MutationRoot {
    /// Apply a typed merge-mask to a spec.
    ///
    /// The mask is a partial update: every field defaults to `Unchanged` when
    /// omitted.  Fields with `{clear: true}` are cleared (optional fields) or
    /// produce a gate error (required fields).  Fields with `{set: "..."}` are
    /// replaced.
    ///
    /// An entirely-empty mask (all fields omitted) is rejected with a gate error.
    ///
    /// Per `presentation-layer` R4 `mutation_handler` + ADR-015 `merge_mask`.
    async fn patch_spec(
        &self,
        ctx: &Context<'_>,
        selector: SpecSelectorInput,
        mask: PatchInput,
        #[graphql(default)] dry_run: bool,
    ) -> MutationResult {
        // Pull the injected WritePersist backend.
        let persist = match ctx.data_opt::<Arc<dyn WritePersist>>() {
            Some(p) => Arc::clone(p),
            None => return MutationResult::err("write backend not configured"),
        };

        let spec_id = selector.spec_id.clone();
        let base_fp = selector.base_fingerprint.clone();

        // Build the applier closure from the mask.
        // `mask` is `Clone` (all fields derive Clone), so we can move into the
        // closure directly.  The closure captures ownership.
        let mutate: Box<MutateFn<'_>> =
            { Box::new(move |sf: &mut SpecFile| mask.clone().apply_all(sf)) };

        match persist.persist(&spec_id, base_fp.as_deref(), dry_run, mutate.as_ref()) {
            Ok(outcome) => {
                if dry_run {
                    MutationResult::dry_run(
                        outcome.findings,
                        outcome.canonical.unwrap_or_default(),
                        outcome.base_fingerprint.unwrap_or_default(),
                    )
                } else {
                    MutationResult::committed(
                        outcome.findings,
                        outcome.base_fingerprint.unwrap_or_default(),
                    )
                }
            }
            Err(PersistError::BaselineMismatch { expected, found }) => {
                MutationResult::mismatch(expected, found)
            }
            Err(PersistError::Gate(gate_err)) => {
                // Preserve the typed GateError variant code + entry context via
                // the canonical `From<GateError> for Finding` projection (HARD-2).
                MutationResult::failed(vec![Finding::from(gate_err)])
            }
            Err(PersistError::Lint(findings)) => {
                // Per-file lint blocked the write — surface the real typed
                // findings so the caller sees "rule is missing a status chip"
                // instead of the generic "lint error" string (POLISH-1).
                MutationResult::failed(findings)
            }
            Err(PersistError::Other(msg)) => {
                // Infrastructure errors (load failure, I/O, etc.) that do NOT
                // carry typed findings fall back to the generic code.
                MutationResult::failed(vec![Finding::gate_error("gate/write-error", msg)])
            }
        }
    }

    /// Apply a batch of `(selector, mask)` patches inside ONE transact (all-or-nothing).
    ///
    /// Intermediate per-op states are NOT individually gated — the barrier check
    /// runs ONCE on the end-state after all masks are applied.  This is the
    /// intended mechanism for changes that are corpus-valid only as a group
    /// (e.g. adding a ref to a term while simultaneously defining that term in
    /// another spec).
    ///
    /// Per `presentation-layer` R5 and ADR-015 D7 `merge_mask`.
    async fn patch_batch(
        &self,
        ctx: &Context<'_>,
        ops: Vec<BatchPersistOp>,
        #[graphql(default)] dry_run: bool,
        #[graphql(default)] allow_breaking: bool,
    ) -> MutationResult {
        let persist = match ctx.data_opt::<Arc<dyn WritePersist>>() {
            Some(p) => Arc::clone(p),
            None => return MutationResult::err("write backend not configured"),
        };

        match persist.persist_batch(ops, dry_run, allow_breaking) {
            Ok(BatchPersistOutcome::Committed { findings }) => {
                MutationResult::committed(findings, String::new())
            }
            Ok(BatchPersistOutcome::DryRun { previews, findings }) => {
                // Concatenate all canonical previews into a single formatted_preview.
                let preview = previews
                    .into_iter()
                    .map(|(id, text)| format!("--- {id} ---\n{text}"))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                MutationResult::dry_run(findings, preview, String::new())
            }
            Err(PersistError::BaselineMismatch { expected, found }) => {
                MutationResult::mismatch(expected, found)
            }
            Err(PersistError::Gate(gate_err)) => {
                MutationResult::failed(vec![Finding::from(gate_err)])
            }
            Err(PersistError::Lint(findings)) => {
                // Lint-gate rejection on batch: surface the real findings
                // (POLISH-1).
                MutationResult::failed(findings)
            }
            Err(PersistError::Other(msg)) => {
                MutationResult::failed(vec![Finding::gate_error("gate/batch-error", msg)])
            }
        }
    }

    /// Apply a typed merge-mask to a `.march` spec.
    ///
    /// The mask carries `components` and `edges` keyed-leaf collections.
    /// An entirely-empty mask (all fields omitted) is rejected with a gate error.
    ///
    /// Per `presentation-layer` R4 `mutation_handler` + ADR-015 `merge_mask` (P5-T3).
    async fn patch_march(
        &self,
        ctx: &Context<'_>,
        selector: SpecSelectorInput,
        mask: MarchPatchInput,
        #[graphql(default)] dry_run: bool,
    ) -> MutationResult {
        let persist = match ctx.data_opt::<Arc<dyn WritePersist>>() {
            Some(p) => Arc::clone(p),
            None => return MutationResult::err("write backend not configured"),
        };

        let spec_id = selector.spec_id.clone();
        let base_fp = selector.base_fingerprint.clone();

        let mutate: Box<MarchMutateFn<'_>> =
            { Box::new(move |mf: &mut MarchFile| mask.clone().apply_all(mf)) };

        match persist.persist_march(&spec_id, base_fp.as_deref(), dry_run, mutate.as_ref()) {
            Ok(outcome) => {
                if dry_run {
                    MutationResult::dry_run(
                        outcome.findings,
                        outcome.canonical.unwrap_or_default(),
                        outcome.base_fingerprint.unwrap_or_default(),
                    )
                } else {
                    MutationResult::committed(
                        outcome.findings,
                        outcome.base_fingerprint.unwrap_or_default(),
                    )
                }
            }
            Err(PersistError::BaselineMismatch { expected, found }) => {
                MutationResult::mismatch(expected, found)
            }
            Err(PersistError::Gate(gate_err)) => {
                MutationResult::failed(vec![Finding::from(gate_err)])
            }
            Err(PersistError::Lint(findings)) => {
                // Lint-gate rejection on march patch: surface real findings
                // (POLISH-1).
                MutationResult::failed(findings)
            }
            Err(PersistError::Other(msg)) => {
                MutationResult::failed(vec![Finding::gate_error("gate/write-error", msg)])
            }
        }
    }

    /// Apply a typed merge-mask to a `.mtypes` spec.
    ///
    /// The mask carries `edgeTypes` and `componentTypes` keyed-leaf collections.
    /// An entirely-empty mask (all fields omitted) is rejected with a gate error.
    ///
    /// Per `presentation-layer` R4 `mutation_handler` + ADR-015 `merge_mask` (P5-T3).
    async fn patch_mtypes(
        &self,
        ctx: &Context<'_>,
        selector: SpecSelectorInput,
        mask: MtypesPatchInput,
        #[graphql(default)] dry_run: bool,
    ) -> MutationResult {
        let persist = match ctx.data_opt::<Arc<dyn WritePersist>>() {
            Some(p) => Arc::clone(p),
            None => return MutationResult::err("write backend not configured"),
        };

        let spec_id = selector.spec_id.clone();
        let base_fp = selector.base_fingerprint.clone();

        let mutate: Box<MtypesMutateFn<'_>> =
            { Box::new(move |mf: &mut MtypesFile| mask.clone().apply_all(mf)) };

        match persist.persist_mtypes(&spec_id, base_fp.as_deref(), dry_run, mutate.as_ref()) {
            Ok(outcome) => {
                if dry_run {
                    MutationResult::dry_run(
                        outcome.findings,
                        outcome.canonical.unwrap_or_default(),
                        outcome.base_fingerprint.unwrap_or_default(),
                    )
                } else {
                    MutationResult::committed(
                        outcome.findings,
                        outcome.base_fingerprint.unwrap_or_default(),
                    )
                }
            }
            Err(PersistError::BaselineMismatch { expected, found }) => {
                MutationResult::mismatch(expected, found)
            }
            Err(PersistError::Gate(gate_err)) => {
                MutationResult::failed(vec![Finding::from(gate_err)])
            }
            Err(PersistError::Lint(findings)) => {
                // Lint-gate rejection on mtypes patch: surface real findings
                // (POLISH-1).
                MutationResult::failed(findings)
            }
            Err(PersistError::Other(msg)) => {
                MutationResult::failed(vec![Finding::gate_error("gate/write-error", msg)])
            }
        }
    }

    /// Write a spec by replacing its full content.
    ///
    /// The content is parsed, validated via per-file lint, formatted
    /// canonically, and persisted via the write pipeline.
    ///
    /// Per `presentation-layer` R4 `mutation_handler`, R4
    /// `mutations_through_manager`, and R4 `corpus_swap_immediate`.
    ///
    /// HARD-1: migrated from serve's local `MutationRoot` so both
    /// transports share this one resolver (ADR-016 "one schema surface").
    async fn write_spec(&self, ctx: &Context<'_>, input: WriteSpecInput) -> MutationResult {
        let persist = match ctx.data_opt::<Arc<dyn WritePersist>>() {
            Some(p) => Arc::clone(p),
            None => return MutationResult::err("write backend not configured"),
        };

        let run_link = input.link.unwrap_or(false);
        match persist.write_spec(
            &input.spec_id,
            &input.content,
            input.base_fingerprint.as_deref(),
            run_link,
        ) {
            Ok(warnings) => {
                // After a successful write, notify the transport so it can
                // refresh its served `CorpusHandle` (the serve daemon).
                // In-process (`cmd/mast`) has no hook — call is a no-op.
                if let Some(hook) = ctx.data_opt::<ReconcileHook>() {
                    if let Err(e) = hook() {
                        return MutationResult::err(format!(
                            "write succeeded but corpus reconcile failed: {e}"
                        ));
                    }
                }
                let warning_msgs: Vec<String> = warnings.into_iter().map(|f| f.message).collect();
                MutationResult::ok(warning_msgs)
            }
            // CARD FIX-2: route stale-CAS through the structured `mismatch`
            // envelope so the CLI's `render_cas_mismatch` emits the R25
            // `mismatch_message`, identical to the mask/typed-patch paths.
            Err(PersistError::BaselineMismatch { expected, found }) => {
                MutationResult::mismatch(expected, found)
            }
            Err(PersistError::Gate(gate_err)) => {
                MutationResult::failed(vec![Finding::from(gate_err)])
            }
            Err(PersistError::Lint(findings)) => MutationResult::failed(findings),
            Err(PersistError::Other(msg)) => MutationResult::err(msg),
        }
    }

    /// Create a new spec scaffolded from header arguments.
    ///
    /// The scaffolded content is assembled by the write pipeline.
    ///
    /// Per `presentation-layer` R4 `mutation_handler` and
    /// `corpus_swap_immediate`.
    ///
    /// HARD-1: migrated from serve's local `MutationRoot` so both
    /// transports share this one resolver (ADR-016 "one schema surface").
    async fn create_spec(&self, ctx: &Context<'_>, input: CreateSpecInput) -> MutationResult {
        let persist = match ctx.data_opt::<Arc<dyn WritePersist>>() {
            Some(p) => Arc::clone(p),
            None => return MutationResult::err("write backend not configured"),
        };

        match persist.create_spec(
            &input.spec_id,
            &input.title,
            input.status.as_deref(),
            input.kind.as_deref(),
        ) {
            Ok(()) => {
                if let Some(hook) = ctx.data_opt::<ReconcileHook>() {
                    if let Err(e) = hook() {
                        return MutationResult::err(format!(
                            "create succeeded but corpus reconcile failed: {e}"
                        ));
                    }
                }
                MutationResult::ok(Vec::new())
            }
            Err(e) => MutationResult::err(e),
        }
    }

    /// Delete a spec by ID.
    ///
    /// The spec file is removed from disk and the corpus is rebuilt.
    ///
    /// Per `presentation-layer` R4 `mutation_handler` and
    /// `corpus_swap_immediate`.
    ///
    /// HARD-1: migrated from serve's local `MutationRoot` so both
    /// transports share this one resolver (ADR-016 "one schema surface").
    async fn delete_spec(&self, ctx: &Context<'_>, input: DeleteSpecInput) -> MutationResult {
        let persist = match ctx.data_opt::<Arc<dyn WritePersist>>() {
            Some(p) => Arc::clone(p),
            None => return MutationResult::err("write backend not configured"),
        };

        match persist.delete_spec(&input.spec_id) {
            Ok(()) => {
                if let Some(hook) = ctx.data_opt::<ReconcileHook>() {
                    if let Err(e) = hook() {
                        return MutationResult::err(format!(
                            "delete succeeded but corpus reconcile failed: {e}"
                        ));
                    }
                }
                MutationResult::ok(Vec::new())
            }
            Err(e) => MutationResult::err(e),
        }
    }
}
