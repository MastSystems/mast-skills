//! `{open_documents}` per R2 + `invariant.no_writes_on_didchange`:
//! `Uri -> String` map mutated by didOpen/didChange/didClose.

use std::collections::HashMap;
use std::path::PathBuf;

use lsp_types::Uri;

#[derive(Debug, Default)]
pub struct OpenDocuments {
    by_uri: HashMap<Uri, String>,
}

impl OpenDocuments {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn open(&mut self, uri: Uri, content: String) {
        self.by_uri.insert(uri, content);
    }
    pub fn replace(&mut self, uri: Uri, content: String) {
        self.by_uri.insert(uri, content);
    }
    pub fn close(&mut self, uri: &Uri) -> Option<String> {
        self.by_uri.remove(uri)
    }
    pub fn get(&self, uri: &Uri) -> Option<&String> {
        self.by_uri.get(uri)
    }
    pub fn uris(&self) -> impl Iterator<Item = &Uri> {
        self.by_uri.keys()
    }
    pub fn is_empty(&self) -> bool {
        self.by_uri.is_empty()
    }
    pub fn len(&self) -> usize {
        self.by_uri.len()
    }

    /// Build `mast_lint::Overrides` from the open set. URIs whose scheme
    /// is not `file://` or whose path doesn't canonicalize are skipped.
    pub fn as_overrides(&self) -> mast_lint::Overrides {
        let mut out = mast_lint::Overrides::new();
        for (uri, content) in &self.by_uri {
            let Some(path) = uri_to_path(uri) else {
                continue;
            };
            let Ok(canonical) = std::fs::canonicalize(&path) else {
                continue;
            };
            out.insert(canonical.to_string_lossy().into_owned(), content.clone());
        }
        out
    }
}

/// `file://` -> PathBuf; other schemes return None per R5 scope.
pub fn uri_to_path(uri: &Uri) -> Option<PathBuf> {
    let scheme = uri.scheme()?.as_str();
    if scheme != "file" {
        return None;
    }
    let path = uri.path().as_str();
    if path.is_empty() {
        return None;
    }
    Some(PathBuf::from(path))
}
