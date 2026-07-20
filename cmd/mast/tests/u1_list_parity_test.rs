//! ADR-009 Lane U / U1 byte-parity tests.
//!
//! Every `list` subcommand except `specs` (U0) is rerouted through the unified
//! GraphQL-query + single-renderer path (`ReadTransport::InProcess` driven by
//! the real `mast_schema` executor injected at the binary entrypoint). These
//! tests assert the NEW in-process GraphQL transport produces output
//! **byte-identical** to the OLD direct-Corpus path (the `mast_cli::run_*`
//! oracle) for the default invocation, `--count`, and each supported filter
//! flag.
//!
//! Two corpora are staged:
//!   - an `.mspec`-only corpus exercising the L7 subcommands (rules, refs,
//!     targets, defines, invariants, deps, extends, cites, symbols, pending);
//!   - the same temp dir additionally carries a `.march` + `.mtypes` so the L6
//!     subcommands (components, connections, domains, edge-types,
//!     component-types) have data.
//!
//! Not covered (still on the direct-Corpus path — see the U1 report):
//!   - `scope` (filesystem file-matching, no GraphQL field),
//!   - `connections --format json` (serde wire shape the projection can't
//!     reproduce byte-for-byte),
//!   - `patterns` / `constitutions`.

use std::process::Command;

use mast_lang_testutil::{write_file, TempProject};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mast"))
}

/// Run the real `mast` binary (unified in-process GraphQL path) for
/// `list <args...>` against `root`, asserting exit 0 and returning stdout.
fn unified(root: &str, args: &[&str]) -> String {
    let mut cmd = bin();
    cmd.args(["--root", root, "list"]);
    cmd.args(args);
    let out = cmd.output().expect("run mast list");
    assert!(
        out.status.success(),
        "mast list {:?} must exit 0; stderr: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("mast stdout is utf8")
}

/// Stage an `.mspec` corpus rich enough to exercise every L7 list facet, plus
/// a `.march` + `.mtypes` pair for the L6 facets.
fn stage(proj: &TempProject) {
    // ── L7 specs ─────────────────────────────────────────────────────────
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
            "Define\n",
            "  greeting: hello\n",
            "  farewell: bye\n",
            "\n",
            "Invariants\n",
            "  alpha stays coherent\n",
            "\n",
            "Reference\n",
            "  $AlphaSym @file=src/alpha.rs#AlphaSym\n",
            "\n",
            "Target\n",
            "  $AlphaImpl @file=src/alpha_impl.rs#AlphaImpl\n",
            "\n",
            "Rule R1 [active]\n",
            "  Given the system is ready\n",
            "  Then it works\n",
            "    MUST do-thing: something happens\n",
            "    MUST also-do: another thing\n",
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
            "extends: alpha\n",
            "\n",
            "Depends on\n",
            "  alpha >= 1\n",
            "\n",
            "Target\n",
            "  $BetaImpl @file=src/beta_impl.rs#BetaImpl\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given a thing\n",
            "  Then another thing\n",
            "    cites: alpha.R1\n",
            "    MUST hold: it holds\n",
        ),
    );

    // ── L6: a domain (.march) + the project vocabulary (.mtypes) ─────────
    write_file(
        &proj.path,
        "demo.march",
        concat!(
            "spec: demo\n",
            "title: Demo domain\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/\n",
            "\n",
            "service Engine\n",
            "  port: start\n",
            "  expose: Engine.start\n",
            "\n",
            "library Helper\n",
            "  port: assist\n",
            "\n",
            "Edges\n",
            "  edge e1: Engine -[Connects]-> Helper @file=src/engine.rs#wire\n",
        ),
    );
    write_file(
        &proj.path,
        "vocab.mtypes",
        concat!(
            "lang: march-types/1\n",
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

// ── L7 oracle wrappers (direct-Corpus path) ──────────────────────────────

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

#[test]
fn list_rules_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "rules text",
        oracle(|o, e| mast_cli::run_query_rules(r, "", "", false, o, e)),
        r,
        &["rules"],
    );
    assert_parity(
        "rules count",
        oracle(|o, e| mast_cli::run_query_rules(r, "", "", true, o, e)),
        r,
        &["rules", "--count"],
    );
    assert_parity(
        "rules --spec alpha",
        oracle(|o, e| mast_cli::run_query_rules(r, "alpha", "", false, o, e)),
        r,
        &["rules", "--spec", "alpha"],
    );
    assert_parity(
        "rules --status active",
        oracle(|o, e| mast_cli::run_query_rules(r, "", "active", false, o, e)),
        r,
        &["rules", "--status", "active"],
    );
    // `--spec` + `--status` are mutually exclusive: the unified path must reject
    // the combo with the same exit code + stderr wording as the direct-Corpus
    // oracle (byte-parity on the error path, not just success).
    assert_rejects_conflict(r, &["rules", "--spec", "alpha", "--status", "active"]);
}

/// Assert the unified binary rejects a mutually-exclusive filter combo exactly
/// like the direct-Corpus path: exit 1 and the `... are mutually exclusive`
/// stderr line.
fn assert_rejects_conflict(root: &str, args: &[&str]) {
    let mut cmd = bin();
    cmd.args(["--root", root, "list"]);
    cmd.args(args);
    let out = cmd.output().expect("run mast list");
    assert_eq!(
        out.status.code(),
        Some(1),
        "{:?} must exit 1 on conflicting filters",
        args
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("are mutually exclusive"),
        "{:?} stderr must report mutual exclusion; got: {}",
        args,
        stderr
    );
}

#[test]
fn list_refs_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "refs text",
        oracle(|o, e| mast_cli::run_query_refs(r, "", "", false, o, e)),
        r,
        &["refs"],
    );
    assert_parity(
        "refs count",
        oracle(|o, e| mast_cli::run_query_refs(r, "", "", true, o, e)),
        r,
        &["refs", "--count"],
    );
    assert_parity(
        "refs --spec alpha",
        oracle(|o, e| mast_cli::run_query_refs(r, "alpha", "", false, o, e)),
        r,
        &["refs", "--spec", "alpha"],
    );
    assert_rejects_conflict(r, &["refs", "--spec", "alpha", "--search", "Alpha"]);
}

#[test]
fn list_targets_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "targets text",
        oracle(|o, e| mast_cli::run_query_targets(r, "", "", false, o, e)),
        r,
        &["targets"],
    );
    assert_parity(
        "targets count",
        oracle(|o, e| mast_cli::run_query_targets(r, "", "", true, o, e)),
        r,
        &["targets", "--count"],
    );
    assert_parity(
        "targets --spec beta",
        oracle(|o, e| mast_cli::run_query_targets(r, "beta", "", false, o, e)),
        r,
        &["targets", "--spec", "beta"],
    );
}

#[test]
fn list_defines_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "defines text",
        oracle(|o, e| mast_cli::run_query_defines(r, "", "", "", false, o, e)),
        r,
        &["defines"],
    );
    assert_parity(
        "defines count",
        oracle(|o, e| mast_cli::run_query_defines(r, "", "", "", true, o, e)),
        r,
        &["defines", "--count"],
    );
    assert_parity(
        "defines --spec alpha",
        oracle(|o, e| mast_cli::run_query_defines(r, "alpha", "", "", false, o, e)),
        r,
        &["defines", "--spec", "alpha"],
    );
}

#[test]
fn list_invariants_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "invariants text",
        oracle(|o, e| mast_cli::run_query_invariants(r, "", false, o, e)),
        r,
        &["invariants"],
    );
    assert_parity(
        "invariants count",
        oracle(|o, e| mast_cli::run_query_invariants(r, "", true, o, e)),
        r,
        &["invariants", "--count"],
    );
}

#[test]
fn list_deps_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "deps text",
        oracle(|o, e| mast_cli::run_list_deps(r, "", false, o, e)),
        r,
        &["deps"],
    );
    assert_parity(
        "deps count",
        oracle(|o, e| mast_cli::run_list_deps(r, "", true, o, e)),
        r,
        &["deps", "--count"],
    );
}

#[test]
fn list_extends_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "extends text",
        oracle(|o, e| mast_cli::run_list_extends(r, "", false, o, e)),
        r,
        &["extends"],
    );
    assert_parity(
        "extends count",
        oracle(|o, e| mast_cli::run_list_extends(r, "", true, o, e)),
        r,
        &["extends", "--count"],
    );
}

#[test]
fn list_cites_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "cites text",
        oracle(|o, e| mast_cli::run_list_cites(r, "", "", false, o, e)),
        r,
        &["cites"],
    );
    assert_parity(
        "cites count",
        oracle(|o, e| mast_cli::run_list_cites(r, "", "", true, o, e)),
        r,
        &["cites", "--count"],
    );
    assert_parity(
        "cites --from beta",
        oracle(|o, e| mast_cli::run_list_cites(r, "beta", "", false, o, e)),
        r,
        &["cites", "--from", "beta"],
    );
    assert_parity(
        "cites --to alpha.R1",
        oracle(|o, e| mast_cli::run_list_cites(r, "", "alpha.R1", false, o, e)),
        r,
        &["cites", "--to", "alpha.R1"],
    );
}

#[test]
fn list_symbols_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    use mast_cli::SymbolKind;
    assert_parity(
        "symbols text",
        oracle(|o, e| mast_cli::run_query_symbols(r, "", "", "", SymbolKind::All, false, o, e)),
        r,
        &["symbols"],
    );
    assert_parity(
        "symbols count",
        oracle(|o, e| mast_cli::run_query_symbols(r, "", "", "", SymbolKind::All, true, o, e)),
        r,
        &["symbols", "--count"],
    );
    assert_parity(
        "symbols --kind ref",
        oracle(|o, e| mast_cli::run_query_symbols(r, "", "", "", SymbolKind::Ref, false, o, e)),
        r,
        &["symbols", "--kind", "ref"],
    );
    assert_parity(
        "symbols --kind target",
        oracle(|o, e| mast_cli::run_query_symbols(r, "", "", "", SymbolKind::Target, false, o, e)),
        r,
        &["symbols", "--kind", "target"],
    );
    assert_parity(
        "symbols --prefix Alpha",
        oracle(|o, e| {
            mast_cli::run_query_symbols(r, "", "Alpha", "", SymbolKind::All, false, o, e)
        }),
        r,
        &["symbols", "--prefix", "Alpha"],
    );
}

#[test]
fn list_pending_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    let ids = vec!["beta".to_string()];
    assert_parity(
        "pending beta",
        oracle(|o, e| mast_cli::run_inspect_pending(r, &ids, false, o, e)),
        r,
        &["pending", "beta"],
    );
    assert_parity(
        "pending beta --count",
        oracle(|o, e| mast_cli::run_inspect_pending(r, &ids, true, o, e)),
        r,
        &["pending", "beta", "--count"],
    );
    // Empty spec-id list: short-circuits to no output / 0 on --count.
    assert_parity(
        "pending (none) --count",
        oracle(|o, e| mast_cli::run_inspect_pending(r, &[], true, o, e)),
        r,
        &["pending", "--count"],
    );
}

// ── L6 subcommands ───────────────────────────────────────────────────────

#[test]
fn list_components_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "components text",
        oracle(|o, e| mast_cli::run_list_components(r, "", None, false, o, e)),
        r,
        &["components"],
    );
    assert_parity(
        "components count",
        oracle(|o, e| mast_cli::run_list_components(r, "", None, true, o, e)),
        r,
        &["components", "--count"],
    );
    assert_parity(
        "components --domain demo",
        oracle(|o, e| mast_cli::run_list_components(r, "demo", None, false, o, e)),
        r,
        &["components", "--domain", "demo"],
    );
    assert_parity(
        "components --type service",
        oracle(|o, e| mast_cli::run_list_components(r, "", Some("service"), false, o, e)),
        r,
        &["components", "--type", "service"],
    );
}

#[test]
fn list_connections_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    use mast_cli::OutputFormat;
    assert_parity(
        "connections text",
        oracle(|o, e| mast_cli::run_list_connections(r, false, &OutputFormat::Text, false, o, e)),
        r,
        &["connections"],
    );
    assert_parity(
        "connections count",
        oracle(|o, e| mast_cli::run_list_connections(r, false, &OutputFormat::Text, true, o, e)),
        r,
        &["connections", "--count"],
    );
    assert_parity(
        "connections --with-debt",
        oracle(|o, e| mast_cli::run_list_connections(r, true, &OutputFormat::Text, false, o, e)),
        r,
        &["connections", "--with-debt"],
    );
}

#[test]
fn list_domains_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "domains text",
        oracle(|o, e| mast_cli::run_list_domains(r, false, o, e)),
        r,
        &["domains"],
    );
    assert_parity(
        "domains count",
        oracle(|o, e| mast_cli::run_list_domains(r, true, o, e)),
        r,
        &["domains", "--count"],
    );
}

#[test]
fn list_edge_types_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "edge-types text",
        oracle(|o, e| mast_cli::run_list_edge_types(r, false, o, e)),
        r,
        &["edge-types"],
    );
    assert_parity(
        "edge-types count",
        oracle(|o, e| mast_cli::run_list_edge_types(r, true, o, e)),
        r,
        &["edge-types", "--count"],
    );
}

#[test]
fn list_component_types_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "component-types text",
        oracle(|o, e| mast_cli::run_list_component_types(r, false, o, e)),
        r,
        &["component-types"],
    );
    assert_parity(
        "component-types count",
        oracle(|o, e| mast_cli::run_list_component_types(r, true, o, e)),
        r,
        &["component-types", "--count"],
    );
}
