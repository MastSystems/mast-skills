//! ADR-009 Lane U / US-A byte-parity tests.
//!
//! US-A closes the deferred subcommands whose data was ALREADY on the GraphQL
//! schema and only needed a CLI-renderer reshape (no schema-crate change). Each
//! test asserts the NEW unified in-process GraphQL transport (the real
//! `mast_schema` executor injected at the binary entrypoint) produces output
//! **byte-identical** to the OLD direct-Corpus path (the `mast_cli::run_*`
//! oracle).
//!
//! Covered (landed in US-A):
//!   - `list connections --format json` (+ `--count`, `--with-debt`)
//!   - `list constitutions` (text AND json, + `--count`)
//!   - `describe governance <domain> --format json`
//!
//! STOPPED (flagged for US-B/C, NOT covered here):
//!   - `list patterns --format json` — the GraphQL `PatternMatch.participants`
//!     field is a lossy flat `Vec<String>` (`schema/src/patterns.rs`), not the
//!     tagged-shape `Participants` union the `Vec<PatternMatch>` serde wire shape
//!     requires. Reproducing the wire shape needs a new SDL field → US-B/C.

use std::process::Command;

use mast_cli::OutputFormat;
use mast_lang_testutil::{write_file, TempProject};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mast"))
}

/// Run the real `mast` binary (unified in-process GraphQL path) for the given
/// top-level args against `root`, asserting exit 0 and returning stdout.
fn unified(root: &str, args: &[&str]) -> String {
    let mut cmd = bin();
    cmd.args(["--root", root]);
    cmd.args(args);
    let out = cmd.output().expect("run mast");
    assert!(
        out.status.success(),
        "mast {:?} must exit 0; stderr: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("mast stdout is utf8")
}

/// Capture the direct-Corpus oracle's stdout, asserting exit 0.
fn oracle<F: FnOnce(&mut Vec<u8>, &mut Vec<u8>) -> i32>(f: F) -> String {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = f(&mut out, &mut err);
    assert_eq!(
        code,
        0,
        "oracle must exit 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    String::from_utf8(out).expect("oracle output is utf8")
}

fn assert_parity(label: &str, expected: String, root: &str, args: &[&str]) {
    let actual = unified(root, args);
    assert_eq!(
        actual, expected,
        "{}: in-process GraphQL output must be byte-identical to direct-Corpus\n--- expected (oracle) ---\n{}\n--- actual (unified) ---\n{}",
        label, expected, actual
    );
}

/// Stage a corpus with a constitution, a governed `.mspec`, a `.march` domain
/// enforcing the constitution (with a non-trivial `certified: R1` / `pending:
/// R2` split), an L6 connection, and the `.mtypes` vocabulary — enough to
/// exercise the three US-A reshapes with real (non-empty) data.
fn stage(proj: &TempProject) {
    write_file(&proj.path, "lang/src/lib.rs", "// core\n");
    write_file(&proj.path, "lang/src/gov.rs", "// gov\n");
    write_file(
        &proj.path,
        "lang/src/engine.rs",
        "// engine\nfn wire() {}\n",
    );

    // Constitution: tier baseline = {R1, R2}.
    write_file(
        &proj.path,
        "gov-baseline.mspec",
        concat!(
            "spec: gov-baseline\n",
            "title: Baseline Governance Constitution\n",
            "status: active\n",
            "version: 1\n",
            "kind: constitution\n",
            "\n",
            "Targets\n",
            "  $GovImpl @file=lang/src/gov.rs\n",
            "\n",
            "Tiers\n",
            "  baseline: R1, R2\n",
            "\n",
            "Rule R1 [active $GovImpl]\n",
            "  Given a spec exists in the corpus\n",
            "  Then it has a non-empty title field\n",
            "\n",
            "Rule R2 [active $GovImpl]\n",
            "  Given a spec exists in the corpus\n",
            "  Then it has a valid status field\n",
        ),
    );

    // A spec governed by the lang domain (Targets inside lang/).
    write_file(
        &proj.path,
        "core.mspec",
        concat!(
            "spec: core\n",
            "title: Core\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $CoreImpl @file=lang/src/lib.rs\n",
            "\n",
            "Rule R1 [active $CoreImpl]\n",
            "  Given the core subsystem loads its configuration\n",
            "  Then it exposes the data plane to consumers\n",
        ),
    );

    // L6 domain enforcing the constitution; certified R1, pending R2.
    write_file(
        &proj.path,
        "lang.march",
        concat!(
            "spec: lang\n",
            "title: Lang Domain\n",
            "status: active\n",
            "version: 1\n",
            "roots: lang/\n",
            "\n",
            "Compliance gov-baseline\n",
            "  enforces: baseline\n",
            "  certified: R1\n",
            "  pending: R2\n",
            "\n",
            "service Engine\n",
            "  port: start\n",
            "  expose: Engine.start\n",
            "\n",
            "library Helper\n",
            "  port: assist\n",
            "\n",
            "Edges\n",
            "  edge e1: Engine -[Connects]-> Helper @file=lang/src/engine.rs#wire\n",
        ),
    );
    write_file(
        &proj.path,
        "vocab.mtypes",
        concat!(
            "spec: vocab\n",
            "title: Demo vocabulary\n",
            "status: active\n",
            "version: 1\n",
            "default-edge-type: Connects\n",
            "\n",
            "EdgeTypes\n",
            "  edge-type Connects\n",
            "    semantics: generic dependency edge\n",
            "\n",
            "ComponentTypes\n",
            "  component-type service\n",
            "    description: long-running daemon\n",
            "  component-type library\n",
            "    description: reusable crate\n",
        ),
    );
}

#[test]
fn list_connections_json_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "connections json",
        oracle(|o, e| mast_cli::run_list_connections(r, false, &OutputFormat::Json, false, o, e)),
        r,
        &["list", "connections", "--format", "json"],
    );
    assert_parity(
        "connections json --count",
        oracle(|o, e| mast_cli::run_list_connections(r, false, &OutputFormat::Json, true, o, e)),
        r,
        &["list", "connections", "--format", "json", "--count"],
    );
    assert_parity(
        "connections json --with-debt",
        oracle(|o, e| mast_cli::run_list_connections(r, true, &OutputFormat::Json, false, o, e)),
        r,
        &["list", "connections", "--format", "json", "--with-debt"],
    );
}

#[test]
fn list_constitutions_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "constitutions text",
        oracle(|o, e| mast_cli::run_list_constitutions(r, &OutputFormat::Text, false, o, e)),
        r,
        &["list", "constitutions"],
    );
    assert_parity(
        "constitutions json",
        oracle(|o, e| mast_cli::run_list_constitutions(r, &OutputFormat::Json, false, o, e)),
        r,
        &["list", "constitutions", "--format", "json"],
    );
    assert_parity(
        "constitutions --count",
        oracle(|o, e| mast_cli::run_list_constitutions(r, &OutputFormat::Text, true, o, e)),
        r,
        &["list", "constitutions", "--count"],
    );
}

#[test]
fn describe_governance_json_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "governance lang (json)",
        oracle(|o, e| mast_cli::run_describe_governance(r, "lang", &OutputFormat::Json, o, e)),
        r,
        &["describe", "governance", "lang", "--format", "json"],
    );
}
