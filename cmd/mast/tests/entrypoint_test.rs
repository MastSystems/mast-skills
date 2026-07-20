// Integration tests for R21: cmd/mast entrypoint + clap + ExitCode.
//
// Constraints exercised:
//   exit-code  — std::process::exit receives the same integer as Go's cli.ExitCode mapping
//   help-sections — mast --help contains "Usage", "Commands", and "Options"

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mast"))
}

fn repo_root() -> PathBuf {
    // Dual-resolves across cargo (walks up to the [workspace] root) and bazel
    // (the runfiles tree, where the corpus is mounted via `data`). The runner
    // branching lives in the resolver, not here.
    mast_lang_testutil::workspace_root()
}

// ─── help-sections ────────────────────────────────────────────────────────────

#[test]
fn help_exits_zero() {
    let out = bin().arg("--help").output().expect("run mast --help");
    assert_eq!(out.status.code(), Some(0), "mast --help must exit 0");
}

#[test]
fn help_contains_usage_section() {
    let out = bin().arg("--help").output().expect("run mast --help");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("Usage"),
        "mast --help must contain 'Usage'; got:\n{stdout}"
    );
}

#[test]
fn help_contains_commands_section() {
    let out = bin().arg("--help").output().expect("run mast --help");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("Commands"),
        "mast --help must contain 'Commands'; got:\n{stdout}"
    );
}

#[test]
fn help_contains_options_section() {
    let out = bin().arg("--help").output().expect("run mast --help");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("Options"),
        "mast --help must contain 'Options'; got:\n{stdout}"
    );
}

#[test]
fn help_names_all_r1_subcommands() {
    let out = bin().arg("--help").output().expect("run mast --help");
    let stdout = String::from_utf8_lossy(&out.stdout);
    for sub in &["lint", "spec", "list", "graph", "describe", "agent"] {
        assert!(
            stdout.contains(sub),
            "mast --help missing subcommand '{sub}'; got:\n{stdout}"
        );
    }
    for sub in &["inspect", "query", "init", "hook", "internal"] {
        assert!(
            !stdout.contains(sub),
            "mast --help must not show retired/hidden subcommand '{sub}'; got:\n{stdout}"
        );
    }
}

// ─── exit-code ────────────────────────────────────────────────────────────────

#[test]
fn unknown_subcommand_exits_nonzero() {
    // Clap/cobra both exit 2 for unknown commands; any non-zero satisfies parity.
    let out = bin()
        .arg("no-such-command")
        .output()
        .expect("run mast no-such-command");
    assert_ne!(
        out.status.code(),
        Some(0),
        "mast with unknown subcommand must exit non-zero"
    );
}

#[test]
fn subcommand_help_exits_zero() {
    // Each visible subcommand's --help must exit 0.
    for sub in &["lint", "spec", "list", "graph", "describe", "agent"] {
        let out = bin()
            .args([sub, "--help"])
            .output()
            .unwrap_or_else(|_| panic!("run mast {sub} --help"));
        assert_eq!(out.status.code(), Some(0), "mast {sub} --help must exit 0");
    }
}

// ─── L5: --version flag prints workspace version ─────────────────────────────

/// Reads `[workspace.package].version` from the workspace root `Cargo.toml`.
///
/// Deliberately does NOT use the test crate's own `env!("CARGO_PKG_VERSION")`:
/// under Bazel that env is `0.0.0` for any target lacking a `version` attr
/// (including the test crate itself), so comparing the binary's `--version`
/// against the test crate's env would be a tautology — both `0.0.0`, both
/// "agreeing", and the regression (an unstamped binary) would pass unnoticed.
/// Parsing the source of truth (`//:Cargo.toml`, mounted via `data`) makes the
/// assertion catch a `0.0.0` binary.
fn workspace_version() -> String {
    let cargo_toml = mast_lang_testutil::workspace_root().join("Cargo.toml");
    let text = std::fs::read_to_string(&cargo_toml)
        .unwrap_or_else(|e| panic!("read {}: {e}", cargo_toml.display()));

    // Find the `[workspace.package]` table, then the first `version = "..."`
    // line within it. A line-scan keeps the test dependency-free (no toml crate).
    let mut in_table = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_table = trimmed == "[workspace.package]";
            continue;
        }
        if in_table {
            if let Some(rest) = trimmed.strip_prefix("version") {
                let rest = rest.trim_start().strip_prefix('=').expect("version = ...");
                return rest.trim().trim_matches('"').to_string();
            }
        }
    }
    panic!("no [workspace.package].version in {}", cargo_toml.display());
}

/// L5: `mast --version` must print the workspace version and exit 0. The
/// expected version is parsed from `//:Cargo.toml` at runtime (NOT from the
/// test crate's `env!("CARGO_PKG_VERSION")` — see `workspace_version`), so this
/// FAILS against an unstamped `0.0.0` binary. Pre-fix, the top-level Cli derive
/// was missing `#[command(version)]`; post that fix it printed the version, but
/// under Bazel the binary still reported `0.0.0` until the `mast-cli` library
/// target (which compiles the clap derive) carried a `version` attr.
#[test]
fn version_flag_prints_workspace_version() {
    let out = bin().arg("--version").output().expect("run mast --version");
    assert_eq!(out.status.code(), Some(0), "mast --version must exit 0");
    let stdout = String::from_utf8_lossy(&out.stdout);

    let ws_ver = workspace_version();
    assert_ne!(
        ws_ver, "0.0.0",
        "workspace version must not be 0.0.0 (sanity on the source of truth)"
    );

    let expected = format!("mast {ws_ver}\n");
    assert_eq!(
        stdout, expected,
        "mast --version stdout must be {expected:?}; got {stdout:?} \
         (a 0.0.0 here means the bazel binary is unstamped — set the `version` \
         attr on //cli:mast-cli)"
    );
}

// ─── R6: uniform stdin convention ────────────────────────────────────────────

/// R6 auto_detect: piped stdin (non-TTY) is read as file paths for `list scope`.
/// Pipes `cli/src/lib.rs` via stdin; cli-api-contract targets that file, so it
/// must appear in the scope output.
#[test]
fn r6_list_scope_reads_file_paths_from_piped_stdin() {
    let root = repo_root();
    let mut child = bin()
        .args(["--root", root.to_str().unwrap(), "list", "scope"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mast list scope");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"cli/src/lib.rs\n")
        .ok();
    let out = child.wait_with_output().expect("wait_with_output");
    assert_eq!(
        out.status.code(),
        Some(0),
        "must exit 0; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("cli-api-contract"),
        "scope output must contain cli-api-contract; got:\n{stdout}"
    );
}

/// R6 auto_detect via `--file -`: passing `-` as a --file value reads from stdin.
#[test]
fn r6_list_scope_reads_from_stdin_when_file_dash_given() {
    let root = repo_root();
    let mut child = bin()
        .args([
            "--root",
            root.to_str().unwrap(),
            "list",
            "scope",
            "--file",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mast list scope --file -");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"cli/src/lib.rs\n")
        .ok();
    let out = child.wait_with_output().expect("wait_with_output");
    assert_eq!(
        out.status.code(),
        Some(0),
        "must exit 0; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("cli-api-contract"),
        "scope output must contain cli-api-contract; got:\n{stdout}"
    );
}

/// R6 no_files_from_stdin_flag: `--files-from-stdin` must no longer exist.
/// Clap must reject it with a non-zero exit rather than silently ignoring it.
#[test]
fn r6_files_from_stdin_flag_removed() {
    let root = repo_root();
    let out = bin()
        .args([
            "--root",
            root.to_str().unwrap(),
            "list",
            "scope",
            "--files-from-stdin",
        ])
        .output()
        .expect("run mast list scope --files-from-stdin");
    assert_ne!(
        out.status.code(),
        Some(0),
        "--files-from-stdin must be rejected (flag was removed per R6)"
    );
}

// ─── Phase 2 (ADR-009-A1): purify `mast` — in-process only ──────────────────

/// presentation-layer v3 `read_dispatch` (R1/R8/I4 retired): `mast spec read
/// <id>` executes every read IN-PROCESS and must succeed with NO `mast-server`
/// on PATH. This is the live-bug fix: before Phase 2 the shipped client
/// hard-failed `spec read` with exit 1 ("daemon dispatch not available") when no
/// daemon was present, while `list`/`graph` fell back to in-process — an
/// inconsistency that disappears once there is no client-side dispatch code.
#[test]
fn spec_read_runs_in_process_without_daemon() {
    let proj = mast_lang_testutil::TempProject::new();
    let spec = "spec: demo-spec\ntitle: Demo spec\nstatus: draft\nversion: 1\n\n\
                Rule R1\n  Given a reader\n  Then the spec reads in-process\n";
    mast_lang_testutil::write_file(&proj.path, "demo-spec.mspec", spec);

    // Scrub PATH so no sibling `mast-server` can be auto-started/discovered.
    let out = bin()
        .args(["--root", &proj.path, "spec", "read", "demo-spec"])
        .env("PATH", "")
        .output()
        .expect("run mast spec read demo-spec");

    assert_eq!(
        out.status.code(),
        Some(0),
        "spec read must run in-process and exit 0 with no mast-server present; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("demo-spec") && stdout.contains("Demo spec"),
        "spec read stdout must contain the spec content; got:\n{stdout}"
    );
}

/// cli-api-contract v5 R1 + build-topology v12 R5: the `--endpoint` global flag
/// is removed. clap must reject it as an unknown argument (exit 2).
#[test]
fn endpoint_flag_removed() {
    let out = bin()
        .args(["--endpoint", "http://x/graphql", "list", "specs"])
        .output()
        .expect("run mast --endpoint ... list specs");
    assert_eq!(
        out.status.code(),
        Some(2),
        "--endpoint must be a clap unknown-argument error (exit 2); stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
