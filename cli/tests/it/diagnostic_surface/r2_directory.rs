//! diagnostic-surface R2 — `mast lint check <directory>` exit-code contract.
//!
//! R2 `no_silent_pass` says: *"no shape of the cli_validator_surface
//! (single file, multiple files, directory, or empty path list) MUST
//! silently exit 0 when the underlying check entry produced at least one
//! error finding attributable to a file in scope."*
//!
//! Pre-fix, `mast lint check .` (or any explicit dir path) silently exited
//! 0 with no output even when the dir contained a broken `.mspec` file.
//! The dir arg was passed verbatim to `mast_lint::check`, which filters
//! per-file results by exact path match — no file's path equals `.`, so
//! every error finding was filtered out. This is the dir-form analogue of
//! the single-file bug PR #71 fixed; the fix in `run_lint_check` expands
//! directory paths to their contained spec files before scope construction.
//!
//! These tests pin the fix so the dir form cannot silently regress.

use mast_cli::run_lint_check;

const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;
use mast_lang_testutil::{write_file, TempProject};

// mast/3 PR6c: `lang:`/`version:` are optional, so the "broken" shape omits
// the still-required `title:` field instead.
fn broken_missing_title(id: &str) -> String {
    format!(
        "lang: mast/2\nspec: {id}\nstatus: draft\nversion: 1\n",
        id = id
    )
}

fn warning_only_with_open_marker(id: &str) -> String {
    format!(
        "lang: mast/2\nspec: {id}\ntitle: {id}\nstatus: pending\nversion: 1\n\n\
         Rule R1 [pending]\n  Given the system is ready\n  Then it works\n    open: undecided detail\n",
        id = id
    )
}

#[test]
fn directory_with_error_exits_2() {
    // R2 no_silent_pass: a dir path containing a broken `.mspec` must exit 2
    // and surface the error finding — same as the single-file and no-args
    // shapes.
    let proj = TempProject::new();
    let file_path = write_file(&proj.path, "broken.mspec", &broken_missing_title("broken"));

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(
        &proj.path,
        std::slice::from_ref(&proj.path),
        false,
        &mut out,
        &mut err,
        EXEC,
    );

    let stdout = String::from_utf8_lossy(&out);
    let stderr = String::from_utf8_lossy(&err);
    let combined = format!("{stdout}{stderr}");
    assert_eq!(
        code, 2,
        "R2 no_silent_pass: dir containing broken `.mspec` must exit 2; \
         stdout={stdout} stderr={stderr}"
    );
    assert!(
        combined.contains("error[missing-required-field]: missing required field: title"),
        "R2 no_silent_pass: dir-form output must contain the \
         `error[missing-required-field]: missing required field: title` finding line; \
         stdout={stdout} stderr={stderr}"
    );
    assert!(
        combined.contains(&file_path),
        "R2 no_silent_pass: the finding must be attributed to the broken \
         file ({file_path}); stdout={stdout} stderr={stderr}"
    );
}

#[test]
fn directory_with_warning_only_exits_0() {
    // R2 success.warning_only generalized to the dir form: a dir whose only
    // findings are warning-severity must exit 0 without `--strict`.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "warning_only.mspec",
        &warning_only_with_open_marker("warning_only"),
    );

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(
        &proj.path,
        std::slice::from_ref(&proj.path),
        false,
        &mut out,
        &mut err,
        EXEC,
    );

    assert_eq!(
        code,
        0,
        "R2 success.warning_only (dir form): warning-only dir invocation \
         must exit 0 without --strict; stdout={} stderr={}",
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(&err)
    );
}

#[test]
fn missing_directory_exits_3() {
    // R7 exit_internal: a non-existent path arg must exit 3 with a
    // diagnostic on stderr — matching `run_lint_fmt`'s contract on the
    // same class of failure. Without this, the expansion step could mask
    // typos as silent-pass cases.
    let bogus = "/nonexistent/path/that/should/not/exist".to_string();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(
        ".",
        std::slice::from_ref(&bogus),
        false,
        &mut out,
        &mut err,
        EXEC,
    );

    let stderr = String::from_utf8_lossy(&err);
    assert_eq!(
        code, 3,
        "missing path must exit 3 (R7 exit_internal); stderr={stderr}"
    );
    assert!(
        stderr.contains(&bogus),
        "missing-path stderr must name the offending path ({bogus}); \
         stderr={stderr}"
    );
}

#[test]
fn directory_form_byte_shape_matches_no_args_invocation() {
    // R2 success.regression byte-shape parity: the error-finding lines
    // surfaced by `mast lint check <dir>` must be byte-identical to those
    // surfaced by `mast lint check` (no args) over the same project. Pre-
    // fix, the dir form produced no lines at all; the fix's expansion step
    // routes both shapes through the same `render_results_to_outcome`
    // pipeline so the bytes match.
    let proj = TempProject::new();
    let _ = write_file(&proj.path, "broken.mspec", &broken_missing_title("broken"));

    let (dir_code, dir_out, dir_err) = invoke(&proj.path, std::slice::from_ref(&proj.path));
    let (noargs_code, noargs_out, noargs_err) = invoke(&proj.path, &[]);

    assert_eq!(
        dir_code, noargs_code,
        "exit codes must match: dir={dir_code} noargs={noargs_code}"
    );
    assert_eq!(
        dir_out, noargs_out,
        "stdout must be byte-identical; \
         dir_out={dir_out:?} noargs_out={noargs_out:?}"
    );
    assert_eq!(
        dir_err, noargs_err,
        "stderr must be byte-identical; \
         dir_err={dir_err:?} noargs_err={noargs_err:?}"
    );
}

fn invoke(root: &str, paths: &[String]) -> (i32, String, String) {
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(root, paths, false, &mut out, &mut err, EXEC);
    (
        code,
        String::from_utf8(out).expect("stdout utf8"),
        String::from_utf8(err).expect("stderr utf8"),
    )
}
