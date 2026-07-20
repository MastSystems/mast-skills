//! `lsp-adapter` R2 `success.didchange_publishes_clean`:
//!
//! Open a `.mspec` buffer with a missing `title` header (broken),
//! observe the corresponding `missing-required-field` error, send
//! `didChange` adding the title header (fixed), and observe a subsequent
//! `publishDiagnostics` for the same URI whose diagnostic set no longer
//! contains the broken-case error -- i.e. the buffer is linted from the
//! in-memory override map (R2 `lint_entry_in_memory_override`), not from
//! the still-stale on-disk content.
//!
//! (mast/3 PR6c: `lang:`/`version:` are optional, so the "broken" shape omits
//! the still-required `title:` field instead of `lang:`.)

use lsp_types::{DiagnosticSeverity, NumberOrString, Uri};
use mast_lang_testutil::{write_file, TempProject};

use super::transport::LspClient;

const BROKEN: &str = "\
lang: mast/2
spec: foo
status: pending
version: 1
";

const FIXED: &str = "\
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

fn has_missing_title_error(diagnostics: &[lsp_types::Diagnostic]) -> bool {
    diagnostics.iter().any(|d| {
        d.severity == Some(DiagnosticSeverity::ERROR)
            && matches!(&d.code, Some(NumberOrString::String(s)) if s == "missing-required-field")
            && d.message.contains("title")
    })
}

#[test]
fn didchange_publishes_clean() {
    let proj = TempProject::new();
    let path = write_file(&proj.path, "foo.mspec", BROKEN);
    let uri: Uri = format!("file://{path}").parse().expect("uri");

    let mut client = LspClient::start(&proj.path);

    // didOpen of the broken buffer surfaces the missing-`title` error.
    client.open(&uri, "mspec", BROKEN);
    let initial = client.next_publish(&uri);
    assert!(
        has_missing_title_error(&initial.diagnostics),
        "broken buffer must surface the missing-`title` error; got {:?}",
        initial.diagnostics
    );

    // didChange supplying the title header clears the broken-case error
    // through the in-memory override map per R2 lint_entry_in_memory_override.
    client.change_full(&uri, 2, FIXED);
    let after = client.next_publish(&uri);
    assert!(
        !has_missing_title_error(&after.diagnostics),
        "fixed buffer must NOT surface the missing-`title` error; got {:?}",
        after.diagnostics
    );

    client.shutdown();
}
