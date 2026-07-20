#![forbid(unsafe_code)]

//! GraphQL projection schema for the mast corpus — FACADE.
//!
//! `mast-schema` is now a thin re-export layer over three sub-crates:
//!
//! - `mast-schema-export`  — leaf types shared across read and write:
//!   scalar enums (`Lifecycle`, `Direction`, `EdgeKind`, `SourcePos`,
//!   `FacetFilter`) + mutation output envelope (`MutationResult`, `Finding`).
//! - `mast-schema-read`    — `QueryRoot` and all read resolvers (no
//!   manager edge, CQRS boundary).
//! - `mast-schema-write`   — `MutationRoot` + mask infrastructure +
//!   `WritePersist` seam (the sole `mast-manager-core` edge).
//!
//! Downstream crates (`cmd/mast`, `serve`, `cli`) import symbols via the
//! `mast_schema::` path — unchanged from before the crate split.
//!
//! Per `specs/projection-schema.mspec` R1-R8 this facade owns the single
//! source of truth for the shape of every byte of corpus-projected JSON on
//! the wire across both the CLI machine-readable surface and the future
//! `mast serve` HTTP surface. The schema is constructed once per process at
//! startup via [`build_schema`] and reused across query executions.
//!
//! Every field on every object type satisfies `schema_field_per_facet`:
//! resolvers are thin wrappers (≤5 lines) that delegate to a named facet
//! method on `mast_store::Corpus` or a projection function in
//! `mast_inspect`. Field arguments satisfy `no_field_args_other_than_id_and_cursor`:
//! only typed identifiers (`SpecId`, `RuleRef`, `ComponentId`, `DomainId`)
//! and relay-style pagination cursors (`after`, `before`, `first`, `last`)
//! are admitted; predicate-shaped filters land at the CLI layer rather than
//! as schema arguments.

use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use async_graphql::{EmptySubscription, Request, Response, Schema, Variables};
use mast_store::Corpus;

// Mutation input/output types remain in the facade until P2-T12 relocates
// them to `mast-schema-write`. The serve crate imports
// `mast_schema::mutation::{…}`, so these must stay resolvable here.
pub mod mutation;

// ── Re-exports from sub-crates ──────────────────────────────────────────────

pub use mast_schema_export::{
    BaselineMismatch, Direction, EdgeKind, FacetFilter, Finding, Lifecycle, MutationResult,
    Severity, SourcePos,
};

pub use mast_schema_read::{
    Component, ComponentId, Connection, Constitution, ConstitutionTier, Define, Domain,
    DomainGovernance, DomainId, EdgeDebt, EdgeType, EdgeTypeAttr, Inbound, Invariant, PatternMatch,
    QueryRoot, Rule, RuleRef, Spec, SpecIdGql, Stats,
};

// Re-export `GraduateContext` from the read crate so that existing
// `mast_schema::GraduateContext` imports in `cmd/mast` continue to resolve.
pub use mast_schema_read::GraduateContext;

// Re-export MutationRoot + WritePersist seam so downstream crates can inject
// and consume the write backend via the facade.
pub use mast_schema_write::{
    BatchPersistOp, BatchPersistOutcome, CreateSpecInput, DeleteSpecInput, MutationRoot,
    PersistError, PersistOutcome, ReconcileHook, WritePersist, WriteSpecInput,
};

// Re-export GateError so WritePersist implementors (e.g. FilePersistBackend
// in cmd/mast) can name the mutation-closure error type without a direct dep
// on mast-schema-write.
pub use mast_schema_write::mask::field::GateError;

// Re-export MaskApply so WritePersist implementors can call apply_all on a
// PatchInput (e.g. FilePersistBackend::persist_batch) without a direct dep on
// mast-schema-write.
pub use mast_schema_write::mask::apply::MaskApply;

// Re-export MarchMutateFn / MtypesMutateFn so WritePersist implementors
// (e.g. FilePersistBackend) can name the march/mtypes mutation-closure types
// without a direct dep on mast-schema-write (P5-T3).
pub use mast_schema_write::{MarchMutateFn, MtypesMutateFn};

// ── Schema type alias + construction ────────────────────────────────────────

/// The full schema type alias used by both the CLI and the future
/// `mast serve` daemon.  `MutationRoot` wires the `patchSpec` resolver
/// per `presentation-layer` R4 `mutation_handler`; `WritePersist` is
/// injected per transport via `execute_sync_with_persist`.
///
/// SDL changes here (mutation type added): regenerate `schema.graphql`
/// after P2-T12 with:
///
///   `UPDATE_GRAPHQL_GOLDENS=1 cargo test -p mast-schema graphql_golden`
pub type CorpusSchema = Schema<QueryRoot, MutationRoot, EmptySubscription>;

/// Documented default for `MaxDepth` per `projection-schema` v5 R10
/// `max_depth_default`. Leaves headroom for the deepest realistic selection
/// set (`Spec.rules.cites.targetRule.spec.attachedComponents.attachedFromSpecs.rules`
/// is depth 8) while rejecting accidental recursion.
pub const MAX_DEPTH_DEFAULT: usize = 16;

/// Documented default for `MaxComplexity` per `projection-schema` v5 R10
/// `max_complexity_default`. Prevents accidental quadratic blowups from
/// cross-product queries against a corpus growing past the bench-harness
/// floor while permitting realistic UI queries.
pub const MAX_COMPLEXITY_DEFAULT: usize = 10_000;

/// Construct the GraphQL schema (without binding a corpus). Resolvers reach
/// the corpus via per-request data injection so a single schema serves an
/// arbitrary number of queries against different corpora.
///
/// The constructor installs `async-graphql`'s depth- and complexity-limit
/// extensions with the documented defaults
/// ([`MAX_DEPTH_DEFAULT`] = 16, [`MAX_COMPLEXITY_DEFAULT`] = 10_000) per
/// `projection-schema` v5 R10 `cost_and_depth_limits` /
/// `invariant.cost_limits_configured`. The limits apply uniformly to
/// in-process CLI execution and the future `mast serve` HTTP path —
/// neither bypasses them — and reject over-budget queries before any
/// resolver runs.
pub fn build_schema() -> CorpusSchema {
    build_schema_with_limits(MAX_DEPTH_DEFAULT, MAX_COMPLEXITY_DEFAULT)
}

/// Construct the GraphQL schema with caller-chosen depth and complexity
/// limits. This is the constructor-level tuning affordance carved out by
/// `projection-schema` v5 R10 `limits_tunable_at_constructor`: limits are
/// a project-level decision, not a per-query override. [`build_schema`]
/// delegates here with the documented defaults; tests pin the depth- and
/// complexity-gate behaviour at tight caps so the validator fires before
/// async-graphql parses a megabyte of over-budget query.
pub fn build_schema_with_limits(max_depth: usize, max_complexity: usize) -> CorpusSchema {
    Schema::build(QueryRoot::default(), MutationRoot, EmptySubscription)
        .limit_depth(max_depth)
        .limit_complexity(max_complexity)
        .finish()
}

/// Execute a GraphQL query synchronously against the schema with the given
/// corpus context. All resolvers are sync compute over in-memory data, so
/// `Poll::Pending` is impossible — the trivial waker drives the future to
/// completion in one poll.
///
/// This overload is suitable for **read-only** queries: no `WritePersist` is
/// injected.  Mutation calls on this path will return a
/// `"write backend not configured"` error.  Use [`execute_sync_with_persist`]
/// for mutation-capable execution.
pub fn execute_sync(schema: &CorpusSchema, corpus: Arc<Corpus>, query: &str) -> Response {
    execute_sync_with_vars(schema, corpus, query, Variables::default())
}

/// Execute a GraphQL query synchronously with bound variables.
pub fn execute_sync_with_vars(
    schema: &CorpusSchema,
    corpus: Arc<Corpus>,
    query: &str,
    variables: Variables,
) -> Response {
    let request = Request::new(query).variables(variables).data(corpus);
    block_on(schema.execute(request))
}

/// Execute a GraphQL query synchronously **without binding a corpus** (Card F1
/// — fmt-via-GraphQL stateless routing). Identical to [`execute_sync_with_vars`]
/// except the request carries no `.data(corpus)`: stateless resolvers
/// (`formatText`, which ignores `ctx` and re-parses the supplied text from
/// scratch) serve cleanly, while corpus-requiring resolvers field-error.
///
/// This is the schema-side half of the corpus-free executor entry
/// (`mast_executor::run_in_process_stateless`): the CLI `fmt` / `lint fmt` /
/// `lint ci` Phase-1 paths must format arbitrary on-disk paths and
/// not-yet-persisted drafts where no `mast.toml` resolves, so they route here
/// and never pay the corpus-load cost.
pub fn execute_sync_stateless(
    schema: &CorpusSchema,
    query: &str,
    variables: Variables,
) -> Response {
    let request = Request::new(query).variables(variables);
    block_on(schema.execute(request))
}

/// Execute a GraphQL query synchronously with bound variables AND the
/// linked-spec AST map injected for the `Query.graduate` resolver
/// (ADR-009 Lane U / US-D). Identical to [`execute_sync_with_vars`] except the
/// request context additionally carries the [`GraduateContext`].
pub fn execute_sync_with_graduate_ctx(
    schema: &CorpusSchema,
    corpus: Arc<Corpus>,
    graduate_ctx: GraduateContext,
    query: &str,
    variables: Variables,
) -> Response {
    let request = Request::new(query)
        .variables(variables)
        .data(corpus)
        .data(graduate_ctx);
    block_on(schema.execute(request))
}

/// Execute a GraphQL operation synchronously with full mutation support.
///
/// Injects the `WritePersist` backend via `ctx.data` so that `patchSpec`
/// mutations route through the provided transport backend (file
/// `pipeline_tail` or redb `transact`).  Suitable for both queries (which
/// ignore the injected persist) and mutations.
///
/// Per ADR-016: one schema surface, persist backend injected per transport.
pub fn execute_sync_with_persist(
    schema: &CorpusSchema,
    corpus: Arc<Corpus>,
    persist: Arc<dyn WritePersist>,
    query: &str,
    variables: Variables,
) -> Response {
    let request = Request::new(query)
        .variables(variables)
        .data(corpus)
        .data(persist);
    block_on(schema.execute(request))
}

/// Execute with graduate context AND mutation support (full context).
pub fn execute_sync_with_graduate_ctx_and_persist(
    schema: &CorpusSchema,
    corpus: Arc<Corpus>,
    graduate_ctx: GraduateContext,
    persist: Arc<dyn WritePersist>,
    query: &str,
    variables: Variables,
) -> Response {
    let request = Request::new(query)
        .variables(variables)
        .data(corpus)
        .data(graduate_ctx)
        .data(persist);
    block_on(schema.execute(request))
}

/// Emit the schema in GraphQL SDL form. Deterministic ordering by the
/// underlying `async-graphql` exporter (types alphabetized, fields in
/// declaration order) satisfies `R7 stable_ordering`.
pub fn schema_sdl(schema: &CorpusSchema) -> String {
    schema.sdl()
}

/// Block-on for sync resolver execution. All resolvers in this crate are
/// pure compute over `&Corpus` (no I/O, no await points), so polling once is
/// sufficient; a `Poll::Pending` return indicates a resolver bug.
fn block_on<F: Future>(fut: F) -> F::Output {
    let mut fut = pin!(fut);
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    match fut.as_mut().poll(&mut cx) {
        Poll::Ready(v) => v,
        Poll::Pending => {
            panic!("mast-schema resolvers must be synchronous; Poll::Pending indicates a bug")
        }
    }
}
