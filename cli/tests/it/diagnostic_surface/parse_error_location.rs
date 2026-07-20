//! `spec write` parse-error rejections must surface the `line N col M` the
//! parser already computes — not collapse to a bare "parse error".
//!
//! Regression guard for the `PipelineError::Parse` Display fix: the parser
//! records `line {n} col {m}: <detail>` per `ParseError`, but the variant used
//! to flatten the whole vec to a locationless `parse error`, forcing agents to
//! hand-bisect rejections. The fix prepends the first error's location while
//! keeping the load-bearing `parse error` prefix so the `finding_path`
//! exit-code classifier (cli-api-contract R7) still returns 2 via `starts_with`.

use mast_cli::run_spec_write;
use mast_lang_testutil::TempProject;

const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;

#[test]
fn spec_write_parse_error_reports_line_and_col() {
    let proj = TempProject::new();

    // A rule with a `Given` but no `Then` is a structural parse error. The
    // parser reports `line N col M: expected "Then", got ""`. The parse runs
    // before corpus load, so this fires regardless of corpus state.
    let body = "spec: pe\ntitle: PE\nstatus: draft\nversion: 1\n\nRule R1\n  Given x\n";
    let mut stdin = body.as_bytes();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();

    let code = run_spec_write(
        &proj.path, "pe", &mut stdin, false, false, None, &mut out, &mut err, EXEC,
    );
    let stderr = String::from_utf8_lossy(&err);

    // Exit 2 (finding_path) must be preserved by the enriched message.
    assert_eq!(
        code, 2,
        "parse error must keep finding-path exit 2; stderr={stderr}"
    );
    // The message must carry the location, not collapse to bare "parse error".
    assert!(
        stderr.contains("parse error: line ") && stderr.contains(" col "),
        "parse error must surface line/col location; got: {stderr}"
    );
}
