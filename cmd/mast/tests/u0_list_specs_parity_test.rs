//! ADR-009 Lane U / U0 byte-parity test.
//!
//! `mast list specs` is the first read subcommand routed through the unified
//! GraphQL-query + single-renderer path. This test asserts the NEW in-process
//! GraphQL transport (driven by the real `mast_schema` executor injected at the
//! binary entrypoint) produces output **byte-identical** to the OLD
//! direct-Corpus path (`mast_cli::run_query_specs`) for:
//!   - plain text
//!   - `--count`
//!   - `--status active` (filter passthrough)
//!
//! Both paths load the same on-disk corpus. The OLD path is the oracle; the
//! NEW path runs the actual `mast` binary as a subprocess so the entire
//! `run_with_handlers` → `dispatch_list` → `ReadTransport::InProcess`
//! → `render_list_specs` chain is exercised end to end.
//!
//! `--format json` is intentionally not covered: `mast list specs` has no
//! `--format` flag (only `connections`/`patterns`/`constitutions` do), so
//! there is no JSON wire shape to assert here. Noted for U1+.

use std::process::Command;

use mast_lang_testutil::{write_file, TempProject};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mast"))
}

/// Stage a small multi-status corpus so the renderer exercises several
/// `Lifecycle` enum values and free-form titles.
fn stage_corpus(proj: &TempProject) {
    write_file(
        &proj.path,
        "alpha.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: alpha\n",
            "title: Alpha Spec\n",
            "status: active\n",
            "version: 2\n",
            "\n",
            "Rule R1 [active]\n",
            "  Given the system is ready\n",
            "  Then it works\n",
            "    MUST do-thing: something happens\n",
        ),
    );
    write_file(
        &proj.path,
        "beta.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: beta\n",
            "title: Beta Spec\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given a thing\n",
            "  Then another thing\n",
            "    MUST hold: it holds\n",
        ),
    );
}

/// OLD direct-Corpus oracle output for `list specs` (+ optional filters/count).
fn oracle(root: &str, status: &str, count: bool) -> String {
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = mast_cli::run_query_specs(root, status, "", "", "", count, &mut out, &mut err);
    assert_eq!(
        code,
        0,
        "oracle run_query_specs must exit 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    String::from_utf8(out).expect("oracle output is utf8")
}

/// NEW unified in-process path output via the real `mast` binary.
fn unified(root: &str, args: &[&str]) -> String {
    let mut cmd = bin();
    cmd.args(["--root", root, "list", "specs"]);
    cmd.args(args);
    let out = cmd.output().expect("run mast list specs");
    assert!(
        out.status.success(),
        "mast list specs must exit 0; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("mast stdout is utf8")
}

#[test]
fn list_specs_text_byte_identical_in_process_vs_direct_corpus() {
    let proj = TempProject::new();
    stage_corpus(&proj);
    let root = proj.path.as_str();

    let expected = oracle(root, "", false);
    let actual = unified(root, &[]);
    assert_eq!(
        actual, expected,
        "in-process GraphQL text output must be byte-identical to direct-Corpus"
    );
    // Sanity: the staged specs are present.
    assert!(actual.contains("alpha\tAlpha Spec\tstatus=active\tv2\trules=1\n"));
    assert!(actual.contains("beta\tBeta Spec\tstatus=draft\tv1\trules=1\n"));
}

#[test]
fn list_specs_count_byte_identical_in_process_vs_direct_corpus() {
    let proj = TempProject::new();
    stage_corpus(&proj);
    let root = proj.path.as_str();

    let expected = oracle(root, "", true);
    let actual = unified(root, &["--count"]);
    assert_eq!(actual, expected, "--count output must be byte-identical");
    assert_eq!(actual, "2\n");
}

#[test]
fn list_specs_status_filter_byte_identical_in_process_vs_direct_corpus() {
    let proj = TempProject::new();
    stage_corpus(&proj);
    let root = proj.path.as_str();

    let expected = oracle(root, "active", false);
    let actual = unified(root, &["--status", "active"]);
    assert_eq!(
        actual, expected,
        "--status filter output must be byte-identical"
    );
    // Only the active spec survives the filter.
    assert!(actual.contains("alpha\t"));
    assert!(!actual.contains("beta\t"));
}
