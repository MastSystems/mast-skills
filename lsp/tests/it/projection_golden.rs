//! `lsp-adapter` R3 `success.projection_is_mechanical`: hand-built
//! `Result` with every field populated MUST project to a `Diagnostic`
//! whose JSON serialization matches the checked-in golden byte-for-byte.

use lsp_types::Uri;
use mast_lint::{FindingCode, Pos, Range, Result, Severity, SpecId};
use mast_lsp::diagnostics::project;

const GOLDEN_PER_FILE: &str = include_str!("../golden/projection_per_file.json");
const GOLDEN_LINKER: &str = include_str!("../golden/projection_linker.json");

fn uri(s: &str) -> Uri {
    s.parse().expect("uri")
}

/// Per-file finding case: spec_id empty -> source = "mast".
#[test]
fn projection_per_file_matches_golden() {
    let r = Result {
        severity: Severity::Warning,
        code: FindingCode::MissingRequiredField,
        message: "missing required field: lang".to_string(),
        pos: Pos { line: 1, col: 1 },
        file: "/abs/path/foo.mspec".to_string(),
        spec_id: SpecId::default(),
        hint: Some("add the lang header at the top of the file".to_string()),
        example: Some("lang: mast/2".to_string()),
        span: Some(Range {
            start: Pos { line: 1, col: 1 },
            end: Pos { line: 1, col: 4 },
        }),
        related: vec![Range {
            start: Pos { line: 2, col: 1 },
            end: Pos { line: 2, col: 10 },
        }],
        fix: None,
    };
    let diagnostic = project(&uri("file:///abs/path/foo.mspec"), &r);
    let actual = serde_json::to_string_pretty(&diagnostic).expect("serialize");
    assert_eq!(
        actual.trim_end_matches('\n'),
        GOLDEN_PER_FILE.trim_end_matches('\n'),
        "projection drift: regenerate `tests/golden/projection_per_file.json` \
         if and only if `lsp-adapter` R3 `projection_table` is amended."
    );
}

/// Linker finding case: spec_id populated -> source = "mast/<id>".
#[test]
fn projection_linker_matches_golden() {
    let r = Result {
        severity: Severity::Error,
        code: FindingCode::CycleDetected,
        message: "cycle detected in Depends on: foo -> bar -> foo".to_string(),
        pos: Pos { line: 1, col: 1 },
        file: String::new(),
        spec_id: SpecId::new("foo"),
        hint: None,
        example: None,
        span: None,
        related: vec![],
        fix: None,
    };
    let diagnostic = project(&uri("file:///abs/path/foo.mspec"), &r);
    let actual = serde_json::to_string_pretty(&diagnostic).expect("serialize");
    assert_eq!(
        actual.trim_end_matches('\n'),
        GOLDEN_LINKER.trim_end_matches('\n'),
        "projection drift (linker case): regenerate \
         `tests/golden/projection_linker.json` only on intentional R3 amendment."
    );
}
