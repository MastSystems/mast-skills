/// Tests for cli-api-contract#R12:
/// The `agent` namespace exposes exactly `init` (user-facing) and `hook`
/// (hidden subgroup with `read` and `edit`). No top-level `hook` or `init`.
use clap::Parser;
use mast_cli::Cli;
use std::process::Command;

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

// ─── init_user_facing ─────────────────────────────────────────────────────────

/// R12 init_user_facing: `mast --help` must list `agent` as a visible command.
#[test]
fn agent_verb_appears_in_top_level_help() {
    let out = run_mast(&["--help"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("agent"),
        "mast --help must show 'agent'; got:\n{stdout}"
    );
}

/// R12 init_user_facing: `mast agent --help` must list `init` as a visible subcommand.
#[test]
fn init_appears_in_agent_help() {
    let out = run_mast(&["agent", "--help"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("init"),
        "mast agent --help must show 'init'; got:\n{stdout}"
    );
}

/// R12 init_user_facing: `mast agent init` parses without error.
#[test]
fn agent_init_parses() {
    Cli::try_parse_from(["mast", "agent", "init"])
        .expect("mast agent init must parse successfully");
}

/// R12 init_user_facing: `mast agent init --force` is accepted.
#[test]
fn agent_init_force_flag_parses() {
    Cli::try_parse_from(["mast", "agent", "init", "--force"])
        .expect("mast agent init --force must parse");
}

// ─── hook_hidden ──────────────────────────────────────────────────────────────

/// R12 hook_hidden: `agent hook` must NOT appear in `mast agent --help`.
#[test]
fn hook_absent_from_agent_help() {
    let out = run_mast(&["agent", "--help"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("hook"),
        "mast agent --help must NOT show 'hook'; got:\n{stdout}"
    );
}

/// R12 hook_hidden: `agent hook read` and `agent hook edit` must NOT appear
/// in any help output even when --help is passed explicitly to the hook group.
#[test]
fn hook_subcommands_absent_from_hook_help() {
    let out = run_mast(&["agent", "hook", "--help"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    // Both `read` and `edit` are hidden; the --help output must not reveal them.
    assert!(
        !stdout.contains("read"),
        "mast agent hook --help must NOT reveal 'read'; got:\n{stdout}"
    );
    assert!(
        !stdout.contains("edit"),
        "mast agent hook --help must NOT reveal 'edit'; got:\n{stdout}"
    );
}

/// R12 hook_hidden / R6 hook_always_reads: `agent hook read` parses and reads
/// stdin unconditionally (no TTY check) — verified by piping a payload directly.
#[test]
fn agent_hook_read_reads_stdin_unconditionally() {
    // Pass a valid non-.mspec payload. Exit 0 proves stdin was read and the
    // hook ran (TTY detection would have caused it to skip reading).
    let payload = br#"{"tool_input":{"file_path":"src/main.rs"}}"#;
    let mut child = Command::new(mast_bin())
        .args(["agent", "hook", "read"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn mast agent hook read");
    use std::io::Write;
    child.stdin.as_mut().unwrap().write_all(payload).ok();
    let out = child.wait_with_output().expect("wait");
    assert_eq!(
        out.status.code(),
        Some(0),
        "agent hook read with non-.mspec payload must exit 0; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// R12 hook_hidden / R6 hook_always_reads: `agent hook edit` also reads stdin
/// unconditionally and blocks .mspec edits with exit 2.
#[test]
fn agent_hook_edit_reads_stdin_unconditionally() {
    let payload = br#"{"tool_input":{"file_path":"specs/foo.mspec"}}"#;
    let mut child = Command::new(mast_bin())
        .args(["agent", "hook", "edit"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn mast agent hook edit");
    use std::io::Write;
    child.stdin.as_mut().unwrap().write_all(payload).ok();
    let out = child.wait_with_output().expect("wait");
    assert_eq!(
        out.status.code(),
        Some(2),
        "agent hook edit with .mspec payload must exit 2 (blocked); stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ─── no_top_level_hook / no_top_level_init ───────────────────────────────────

/// R12 no_top_level_hook: `mast hook` must not be a valid top-level command.
#[test]
fn hook_not_a_top_level_command() {
    let result = Cli::try_parse_from(["mast", "hook", "read"]);
    assert!(
        result.is_err(),
        "mast hook must not parse — it lives under agent"
    );
}

/// R12 no_top_level_init: `mast init` must not be a valid top-level command.
#[test]
fn init_not_a_top_level_command() {
    let result = Cli::try_parse_from(["mast", "init"]);
    assert!(
        result.is_err(),
        "mast init must not parse — it lives under agent"
    );
}
