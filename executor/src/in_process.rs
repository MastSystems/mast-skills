//! In-process GraphQL executor (ADR-009 Lane U).
//!
//! The `mast-cli` library is the single read-path query layer but stays
//! schema-free (and tokio-free) by design: the GraphQL projection lives in
//! `mast-schema`, whose async-graphql closure would otherwise gate every cli
//! compile. So the in-process executor is *injected* from the binary crate
//! (`cmd/mast`, which links this `mast-executor` crate) via
//! [`mast_cli::run_with_handlers`], exactly like `serve` and `schema-dump`.
//!
//! Given a GraphQL query string, JSON variables, and the project root, this
//! loads the live corpus from disk, builds the schema, runs
//! `mast_schema::execute_sync`, and returns the GraphQL response's `data`
//! object as a `serde_json::Value` (or an error string). Corpus building
//! mirrors `serve`'s `load_corpus_inputs` → `Corpus::from_specs` path so the
//! in-process and HTTP transports project byte-identical results.

use std::sync::Arc;

use async_graphql::Variables;

/// Real in-process GraphQL executor plugged into
/// [`mast_cli::run_with_handlers`]. Matches the [`mast_cli::InProcessExec`]
/// signature: `(query, vars, root) -> Result<data, error>`.
///
/// Injects a [`crate::write_persist::FilePersistBackend`] into the GraphQL
/// context so `patchSpec` mutations route through the shared write pipeline
/// (`pipeline_tail`) in-process (S7 seam, P2-T12). Read-only queries ignore
/// the injected persist backend entirely.
pub fn run_in_process(
    query: &str,
    vars: serde_json::Value,
    root: &str,
) -> Result<serde_json::Value, String> {
    // Load the live corpus from disk (same path as `mast serve`).
    let (graph, _issues, root_str, specs_dir_str) =
        mast_lint::load_corpus_inputs(root).map_err(|e| e.to_string())?;
    let corpus = Arc::new(mast_store::Corpus::from_specs(
        &graph,
        &root_str,
        &specs_dir_str,
    ));

    // ADR-009 Lane U / US-D: the `Query.graduate` resolver needs the live
    // `Spec<Linked>` AST (graduation re-formats a mutated `SpecFile`, which the
    // pure-`Corpus` projection layer cannot reach). `mast-schema` may not name
    // `Spec<Linked>` per `build-topology`, so the linked-spec map is wrapped in
    // the inspect-owned `GraduateInputs` holder and injected into the GraphQL
    // context. The executor crate is the one place that links both `mast-lint`
    // (to obtain the link graph) and `mast-schema` (to run the resolver). The
    // L6/L5 id sets ride along so the resolver reproduces the legacy
    // unknown-spec vs not-an-mspec stderr wording byte-for-byte.
    let graduate_inputs = mast_inspect::GraduateInputs::new(
        graph.specs,
        graph.archs.into_keys(),
        graph.vocabs.into_keys(),
    );
    let graduate_ctx = mast_schema::GraduateContext(Arc::new(graduate_inputs));

    // S7 seam (P2-T12): inject the file-backed WritePersist so patchSpec
    // mutations route through pipeline_tail in-process.  Read queries ignore
    // this context value entirely.
    let persist = crate::write_persist::FilePersistBackend::arc(root);

    // Convert the JSON variables into async-graphql `Variables`.
    let variables = Variables::from_json(vars);

    let schema = mast_schema::build_schema();
    let response = mast_schema::execute_sync_with_graduate_ctx_and_persist(
        &schema,
        corpus,
        graduate_ctx,
        persist,
        query,
        variables,
    );

    // Surface GraphQL-level errors as an error string (mirrors the daemon's
    // GraphQL-error handling so both transports report the same shape).
    if !response.errors.is_empty() {
        let msgs: Vec<String> = response.errors.iter().map(|e| e.message.clone()).collect();
        return Err(format!("graphql: {}", msgs.join("; ")));
    }

    // Project the response `data` into a plain `serde_json::Value`.
    serde_json::to_value(&response.data).map_err(|e| format!("graphql: serialize data: {e}"))
}

/// Corpus-free in-process GraphQL executor (Card F1 — fmt-via-GraphQL stateless
/// routing). Matches the `(query, vars) -> Result<data, error>` shape of a
/// rootless [`mast_cli::StatelessExec`] seam.
///
/// Unlike [`run_in_process`], this entry does **not** call
/// `mast_lint::load_corpus_inputs` and takes no project root: it builds the
/// schema and executes via [`mast_schema::execute_sync_stateless`], which omits
/// the `.data(corpus)` injection. Stateless resolvers (`formatText`, which
/// re-parses the supplied text and never touches the corpus) serve cleanly,
/// so the CLI's `fmt` / `lint fmt` / `lint ci` Phase-1 paths format arbitrary
/// on-disk paths and not-yet-persisted drafts even where no `mast.toml`
/// resolves — exactly the cases where [`run_in_process`] errs on the eager
/// corpus load. Corpus-requiring resolvers field-error; the CLI never routes
/// them here.
///
/// Error and data projection are byte-identical to [`run_in_process`]: GraphQL
/// errors collapse to a `"graphql: …"` error string, and `data` is projected
/// to a plain `serde_json::Value`.
pub fn run_in_process_stateless(
    query: &str,
    vars: serde_json::Value,
) -> Result<serde_json::Value, String> {
    // Convert the JSON variables into async-graphql `Variables`.
    let variables = Variables::from_json(vars);

    let schema = mast_schema::build_schema();
    let response = mast_schema::execute_sync_stateless(&schema, query, variables);

    // Surface GraphQL-level errors as an error string (same shape as
    // `run_in_process` so both entries report identically).
    if !response.errors.is_empty() {
        let msgs: Vec<String> = response.errors.iter().map(|e| e.message.clone()).collect();
        return Err(format!("graphql: {}", msgs.join("; ")));
    }

    // Project the response `data` into a plain `serde_json::Value`.
    serde_json::to_value(&response.data).map_err(|e| format!("graphql: serialize data: {e}"))
}

#[cfg(test)]
mod stateless_tests {
    use super::{run_in_process, run_in_process_stateless};

    /// A `.mtypes` draft that parses cleanly but is NOT a corpus member.
    const SAMPLE_MTYPES: &str = concat!(
        "spec: draft-types\n",
        "title: Draft types\n",
        "status: pending\n",
        "version: 1\n",
        "default-edge-type: Connects\n",
        "\n",
        "EdgeTypes\n",
        "  edge-type Connects\n",
        "    semantics: a generic dependency edge\n",
    );

    /// Card F1: `run_in_process_stateless` serves `formatText` against a path
    /// where NO `mast.toml` resolves, returning the formatted text. The same
    /// query through `run_in_process` (which eagerly loads the corpus) errs
    /// there — proving the corpus-free path works where the corpus-backed one
    /// cannot.
    #[test]
    fn stateless_serves_format_text_where_corpus_path_errs() {
        // A bare temp dir with NO `mast.toml` and no ancestor `mast.toml`
        // (under the OS temp root, outside this repo's tree). `mast_config::load`
        // walks upward and finds nothing, so `load_corpus_inputs` errs.
        let dir = std::env::temp_dir().join(format!(
            "mast-card-f1-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("create bare temp dir");
        let dir = std::fs::canonicalize(&dir).expect("canonicalize temp dir");
        let root = dir.to_string_lossy().into_owned();

        let query = format!(
            r#"{{ formatText(text: {}, kind: MTYPES, width: 0) }}"#,
            serde_json::to_string(SAMPLE_MTYPES).unwrap()
        );

        // Corpus-backed path fails: no `mast.toml` resolves from this root.
        let corpus_backed = run_in_process(&query, serde_json::json!({}), &root);
        assert!(
            corpus_backed.is_err(),
            "run_in_process must err with no resolvable mast.toml, got: {corpus_backed:?}"
        );

        // Corpus-free path serves the stateless `formatText` cleanly.
        let stateless = run_in_process_stateless(&query, serde_json::json!({}))
            .expect("stateless formatText must succeed without a corpus");
        let out = stateless["formatText"]
            .as_str()
            .expect("formatText returns a string");
        assert!(out.contains("edge-type Connects"), "got:\n{out}");
        assert!(out.ends_with('\n'), "canonical text ends with newline");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
