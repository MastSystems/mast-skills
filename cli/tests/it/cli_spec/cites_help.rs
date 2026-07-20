//! Regression tests for cites-arity discoverability in `--help`.
//!
//! The `Cites` clause arity (`<spec>.R<n>` for rules, `<spec>.I<n>.<name>`
//! for invariants, bare `<spec>.I<n>` rejected) must be documented on the
//! help surfaces an author actually consults: `mast spec write --help` and
//! `mast cite --help`. Undocumented arity here burns `spec write` attempts.

use std::process::Command;

fn mast_bin() -> std::path::PathBuf {
    let p = mast_lang_testutil::mast_binary();
    assert!(
        p.exists(),
        "mast binary not at {p:?} -- build with `cargo build`"
    );
    p
}

fn help_stdout(args: &[&str]) -> String {
    let out = Command::new(mast_bin())
        .args(args)
        .output()
        .expect("spawn mast");
    String::from_utf8(out.stdout).expect("help stdout is utf-8")
}

#[test]
fn spec_write_help_documents_cites_arity() {
    let help = help_stdout(&["spec", "write", "--help"]);
    assert!(
        help.contains("Cites my-feature.R1, other-spec.I1.no-dup-writes"),
        "spec write --help must show a Cites example line; got:\n{help}"
    );
    assert!(
        help.contains("`<spec>.R<n>` (a rule) or `<spec>.I<n>.<name>`"),
        "spec write --help must state the two cite-entry forms; got:\n{help}"
    );
    assert!(
        help.contains("a bare `<spec>.I<n>` is rejected"),
        "spec write --help must note that a bare invariant cite is rejected; got:\n{help}"
    );
}

#[test]
fn cite_group_help_documents_cites_arity() {
    let help = help_stdout(&["cite", "--help"]);
    assert!(
        help.contains("Cites my-feature.R1, other-spec.I1.no-dup-writes"),
        "cite --help must show a Cites example line; got:\n{help}"
    );
    assert!(
        help.contains("`<spec>.R<n>` (a rule) or `<spec>.I<n>.<name>`"),
        "cite --help must state the two cite-entry forms; got:\n{help}"
    );
    assert!(
        help.contains("a bare `<spec>.I<n>` is rejected"),
        "cite --help must note that a bare invariant cite is rejected; got:\n{help}"
    );
}
