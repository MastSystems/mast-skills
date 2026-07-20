//! diagnostic-surface R2 — `mast lint check <single-file>` exit-code contract.
//!
//! R2 success criteria guarded here:
//!   * `success.regression`: a broken `.mspec` file with a missing `title`
//!     header passed as a single positional argument exits with code 2 and
//!     surfaces at least one `error[missing-required-field]: missing required
//!     field: title` finding
//!     for the named file (per cli-api-contract R7 `exit_finding`). Note:
//!     mast/3 PR6c made `lang:`/`version:` optional, so the still-required
//!     `title:` is the canonical "broken" shape now.
//!   * `success.warning_only`: a `.mspec` file producing only
//!     warning-severity findings (e.g. an `open:` marker) under single-file
//!     invocation exits 0 without `--strict`.
//!
//! Background: prior to PR #71 the per-file routing inside `mast lint check`
//! filtered Result entries by exact path match before the outcome stage saw
//! them, so single-file invocations silently exited 0 even when the named
//! file produced an error finding. These tests pin the regression so the
//! routing cannot revert.

use mast_cli::run_lint_check;

const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;
use mast_lang_testutil::{write_file, TempProject};

/// A `.mspec` file missing the `title` header — the canonical "broken" shape
/// used by R2 `success.regression`. Per-file lint's header-fields validator
/// emits a Severity::Error finding for the missing required field. (mast/3
/// PR6c: `lang:`/`version:` are optional, so `title:` is the broken field.)
fn broken_missing_title(id: &str) -> String {
    format!(
        "lang: mast/2\nspec: {id}\nstatus: draft\nversion: 1\n",
        id = id
    )
}

/// A `.mspec` file that lints clean apart from one warning-severity finding:
/// the `open:` marker inside a rule constraint triggers `OpenMarker` at
/// Severity::Warning. Used by R2 `success.warning_only`.
fn warning_only_with_open_marker(id: &str) -> String {
    format!(
        "lang: mast/2\nspec: {id}\ntitle: {id}\nstatus: pending\nversion: 1\n\n\
         Rule R1 [pending]\n  Given the system is ready\n  Then it works\n    open: undecided detail\n",
        id = id
    )
}

#[test]
fn single_file_with_error_exits_2() {
    // R2 success.regression: a single broken `.mspec` path argument must
    // exit 2 (cli-api-contract R7 `exit_finding`) and surface the error
    // finding for the named file. The pre-PR-#71 bug was a silent exit 0.
    let proj = TempProject::new();
    let file_path = write_file(&proj.path, "broken.mspec", &broken_missing_title("broken"));

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(
        &proj.path,
        std::slice::from_ref(&file_path),
        false, // strict
        &mut out,
        &mut err,
        EXEC,
    );

    let stdout = String::from_utf8_lossy(&out);
    let stderr = String::from_utf8_lossy(&err);
    assert_eq!(
        code, 2,
        "R2 success.regression: single broken `.mspec` must exit 2; \
         stdout={stdout} stderr={stderr}"
    );
    // The finding line is rendered by `render_results_to_outcome` via the
    // text-row pipeline; assert the byte shape required by R2 appears in
    // the captured user-visible output (stdout or stderr — capture both so
    // the test does not pin the channel choice while the diagnostic surface
    // pivot lands).
    let combined = format!("{stdout}{stderr}");
    assert!(
        combined.contains("error[missing-required-field]: missing required field: title"),
        "R2 success.regression: output must contain the \
         `error[missing-required-field]: missing required field: title` finding line; \
         stdout={stdout} stderr={stderr}"
    );
    assert!(
        combined.contains(&file_path),
        "R2 success.regression: the finding must be attributed to the named \
         file ({file_path}); stdout={stdout} stderr={stderr}"
    );
}

#[test]
fn single_file_with_warning_only_exits_0() {
    // R2 success.warning_only: a single-file invocation that produces only
    // warning-severity findings exits 0 without `--strict`, matching the
    // no-path invocation's behavior.
    let proj = TempProject::new();
    let file_path = write_file(
        &proj.path,
        "warning_only.mspec",
        &warning_only_with_open_marker("warning_only"),
    );

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(
        &proj.path,
        std::slice::from_ref(&file_path),
        false, // strict
        &mut out,
        &mut err,
        EXEC,
    );

    assert_eq!(
        code,
        0,
        "R2 success.warning_only: warning-only single-file invocation must \
         exit 0 without --strict; stdout={} stderr={}",
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(&err)
    );
}
