//! Server-side state owned by `main_loop` and mutated in place.

use std::collections::HashSet;
use std::path::PathBuf;

use lsp_types::Uri;

use crate::documents::OpenDocuments;

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub enum LifecycleState {
    #[default]
    AwaitingInitialized,
    Running,
    ShuttingDown,
}

#[derive(Debug, Default)]
pub struct Session {
    pub workspace_root: Option<PathBuf>,
    pub documents: OpenDocuments,
    pub state: LifecycleState,
    /// R5 `log_dedup`: full-URI set, cleared on shutdown.
    seen_non_file_uris: HashSet<String>,
}

impl Session {
    /// Construct a fresh session in the `Running` state. lsp-server's
    /// `Connection::initialize_finish` blocks until it receives the
    /// `initialized` notification from the client, so by the time
    /// `lifecycle::initialize` returns we are already past the handshake.
    /// `AwaitingInitialized` remains in the enum for completeness; the
    /// dispatch_request error path that uses it is structurally unreachable
    /// in v1 and kept for spec compliance with `lsp-adapter` R1
    /// `initialized_handshake`.
    pub fn new(workspace_root: Option<PathBuf>) -> Self {
        Self {
            workspace_root,
            state: LifecycleState::Running,
            ..Self::default()
        }
    }

    /// Returns `true` on first sight (caller should log).
    pub fn record_non_file_uri(&mut self, uri: &Uri) -> bool {
        self.seen_non_file_uris.insert(uri.as_str().to_string())
    }

    /// R5 `log_dedup` cleared-on-shutdown semantics: explicit reset of
    /// the per-URI dedup set. Called from `lifecycle::main_loop` when
    /// `handle_shutdown` returns true. Drop would clear the set
    /// implicitly, but the explicit call documents the spec contract.
    pub fn clear_seen_uris(&mut self) {
        self.seen_non_file_uris.clear();
    }
}
