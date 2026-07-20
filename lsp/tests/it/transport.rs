//! In-memory LSP transport harness. Pairs `lsp_server::Connection::memory()`
//! with a worker thread running `mast_lsp::lifecycle::{initialize, main_loop}`,
//! exposing a synchronous client surface tests can drive.

#![allow(dead_code)] // shared across multiple test modules; some helpers may be unused per test

use std::sync::atomic::{AtomicI32, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use lsp_server::{Connection, Message, Notification, Request, RequestId};
use lsp_types::{
    InitializeParams, InitializeResult, InitializedParams, PublishDiagnosticsParams, Uri,
    WorkspaceFolder,
};

const RECV_TIMEOUT: Duration = Duration::from_secs(5);

pub struct LspClient {
    conn: Connection,
    handle: Option<JoinHandle<Result<(), mast_lsp::LifecycleError>>>,
    next_id: AtomicI32,
}

impl LspClient {
    /// Start the server in a worker thread and complete the
    /// initialize -> initialized handshake. The returned client is in the
    /// `Running` state, ready for textDocument/* events.
    pub fn start(root: &str) -> Self {
        let (server, client) = Connection::memory();
        let handle = thread::spawn(move || {
            let session = mast_lsp::lifecycle::initialize(&server)?;
            mast_lsp::lifecycle::main_loop(&server, session)
        });
        let mut c = Self {
            conn: client,
            handle: Some(handle),
            next_id: AtomicI32::new(1),
        };
        c.handshake(root);
        c
    }

    fn handshake(&mut self, root: &str) {
        let folder_uri: Uri = format!("file://{root}").parse().expect("workspace uri");
        let params = InitializeParams {
            workspace_folders: Some(vec![WorkspaceFolder {
                uri: folder_uri,
                name: "test".into(),
            }]),
            ..Default::default()
        };
        let id = self.next_id();
        self.send_request("initialize", id.clone(), &params);
        let _: InitializeResult = self.read_response(id);
        self.send_notification("initialized", &InitializedParams {});
    }

    pub fn open(&mut self, uri: &Uri, language_id: &str, text: &str) {
        let params = lsp_types::DidOpenTextDocumentParams {
            text_document: lsp_types::TextDocumentItem {
                uri: uri.clone(),
                language_id: language_id.into(),
                version: 1,
                text: text.into(),
            },
        };
        self.send_notification("textDocument/didOpen", &params);
    }

    pub fn change_full(&mut self, uri: &Uri, version: i32, text: &str) {
        let params = lsp_types::DidChangeTextDocumentParams {
            text_document: lsp_types::VersionedTextDocumentIdentifier {
                uri: uri.clone(),
                version,
            },
            content_changes: vec![lsp_types::TextDocumentContentChangeEvent {
                range: None,
                range_length: None,
                text: text.into(),
            }],
        };
        self.send_notification("textDocument/didChange", &params);
    }

    /// Wait for the next `textDocument/publishDiagnostics` whose URI
    /// matches `uri`. Skips other notifications until one arrives or the
    /// timeout fires.
    pub fn next_publish(&self, uri: &Uri) -> PublishDiagnosticsParams {
        let deadline = Instant::now() + RECV_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let msg = self
                .conn
                .receiver
                .recv_timeout(remaining)
                .unwrap_or_else(|_| panic!("publishDiagnostics timeout for {}", uri.as_str()));
            if let Message::Notification(n) = msg {
                if n.method == "textDocument/publishDiagnostics" {
                    let params: PublishDiagnosticsParams =
                        serde_json::from_value(n.params).expect("publishDiagnostics shape");
                    if &params.uri == uri {
                        return params;
                    }
                }
            }
        }
    }

    /// Wait for the next `window/logMessage` notification.
    pub fn next_log_message(&self) -> (i32, String) {
        let deadline = Instant::now() + RECV_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let msg = self
                .conn
                .receiver
                .recv_timeout(remaining)
                .expect("window/logMessage timeout");
            if let Message::Notification(n) = msg {
                if n.method == "window/logMessage" {
                    let ty = n.params.get("type").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    let msg = n
                        .params
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    return (ty, msg);
                }
            }
        }
    }

    /// Wait for the next `window/showMessage` notification.
    pub fn next_show_message(&self) -> (i32, String) {
        let deadline = Instant::now() + RECV_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let msg = self
                .conn
                .receiver
                .recv_timeout(remaining)
                .expect("window/showMessage timeout");
            if let Message::Notification(n) = msg {
                if n.method == "window/showMessage" {
                    let ty = n.params.get("type").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    let msg = n
                        .params
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    return (ty, msg);
                }
            }
        }
    }

    /// Send shutdown + exit and join the worker thread. Asserts a clean
    /// `Ok(())` return from main_loop so a test failure surfaces here
    /// rather than as a silent timeout on the next test run.
    pub fn shutdown(mut self) {
        let id = self.next_id();
        self.send_request("shutdown", id.clone(), &serde_json::Value::Null);
        let _: serde_json::Value = self.read_response(id);
        self.send_notification("exit", &serde_json::Value::Null);
        let handle = self.handle.take().expect("handle");
        match handle.join().expect("join") {
            Ok(()) => {}
            Err(e) => panic!("server exited with error: {e}"),
        }
    }

    fn send_request<P: serde::Serialize>(&self, method: &str, id: RequestId, params: &P) {
        let req = Request {
            id,
            method: method.to_string(),
            params: serde_json::to_value(params).expect("request params"),
        };
        self.conn
            .sender
            .send(Message::Request(req))
            .expect("send request");
    }

    fn send_notification<P: serde::Serialize>(&self, method: &str, params: &P) {
        let note = Notification {
            method: method.to_string(),
            params: serde_json::to_value(params).expect("notification params"),
        };
        self.conn
            .sender
            .send(Message::Notification(note))
            .expect("send notification");
    }

    fn read_response<R: serde::de::DeserializeOwned>(&self, expect_id: RequestId) -> R {
        let deadline = Instant::now() + RECV_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let msg = self
                .conn
                .receiver
                .recv_timeout(remaining)
                .expect("response timeout");
            if let Message::Response(resp) = msg {
                if resp.id == expect_id {
                    let val = resp.result.expect("response missing result");
                    return serde_json::from_value(val).expect("response shape");
                }
            }
        }
    }

    fn next_id(&self) -> RequestId {
        RequestId::from(self.next_id.fetch_add(1, Ordering::SeqCst))
    }
}

impl Drop for LspClient {
    fn drop(&mut self) {
        // If the test forgot to call `shutdown()`, force-close so the
        // worker thread doesn't outlive the test. Best-effort; a hung
        // server still pegs the join timeout in `shutdown`.
        if let Some(handle) = self.handle.take() {
            let _ = self.conn.sender.send(Message::Notification(Notification {
                method: "exit".to_string(),
                params: serde_json::Value::Null,
            }));
            let _ = handle.join();
        }
    }
}
