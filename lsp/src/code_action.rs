//! `textDocument/codeAction` handler per `lsp-adapter` R4. Eager edits
//! (no resolve phase); one CodeAction per (finding, fix) pair.

use std::collections::HashMap;

use lsp_server::{Request, Response};
use lsp_types::{
    CodeAction, CodeActionKind, CodeActionOrCommand, CodeActionParams, Position, Range, TextEdit,
    Uri, WorkspaceEdit,
};

use crate::diagnostics::{position_from_pos, project, range_from_result};
use crate::documents::uri_to_path;
use crate::session::Session;

pub fn handle(req: Request, session: &Session) -> Response {
    let id = req.id.clone();
    let params = match serde_json::from_value::<CodeActionParams>(req.params) {
        Ok(p) => p,
        Err(e) => return Response::new_err(id, -32602, format!("invalid params: {e}")),
    };
    Response::new_ok(id, build_actions(session, &params))
}

fn build_actions(session: &Session, params: &CodeActionParams) -> Vec<CodeActionOrCommand> {
    let uri = params.text_document.uri.clone();
    let Some(root) = session.workspace_root.as_deref() else {
        return Vec::new();
    };
    let Some(canonical) = canonical_path_for(&uri) else {
        return Vec::new();
    };
    let overrides = session.documents.as_overrides();
    let results =
        mast_lint::check_with_overrides(root.to_string_lossy().as_ref(), None, Some(&overrides));
    let mut out: Vec<CodeActionOrCommand> = Vec::new();
    for r in results.iter().filter(|r| r.file == canonical) {
        if !ranges_intersect(&params.range, &range_from_result(r)) {
            continue;
        }
        let Some(fix) = &r.fix else { continue };
        out.push(CodeActionOrCommand::CodeAction(project_fix(&uri, r, fix)));
    }
    if out.len() == 1 {
        if let CodeActionOrCommand::CodeAction(a) = &mut out[0] {
            a.is_preferred = Some(true);
        }
    }
    out
}

/// CodeAction projection for a single (uri, result, fix) triple per R4
/// `code_action_shape`. Public so tests can exercise the projection
/// without a server.
#[allow(clippy::mutable_key_type)] // WorkspaceEdit.changes is keyed by Uri per LSP wire spec.
pub fn project_fix(uri: &Uri, r: &mast_lint::Result, fix: &mast_lint::Fix) -> CodeAction {
    let mut changes: HashMap<Uri, Vec<TextEdit>> = HashMap::new();
    changes.insert(
        uri.clone(),
        vec![TextEdit {
            range: Range {
                start: position_from_pos(&fix.range.start),
                end: position_from_pos(&fix.range.end),
            },
            new_text: fix.replacement.clone(),
        }],
    );
    CodeAction {
        title: format!("{}: apply fix", r.code.as_str()),
        kind: Some(CodeActionKind::QUICKFIX),
        diagnostics: Some(vec![project(uri, r)]),
        edit: Some(WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: None,
        disabled: None,
        data: None,
    }
}

fn canonical_path_for(uri: &Uri) -> Option<String> {
    std::fs::canonicalize(uri_to_path(uri)?)
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

/// Half-open intersection: `!(a.end < b.start || b.end < a.start)`.
fn ranges_intersect(a: &Range, b: &Range) -> bool {
    !(position_lt(&a.end, &b.start) || position_lt(&b.end, &a.start))
}

fn position_lt(a: &Position, b: &Position) -> bool {
    (a.line, a.character) < (b.line, b.character)
}
