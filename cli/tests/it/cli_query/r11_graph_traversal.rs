//! R11: graph traversal flags --direction, --depth, --edge; legacy flags retired.

use clap::Parser;
use mast_cli::{run_graph_traverse, run_list_deps, Cli, EdgeKind};
use mast_lang_testutil::{write_file, TempProject};

fn make_corpus() -> TempProject {
    let p = TempProject::new();
    // dep chain: a → b → c (a imports b, b imports c)
    write_file(
        &p.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: draft\nversion: 1\n\nDepends on\n  b >= 1\n",
    );
    write_file(
        &p.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: draft\nversion: 1\n\nDepends on\n  c >= 1\n",
    );
    write_file(
        &p.path,
        "c.mspec",
        "lang: mast/2\nspec: c\ntitle: C\nstatus: draft\nversion: 1\n",
    );
    // extends chain: child extends parent extends grandparent
    write_file(
        &p.path,
        "grandparent.mspec",
        "lang: mast/2\nspec: grandparent\ntitle: GP\nstatus: draft\nversion: 1\n",
    );
    write_file(
        &p.path,
        "parent.mspec",
        "lang: mast/2\nspec: parent\ntitle: P\nstatus: draft\nversion: 1\n\nextends: grandparent >= 1\n",
    );
    write_file(
        &p.path,
        "child.mspec",
        "lang: mast/2\nspec: child\ntitle: C\nstatus: draft\nversion: 1\n\nextends: parent >= 1\n",
    );
    p
}

// ─── edge=deps ────────────────────────────────────────────────────────────────

#[test]
fn graph_deps_out_unbounded() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // a's importees (outbound): b, c (transitive)
    let rc = run_graph_traverse(&p.path, "a", &EdgeKind::Deps, false, 0, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("b"), "expected b in output: {stdout}");
    assert!(stdout.contains("c"), "expected c in output: {stdout}");
}

#[test]
fn graph_deps_out_depth1() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // a's direct importees (depth=1): only b
    let rc = run_graph_traverse(&p.path, "a", &EdgeKind::Deps, false, 1, &mut out, &mut err);
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("b"), "expected b: {stdout}");
    assert!(
        !stdout.contains("c"),
        "c should not appear at depth=1: {stdout}"
    );
}

#[test]
fn graph_deps_in_unbounded() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // c's importers (inbound): b, a (transitive)
    let rc = run_graph_traverse(&p.path, "c", &EdgeKind::Deps, true, 0, &mut out, &mut err);
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("b"), "expected b: {stdout}");
    assert!(stdout.contains("a"), "expected a: {stdout}");
}

#[test]
fn graph_deps_in_depth1() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // c's direct importer (depth=1): only b
    let rc = run_graph_traverse(&p.path, "c", &EdgeKind::Deps, true, 1, &mut out, &mut err);
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("b"), "expected b: {stdout}");
    assert!(
        !stdout.contains("a"),
        "a should not appear at depth=1: {stdout}"
    );
}

// ─── edge=extends ─────────────────────────────────────────────────────────────

#[test]
fn graph_extends_out_descendants() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // grandparent's descendants: parent, child
    let rc = run_graph_traverse(
        &p.path,
        "grandparent",
        &EdgeKind::Extends,
        false,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("parent"), "expected parent: {stdout}");
    assert!(stdout.contains("child"), "expected child: {stdout}");
}

#[test]
fn graph_extends_out_depth1() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // grandparent's direct children (depth=1): only parent
    let rc = run_graph_traverse(
        &p.path,
        "grandparent",
        &EdgeKind::Extends,
        false,
        1,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("parent"), "expected parent: {stdout}");
    assert!(
        !stdout.contains("child"),
        "child should not appear at depth=1: {stdout}"
    );
}

#[test]
fn graph_extends_in_ancestors() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // child's ancestors: parent, grandparent
    let rc = run_graph_traverse(
        &p.path,
        "child",
        &EdgeKind::Extends,
        true,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("parent"), "expected parent: {stdout}");
    assert!(
        stdout.contains("grandparent"),
        "expected grandparent: {stdout}"
    );
}

#[test]
fn graph_extends_in_depth1_ancestors() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // child's ancestors within 1 hop: only parent
    let rc = run_graph_traverse(
        &p.path,
        "child",
        &EdgeKind::Extends,
        true,
        1,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("parent"), "expected parent: {stdout}");
    assert!(
        !stdout.contains("grandparent"),
        "grandparent should not appear at depth=1: {stdout}"
    );
}

// ─── JSON output ──────────────────────────────────────────────────────────────

// ─── error paths ─────────────────────────────────────────────────────────────

#[test]
fn graph_unknown_spec_exits_1() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_graph_traverse(
        &p.path,
        "does-not-exist",
        &EdgeKind::Deps,
        false,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 1);
    assert!(String::from_utf8_lossy(&err).contains("unknown spec"));
}

// ─── list deps ────────────────────────────────────────────────────────────────

#[test]
fn list_deps_all() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_deps(&p.path, "", false, &mut out, &mut err);
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    // a→b and b→c dep edges should appear
    assert!(stdout.contains("a"), "expected a in deps: {stdout}");
    assert!(stdout.contains("b"), "expected b in deps: {stdout}");
}

#[test]
fn list_deps_count() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_deps(&p.path, "", true, &mut out, &mut err);
    assert_eq!(rc, 0);
    let n: usize = String::from_utf8_lossy(&out)
        .trim()
        .parse()
        .expect("integer count");
    assert_eq!(n, 2); // a→b and b→c
}

// ─── no legacy flags (R11 no_legacy_traversal_flags) ─────────────────────────

#[test]
fn no_legacy_transitive_flag() {
    let result = Cli::try_parse_from(["mast", "graph", "a", "--edge", "deps", "--transitive"]);
    assert!(result.is_err(), "graph must reject --transitive");
}

#[test]
fn no_legacy_reverse_flag() {
    let result = Cli::try_parse_from(["mast", "graph", "a", "--edge", "deps", "--reverse"]);
    assert!(result.is_err(), "graph must reject --reverse");
}

#[test]
fn no_legacy_ancestors_flag() {
    let result = Cli::try_parse_from(["mast", "graph", "a", "--edge", "extends", "--ancestors"]);
    assert!(result.is_err(), "graph must reject --ancestors");
}

#[test]
fn no_legacy_descendants_flag() {
    let result = Cli::try_parse_from(["mast", "graph", "a", "--edge", "extends", "--descendants"]);
    assert!(result.is_err(), "graph must reject --descendants");
}

// ─── edge is required ─────────────────────────────────────────────────────────

#[test]
fn edge_flag_is_required() {
    let result = Cli::try_parse_from(["mast", "graph", "some-spec"]);
    assert!(result.is_err(), "graph must require --edge");
}

// ─── direction defaults to out ────────────────────────────────────────────────

#[test]
fn direction_defaults_to_out() {
    let cli = Cli::try_parse_from(["mast", "graph", "a", "--edge", "deps"]).unwrap();
    match cli.command {
        mast_cli::Commands::Graph(args) => {
            assert!(
                matches!(args.direction, mast_cli::Direction::Out),
                "direction must default to Out"
            );
        }
        _ => panic!("expected Commands::Graph"),
    }
}
