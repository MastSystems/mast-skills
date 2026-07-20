#![forbid(unsafe_code)]
//! `mast-server` is a PURE GraphQL daemon (serve-daemon R1/R2, cli-api-contract
//! v5 R26): its closed verb set is exactly `{serve, lsp}`. It MUST NOT parse any
//! corpus verb (`list`, `describe`, `graph`, `spec`, `lint`, …) — those live on
//! the thin `mast` client. This test proves the negative space:
//!
//! * `mast-server list specs` → clap unknown-subcommand error, exit code 2.
//! * `mast-server --help` lists exactly `serve` and `lsp` (no corpus verbs).

use std::process::Command;

fn server_bin() -> std::path::PathBuf {
    mast_lang_testutil::mast_server_binary()
}

#[test]
fn corpus_verb_is_unknown_subcommand() {
    let out = Command::new(server_bin())
        .args(["list", "specs"])
        .output()
        .expect("run mast-server list specs");

    // clap reports an unrecognized subcommand with exit code 2.
    assert_eq!(
        out.status.code(),
        Some(2),
        "`mast-server list specs` must exit 2 (clap unknown subcommand); stdout: {}, stderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("unrecognized subcommand") || stderr.contains("error:"),
        "expected a clap unknown-subcommand error; got stderr: {stderr}"
    );
}

#[test]
fn help_lists_exactly_serve_and_lsp() {
    let out = Command::new(server_bin())
        .arg("--help")
        .output()
        .expect("run mast-server --help");
    assert_eq!(
        out.status.code(),
        Some(0),
        "`mast-server --help` must exit 0; stderr: {}",
        String::from_utf8_lossy(&out.stderr),
    );
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert!(
        stdout.contains("serve"),
        "help must list `serve`; got: {stdout}"
    );
    assert!(
        stdout.contains("lsp"),
        "help must list `lsp`; got: {stdout}"
    );

    // No corpus verbs must leak onto the daemon surface.
    for verb in [
        "list", "describe", "graph", "spec", "lint", "cite", "context",
    ] {
        // Guard against substring false-positives by checking for the verb as a
        // command entry (line beginning with whitespace then the verb).
        let leaked = stdout
            .lines()
            .any(|l| l.trim_start().starts_with(verb) && !l.contains("mast-server"));
        assert!(
            !leaked,
            "corpus verb `{verb}` must not appear on the mast-server surface; got: {stdout}"
        );
    }
}
