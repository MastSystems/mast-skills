#![forbid(unsafe_code)]
//! `mast-executor` — the in-process GraphQL executor body (ADR-009-A1 Phase 2).
//!
//! This crate is the single quarantine where `mast-schema` + `async-graphql` +
//! the engine crates (`mast-lint`, `mast-store`, `mast-inspect`,
//! `mast-manager-core`) meet, behind the `mast_cli::InProcessExec` `dyn Fn`
//! seam (`cli/src/read_transport.rs`). It owns what used to live directly in
//! the `mast` binary crate (`cmd/mast/src/{in_process,write_persist,
//! schema_dump}.rs`).
//!
//! After the extraction, `cmd/mast` depends only on `{mast-cli, mast-executor}`
//! and injects this crate's handlers via [`mast_cli::run_with_handlers`]. The
//! `mast-cli` library itself stays schema-free (and tokio-free) by design — the
//! async-graphql closure would otherwise gate every cli compile.
//!
//! Bazel visibility is scoped to `//cmd/mast` only — this crate is not a public
//! re-export surface.

mod in_process;
mod schema_dump;
mod write_persist;

pub use in_process::{run_in_process, run_in_process_stateless};
pub use schema_dump::run_schema_dump;
