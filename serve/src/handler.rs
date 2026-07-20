//! HTTP request handlers for the `mast serve` daemon.
//!
//! Per `serve-daemon` R3 the daemon exposes exactly one transport route
//! (`POST /graphql`) plus an optional `GET /graphql` for GraphiQL when
//! `--dev` is set. Every other path returns 405 (for `GET /graphql` in
//! production) or 404 — the Wave 4 SPA fallback (R4) is not wired yet.
//!
//! The single shared schema instance flows through axum's `State` extractor
//! plus a per-request `data(corpus)` injection so resolvers see the live
//! `Corpus` without rebuilding the schema on every request (R3
//! `shared_schema_instance`).
//!
//! Per `presentation-layer` R4 the schema includes a `MutationRoot` that
//! routes writes through the manager pipeline. HARD-1 (ADR-016): serve now
//! uses the facade `CorpusSchema` (`mast_schema::CorpusSchema`) — one schema
//! surface across all transports. The local `MutationRoot` in
//! `serve/src/mutation.rs` is deleted; all resolvers live in `mast-schema-write`.

use std::sync::Arc;

use async_graphql::parser::types::OperationType;
use async_graphql::{Request, Response, ServerError};
use axum::extract::{Path, State};
use axum::http::{header, Method, StatusCode};
use axum::response::{Html, IntoResponse, Response as AxumResponse};
use axum::routing::{get, post};
use axum::{Json, Router};
use mast_persist::{CorpusHandle, RedbStore};
use mast_schema::CorpusSchema;

use crate::assets;

/// Schema type alias for the serve daemon.  Uses the facade `CorpusSchema`
/// (ADR-016 "one schema surface") so serve and cmd/mast share the same
/// `MutationRoot` with identical resolver logic and error projection.
///
/// HARD-1 (P2-T12b): previously `ServeSchema = Schema<QueryRoot, serve::MutationRoot, …>`.
/// Replaced by `CorpusSchema = Schema<QueryRoot, mast_schema_write::MutationRoot, …>`.
pub type ServeSchema = CorpusSchema;

/// Canonical rejection message for subscriptions. Mutations are now
/// accepted per `presentation-layer` R4; only subscriptions remain
/// rejected.
pub const SUBSCRIPTION_REJECTION: &str = "subscriptions are not supported on this endpoint";

/// Legacy constant kept for backward compatibility with existing tests.
/// The serve daemon now accepts mutations (R4); only subscriptions are
/// rejected.
pub const NON_QUERY_REJECTION: &str =
    "mutations and subscriptions are not supported on this endpoint";

/// Shared per-request state — the schema and corpus handle passed
/// through axum's [`State`] extractor. Both are reference-counted; cloning
/// is cheap.
#[derive(Clone)]
pub struct AppState {
    pub schema: Arc<ServeSchema>,
    pub corpus: CorpusHandle,
    /// Optional `Repository<ReadWrite>` for the `POST /invalidate` re-derive
    /// and for building the per-request `ReconcileHook` injected into GraphQL
    /// context so write/create/delete mutations can refresh the served corpus.
    /// When absent, mutations still succeed (disk write happens) but the served
    /// corpus is not swapped — the 2-second poll backstop catches it.
    pub repo: Option<mast_manager::Repository>,
    /// Open `RedbStore` (Arc-shared `Database`) for the `POST /invalidate`
    /// re-derive to write a reconciled snapshot. `None` when no redb backs
    /// the daemon (live-only mode) — then `/invalidate` swaps the served
    /// corpus from disk without touching redb. Cloning is cheap (Arc).
    pub store: Option<RedbStore>,
    /// When `true` the daemon was started with an explicit `--db` pin: its
    /// snapshot is shipped content and MUST NOT be reconciled from disk
    /// (`persist-layer` R8 `explicit_db_error`, `serve-daemon` R8
    /// `operator_override`). `/invalidate` is a no-op in this mode.
    pub pinned: bool,
    /// Workspace root for the re-derive's disk re-parse and for the
    /// `WritePersist` backend root injection.
    pub root: String,
    /// Whether GraphiQL is served on `GET /graphql` per R3
    /// `get_introspection_dev_only`. Production deployments (`--dev`
    /// absent) reject GET with 405.
    pub dev: bool,
}

/// Build the serve-daemon schema using the facade `CorpusSchema`.
///
/// HARD-1 (ADR-016): serve now delegates to `mast_schema::build_schema()`
/// so both the CLI and the daemon use the identical `MutationRoot` — one
/// schema surface, one resolver per verb, one error projection.
pub fn build_serve_schema() -> ServeSchema {
    mast_schema::build_schema()
}

/// Compose the router with the GraphQL endpoint per R3
/// `graphql_over_http` plus the embedded-asset routes per R4. The
/// schema is wrapped in an `Arc` so axum's state cloning is O(1); the
/// corpus handle is similarly cheap to clone.
///
/// This overload takes a pre-built [`ServeSchema`] (constructed via
/// [`build_serve_schema`]) which includes the `MutationRoot`.
///
/// Route table:
///
/// | Method  | Path             | Handler                |
/// |---------|------------------|------------------------|
/// | POST    | `/graphql`       | [`graphql_post`]       |
/// | GET     | `/graphql`       | [`graphql_get`]        |
/// | GET     | `/`              | [`root_index`]         |
/// | GET     | `/assets/*path`  | [`asset_get`]          |
/// | GET (any other)              | [`spa_fallback`]       |
pub fn build_router(schema: ServeSchema, corpus: CorpusHandle, dev: bool) -> Router {
    build_router_with_repo(schema, corpus, None, dev)
}

/// Build the router with an optional `Repository<ReadWrite>` for mutation
/// support. When `repo` is `Some`, mutation resolvers can access the
/// manager pipeline.
///
/// `/invalidate` runs without a redb store (live-only mode) — it swaps the
/// served corpus from disk via the repository. Use
/// [`build_router_full`] to thread a `RedbStore` so the re-derive also
/// reconciles the on-disk snapshot.
pub fn build_router_with_repo(
    schema: ServeSchema,
    corpus: CorpusHandle,
    repo: Option<mast_manager::Repository>,
    dev: bool,
) -> Router {
    build_router_full(schema, corpus, repo, None, false, String::from("."), dev)
}

/// Build the router with the full state needed for the `POST /invalidate`
/// re-derive: an optional open `RedbStore` for snapshot reconciliation, the
/// `pinned` flag (`--db` mode is a no-op re-derive), and the workspace root.
#[allow(clippy::too_many_arguments)]
pub fn build_router_full(
    schema: ServeSchema,
    corpus: CorpusHandle,
    repo: Option<mast_manager::Repository>,
    store: Option<RedbStore>,
    pinned: bool,
    root: String,
    dev: bool,
) -> Router {
    let state = AppState {
        schema: Arc::new(schema),
        corpus,
        repo,
        store,
        pinned,
        root,
        dev,
    };
    Router::new()
        .route("/graphql", post(graphql_post).get(graphql_get))
        .route("/healthz", get(healthz))
        .route("/invalidate", post(invalidate_post))
        .route("/", get(root_index))
        .route("/assets/*path", get(asset_get))
        .fallback(get(spa_fallback))
        .with_state(state)
}

/// `GET /` — embedded `index.html` per R4 `root_serves_index`, or the
/// placeholder per R4 `missing_dist_warning` when `web/dist/` is empty.
async fn root_index() -> AxumResponse {
    assets::index_or_placeholder()
}

/// `GET /assets/*path` — serve a single embedded asset per R4
/// `static_assets`. Returns 404 with `text/plain` for unknown asset
/// paths (the SPA fallback does NOT cover `/assets/*` since those are
/// addressable resources, not router paths).
async fn asset_get(Path(path): Path<String>) -> AxumResponse {
    assets::asset_response(&path)
}

/// R4 `spa_fallback` — any unmatched GET request whose path is not
/// `/graphql` falls through here. Non-GET methods return 405 so writes
/// continue to fail loudly (R3 `queries_only` for `/graphql` already
/// guards the GraphQL surface; this is the symmetric guard for the SPA
/// transport). The axum fallback only fires when no route matches, so
/// the GraphQL route is unaffected.
async fn spa_fallback(method: Method) -> AxumResponse {
    if method != Method::GET {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::ALLOW, "GET")],
            "only GET is permitted for SPA paths\n",
        )
            .into_response();
    }
    assets::spa_fallback_html()
}

/// `GET /healthz` — lightweight liveness probe for the auto-start path.
async fn healthz() -> &'static str {
    "ok\n"
}

/// `POST /invalidate` — re-derive the served corpus from the on-disk
/// `.mspec` files. The CLI pokes this after writing a spec file so a running
/// daemon reflects the change immediately instead of waiting for the
/// 2-second poll backstop (the poll's disk-hash drift detection, R11
/// `disk_primary`).
///
/// Per `serve-daemon` R8 / `persist-layer` R11 `invalidate_trigger` the
/// re-derive runs as ONE critical section (`serve-daemon` R8
/// `single_writer_lock`, persist-layer I5):
///
/// * lock the `CorpusRepo` mutex + cross-process file write lock,
/// * re-parse the working tree through the manager pipeline,
/// * write the reconciled redb snapshot via `sync_corpus` (idempotent —
///   `corpus_differs` skips the write when disk matches the snapshot),
/// * only THEN swap the served corpus — so on a snapshot failure the served
///   view is unchanged and the `500` genuinely means "did not advance"
///   (R8 `reconcile_on_divergence`).
///
/// It is a **no-op in pinned `--db` mode** (`persist-layer` R8
/// `operator_override`): a pinned snapshot is shipped content, never
/// reconciled from disk. In read-only mode (no `Repository`) there is no
/// mutation path to race, so the daemon re-parses disk and swaps the served
/// corpus directly without a redb write.
///
/// Returns `"ok\n"` on success (including the pinned no-op and the
/// content-identical no-write case); `500` with a message on a re-derive or
/// snapshot failure so the caller learns the daemon's view did not advance.
async fn invalidate_post(State(state): State<AppState>) -> AxumResponse {
    // Pinned `--db` mode: the snapshot is operator-supplied content, not
    // reconciled from disk. Acknowledge without re-deriving.
    if state.pinned {
        return (StatusCode::OK, "ok\n").into_response();
    }

    let Some(repo) = state.repo.as_ref() else {
        // Read-only mode (no manager Repository). There is no mutation path
        // to race, so re-parse disk and swap the served corpus directly —
        // the daemon still advances its view. No redb is written here.
        let root = state.root.clone();
        let corpus = state.corpus.clone();
        return match tokio::task::spawn_blocking(move || crate::load_live_corpus(&root)).await {
            Ok(Ok((parsed, _issues))) => {
                corpus.swap(Arc::new(parsed));
                (StatusCode::OK, "ok\n").into_response()
            }
            Ok(Err(e)) => internal_error(format!("invalidate: re-derive failed: {e}\n")),
            Err(e) => internal_error(format!("invalidate: re-derive task failed: {e}\n")),
        };
    };

    // Re-derive the projection from disk under the transact lock, writing the
    // reconciled snapshot in the SAME critical section before the served
    // corpus is swapped. This is the corpus-wide counterpart to a single-spec
    // mutation; it cannot race a concurrent `apply()` or invalidate because
    // all hold the same `CorpusRepo` mutex.
    let repo = repo.clone();
    let store = state.store.clone();
    let reconciled = match tokio::task::spawn_blocking(move || match store {
        Some(store) => repo.reconcile_from_disk(crate::redb_sync(store)),
        None => repo.reconcile_from_disk(crate::no_sync),
    })
    .await
    {
        Ok(Ok(corpus)) => corpus,
        Ok(Err(e)) => {
            return internal_error(format!("invalidate: re-derive failed: {e}\n"));
        }
        Err(e) => {
            return internal_error(format!("invalidate: re-derive task failed: {e}\n"));
        }
    };

    // The snapshot is already reconciled inside the locked reconcile above;
    // swap the served corpus so subsequent GraphQL queries reflect disk.
    state.corpus.swap(Arc::clone(&reconciled));

    (StatusCode::OK, "ok\n").into_response()
}

/// Build a 500 text/plain response for an invalidate failure.
fn internal_error(msg: String) -> AxumResponse {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(header::CONTENT_TYPE, "text/plain")],
        msg,
    )
        .into_response()
}

/// `POST /graphql` handler per R3 `graphql_over_http` +
/// `response_content_type` + `shared_schema_instance`, amended by
/// `presentation-layer` R4 to accept mutations.
///
/// The request body is parsed as a standard GraphQL-over-HTTP document
/// (`{"query": ..., "variables": ...}`); subscriptions are rejected with a
/// canonical error before reaching the schema's executor. Mutations are
/// accepted and routed through the facade `MutationRoot` (HARD-1 / ADR-016).
/// The response Content-Type is always `application/json`.
///
/// Per-request injections:
/// - `Arc<Corpus>` — the served corpus snapshot for read resolvers.
/// - `Arc<dyn WritePersist>` — the redb-backed write backend (S7 seam).
/// - `ReconcileHook` — optional post-mutation corpus-swap callback injected
///   when a `Repository` is available so write/create/delete mutations
///   refresh the served `CorpusHandle` after a successful disk write.
async fn graphql_post(State(state): State<AppState>, Json(request): Json<Request>) -> AxumResponse {
    let corpus = state.corpus.get();
    let mut request = request.data(corpus);

    // S7 seam: inject the redb-backed WritePersist backend so all mutation
    // resolvers (patchSpec, writeSpec, createSpec, deleteSpec) route through
    // pipeline_tail in the daemon.  The backend is cheap to construct.
    {
        let persist: Arc<dyn mast_schema::WritePersist> =
            crate::write_persist::RedbPersistBackend::arc(state.root.clone());
        request = request.data(persist);
    }

    // ReconcileHook — injected when a Repository is available so the facade
    // MutationRoot can refresh the served CorpusHandle after writeSpec,
    // createSpec, and deleteSpec succeed.  For patchSpec the WritePersist
    // backend already writes the disk bytes; the reconcile runs here too
    // so the served corpus is kept in sync.
    //
    // The closure captures (repo, corpus_handle, store) and calls
    // `reconcile_from_disk(no_sync)` which re-parses disk under the
    // Repository mutex and swaps the CorpusHandle atomically.
    // We skip the full redb snapshot write (redb_sync) here to avoid the
    // async `sync_corpus` dependency — the background poll (2s cadence)
    // keeps the snapshot consistent.
    if let Some(repo) = state.repo.clone() {
        let corpus_handle = state.corpus.clone();
        let hook: mast_schema::ReconcileHook = Arc::new(move || {
            repo.reconcile_from_disk(crate::no_sync)
                .map(|new_corpus| corpus_handle.swap(new_corpus))
                .map_err(|e| e.to_string())
        });
        request = request.data(hook);
    }

    // Reject Subscriptions before any resolver runs. Mutations are now
    // accepted per `presentation-layer` R4 `mutation_handler`.
    if let Some(op_type) = peek_operation_type(&request) {
        if matches!(op_type, OperationType::Subscription) {
            let mut resp = Response::default();
            resp.errors
                .push(ServerError::new(SUBSCRIPTION_REJECTION, None));
            return graphql_json_response(resp);
        }
    }

    let response = state.schema.execute(request).await;
    graphql_json_response(response)
}

/// `GET /graphql` handler. Per R3 `get_introspection_dev_only` we serve
/// GraphiQL when `--dev` is set; otherwise return 405 Method Not Allowed.
async fn graphql_get(State(state): State<AppState>) -> AxumResponse {
    if state.dev {
        Html(graphiql_html()).into_response()
    } else {
        (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::ALLOW, "POST")],
            "GET /graphql is dev-only; pass --dev to enable GraphiQL\n",
        )
            .into_response()
    }
}

/// Inspect the parsed GraphQL operation type without invoking
/// resolvers. Returns `None` when the request body has no `query`
/// field or fails to parse — the schema's executor will surface the
/// parse error in its own [`ServerError`] response.
fn peek_operation_type(request: &Request) -> Option<OperationType> {
    let query = &request.query;
    if query.is_empty() {
        return None;
    }
    let doc = async_graphql::parser::parse_query(query).ok()?;
    let operation_name = request.operation_name.as_deref();
    // Walk the parsed operations; respect `operationName` if the
    // request named one, otherwise take the first operation. This
    // matches `async_graphql`'s own dispatch behavior.
    let mut iter = doc.operations.iter();
    if let Some(name) = operation_name {
        for (op_name_opt, op_def) in iter.by_ref() {
            if op_name_opt.as_ref().is_some_and(|n| n.as_str() == name) {
                return Some(op_def.node.ty);
            }
        }
        None
    } else {
        // No operationName: take whichever is exposed by the iterator
        // first. `operations` is keyed deterministically by document
        // position.
        iter.next().map(|(_, op_def)| op_def.node.ty)
    }
}

/// Build the axum response from an async-graphql [`Response`]. Always
/// `application/json` per R3 `response_content_type` (we do NOT emit
/// `application/graphql-response+json` until graphql-over-http
/// stabilises that header).
fn graphql_json_response(response: Response) -> AxumResponse {
    match serde_json::to_vec(&response) {
        Ok(body) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            body,
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            [(header::CONTENT_TYPE, "text/plain")],
            format!("graphql response serialization failed: {e}"),
        )
            .into_response(),
    }
}

/// Minimal GraphiQL placeholder page served on `GET /graphql` when
/// `--dev` is set. We avoid the `async_graphql::http::GraphiQLSource`
/// dependency (gated behind the `graphiql` feature) because pulling it
/// in would expand the `mast-schema` feature surface for every consumer.
/// Wave 4 may upgrade this to the full GraphiQL bundle once the dev-mode
/// scope crystallises; for now the page documents the endpoint and
/// hands the user off to GraphiQL's hosted version.
fn graphiql_html() -> String {
    r#"<!doctype html>
<html>
<head><title>mast serve — GraphQL</title><meta charset="utf-8"></head>
<body style="font-family: system-ui, sans-serif; max-width: 40rem; margin: 4rem auto; line-height: 1.5;">
<h1>mast serve — GraphQL</h1>
<p>This endpoint speaks GraphQL over HTTP. Send queries with:</p>
<pre>curl -X POST -H 'Content-Type: application/json' \
  http://localhost:3030/graphql \
  -d '{"query":"{stats{specCount}}"}'</pre>
<p>For an in-browser editor, point GraphiQL or Insomnia at <code>/graphql</code>.</p>
<p>Query and Mutation operations are accepted. Subscriptions return an error.</p>
</body>
</html>
"#.to_string()
}
