#![forbid(unsafe_code)]
//! `mast` — the thin client binary (ADR-009 D2 / ADR-009-A1 Phase 2).
//!
//! After the D2 binary split and the ADR-009-A1 Phase 2 purification, this
//! client links only `mast-cli` (the corpus read/write surface) plus
//! `mast-executor` (the in-process GraphQL executor body used by the read
//! transport and `internal schema-dump`). The `mast-schema`, `async-graphql`,
//! and engine dependency closure is quarantined behind `mast-executor`'s
//! `dyn Fn` seam, so the binary itself no longer names schema/async-graphql/
//! engine crates directly (build-topology R6, two-edge amendment).
//!
//! It deliberately does NOT link the server transports — `mast-serve` (HTTP
//! daemon), `mast-lsp` (language server), `mast-persist`, or their
//! `axum`/`hyper`/`redb` closures. Those live in the `mast-server` binary at
//! `cmd/mast-server`.
//!
//! The `serve`/`lsp` verbs are NOT on the client's clap surface at all — after
//! Phase 3 they belong exclusively to the `mast-server` daemon binary and the
//! shared `mast_cli::Cli` no longer defines them (cli-api-contract v5 R26,
//! build-topology v12 R14). The real in-process and schema-dump handlers (both
//! `mast-schema`-backed) live in `mast-executor`: in-process GraphQL reads are
//! a client capability.
use clap::Parser;
use mast_cli::{run_with_handlers, Cli};

fn main() {
    let cli = Cli::parse();
    std::process::exit(run_with_handlers(
        cli,
        mast_executor::run_schema_dump,
        &mast_executor::run_in_process,
        &mast_executor::run_in_process_stateless,
    ));
}
