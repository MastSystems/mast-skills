//! `lsp-adapter` R6 `success.panic_recovery`:
//!
//! Inject a synthetic panic inside a `didChange` handler via the
//! `__mast_lsp_panic__` sentinel URI (debug-build-only hook in
//! `sync.rs`). Verify the adapter:
//!
//! 1. Catches the panic at the handler boundary
//!    (R6 `catch_unwind`).
//! 2. Surfaces one `window/showMessage` at severity Error with the
//!    spec template (R6 `showmessage_shape`).
//! 3. Keeps the JSON-RPC connection open so a subsequent `didChange`
//!    on a normal document is processed normally
//!    (R6 `connection_stays_open`).

use lsp_types::Uri;
use mast_lang_testutil::{write_file, TempProject};

use super::transport::LspClient;

const LSP_ERROR: i32 = 1;

const SPEC_BODY: &str = "\
lang: mast/2
spec: foo
title: Foo
status: pending
version: 1

Rule R1 [pending]
  Given context
  Then outcome
    MUST con: text
    open: pick the threshold
";

#[test]
fn panic_recovery() {
    let proj = TempProject::new();
    let path = write_file(&proj.path, "foo.mspec", SPEC_BODY);
    let real_uri: Uri = format!("file://{path}").parse().expect("real uri");
    let panic_uri: Uri = "file:///__mast_lsp_panic__/foo.mspec"
        .parse()
        .expect("panic uri");

    let mut client = LspClient::start(&proj.path);

    // Open a normal document so the test has something to lint later.
    client.open(&real_uri, "mspec", SPEC_BODY);
    let _ = client.next_publish(&real_uri);

    // Trigger the synthetic panic via didChange on the sentinel URI.
    // `catch_unwind` should surface a window/showMessage at Error severity.
    client.change_full(&panic_uri, 1, SPEC_BODY);
    let (severity, msg) = client.next_show_message();
    assert_eq!(
        severity, LSP_ERROR,
        "showMessage severity must be Error (1)"
    );
    assert!(
        msg.contains("mast-lsp: internal error handling textDocument/didChange"),
        "showMessage must use R6 showmessage_shape template; got: {msg}"
    );
    assert!(
        msg.contains("Server is still running"),
        "showMessage must reassure the user the server is alive; got: {msg}"
    );
    // R6 no panic-payload leak: panic message MUST NOT appear.
    assert!(
        !msg.contains("synthetic test panic"),
        "showMessage MUST NOT leak the panic payload; got: {msg}"
    );

    // R6 `connection_stays_open`: the next didChange on a normal URI
    // produces a normal publishDiagnostics for that URI.
    client.change_full(&real_uri, 2, SPEC_BODY);
    let _ = client.next_publish(&real_uri);

    client.shutdown();
}
