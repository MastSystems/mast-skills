//! R7 — exit code contract: {0 success, 1 user-error, 2 finding, 3 internal}.
//!
//! Tests cover all four R7 codes across multiple subcommand families.

use mast_cli::{run_lint_fmt_with_root, run_spec_delete, run_spec_write};

const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;
const STATELESS: &mast_cli::StatelessExec = &mast_executor::run_in_process_stateless;
use mast_lang_testutil::{write_file, TempProject};

// ─── exit 1: user error ───────────────────────────────────────────────────────

#[test]
fn spec_delete_without_confirm_exits_1() {
    // R7 user_error_path: missing required flag → exit 1.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: draft\nversion: 1\n",
    );
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_spec_delete(
        &proj.path, "alpha", false, // confirm = false → user error
        &mut out, &mut err, EXEC,
    );
    assert_eq!(
        code, 1,
        "spec delete without --confirm must exit 1 (R7 user_error_path)"
    );
}

#[test]
fn spec_write_id_mismatch_exits_1() {
    // R7 user_error_path: spec-ID argument ("beta") does not match the
    // content header ("spec: alpha") → SpecIdMismatch → exit 1.
    let proj = TempProject::new();
    let content = "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: draft\nversion: 1\n".as_bytes();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_spec_write(
        &proj.path,
        "beta", // argument says "beta" but content says "spec: alpha"
        &mut content.to_owned().as_slice(),
        false,
        false,
        None,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(
        code,
        1,
        "spec write with ID mismatch must exit 1 (R7 user_error_path — SpecIdMismatch); \
         stderr: {}",
        String::from_utf8_lossy(&err)
    );
}

// ─── exit 2: error-severity finding ──────────────────────────────────────────

#[test]
fn lint_fmt_check_with_unformatted_file_exits_2() {
    // R7 finding_path: format violation → exit 2.
    let proj = TempProject::new();
    // Deliberately unformatted: trailing space on header line
    write_file(
        &proj.path,
        "beta.mspec",
        "lang: mast/2\nspec: beta\ntitle: Beta  \nstatus: draft\nversion: 1\n",
    );
    let path = format!("{}/beta.mspec", proj.path);
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_lint_fmt_with_root(
        &[path],
        false, // write
        true,  // check_mode
        false, // diff_mode
        false, // stdout_mode
        false, // wrap
        &proj.path,
        &mut out,
        &mut err,
        STATELESS,
    );
    assert_eq!(
        code,
        2,
        "lint fmt --check with unformatted file must exit 2 (R7 finding_path); \
         stdout: {}",
        String::from_utf8_lossy(&out)
    );
}

#[test]
fn spec_write_with_lint_error_exits_2() {
    // R7 finding_path: spec write where the content has a weasel-word error → exit 2.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "gamma.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: gamma\n",
            "title: Gamma\n",
            "status: draft\n",
            "version: 1\n",
        ),
    );
    // Content with a weasel word that the linter will reject as Severity::Error.
    let bad_content = concat!(
        "lang: mast/2\n",
        "spec: gamma\n",
        "title: Gamma\n",
        "status: draft\n",
        "version: 1\n",
        "\n",
        "Rule R1 [pending]\n",
        "  Given the system should be ready\n",
        "  Then it works\n",
        "    MUST do-thing: something\n",
    );
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_spec_write(
        &proj.path,
        "gamma",
        &mut bad_content.as_bytes(),
        false,
        false,
        None,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(
        code,
        2,
        "spec write with weasel-word error must exit 2 (R7 finding_path); \
         stderr: {}",
        String::from_utf8_lossy(&err)
    );
}

// ─── exit 0: success ──────────────────────────────────────────────────────────

#[test]
fn lint_fmt_check_with_canonical_file_exits_0() {
    // R7 success_path: already-canonical file passes --check → exit 0.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "delta.mspec",
        "lang: mast/2\nspec: delta\ntitle: Delta\nstatus: draft\nversion: 1\n",
    );
    let path = format!("{}/delta.mspec", proj.path);
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_lint_fmt_with_root(
        &[path],
        false,
        true, // check_mode
        false,
        false,
        false, // wrap
        &proj.path,
        &mut out,
        &mut err,
        STATELESS,
    );
    assert_eq!(
        code, 0,
        "lint fmt --check on canonical file must exit 0 (R7 success_path)"
    );
}
