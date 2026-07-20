//! Format-drift diagnostics for `mast lint fmt --check` and `mast lint ci`.
//!
//! Bug-1b regression (blind-eval finding): `lint ci` exited 2 on format
//! drift while printing NOTHING about it — the operator saw only unrelated
//! warnings and had to hunt for the non-canonical file. `lint fmt --check`
//! printed the bare filename but not where or how the file diverged.
//!
//! Both paths now emit an `error[fmt-drift]` diagnostic on stderr naming the
//! file, the 1-based line number of the first divergence, the expected
//! (canonical) and actual (on-disk) line, and the `lint fmt --write` fix
//! hint. `--check`'s bare-filename stdout contract is unchanged so scripts
//! consuming the file list keep working.
//!
//! Also pins the Bug-1 end-to-end regression through the CLI seam: a file
//! whose pipe-block lines are short (well under the width budget) — the
//! shape `mast spec write` persists verbatim — must pass the format check
//! now that reflow is split-only.

use mast_cli::{run_lint_ci, run_lint_fmt_with_root};

const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;
const STATELESS: &mast_cli::StatelessExec = &mast_executor::run_in_process_stateless;
use mast_lang_testutil::{write_file, TempProject};

/// Non-canonical: extra blank lines before the rule, which the formatter
/// collapses to one. Parses cleanly, so the only finding is format drift.
/// First divergence is at line 6: canonical has `Rule R1 [pending]` where
/// the raw bytes still have a blank line.
fn non_canonical(id: &str) -> String {
    format!(
        "spec: {id}\ntitle: {id}\nstatus: draft\nversion: 1\n\n\n\n\
         Rule R1 [pending]\n  Given the system is ready\n  Then it works\n",
        id = id
    )
}

/// Canonical file with SHORT pipe-block lines (the Bug-1 repro shape): this
/// is byte-identical to what the bare-format `spec write` pipeline persists.
fn short_pipe_canonical(id: &str) -> String {
    format!(
        "spec: {id}\ntitle: {id}\nstatus: draft\nversion: 1\n\n\
         Define\n  thing:\n    | this is a short line\n    | and another short line\n\n\
         Rule R1 [pending]\n  Given a probe\n  Then it holds\n    MUST body:\n      | short constraint line one\n      | short constraint line two\n",
        id = id
    )
}

#[test]
fn fmt_check_reports_first_divergent_line_on_stderr() {
    let proj = TempProject::new();
    let file_path = write_file(&proj.path, "messy.mspec", &non_canonical("messy"));

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_fmt_with_root(
        &[],
        false,
        true, // --check
        false,
        false,
        false,
        &proj.path,
        &mut out,
        &mut err,
        STATELESS,
    );
    let stdout = String::from_utf8_lossy(&out);
    let stderr = String::from_utf8_lossy(&err);
    assert_eq!(code, 2, "stdout={stdout} stderr={stderr}");
    // stdout contract unchanged: bare filename list.
    assert!(
        stdout.contains(&file_path),
        "stdout keeps the bare file list; stdout={stdout}"
    );
    // stderr names file + line, shows expected/actual, and the fix hint.
    assert!(
        stderr.contains(&format!("{file_path}:6: error[fmt-drift]:")),
        "stderr must carry `file:line: error[fmt-drift]:`; stderr={stderr}"
    );
    assert!(
        stderr.contains("expected: Rule R1 [pending]"),
        "stderr shows the canonical line; stderr={stderr}"
    );
    assert!(
        stderr.contains("actual:   "),
        "stderr shows the on-disk line; stderr={stderr}"
    );
    assert!(
        stderr.contains(&format!("hint: run `mast lint fmt --write {file_path}`")),
        "stderr carries the fix hint; stderr={stderr}"
    );
}

#[test]
fn lint_ci_names_fmt_drift_instead_of_failing_silently() {
    let proj = TempProject::new();
    let file_path = write_file(&proj.path, "messy.mspec", &non_canonical("messy"));

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_ci(&proj.path, &mut out, &mut err, EXEC, STATELESS);
    let stdout = String::from_utf8_lossy(&out);
    let stderr = String::from_utf8_lossy(&err);
    assert_eq!(code, 2, "stdout={stdout} stderr={stderr}");
    assert!(
        stderr.contains(&format!("{file_path}:6: error[fmt-drift]:")),
        "lint ci must name the drifted file and line (pre-fix: silent); stderr={stderr}"
    );
    assert!(
        stderr.contains(&format!("hint: run `mast lint fmt --write {file_path}`")),
        "lint ci drift output carries the fix hint; stderr={stderr}"
    );
}

#[test]
fn short_pipe_lines_pass_fmt_check_end_to_end() {
    // Bug-1 regression at the CLI layer: the verbatim short-pipe-line form
    // (what `spec write` persists) must be check-clean. Pre-fix the check
    // path joined the short lines, so this file was non-canonical forever.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "shortpipe.mspec",
        &short_pipe_canonical("shortpipe"),
    );

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_fmt_with_root(
        &[],
        false,
        true, // --check
        false,
        false,
        false,
        &proj.path,
        &mut out,
        &mut err,
        STATELESS,
    );
    let stdout = String::from_utf8_lossy(&out);
    let stderr = String::from_utf8_lossy(&err);
    assert_eq!(
        code, 0,
        "short-pipe-line canonical file must pass --check; stdout={stdout} stderr={stderr}"
    );
    assert!(
        stderr.is_empty(),
        "no drift diagnostic for a canonical file; stderr={stderr}"
    );
}
