//! `lsp-adapter` R5 `success.untitled_scheme_handled`:
//!
//! `textDocument/didOpen` carrying `untitled:Untitled-1` produces no
//! parse error, publishes an empty diagnostics array for that URI, and
//! emits exactly one `window/logMessage` at severity Info naming the URI.

use lsp_types::Uri;
use mast_lang_testutil::TempProject;

use super::transport::LspClient;

const LSP_INFO: i32 = 3;

#[test]
fn untitled_scheme_handled() {
    let proj = TempProject::new();
    let mut client = LspClient::start(&proj.path);

    let uri: Uri = "untitled:Untitled-1".parse().expect("untitled uri");
    client.open(
        &uri,
        "mspec",
        "lang: mast/2\nspec: x\ntitle: x\nstatus: pending\nversion: 1\n",
    );

    // R5: an empty diagnostics array MUST be published for the URI.
    let publish = client.next_publish(&uri);
    assert!(
        publish.diagnostics.is_empty(),
        "untitled URI must publish an empty diagnostics array; got {:?}",
        publish.diagnostics
    );

    // R5 log_dedup first-sight: one window/logMessage at Info.
    let (severity, msg) = client.next_log_message();
    assert_eq!(severity, LSP_INFO, "log severity must be Info (3)");
    assert!(
        msg.contains("untitled:Untitled-1"),
        "log must name the URI; got: {msg}"
    );
    assert!(
        msg.contains("non-file URI"),
        "log must mention the scheme rejection; got: {msg}"
    );

    client.shutdown();
}
