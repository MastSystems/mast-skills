//! `textDocument/*` notification handlers per `lsp-adapter` R2.
//! Full-sync only; incremental sync out of scope for v1.

use lsp_server::{Connection, Notification};
use lsp_types::{
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    DidSaveTextDocumentParams, Uri,
};
use serde::de::DeserializeOwned;

use crate::diagnostics;
use crate::lifecycle::{log_message, LOG_MESSAGE_INFO};
use crate::session::Session;

/// Returns `true` if `note.method` is a textDocument/* event this module owns.
pub fn dispatch_notification(
    connection: &Connection,
    session: &mut Session,
    note: &Notification,
) -> bool {
    match note.method.as_str() {
        "textDocument/didOpen" => with(note, |p: DidOpenTextDocumentParams| {
            let uri = p.text_document.uri.clone();
            after_mutate(connection, session, &uri, |s| {
                s.documents.open(p.text_document.uri, p.text_document.text);
            });
        }),
        "textDocument/didChange" => with(note, |p: DidChangeTextDocumentParams| {
            // Test-only synthetic panic hook for R6 `success.panic_recovery`.
            // Stripped from release builds via `debug_assertions`. The
            // substring is the spec-deferred sentinel that lets fixture
            // tests verify the `catch_unwind` -> `window/showMessage` ->
            // connection-stays-open chain end-to-end without polluting
            // any prod code path.
            #[cfg(debug_assertions)]
            if p.text_document.uri.as_str().contains("__mast_lsp_panic__") {
                panic!("mast-lsp synthetic test panic on didChange");
            }
            let Some(change) = p.content_changes.into_iter().next() else {
                return;
            };
            let uri = p.text_document.uri.clone();
            after_mutate(connection, session, &uri, |s| {
                s.documents.replace(p.text_document.uri, change.text);
            });
        }),
        "textDocument/didSave" => with(note, |p: DidSaveTextDocumentParams| {
            after_mutate(connection, session, &p.text_document.uri, |_| {});
        }),
        "textDocument/didClose" => with(note, |p: DidCloseTextDocumentParams| {
            let uri = p.text_document.uri;
            after_mutate(connection, session, &uri.clone(), |s| {
                s.documents.close(&uri);
                diagnostics::publish_clear(connection, uri.clone());
            });
        }),
        _ => false,
    }
}

fn with<T: DeserializeOwned>(note: &Notification, f: impl FnOnce(T)) -> bool {
    if let Ok(p) = serde_json::from_value::<T>(note.params.clone()) {
        f(p);
    }
    true
}

/// Reject non-file URIs (R5), run `mutate`, then republish.
fn after_mutate(
    connection: &Connection,
    session: &mut Session,
    uri: &Uri,
    mutate: impl FnOnce(&mut Session),
) {
    if reject_non_file(connection, session, uri) {
        return;
    }
    mutate(session);
    diagnostics::publish_for_all_open(
        connection,
        session.workspace_root.as_deref(),
        &session.documents,
    );
}

/// R5 scheme_allowlist + log_dedup + no_diagnostic_silence. Returns
/// `true` if the URI was rejected; callers MUST early-return.
fn reject_non_file(connection: &Connection, session: &mut Session, uri: &Uri) -> bool {
    let scheme = uri.scheme().map(|s| s.as_str()).unwrap_or("");
    if scheme == "file" {
        return false;
    }
    diagnostics::publish_clear(connection, uri.clone());
    if session.record_non_file_uri(uri) {
        log_message(
            connection,
            LOG_MESSAGE_INFO,
            &format!(
                "mast-lsp: ignoring non-file URI (scheme `{scheme}` out of scope for v1): {}",
                uri.as_str()
            ),
        );
    }
    true
}
