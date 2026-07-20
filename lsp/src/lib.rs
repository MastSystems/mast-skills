#![forbid(unsafe_code)]

//! `mast-lsp` — LSP adapter per `specs/lsp-adapter.mspec`.
//! Sync transport via `lsp-server` (no tokio). Thin projection over
//! `mast_lint::Result` per `diagnostic-surface` R4.

pub mod capabilities;
pub mod code_action;
pub mod diagnostics;
pub mod documents;
pub mod lifecycle;
pub mod session;
pub mod sync;

pub use capabilities::{server_capabilities, SERVER_INFO_NAME};
pub use lifecycle::LifecycleError;
pub use session::{LifecycleState, Session};

use lsp_server::Connection;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("transport: {0}")]
    Transport(#[from] lsp_server::ProtocolError),
    #[error("lifecycle: {0}")]
    Lifecycle(#[from] LifecycleError),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("serde_json: {0}")]
    Json(#[from] serde_json::Error),
}

/// Run the LSP server on stdio per `lsp-adapter` R7 `stdio_transport`.
/// `ExitWithoutShutdown` on the error path per R1 `shutdown_then_exit`.
pub fn run() -> Result<(), Error> {
    let (connection, io_threads) = Connection::stdio();
    let session = lifecycle::initialize(&connection)?;
    lifecycle::main_loop(&connection, session)?;
    io_threads
        .join()
        .map_err(|e| Error::Lifecycle(LifecycleError::IoThreads(e.to_string())))?;
    Ok(())
}
