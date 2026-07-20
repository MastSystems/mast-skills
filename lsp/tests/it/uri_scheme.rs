//! `lsp-adapter` R5: URI scheme allowlist (file:// only in v1) and the
//! log dedup behavior driven by `Session::record_non_file_uri`.

use lsp_types::Uri;
use mast_lsp::session::Session;

fn uri(s: &str) -> Uri {
    s.parse().expect("uri")
}

/// R5 `log_dedup`: first sight of a non-file URI logs; subsequent sights
/// don't. Session tracks the dedup set as a `HashSet<String>` keyed on
/// the full URI string.
#[test]
fn record_non_file_uri_dedups() {
    let mut session = Session::default();
    let u = uri("untitled:Untitled-1");
    assert!(
        session.record_non_file_uri(&u),
        "first sight MUST log (record returns true)"
    );
    assert!(
        !session.record_non_file_uri(&u),
        "subsequent sights of the same URI MUST NOT re-log (record returns false)"
    );
}

/// R5 `log_dedup`: the dedup set is cleared on `shutdown` so a
/// subsequent `initialize` on the same connection re-logs the URI.
#[test]
fn clear_seen_uris_resets_dedup() {
    let mut session = Session::default();
    let u = uri("untitled:Untitled-1");
    let _ = session.record_non_file_uri(&u);
    session.clear_seen_uris();
    assert!(
        session.record_non_file_uri(&u),
        "after clear, the URI is logged again on next sight"
    );
}

/// R5 `log_dedup` per-URI granularity: distinct URIs are tracked
/// independently.
#[test]
fn dedup_is_per_uri() {
    let mut session = Session::default();
    let a = uri("untitled:Untitled-1");
    let b = uri("vscode-notebook-cell:cell-1");
    assert!(session.record_non_file_uri(&a));
    assert!(
        session.record_non_file_uri(&b),
        "distinct URI MUST log on first sight even if another non-file URI was seen"
    );
}
