//! Diagnostic projection (R3) + publishDiagnostics pipeline (R2).

use std::collections::HashMap;
use std::path::Path;

use lsp_server::{Connection, Message, Notification};
use lsp_types::{
    Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity, Location, NumberOrString,
    Position, PublishDiagnosticsParams, Range, Uri,
};
use mast_lint::{Pos, Severity};

use crate::documents::{uri_to_path, OpenDocuments};

/// Run lint with `documents` as overrides; publish per open URI.
pub fn publish_for_all_open(
    connection: &Connection,
    workspace_root: Option<&Path>,
    documents: &OpenDocuments,
) {
    let Some(root) = workspace_root else {
        for uri in documents.uris() {
            publish(connection, uri.clone(), Vec::new());
        }
        return;
    };
    let overrides = documents.as_overrides();
    let results =
        mast_lint::check_with_overrides(root.to_string_lossy().as_ref(), None, Some(&overrides));
    let by_path = group_by_path(&results);
    for uri in documents.uris() {
        publish(connection, uri.clone(), diagnostics_for_uri(uri, &by_path));
    }
}

/// Empty publish so the editor clears stale markers (R2 `didclose_clear`).
pub fn publish_clear(connection: &Connection, uri: Uri) {
    publish(connection, uri, Vec::new());
}

fn group_by_path(results: &[mast_lint::Result]) -> HashMap<String, Vec<&mast_lint::Result>> {
    let mut out: HashMap<String, Vec<&mast_lint::Result>> = HashMap::new();
    for r in results {
        if !r.file.is_empty() {
            out.entry(r.file.clone()).or_default().push(r);
        }
    }
    out
}

fn diagnostics_for_uri(
    uri: &Uri,
    by_path: &HashMap<String, Vec<&mast_lint::Result>>,
) -> Vec<Diagnostic> {
    let Some(path) = uri_to_path(uri) else {
        return Vec::new();
    };
    let Ok(canonical) = std::fs::canonicalize(&path) else {
        return Vec::new();
    };
    by_path
        .get(canonical.to_string_lossy().as_ref())
        .map(|v| v.iter().map(|r| project(uri, r)).collect())
        .unwrap_or_default()
}

/// `Result -> Diagnostic` per R3 `projection_table`. Fix is NOT embedded
/// (R4 handler owns it); tags/data/codeDescription stay absent per R3
/// `no_extension_fields`.
pub fn project(uri: &Uri, r: &mast_lint::Result) -> Diagnostic {
    let mut message = r.message.clone();
    if let Some(h) = r.hint.as_deref().filter(|s| !s.is_empty()) {
        message.push_str("\n\nhint: ");
        message.push_str(h);
    }
    if let Some(e) = r.example.as_deref().filter(|s| !s.is_empty()) {
        message.push_str("\n\nexample:\n");
        message.push_str(e);
    }
    let source = if r.spec_id.is_empty() {
        "mast".to_string()
    } else {
        format!("mast/{}", r.spec_id.as_str())
    };
    let code = (!r.code.is_empty()).then(|| NumberOrString::String(r.code.as_str().to_string()));
    let related_information = (!r.related.is_empty()).then(|| {
        r.related
            .iter()
            .map(|rng| DiagnosticRelatedInformation {
                location: Location {
                    uri: uri.clone(),
                    range: range_of(&rng.start, &rng.end),
                },
                message: String::new(),
            })
            .collect()
    });
    Diagnostic {
        range: range_from_result(r),
        severity: Some(map_severity(r.severity)),
        code,
        code_description: None,
        source: Some(source),
        message,
        related_information,
        tags: None,
        data: None,
    }
}

fn map_severity(s: Severity) -> DiagnosticSeverity {
    match s {
        Severity::Error => DiagnosticSeverity::ERROR,
        Severity::Warning => DiagnosticSeverity::WARNING,
        Severity::Info => DiagnosticSeverity::INFORMATION,
    }
}

/// Span -> Range, falling back to zero-extent at pos (R3 `empty_span_fallback`).
pub(crate) fn range_from_result(r: &mast_lint::Result) -> Range {
    match &r.span {
        Some(s) => range_of(&s.start, &s.end),
        None => {
            let p = position_from_pos(&r.pos);
            Range { start: p, end: p }
        }
    }
}

fn range_of(start: &Pos, end: &Pos) -> Range {
    Range {
        start: position_from_pos(start),
        end: position_from_pos(end),
    }
}

/// 1-indexed lint Pos -> 0-indexed LSP Position.
pub(crate) fn position_from_pos(pos: &Pos) -> Position {
    Position {
        line: (pos.line as u32).saturating_sub(1),
        character: (pos.col as u32).saturating_sub(1),
    }
}

fn publish(connection: &Connection, uri: Uri, diagnostics: Vec<Diagnostic>) {
    let _ = connection.sender.send(Message::Notification(Notification {
        method: "textDocument/publishDiagnostics".to_string(),
        params: serde_json::to_value(&PublishDiagnosticsParams {
            uri,
            diagnostics,
            version: None,
        })
        .unwrap_or(serde_json::Value::Null),
    }));
}
