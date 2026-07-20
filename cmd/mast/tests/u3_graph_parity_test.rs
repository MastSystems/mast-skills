//! ADR-009 Lane U / U3 byte-parity tests.
//!
//! The `graph` traversal command is rerouted through the unified
//! GraphQL-query plus single-renderer path (`ReadTransport::InProcess` driven
//! by the real `mast_schema` executor injected at the binary entrypoint).
//! These tests assert the NEW in-process GraphQL transport produces output
//! byte-identical to the OLD direct-Corpus path (the
//! `mast_cli::run_graph_traverse` oracle) across edge types, `--direction
//! in|out`, `--depth N`, and the error paths (unknown spec, unknown component,
//! malformed dotted id).
//!
//! Routed (covered here):
//!   - `--edge deps`    (L7 dependency graph: importees / importers)
//!   - `--edge extends` (L7 inheritance graph: descendants / ancestors)
//!   - `--edge cites`   (L7 rule-to-rule citation graph)
//!   - `--edge connects` (L6 component connection walk; the projection emits
//!     `"<domain>/<name>"`, reconciled to the canonical dotted form by the
//!     renderer)
//!
//! Previously deferred, now UNBLOCKED in ADR-009 Lane U / US-C (covered by
//! `cmd/mast/tests/us_c_parity_test.rs::graph_composes_parity`):
//!   - `--edge composes` — a distinct `TraversalEdge::Composes` (backed by
//!     `Corpus::composes_components`) replaced the prior collapse onto
//!     `CONNECTS`, so `component.connected(args:{edge: COMPOSES})` walks the
//!     Composes edge set and reproduces the oracle byte-for-byte.

use std::process::Command;

use mast_cli::EdgeKind;
use mast_lang_testutil::{write_file, TempProject};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mast"))
}

/// Run the real `mast` binary (unified in-process GraphQL path) for
/// `graph <args...>` against `root`, asserting exit 0 and returning stdout.
fn unified(root: &str, args: &[&str]) -> String {
    let mut cmd = bin();
    cmd.args(["--root", root, "graph"]);
    cmd.args(args);
    let out = cmd.output().expect("run mast graph");
    assert!(
        out.status.success(),
        "mast graph {:?} must exit 0; stderr: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("mast stdout is utf8")
}

fn assert_parity(label: &str, oracle: String, root: &str, args: &[&str]) {
    let actual = unified(root, args);
    assert_eq!(
        actual, oracle,
        "{}: in-process GraphQL output must be byte-identical to direct-Corpus\n--- expected (oracle) ---\n{}\n--- actual (unified) ---\n{}",
        label, oracle, actual
    );
}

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

/// Assert the unified binary matches the direct-Corpus oracle on an error path:
/// exit code 1, identical stdout, identical stderr.
fn assert_err_parity<F: FnOnce(&mut Vec<u8>, &mut Vec<u8>) -> i32>(
    root: &str,
    args: &[&str],
    oracle_fn: F,
) {
    let mut oout = Vec::new();
    let mut oerr = Vec::new();
    let ocode = oracle_fn(&mut oout, &mut oerr);
    assert_eq!(ocode, 1, "oracle must exit 1 for {:?}", args);

    let mut cmd = bin();
    cmd.args(["--root", root, "graph"]);
    cmd.args(args);
    let out = cmd.output().expect("run mast graph");
    assert_eq!(
        out.status.code(),
        Some(1),
        "unified must exit 1 for {:?}",
        args
    );
    assert_eq!(out.stdout, oout, "{:?}: stdout must match oracle", args);
    assert_eq!(out.stderr, oerr, "{:?}: stderr must match oracle", args);
}

/// Stage a lint-clean L7 (deps / extends) + L6 (.march connects) corpus rich
/// enough to exercise the `deps`, `extends`, and `connects` graph edges in both
/// directions and at a bounded depth. All L7 specs are `draft` (exempt from the
/// active rule-count requirement), keeping the corpus free of load warnings so
/// the in-process executor (which discards `_issues`) and the direct-Corpus
/// oracle (which prints them) agree on stderr in the error-path tests.
fn stage(proj: &TempProject) {
    // ── L7 dependency chain: a -> b -> c ────────────────────────────────────
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: draft\nversion: 1\n\nDepends on\n  b >= 1\n",
    );
    write_file(
        &proj.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: draft\nversion: 1\n\nDepends on\n  c >= 1\n",
    );
    write_file(
        &proj.path,
        "c.mspec",
        "lang: mast/2\nspec: c\ntitle: C\nstatus: draft\nversion: 1\n",
    );

    // ── L7 inheritance chain: child extends parent extends grandparent ──────
    write_file(
        &proj.path,
        "grandparent.mspec",
        "lang: mast/2\nspec: grandparent\ntitle: GP\nstatus: draft\nversion: 1\n",
    );
    write_file(
        &proj.path,
        "parent.mspec",
        "lang: mast/2\nspec: parent\ntitle: P\nstatus: draft\nversion: 1\n\nextends: grandparent >= 1\n",
    );
    write_file(
        &proj.path,
        "child.mspec",
        "lang: mast/2\nspec: child\ntitle: Ch\nstatus: draft\nversion: 1\n\nextends: parent >= 1\n",
    );

    // ── L6 component connection chain: Payments -> Accounts -> Ledger ───────
    write_file(
        &proj.path,
        "arch.mtypes",
        "lang: march-types/1\nspec: arch-types\ntitle: Edge types\nstatus: active\nversion: 1\n\nEdgeTypes\n  edge-type Connects\n    via: tcp\n",
    );
    write_file(
        &proj.path,
        "arch/billing.march",
        "lang: march/1\nspec: billing\ntitle: Billing\nstatus: active\nversion: 1\n\ncomponent Payments\n  port: http\n\ncomponent Accounts\n  port: http\n\ncomponent Ledger\n  port: http\n\nEdges\n  edge e1: Payments -[Connects]-> Accounts\n  edge e2: Accounts -[Connects]-> Ledger\n",
    );
}

/// Stage a lint-clean citation corpus (`cite-c.R1` -> `cite-a.R1` ->
/// `cite-b.R1`) for the `--edge cites` parity test. The cite specs must be
/// `active` with anchored rules and a `mast.lock` covering every cite, so this
/// stages the anchor source files and then seeds the lock by invoking the real
/// binary's `cite ack --all` — leaving the corpus free of `missing-lock` /
/// `missing-anchor` load warnings.
fn stage_cites(proj: &TempProject) {
    write_file(
        &proj.path,
        "src/cite_b.rs",
        "// cite-b anchor\nfn respond() {}\n",
    );
    write_file(
        &proj.path,
        "src/cite_a.rs",
        "// cite-a anchor\nfn request() {}\n",
    );
    write_file(
        &proj.path,
        "src/cite_c.rs",
        "// cite-c anchor\nfn init() {}\n",
    );
    write_file(
        &proj.path,
        "cite-b.mspec",
        "\
lang: mast/2
spec: cite-b
title: Cite B
status: active
version: 1

Targets
  $BImpl @file=src/cite_b.rs#respond

Rule R1 [active $BImpl]
  Given the system runs
  Then it MUST respond
",
    );
    write_file(
        &proj.path,
        "cite-a.mspec",
        "\
lang: mast/2
spec: cite-a
title: Cite A
status: active
version: 1

Depends on
  cite-b >= 1

Targets
  $AImpl @file=src/cite_a.rs#request

Rule R1 [active $AImpl]
  Cites cite-b.R1
  Given the caller sends a request
  Then it MUST receive a response
",
    );
    write_file(
        &proj.path,
        "cite-c.mspec",
        "\
lang: mast/2
spec: cite-c
title: Cite C
status: active
version: 1

Depends on
  cite-a >= 1

Targets
  $CImpl @file=src/cite_c.rs#init

Rule R1 [active $CImpl]
  Cites cite-a.R1
  Given the outer system starts
  Then it MUST initialize
",
    );
    // Seed the lockfile so the cites are fully resolved (no `missing-lock`).
    let ack = bin()
        .args(["--root", proj.path.as_str(), "cite", "ack", "--all"])
        .output()
        .expect("run mast cite ack --all");
    assert!(
        ack.status.success(),
        "cite ack --all must succeed; stderr: {}",
        String::from_utf8_lossy(&ack.stderr)
    );
}

// ── deps ────────────────────────────────────────────────────────────────────

#[test]
fn graph_deps_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    // outbound unbounded
    assert_parity(
        "deps a out",
        oracle(|o, e| mast_cli::run_graph_traverse(r, "a", &EdgeKind::Deps, false, 0, o, e)),
        r,
        &["a", "--edge", "deps", "--direction", "out"],
    );
    // outbound depth 1
    assert_parity(
        "deps a out depth1",
        oracle(|o, e| mast_cli::run_graph_traverse(r, "a", &EdgeKind::Deps, false, 1, o, e)),
        r,
        &["a", "--edge", "deps", "--direction", "out", "--depth", "1"],
    );
    // inbound unbounded
    assert_parity(
        "deps c in",
        oracle(|o, e| mast_cli::run_graph_traverse(r, "c", &EdgeKind::Deps, true, 0, o, e)),
        r,
        &["c", "--edge", "deps", "--direction", "in"],
    );
    // unknown spec error path
    assert_err_parity(r, &["nope", "--edge", "deps"], |o, e| {
        mast_cli::run_graph_traverse(r, "nope", &EdgeKind::Deps, false, 0, o, e)
    });
}

// ── extends ───────────────────────────────────────────────────────────────────

#[test]
fn graph_extends_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    // descendants (outbound)
    assert_parity(
        "extends grandparent out",
        oracle(|o, e| {
            mast_cli::run_graph_traverse(r, "grandparent", &EdgeKind::Extends, false, 0, o, e)
        }),
        r,
        &["grandparent", "--edge", "extends", "--direction", "out"],
    );
    // ancestors (inbound)
    assert_parity(
        "extends child in",
        oracle(|o, e| mast_cli::run_graph_traverse(r, "child", &EdgeKind::Extends, true, 0, o, e)),
        r,
        &["child", "--edge", "extends", "--direction", "in"],
    );
    // ancestors bounded depth 1
    assert_parity(
        "extends child in depth1",
        oracle(|o, e| mast_cli::run_graph_traverse(r, "child", &EdgeKind::Extends, true, 1, o, e)),
        r,
        &[
            "child",
            "--edge",
            "extends",
            "--direction",
            "in",
            "--depth",
            "1",
        ],
    );
}

// ── cites ─────────────────────────────────────────────────────────────────────

#[test]
fn graph_cites_parity() {
    let proj = TempProject::new();
    stage_cites(&proj);
    let r = proj.path.as_str();
    // outbound citations from cite-c
    assert_parity(
        "cites cite-c out",
        oracle(|o, e| mast_cli::run_graph_traverse(r, "cite-c", &EdgeKind::Cites, false, 0, o, e)),
        r,
        &["cite-c", "--edge", "cites", "--direction", "out"],
    );
    // inbound citations to cite-b
    assert_parity(
        "cites cite-b in",
        oracle(|o, e| mast_cli::run_graph_traverse(r, "cite-b", &EdgeKind::Cites, true, 0, o, e)),
        r,
        &["cite-b", "--edge", "cites", "--direction", "in"],
    );
}

// ── connects (L6 component walk) ──────────────────────────────────────────────

#[test]
fn graph_connects_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    // outbound from Payments: Accounts, Ledger
    assert_parity(
        "connects billing.Payments out",
        oracle(|o, e| {
            mast_cli::run_graph_traverse(r, "billing.Payments", &EdgeKind::Connects, false, 0, o, e)
        }),
        r,
        &[
            "billing.Payments",
            "--edge",
            "connects",
            "--direction",
            "out",
        ],
    );
    // inbound to Ledger: Accounts, Payments
    assert_parity(
        "connects billing.Ledger in",
        oracle(|o, e| {
            mast_cli::run_graph_traverse(r, "billing.Ledger", &EdgeKind::Connects, true, 0, o, e)
        }),
        r,
        &["billing.Ledger", "--edge", "connects", "--direction", "in"],
    );
    // outbound bounded depth 1 from Payments: Accounts only
    assert_parity(
        "connects billing.Payments out depth1",
        oracle(|o, e| {
            mast_cli::run_graph_traverse(r, "billing.Payments", &EdgeKind::Connects, false, 1, o, e)
        }),
        r,
        &[
            "billing.Payments",
            "--edge",
            "connects",
            "--direction",
            "out",
            "--depth",
            "1",
        ],
    );
    // unknown component error path
    assert_err_parity(r, &["billing.Nope", "--edge", "connects"], |o, e| {
        mast_cli::run_graph_traverse(r, "billing.Nope", &EdgeKind::Connects, false, 0, o, e)
    });
    // malformed dotted id error path
    assert_err_parity(r, &["nodot", "--edge", "connects"], |o, e| {
        mast_cli::run_graph_traverse(r, "nodot", &EdgeKind::Connects, false, 0, o, e)
    });
}
