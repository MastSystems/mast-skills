//! `mast internal schema-dump` subcommand body.
//!
//! Per `projection-schema` R7 `dump_subcommand`, this subcommand emits
//! the GraphQL projection-schema SDL to stdout so `web-frontend`'s
//! graphql-codegen pipeline can consume a single canonical interlanguage
//! interchange document.
//!
//! This body lives in the `mast-executor` crate (rather than the
//! `mast-cli` library) so the `mast-schema` + `async-graphql` dependency
//! closure (~40 s of host-side proc-macro compile time on a clean build)
//! stays off the critical path of every `mast-cli` build.
//! `cmd/mast/src/main.rs` plugs this body into
//! [`mast_cli::run_with_handlers`] at the binary entry point.
//!
//! Field ordering is delegated to `async-graphql`'s exporter
//! (lexicographic type order, declaration-order fields per
//! `projection-schema` R7 `stable_ordering`).

use std::io::Write;

/// Body of `mast internal schema-dump`. Returns the process exit code
/// per `cli-api-contract` R7 -- `0` on success, `1` on stdout write
/// failure.
pub fn run_schema_dump(out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let schema = mast_schema::build_schema();
    let sdl = mast_schema::schema_sdl(&schema);
    if let Err(e) = out.write_all(sdl.as_bytes()) {
        let _ = writeln!(err, "schema-dump: write failed: {e}");
        return 1;
    }
    // The SDL emitter does not append a trailing newline; add one so
    // downstream consumers see a clean line-terminated stream.
    if !sdl.ends_with('\n') {
        if let Err(e) = out.write_all(b"\n") {
            let _ = writeln!(err, "schema-dump: write failed: {e}");
            return 1;
        }
    }
    0
}
