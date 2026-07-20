//! R8 — --strict escalates warnings to exit 2 on lint check and spec write.
//!
//! R8 constraints:
//!   affects_lint_check: lint check --strict exits 2 if any finding has Warning or Error severity.
//!   affects_spec_write: spec write --lint --strict exits 2 if post-write linker emits any Warning.
//!   no_op_elsewhere: --strict is silently ignored on subcommands where it does not apply.

use mast_cli::{run_lint_check, run_spec_write};

const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;
use mast_lang_testutil::{write_file, TempProject};

fn new_spec_with_no_open_markers(id: &str) -> String {
    // A spec with status=pending and rules but no {open_markers} produces a
    // per-file Warning (NewSpecMissingOpenMarkers) with no Error findings.
    format!(
        "lang: mast/2\nspec: {id}\ntitle: {id}\nstatus: pending\nversion: 1\n\nRule R1 [pending]\n  Given the system is ready\n  Then it works\n    MUST do-thing: something\n",
        id = id
    )
}

// ─── affects_lint_check ───────────────────────────────────────────────────────

#[test]
fn lint_check_strict_escalates_warning_to_exit_2() {
    // R8 affects_lint_check: strict=true and warning-only corpus → exit 2.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        &new_spec_with_no_open_markers("alpha"),
    );

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    // Without strict: warning-only → exit 0
    let code_no_strict = run_lint_check(&proj.path, &[], false, &mut out, &mut err, EXEC);
    assert_eq!(
        code_no_strict,
        0,
        "warning-only corpus without --strict must exit 0; stdout={} stderr={}",
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(&err)
    );

    let mut out2 = Vec::<u8>::new();
    let mut err2 = Vec::<u8>::new();
    // With strict: warning-only → exit 2
    let code_strict = run_lint_check(&proj.path, &[], true, &mut out2, &mut err2, EXEC);
    assert_eq!(
        code_strict,
        2,
        "R8 affects_lint_check: warning-only corpus with --strict must exit 2; \
         stdout={} stderr={}",
        String::from_utf8_lossy(&out2),
        String::from_utf8_lossy(&err2)
    );
}

#[test]
fn lint_check_strict_on_clean_corpus_still_exits_zero() {
    // R8 no_op on clean corpus: strict=true with zero findings → exit 0.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: alpha\n",
            "title: Alpha\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given the system is ready\n",
            "  Then it works\n",
            "    MUST do-thing: something\n",
        ),
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(&proj.path, &[], true, &mut out, &mut err, EXEC);
    assert_eq!(
        code,
        0,
        "R8: strict on a clean corpus must still exit 0; stderr={}",
        String::from_utf8_lossy(&err)
    );
}

// ─── affects_spec_write ───────────────────────────────────────────────────────

#[test]
fn spec_write_lint_strict_escalates_linker_warning_to_exit_2() {
    // R8 affects_spec_write: spec write --lint --strict exits 2 when the
    // post-write linker emits a Warning.
    //
    // The linker's TargetConflict (Warning) fires when two specs share a
    // target file. We write alpha (which already references targets that
    // collide with beta) and verify that:
    //   - without strict: exits 0 (write succeeded; warnings suppressed)
    //   - with strict: exits 2 (write succeeded; warnings surfaced as exit 2)
    //
    // Since constructing a TargetConflict requires two specs with colliding
    // targets, and that's brittle, we use the NewSpecMissingOpenMarkers
    // warning path instead: write a well-formed new-status spec with no
    // open markers so the per-file linker pass sees a Warning.
    //
    // NOTE: spec write's post-write linker is `mast_lint::check` (full
    // corpus scan), not the per-file linter. Per-file warnings are already
    // surfaced before the write. The strict path here is exercised only if
    // the per-file lint yields no errors (allowing the write to proceed).
    let proj = TempProject::new();
    // alpha already exists so spec write can resolve the spec ID.
    write_file(
        &proj.path,
        "alpha.mspec",
        &new_spec_with_no_open_markers("alpha"),
    );

    // Write alpha again through the pipeline with run_link=true so
    // maybe_link fires. The post-write corpus still has the warning.
    let content = new_spec_with_no_open_markers("alpha");
    let mut stdin = content.as_bytes();

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code_no_strict = run_spec_write(
        &proj.path, "alpha", &mut stdin, true, false, None, &mut out, &mut err, EXEC,
    );
    assert_eq!(
        code_no_strict,
        0,
        "spec write --lint without --strict: warning-only linker result must exit 0; \
         stderr={}",
        String::from_utf8_lossy(&err)
    );

    // Re-write for the strict pass (re-stage the content).
    let content2 = new_spec_with_no_open_markers("alpha");
    let mut stdin2 = content2.as_bytes();
    let mut out2 = Vec::<u8>::new();
    let mut err2 = Vec::<u8>::new();
    let code_strict = run_spec_write(
        &proj.path,
        "alpha",
        &mut stdin2,
        true,
        true,
        None,
        &mut out2,
        &mut err2,
        EXEC,
    );
    assert_eq!(
        code_strict,
        2,
        "R8 affects_spec_write: spec write --lint --strict must exit 2 on linker warning; \
         stderr={}",
        String::from_utf8_lossy(&err2)
    );
    // The spec file must still exist (no rollback for warning-only strict path).
    let written_content =
        std::fs::read_to_string(std::path::Path::new(&proj.path).join("alpha.mspec"))
            .expect("alpha.mspec must exist after strict-warning write");
    assert!(
        written_content.contains("spec: alpha"),
        "file retained after strict-warning write (no rollback): {}",
        written_content
    );
}
