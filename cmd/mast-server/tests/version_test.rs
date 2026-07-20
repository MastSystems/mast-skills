#![forbid(unsafe_code)]
//! Version-stamping guard for the `mast-server` binary (Phase 0, ADR-009-A1).
//!
//! rules_rust leaves `CARGO_PKG_VERSION` at `0.0.0` unless a `version` attr is
//! set on the target compiling the clap `#[command(version)]` derive. The
//! `mast-server` binary links `mast_cli::Cli`, whose derive bakes in the
//! `mast-cli` crate's `CARGO_PKG_VERSION`; if neither `//cli:mast-cli` nor this
//! binary carries the `version` attr, `mast-server --version` reports `0.0.0`.
//!
//! The expected version is parsed from `//:Cargo.toml`
//! (`[workspace.package].version`, mounted via `data`) at runtime rather than
//! the test crate's own `env!("CARGO_PKG_VERSION")` — under Bazel the latter is
//! also `0.0.0`, so comparing them would tautologically pass against an
//! unstamped binary.
//!
//! Phase 3 introduced the dedicated `ServerCli` with `#[command(name =
//! "mast-server")]`, so `mast-server --version` now prints `mast-server <ver>`.
//! This test asserts BOTH the `mast-server` program name AND the workspace
//! version (and that it is not the unstamped `0.0.0`).

use std::process::Command;

/// Reads `[workspace.package].version` from the workspace root `Cargo.toml`
/// (mounted via the test target's `data = ["//:Cargo.toml"]`). Line-scan keeps
/// the test dependency-free (no `toml` crate needed).
fn workspace_version() -> String {
    let cargo_toml = mast_lang_testutil::workspace_root().join("Cargo.toml");
    let text = std::fs::read_to_string(&cargo_toml)
        .unwrap_or_else(|e| panic!("read {}: {e}", cargo_toml.display()));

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

#[test]
fn version_flag_reports_workspace_version() {
    let bin = mast_lang_testutil::mast_server_binary();
    let out = Command::new(&bin)
        .arg("--version")
        .output()
        .unwrap_or_else(|e| panic!("run {} --version: {e}", bin.display()));
    assert_eq!(
        out.status.code(),
        Some(0),
        "mast-server --version must exit 0; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8_lossy(&out.stdout);

    let ws_ver = workspace_version();
    assert_ne!(
        ws_ver, "0.0.0",
        "workspace version must not be 0.0.0 (sanity on the source of truth)"
    );

    assert!(
        stdout.contains(&ws_ver),
        "mast-server --version must contain the workspace version {ws_ver:?}; got {stdout:?}"
    );
    assert!(
        !stdout.contains("0.0.0"),
        "mast-server --version must not be 0.0.0 (unstamped bazel binary); got {stdout:?}"
    );
    // Phase 3: ServerCli sets `name = "mast-server"`, so clap prints the daemon
    // program name (not the shared `mast` token) before the version.
    assert!(
        stdout.contains("mast-server"),
        "mast-server --version must print the `mast-server` program name; got {stdout:?}"
    );
}
