//! Hidden `mast internal` namespace bodies.
//!
//! Per `cli-api-contract` R1 `closed_verb_set`, `internal` is parsed but
//! hidden from top-level `--help`; the subcommands here are build-tool
//! surfaces, not user-facing UX. Today's catalogue:
//!
//! * `mast internal debug <path>` — S-expression AST dump used by parser
//!   development. Delegates to [`crate::lint::run_lint_debug`].
//! * `mast internal schema-dump` — emits the GraphQL projection-schema
//!   SDL to stdout per `projection-schema` R7 `dump_subcommand`. The
//!   subcommand body is plugged in by `cmd/mast/` via the
//!   `schema_dump_handler` callback so the GraphQL stack
//!   (`mast-schema` + `async-graphql`) stays off the `mast-cli` library's
//!   dependency closure. The downstream consumer is `web-frontend`'s
//!   graphql-codegen pipeline; this subcommand is the canonical
//!   interlanguage interchange surface per `projection-schema`
//!   `ts_codegen_target`.

use std::io::Write;

use crate::lint::run_lint_debug;

/// Body of `mast internal debug <path>`. Forwards to the existing
/// `run_lint_debug` helper in `cli/src/lint.rs` so the AST-dump output is
/// byte-identical to its pre-extraction shape.
pub fn run_internal_debug(path: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    run_lint_debug(path, out, err)
}
