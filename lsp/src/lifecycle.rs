//! Lifecycle handlers per `lsp-adapter` R1.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

use lsp_server::{Connection, Message, Notification, Request, Response};
use lsp_types::{InitializeParams, InitializeResult, ServerInfo};

use crate::capabilities::{server_capabilities, SERVER_INFO_NAME};
use crate::code_action;
use crate::documents::uri_to_path;
use crate::session::{LifecycleState, Session};
use crate::sync;

// JSON-RPC + LSP error codes (lsp-server 0.7 doesn't re-export these).
pub const ERROR_CODE_INVALID_REQUEST: i32 = -32600;
pub const ERROR_CODE_METHOD_NOT_FOUND: i32 = -32601;
pub const ERROR_CODE_SERVER_NOT_INITIALIZED: i32 = -32002;
pub(crate) const ERROR_CODE_INTERNAL_ERROR: i32 = -32603;

// LSP MessageType: 1=Error, 2=Warning, 3=Info, 4=Log.
pub(crate) const LOG_MESSAGE_ERROR: i32 = 1;
pub(crate) const LOG_MESSAGE_WARNING: i32 = 2;
pub(crate) const LOG_MESSAGE_INFO: i32 = 3;

#[derive(thiserror::Error, Debug)]
pub enum LifecycleError {
    #[error("initialize: {0}")]
    Initialize(String),
    #[error("io threads: {0}")]
    IoThreads(String),
    #[error("exit received without prior shutdown")]
    ExitWithoutShutdown,
    #[error("transport: {0}")]
    Transport(#[from] lsp_server::ProtocolError),
    #[error("send: {0}")]
    Send(String),
    #[error("serde_json: {0}")]
    Json(#[from] serde_json::Error),
}

/// R1 initialize handshake. Workspace root: workspaceFolders[0], then rootUri.
pub fn initialize(connection: &Connection) -> Result<Session, LifecycleError> {
    let (id, params) = connection
        .initialize_start()
        .map_err(|e| LifecycleError::Initialize(format!("{e}")))?;
    let params: InitializeParams = serde_json::from_value(params)?;
    let workspace_root = resolve_workspace_root(&params, connection);
    let result = InitializeResult {
        capabilities: server_capabilities(),
        server_info: Some(ServerInfo {
            name: SERVER_INFO_NAME.to_string(),
            version: None,
        }),
    };
    connection
        .initialize_finish(id, serde_json::to_value(&result)?)
        .map_err(|e| LifecycleError::Initialize(format!("{e}")))?;
    Ok(Session::new(workspace_root))
}

#[allow(deprecated)]
fn resolve_workspace_root(params: &InitializeParams, connection: &Connection) -> Option<PathBuf> {
    if let Some(folders) = &params.workspace_folders {
        if folders.len() > 1 {
            log_message(
                connection,
                LOG_MESSAGE_WARNING,
                "mast-lsp: multiple workspaceFolders received; v1 uses the first",
            );
        }
        if let Some(first) = folders.first() {
            return uri_to_path(&first.uri);
        }
    }
    params.root_uri.as_ref().and_then(uri_to_path)
}

/// Post-initialize message loop. Returns on `exit`.
pub fn main_loop(connection: &Connection, mut session: Session) -> Result<(), LifecycleError> {
    for msg in &connection.receiver {
        match msg {
            Message::Request(req) => {
                if connection.handle_shutdown(&req)? {
                    // `handle_shutdown` returns true once it has both
                    // responded to `shutdown` AND consumed the subsequent
                    // `exit` notification. Clear the R5 dedup set per
                    // `log_dedup` cleared-on-shutdown and return.
                    session.clear_seen_uris();
                    return Ok(());
                }
                let resp = run_request(connection, &session, req);
                send(connection, Message::Response(resp))?;
            }
            Message::Notification(note) => {
                if note.method == "exit" {
                    return on_exit(session.state);
                }
                if matches!(session.state, LifecycleState::Running) {
                    run_notification(connection, &mut session, &note);
                }
            }
            Message::Response(_) => {}
        }
    }
    Err(LifecycleError::ExitWithoutShutdown)
}

/// R6 request-side `catch_unwind`. On panic: announce + InternalError reply.
fn run_request(connection: &Connection, session: &Session, req: Request) -> Response {
    let method = req.method.clone();
    let id = req.id.clone();
    match catch_unwind(AssertUnwindSafe(|| dispatch_request(req, session))) {
        Ok(r) => r,
        Err(_) => {
            announce_panic(connection, &method);
            Response::new_err(
                id,
                ERROR_CODE_INTERNAL_ERROR,
                "internal error; server is still running".to_string(),
            )
        }
    }
}

/// R6 notification-side `catch_unwind`. On panic: announce; report as handled.
fn run_notification(connection: &Connection, session: &mut Session, note: &Notification) -> bool {
    let method = note.method.clone();
    match catch_unwind(AssertUnwindSafe(|| {
        sync::dispatch_notification(connection, session, note)
    })) {
        Ok(b) => b,
        Err(_) => {
            announce_panic(connection, &method);
            true
        }
    }
}

fn dispatch_request(req: Request, session: &Session) -> Response {
    match session.state {
        LifecycleState::AwaitingInitialized => Response::new_err(
            req.id,
            ERROR_CODE_SERVER_NOT_INITIALIZED,
            format!("server not initialized; cannot handle {}", req.method),
        ),
        LifecycleState::ShuttingDown => Response::new_err(
            req.id,
            ERROR_CODE_INVALID_REQUEST,
            "server is shutting down".to_string(),
        ),
        LifecycleState::Running => match req.method.as_str() {
            "textDocument/codeAction" => code_action::handle(req, session),
            _ => Response::new_err(
                req.id,
                ERROR_CODE_METHOD_NOT_FOUND,
                format!("method not found: {}", req.method),
            ),
        },
    }
}

fn on_exit(state: LifecycleState) -> Result<(), LifecycleError> {
    match state {
        LifecycleState::ShuttingDown => Ok(()),
        _ => Err(LifecycleError::ExitWithoutShutdown),
    }
}

pub(crate) fn log_message(connection: &Connection, severity: i32, message: &str) {
    let _ = connection.sender.send(Message::Notification(Notification {
        method: "window/logMessage".to_string(),
        params: serde_json::json!({ "type": severity, "message": message }),
    }));
}

/// R6 `showmessage_shape`: static template, no panic payload leak.
fn announce_panic(connection: &Connection, method: &str) {
    let _ = connection.sender.send(Message::Notification(Notification {
        method: "window/showMessage".to_string(),
        params: serde_json::json!({
            "type": LOG_MESSAGE_ERROR,
            "message": format!(
                "mast-lsp: internal error handling {method}; see CLI logs. Server is still running."
            ),
        }),
    }));
}

fn send(connection: &Connection, msg: Message) -> Result<(), LifecycleError> {
    connection
        .sender
        .send(msg)
        .map_err(|e| LifecycleError::Send(e.to_string()))
}
