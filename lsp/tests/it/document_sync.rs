//! `lsp-adapter` R2 document sync — `OpenDocuments` map operations and
//! the full-sync change event shape. The dispatcher itself is exercised
//! via the in-memory transport integration test.

use lsp_types::{TextDocumentContentChangeEvent, Uri};
use mast_lsp::documents::OpenDocuments;

fn uri(s: &str) -> Uri {
    s.parse().expect("uri")
}

#[test]
fn did_open_inserts_into_documents() {
    let mut docs = OpenDocuments::new();
    let u = uri("file:///tmp/foo.mspec");
    docs.open(u.clone(), "lang: mast/2\n".to_string());
    assert_eq!(docs.get(&u).map(String::as_str), Some("lang: mast/2\n"));
}

#[test]
fn did_change_replaces_buffer() {
    let mut docs = OpenDocuments::new();
    let u = uri("file:///tmp/foo.mspec");
    docs.open(u.clone(), "old".to_string());
    docs.replace(u.clone(), "new".to_string());
    assert_eq!(docs.get(&u).map(String::as_str), Some("new"));
}

#[test]
fn did_close_removes_buffer() {
    let mut docs = OpenDocuments::new();
    let u = uri("file:///tmp/foo.mspec");
    docs.open(u.clone(), "content".to_string());
    docs.close(&u);
    assert!(docs.get(&u).is_none());
}

#[test]
fn full_sync_change_event_carries_full_buffer() {
    let evt = TextDocumentContentChangeEvent {
        range: None,
        range_length: None,
        text: "new full buffer".to_string(),
    };
    assert_eq!(evt.range, None);
    assert_eq!(evt.range_length, None);
    assert_eq!(evt.text, "new full buffer");
}
