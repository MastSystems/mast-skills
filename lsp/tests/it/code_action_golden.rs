//! `lsp-adapter` R4 `code_action_shape`: byte-pinned `CodeAction`
//! projection for a single (uri, result, fix) triple.

use lsp_types::Uri;
use mast_lint::{FindingCode, Fix, Pos, Range, Result, Severity, SpecId};
use mast_lsp::code_action::project_fix;

const GOLDEN: &str = include_str!("../golden/code_action_quickfix.json");

fn uri(s: &str) -> Uri {
    s.parse().expect("uri")
}

#[test]
fn quickfix_shape_matches_golden() {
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
        related: vec![],
        fix: None, // exercised via the explicit `fix` parameter below.
    };
    let fix = Fix {
        range: Range {
            start: Pos { line: 1, col: 1 },
            end: Pos { line: 1, col: 1 },
        },
        replacement: "lang: mast/2\n".to_string(),
    };
    let u = uri("file:///abs/path/foo.mspec");
    let action = project_fix(&u, &r, &fix);
    let actual = serde_json::to_string_pretty(&action).expect("serialize");
    assert_eq!(
        actual.trim_end_matches('\n'),
        GOLDEN.trim_end_matches('\n'),
        "CodeAction drift -- regenerate `tests/golden/code_action_quickfix.json` \
         only on intentional R4 `code_action_shape` amendment."
    );
}
