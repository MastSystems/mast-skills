//! Consolidated integration tests for `mast-lsp`.
//!
//! Follows the workspace convention: `autotests = false` in `Cargo.toml`,
//! a single `[[test]]` entry named `it`, and per-axis tests under
//! `tests/it/` included via `#[path]`.

#[path = "it/capabilities_golden.rs"]
mod capabilities_golden;
#[path = "it/code_action_golden.rs"]
mod code_action_golden;
#[path = "it/document_sync.rs"]
mod document_sync;
#[path = "it/panic_recovery.rs"]
mod panic_recovery;
#[path = "it/projection_golden.rs"]
mod projection_golden;
#[path = "it/sync_clean.rs"]
mod sync_clean;
#[path = "it/transport.rs"]
mod transport;
#[path = "it/uri_scheme.rs"]
mod uri_scheme;
#[path = "it/uri_scheme_handled.rs"]
mod uri_scheme_handled;
