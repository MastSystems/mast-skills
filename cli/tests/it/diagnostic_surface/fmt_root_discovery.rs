//! `mast lint fmt` with no positional path must discover specs under `--root`.
//!
//! Pre-fix, `run_lint_fmt_inner` built its work list ONLY from positional
//! `paths`. With no positional argument the list was empty, the format loop
//! never ran, and so `--check` exited 0 (a false "clean"), `--write` was a
//! no-op, and `--stdout` printed nothing. That made `mast lint fmt --check
//! --root .` a green-always CI gate even over a non-canonical corpus.
//!
//! The fix discovers spec files under `--root` (default `.`) via the SAME
//! project-aware discovery `mast lint ci` uses (`discover_specs_in_project`,
//! which routes through `index::discover()`), when no positional path is
//! given. These tests pin that behavior so the no-path form cannot silently
//! regress.

use mast_cli::run_lint_fmt_with_root;

const STATELESS: &mast_cli::StatelessExec = &mast_executor::run_in_process_stateless;
use mast_lang_testutil::{write_file, TempProject};

/// A spec whose bytes are NOT in canonical form: extra blank lines and
/// trailing whitespace the formatter will collapse. Parses cleanly so the
/// only finding is the format violation (exit 2), not a parse error.
fn non_canonical(id: &str) -> String {
    format!(
        "lang: mast/2\nspec: {id}\ntitle: {id}\nstatus: draft\nversion: 1\n\n\n\n\
         Rule R1 [pending]\n  Given the system is ready\n  Then it works\n",
        id = id
    )
}

/// A spec already in canonical form (formatter is a fixpoint over it).
fn canonical(id: &str) -> String {
    format!(
        "lang: mast/2\nspec: {id}\ntitle: {id}\nstatus: draft\nversion: 1\n\n\
         Rule R1 [pending]\n  Given the system is ready\n  Then it works\n",
        id = id
    )
}

#[test]
fn check_with_root_no_path_exits_2_and_reports_file() {
    // `mast lint fmt --check --root <dir>` with NO positional path must
    // discover the non-canonical spec under the root, exit 2, and name it.
    let proj = TempProject::new();
    let file_path = write_file(&proj.path, "messy.mspec", &non_canonical("messy"));

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    // args: (paths, write, check_mode, diff_mode, stdout_mode, wrap, root, ..)
    let code = run_lint_fmt_with_root(
        &[], // no positional path
        false,
        true,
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
        code, 2,
        "no-path --check over a non-canonical corpus must exit 2; \
         stdout={stdout} stderr={stderr}"
    );
    assert!(
        stdout.contains(&file_path),
        "the non-canonical file ({file_path}) must be reported; \
         stdout={stdout} stderr={stderr}"
    );
}

#[test]
fn write_then_recheck_with_root_no_path_is_clean() {
    // `--write --root <dir>` (no path) must canonicalize the file; a
    // subsequent `--check --root <dir>` (no path) must then exit 0.
    let proj = TempProject::new();
    let file_path = write_file(&proj.path, "messy.mspec", &non_canonical("messy"));

    // Write pass.
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let write_code = run_lint_fmt_with_root(
        &[],
        true,
        false,
        false,
        false,
        false,
        &proj.path,
        &mut out,
        &mut err,
        STATELESS,
    );
    let werr = String::from_utf8_lossy(&err);
    assert!(
        write_code == 0 || write_code == 2,
        "write pass returns the worst per-file code; stderr={werr}"
    );

    // The on-disk bytes are now canonical.
    let after = std::fs::read_to_string(&file_path).expect("read reformatted file");
    assert_eq!(
        after,
        canonical("messy"),
        "file must be canonical after `lint fmt --write --root <dir>` (no path)"
    );

    // Re-check pass: clean → exit 0.
    let mut out2 = Vec::<u8>::new();
    let mut err2 = Vec::<u8>::new();
    let check_code = run_lint_fmt_with_root(
        &[],
        false,
        true,
        false,
        false,
        false,
        &proj.path,
        &mut out2,
        &mut err2,
        STATELESS,
    );
    let stdout2 = String::from_utf8_lossy(&out2);
    let stderr2 = String::from_utf8_lossy(&err2);
    assert_eq!(
        check_code, 0,
        "re-check over the now-canonical corpus must exit 0; \
         stdout={stdout2} stderr={stderr2}"
    );
}

#[test]
fn check_with_root_no_path_clean_corpus_exits_0() {
    // A clean corpus must still exit 0 under the no-path discovery form.
    let proj = TempProject::new();
    write_file(&proj.path, "clean.mspec", &canonical("clean"));

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_fmt_with_root(
        &[],
        false,
        true,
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
        "no-path --check over a clean corpus must exit 0; \
         stdout={stdout} stderr={stderr}"
    );
}
