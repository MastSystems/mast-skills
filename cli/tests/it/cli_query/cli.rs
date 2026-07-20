use mast_cli::SymbolKind;

const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;
const STATELESS: &mast_cli::StatelessExec = &mast_executor::run_in_process_stateless;
/// Tests for R19 subcommand-parity and flag-parity.
use mast_cli::{
    run_inspect_pending, run_inspect_scope, run_lint_check, run_lint_ci, run_lint_debug,
    run_lint_fmt_with_root, run_list_extends, run_query_specs, run_query_stats, run_query_symbols,
};
use mast_lang_testutil::{write_file, TempProject};
use std::process::Command;

fn minimal_corpus(proj: &TempProject) {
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
            "    MUST do-thing: something happens\n",
        ),
    );
}

// ─── lint subcommand-parity ───────────────────────────────────────────────────

#[test]
fn lint_check_clean_corpus_exits_zero() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(&proj.path, &[], false, &mut out, &mut err, EXEC);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    assert!(out.is_empty(), "no lint output for clean corpus");
}

/// H3: When no path arguments are given, `lint check` must lint every
/// discovered spec — *not* silently drop per-file findings as if `Some(&[])`
/// (which `mast_lint::check` interprets as "no per-file output"). This test
/// stages a weasel-word spec that *will* produce an error if per-file lint
/// runs; if `run_lint_check` regresses to passing `Some(paths)` for the
/// empty slice, no findings emit and the assertion fails.
#[test]
fn lint_check_with_no_paths_emits_per_file_findings() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "weasel.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: weasel\n",
            "title: Weasel\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given the system should work\n",
            "  Then it does work\n",
        ),
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(&proj.path, &[], false, &mut out, &mut err, EXEC);
    let stdout = String::from_utf8_lossy(&out);
    // R7 finding_path: error-severity finding → exit 2
    assert_eq!(
        code, 2,
        "weasel-word spec must surface as Error (exit 2, R7 finding_path)"
    );
    assert!(
        stdout.contains("weasel"),
        "per-file findings must mention the weasel word; got stdout: {stdout:?}"
    );
}

/// H3 (subset path): when an explicit file path is passed, per-file findings
/// must surface for that file. Distinct from the no-paths case: this exercises
/// the `LintScope::Subset` arm.
#[test]
fn lint_check_with_explicit_path_emits_findings_for_that_file() {
    let proj = TempProject::new();
    let weasel_path = write_file(
        &proj.path,
        "weasel.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: weasel\n",
            "title: Weasel\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given the system should work\n",
            "  Then it does work\n",
        ),
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(
        &proj.path,
        std::slice::from_ref(&weasel_path),
        false,
        &mut out,
        &mut err,
        EXEC,
    );
    let stdout = String::from_utf8_lossy(&out);
    // R7 finding_path: error-severity finding → exit 2
    assert_eq!(
        code, 2,
        "explicit-path lint must surface error (exit 2, R7 finding_path)"
    );
    assert!(
        stdout.contains(&weasel_path) || stdout.contains("weasel"),
        "stdout must mention the explicit file or its findings; got: {stdout:?}"
    );
}

/// M8: `lint check <path>` must resolve mast.toml from the path argument's
/// ancestors, *not* from the current working directory. Pre-fix, the runner
/// always called `mast_config::load(root)` with `root == "."`, so a path
/// argument outside CWD failed with "no mast.toml found starting from <cwd>".
#[test]
fn lint_check_with_path_outside_cwd_finds_ancestor_mast_toml() {
    let proj = TempProject::new();
    let weasel_path = write_file(
        &proj.path,
        "weasel.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: weasel\n",
            "title: Weasel\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given the system should work\n",
            "  Then it does work\n",
        ),
    );
    // Use a directory that has no mast.toml as the "root" — the runner must
    // ignore it and walk from the explicit path argument's dir instead.
    let unrelated = std::env::temp_dir();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(
        &unrelated.to_string_lossy(),
        std::slice::from_ref(&weasel_path),
        false,
        &mut out,
        &mut err,
        EXEC,
    );
    let stdout = String::from_utf8_lossy(&out);
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        !stdout.contains("no mast.toml found") && !stderr.contains("no mast.toml found"),
        "must locate mast.toml via the path arg's ancestors; stdout={stdout:?} stderr={stderr:?}"
    );
    // R7 finding_path: error-severity finding → exit 2
    assert_eq!(
        code, 2,
        "weasel error must still surface (exit 2, R7 finding_path); stdout={stdout:?} stderr={stderr:?}"
    );
}

#[test]
fn lint_fmt_outputs_canonical_text_to_stdout() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let path = std::path::Path::new(&proj.path)
        .join("alpha.mspec")
        .to_string_lossy()
        .into_owned();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_fmt_with_root(
        &[path],
        false,
        false,
        false,
        false,
        false,
        &proj.path,
        &mut out,
        &mut err,
        STATELESS,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("spec: alpha"), "canonical text on stdout");
}

#[test]
fn lint_fmt_check_exits_zero_for_canonical_file() {
    let proj = TempProject::new();
    // Write a pre-formatted canonical spec directly.
    write_file(
        &proj.path,
        "canon.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: canon\n",
            "title: Canon\n",
            "status: draft\n",
            "version: 1\n",
        ),
    );
    let path = std::path::Path::new(&proj.path)
        .join("canon.mspec")
        .to_string_lossy()
        .into_owned();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_fmt_with_root(
        &[path],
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
    assert_eq!(code, 0, "canonical file should exit 0 in --check mode");
}

#[test]
fn lint_ci_clean_exits_zero() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_ci(&proj.path, &mut out, &mut err, EXEC, STATELESS);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
}

/// Discovery anchor: when the user invokes `mast lint ci <ancestor>` or
/// `mast lint fmt --check <ancestor>` from above the project root, the
/// walker MUST anchor on `specs_dir` (resolved via `mast.toml` ancestor
/// walk) instead of recursing through the supplied path. Otherwise large
/// repositories pay tens of thousands of `lstat` syscalls visiting build
/// artifacts (`target/`, `.git/`, etc.) that cannot ever contain specs.
#[test]
fn lint_ci_anchors_on_specs_dir_not_user_path() {
    let proj = TempProject::new();
    // Reconfigure: specs live under specs/, NOT at the project root.
    let toml = std::path::Path::new(&proj.path).join("mast.toml");
    std::fs::write(&toml, "specs_dir = \"specs\"\n").unwrap();
    let specs_dir = std::path::Path::new(&proj.path).join("specs");
    std::fs::create_dir_all(&specs_dir).unwrap();
    write_file(
        specs_dir.to_str().unwrap(),
        "real.mspec",
        "lang: mast/2\nspec: real\ntitle: Real\nstatus: draft\nversion: 1\n",
    );
    // Decoy: a malformed .mspec at the project root that would FAIL parsing
    // if the walker picked it up. If discovery anchors on specs_dir as
    // intended, this file is invisible.
    write_file(&proj.path, "decoy.mspec", "not a real spec\n");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_ci(&proj.path, &mut out, &mut err, EXEC, STATELESS);
    assert_eq!(
        code,
        0,
        "decoy.mspec at project root must not be discovered; stderr: {}",
        String::from_utf8_lossy(&err),
    );
}

#[test]
fn lint_fmt_check_anchors_on_specs_dir_not_user_path() {
    let proj = TempProject::new();
    let toml = std::path::Path::new(&proj.path).join("mast.toml");
    std::fs::write(&toml, "specs_dir = \"specs\"\n").unwrap();
    let specs_dir = std::path::Path::new(&proj.path).join("specs");
    std::fs::create_dir_all(&specs_dir).unwrap();
    // Canonical spec inside specs/.
    write_file(
        specs_dir.to_str().unwrap(),
        "canon.mspec",
        "lang: mast/2\nspec: canon\ntitle: Canon\nstatus: draft\nversion: 1\n",
    );
    // Decoy malformed .mspec at project root; if walker picked it up
    // run_lint_fmt would emit a parse-error finding (exit 2).
    write_file(&proj.path, "decoy.mspec", "not a real spec\n");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_fmt_with_root(
        std::slice::from_ref(&proj.path),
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
    assert_eq!(
        code,
        0,
        "decoy.mspec at project root must not be discovered; stderr: {}",
        String::from_utf8_lossy(&err),
    );
}

#[test]
fn lint_debug_prints_sexp() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let path = std::path::Path::new(&proj.path)
        .join("alpha.mspec")
        .to_string_lossy()
        .into_owned();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_debug(&path, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec_file"),
        "S-expression contains spec_file node"
    );
}

// ─── inspect subcommand-parity ────────────────────────────────────────────────

#[test]
fn inspect_scope_empty_files_returns_empty() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_inspect_scope(&proj.path, &[], false, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    assert!(out.is_empty(), "no scope entries for empty file list");
}

#[test]
fn inspect_pending_lists_new_rules() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_inspect_pending(
        &proj.path,
        &["alpha".to_string()],
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("alpha#R1"),
        "pending output includes alpha#R1"
    );
}

#[test]
fn inspect_pending_no_args_lists_corpus_wide() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    // No positional specs => corpus-wide, matching the default-wide behavior of
    // the other `list` subcommands (no silent-empty footgun).
    let code = run_inspect_pending(&proj.path, &[], false, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("alpha#R1"),
        "bare pending lists every pending rule in the corpus: {stdout}"
    );
}

/// Same corpus-wide default on the shipping surface: the unified
/// `mast list pending` runner (clap → dispatch → GraphQL transport), exercised
/// through the real binary. A bare invocation previously printed nothing and
/// `--count` a hardcoded 0.
#[test]
fn list_pending_no_args_lists_corpus_wide_unified() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let out = run_mast(&["list", "pending", "--root", &proj.path]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("alpha#R1"),
        "bare `list pending` lists every pending rule on the unified path: {stdout}"
    );

    let counted = run_mast(&["list", "pending", "--count", "--root", &proj.path]);
    assert!(
        counted.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&counted.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&counted.stdout).trim(),
        "1",
        "--count reports the corpus-wide pending total, not a hardcoded 0"
    );
}

// ─── R32 parallel-ci coexistence ─────────────────────────────────────────────

#[test]
fn r32_query_specs_deterministic_across_runs() {
    // The parallel-ci diff job diffs both binaries' stdout byte-for-byte.
    // This test guards the precondition: Rust output is stable on repeated
    // calls against the same corpus (required for the diff to be meaningful).
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "beta.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: beta\n",
            "title: Beta\n",
            "status: draft\n",
            "version: 1\n",
        ),
    );
    write_file(
        &proj.path,
        "alpha.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: alpha\n",
            "title: Alpha\n",
            "status: draft\n",
            "version: 1\n",
        ),
    );
    let run = || {
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_query_specs(&proj.path, "", "", "", "", false, &mut out, &mut err);
        (code, out, err)
    };
    let (code1, out1, _) = run();
    let (code2, out2, _) = run();
    assert_eq!(code1, 0);
    assert_eq!(code2, 0);
    assert_eq!(
        out1, out2,
        "query specs output must be identical across runs"
    );
    // Output must be sorted by spec ID so the CI diff is order-stable.
    let text = String::from_utf8_lossy(&out1);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() >= 2, "both specs appear in output");
    let alpha_pos = lines
        .iter()
        .position(|l| l.starts_with("alpha"))
        .expect("alpha in output");
    let beta_pos = lines
        .iter()
        .position(|l| l.starts_with("beta"))
        .expect("beta in output");
    assert!(
        alpha_pos < beta_pos,
        "specs are sorted alphabetically in query output"
    );
}

// ─── R9: uniform --count on all list subcommands ──────────────────────────────

fn extends_corpus(proj: &TempProject) {
    write_file(
        &proj.path,
        "parent.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: parent\n",
            "title: Parent\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Exports\n",
            "  foo\n",
            "\n",
            "Define\n",
            "  foo: bar\n",
        ),
    );
    write_file(
        &proj.path,
        "child.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: child\n",
            "title: Child\n",
            "status: draft\n",
            "version: 1\n",
            "extends: parent\n",
        ),
    );
}

#[test]
fn r9_symbols_count_returns_integer() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "sym.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: sym\n",
            "title: Sym\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "References\n",
            "  $foo @file=src/lib.rs\n",
        ),
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_query_symbols(
        &proj.path,
        "",
        "",
        "",
        SymbolKind::All,
        true,
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert_eq!(stdout.trim(), "1", "symbols --count returns integer count");
}

#[test]
fn r9_pending_count_returns_integer() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_inspect_pending(&proj.path, &["alpha".to_string()], true, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert_eq!(
        stdout.trim(),
        "1",
        "pending --count for alpha returns 1 (one [pending] rule)"
    );
}

#[test]
fn r9_scope_count_returns_integer() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_inspect_scope(&proj.path, &[], true, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert_eq!(stdout.trim(), "0", "scope --count with no files returns 0");
}

#[test]
fn r9_extends_lists_edge() {
    let proj = TempProject::new();
    extends_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_list_extends(&proj.path, "", false, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("child"), "extends output contains child");
    assert!(stdout.contains("parent"), "extends output contains parent");
}

#[test]
fn r9_extends_count_returns_integer() {
    let proj = TempProject::new();
    extends_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_list_extends(&proj.path, "", true, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert_eq!(stdout.trim(), "1", "extends --count returns 1 edge");
}

#[test]
fn r9_extends_count_empty_corpus() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_list_extends(&proj.path, "", true, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert_eq!(
        stdout.trim(),
        "0",
        "extends --count returns 0 when no extends edges"
    );
}

// ─── R10: output shape is invariant across flag combinations ─────────────────

// ─── query text rendering ────────────────────────────────────────────────────

#[test]
fn query_specs_text_format() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_query_specs(&proj.path, "", "", "", "", false, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("alpha"), "text output contains spec ID");
}

#[test]
fn query_stats_text_format_shows_counts() {
    let proj = TempProject::new();
    minimal_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_query_stats(&proj.path, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("specs: 1"), "stats text shows spec count");
    assert!(stdout.contains("rules: 1"), "stats text shows rule count");
}

// ─── M2: text format must escape control chars in rendered titles ────────────
//
// Hostile spec titles can contain ANSI escapes, NUL, or CR. JSON output already
// escapes via serde; text output rendered the raw bytes through `format!("{}", ...)`
// pre-fix, allowing terminal-clearing or line-overwrite attacks.
//
// Each test writes a hostile spec to a temp dir, invokes the `mast` binary's
// `query specs --format text`, and asserts the raw escape sequence is NOT
// present in stdout — it should appear escaped.

fn mast_bin() -> std::path::PathBuf {
    let p = mast_lang_testutil::mast_binary();
    assert!(
        p.exists(),
        "mast binary not at {p:?} — build with `cargo build` (cargo) \
         or declare `data = [\"//cmd/mast:mast\"]` on the rust_test (bazel)"
    );
    p
}

fn run_mast(args: &[&str]) -> std::process::Output {
    Command::new(mast_bin())
        .args(args)
        .output()
        .expect("spawn mast")
}

fn write_hostile_title_spec(proj: &TempProject, hostile_title: &str) {
    // Use writeln directly to avoid any sanitization in the helper.
    let content = format!(
        "lang: mast/2\nspec: hostile\ntitle: {}\nstatus: draft\nversion: 1\n",
        hostile_title
    );
    let path = std::path::Path::new(&proj.path).join("hostile.mspec");
    std::fs::write(&path, content.as_bytes()).expect("write hostile spec");
}

#[test]
fn text_format_escapes_ansi_in_titles() {
    let proj = TempProject::new();
    // ESC (\x1B) [2J [H = clear screen + home cursor.
    write_hostile_title_spec(&proj, "boom\x1b[2J\x1b[Hpwn");
    let out = run_mast(&["list", "specs", "--root", &proj.path]);
    assert!(
        out.status.success(),
        "list specs must succeed; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains('\x1b'),
        "text-format output must not contain raw ESC byte; got bytes: {:?}",
        out.stdout
    );
}

#[test]
fn text_format_escapes_nul() {
    let proj = TempProject::new();
    write_hostile_title_spec(&proj, "before\x00after");
    let out = run_mast(&["list", "specs", "--root", &proj.path]);
    assert!(
        out.status.success(),
        "list specs must succeed; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !out.stdout.contains(&0x00u8),
        "text-format output must not contain raw NUL byte; got bytes: {:?}",
        out.stdout
    );
}

#[test]
fn text_format_escapes_cr() {
    let proj = TempProject::new();
    write_hostile_title_spec(&proj, "first\rOVER");
    let out = run_mast(&["list", "specs", "--root", &proj.path]);
    assert!(
        out.status.success(),
        "list specs must succeed; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !out.stdout.contains(&b'\r'),
        "text-format output must not contain raw CR byte; got bytes: {:?}",
        out.stdout
    );
}

// ── lang-march regression: run_lint_fmt and run_lint_ci dispatch parse on
// file extension so .march and .mtypes inputs roundtrip through the unified
// parser entry, not the legacy mspec-only one (issue #50). ────────────────

#[test]
fn lint_fmt_check_exits_zero_for_canonical_march_file() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "domain-a.march",
        concat!(
            "lang: march/1\n",
            "spec: domain-a\n",
            "title: Domain A fixture\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "component Widget\n",
            "  port: render\n",
        ),
    );
    let path = std::path::Path::new(&proj.path)
        .join("domain-a.march")
        .to_string_lossy()
        .into_owned();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_fmt_with_root(
        &[path],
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
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        !stderr.contains("unexpected token"),
        ".march must not route through mspec parser, stderr: {stderr}"
    );
    assert_eq!(
        code, 0,
        "canonical .march should exit 0 in --check mode, stderr: {stderr}"
    );
}

#[test]
fn lint_fmt_check_exits_zero_for_canonical_mtypes_file() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "vocab.mtypes",
        concat!(
            "lang: march-types/1\n",
            "spec: vocab\n",
            "title: Vocab fixture\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "EdgeTypes\n",
            "  edge-type Connects\n",
            "    transport: tcp\n",
        ),
    );
    let path = std::path::Path::new(&proj.path)
        .join("vocab.mtypes")
        .to_string_lossy()
        .into_owned();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_fmt_with_root(
        &[path],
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
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        !stderr.contains("unexpected token"),
        ".mtypes must not route through mspec parser, stderr: {stderr}"
    );
    assert_eq!(
        code, 0,
        "canonical .mtypes should exit 0 in --check mode, stderr: {stderr}"
    );
}

#[test]
fn lint_ci_clean_with_march_and_mtypes_in_corpus() {
    let proj = TempProject::new();
    // A minimal but valid mixed-kind corpus that exercises the fmt-check
    // dispatch path on all three file kinds in a single invocation.
    write_file(
        &proj.path,
        "alpha.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: alpha\n",
            "title: Alpha\n",
            "status: draft\n",
            "version: 1\n",
        ),
    );
    write_file(
        &proj.path,
        "domain-a.march",
        concat!(
            "lang: march/1\n",
            "spec: domain-a\n",
            "title: Domain A\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "component Widget\n",
            "  port: render\n",
        ),
    );
    write_file(
        &proj.path,
        "vocab.mtypes",
        concat!(
            "lang: march-types/1\n",
            "spec: vocab\n",
            "title: Vocab\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "EdgeTypes\n",
            "  edge-type Connects\n",
            "    transport: tcp\n",
        ),
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_ci(&proj.path, &mut out, &mut err, EXEC, STATELESS);
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        !stderr.contains("unexpected token"),
        "lint ci must dispatch .march/.mtypes through the right parser, stderr: {stderr}"
    );
    assert_eq!(
        code, 0,
        "mixed-kind canonical corpus should exit 0, stderr: {stderr}"
    );
}
