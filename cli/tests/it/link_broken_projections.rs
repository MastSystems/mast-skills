//! Regression tests for read projections over a link-broken corpus and for
//! cross-domain endpoint attribution (the two read-projection bugs).
//!
//! Bug 1: `list patterns` must resolve L6 edge endpoints through the same
//! global component registry `mast graph --edge connects` walks — an imported
//! endpoint belongs to its declaring domain, leafness is global, and gravity
//! counts only locally-declared components.
//!
//! Bug 2: when the corpus carries link errors (e.g. an edge naming an
//! undeclared component), the read projections (`graph`, `list
//! components|connections|patterns`) emit a stderr warning, `graph` renders the
//! phantom endpoint as `… (unresolved)`, and no projection counts the phantom
//! as a real component. stdout stays machine-stable; exit code stays 0.
//!
//! These spawn the real `mast` binary (same pattern as
//! `cli_query/cli.rs::run_mast`) because the unified read path injects the
//! in-process GraphQL executor from `cmd/mast` — the library-level
//! `dispatch_for_test` deliberately has no executor.

use mast_lang_testutil::{write_file, TempProject};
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

const TYPES_MTYPES: &str = "lang: march-types/1\nspec: types\ntitle: Edge types\n\
     status: active\nversion: 1\n\nEdgeTypes\n  edge-type Connects\n    via: tcp\n";

const ALPHA_MARCH: &str =
    "lang: march/1\nspec: alpha\ntitle: Alpha\nstatus: active\nversion: 1\n\n\
     component Hub\n\ncomponent Sink\n\n\
     Edges\n  edge e1: Hub -[Connects]-> Sink\n";

/// beta imports alpha's Hub and points Consumer at it plus three local leaves.
const BETA_MARCH_CLEAN: &str =
    "lang: march/1\nspec: beta\ntitle: Beta\nstatus: active\nversion: 1\n\n\
     uses { component:Hub } from alpha\n\n\
     component Consumer\n\ncomponent LeafA\n\ncomponent LeafB\n\ncomponent LeafC\n\n\
     Edges\n  edge e1: Consumer -[Connects]-> Hub\n  \
     edge e2: Consumer -[Connects]-> LeafA\n  \
     edge e3: Consumer -[Connects]-> LeafB\n  \
     edge e4: Consumer -[Connects]-> LeafC\n";

/// Same as [`BETA_MARCH_CLEAN`] plus one dangling edge to the undeclared Ghost.
const BETA_MARCH_GHOST: &str =
    "lang: march/1\nspec: beta\ntitle: Beta\nstatus: active\nversion: 1\n\n\
     uses { component:Hub } from alpha\n\n\
     component Consumer\n\ncomponent LeafA\n\ncomponent LeafB\n\ncomponent LeafC\n\n\
     Edges\n  edge e1: Consumer -[Connects]-> Hub\n  \
     edge e2: Consumer -[Connects]-> LeafA\n  \
     edge e3: Consumer -[Connects]-> LeafB\n  \
     edge e4: Consumer -[Connects]-> LeafC\n  \
     edge e5: Consumer -[Connects]-> Ghost\n";

fn two_domain_corpus(beta: &str) -> TempProject {
    let p = TempProject::new();
    write_file(&p.path, "types.mtypes", TYPES_MTYPES);
    write_file(&p.path, "alpha.march", ALPHA_MARCH);
    write_file(&p.path, "beta.march", beta);
    p
}

const WARNING_PREFIX: &str = "warning: corpus has ";

// ─── Bug 1: global endpoint attribution in `list patterns` ───────────────────

#[test]
fn patterns_attribute_imported_endpoint_to_home_domain() {
    let p = two_domain_corpus(BETA_MARCH_CLEAN);
    let out = run_mast(&["list", "patterns", "--root", &p.path]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    // Hub is declared in alpha and owns an outbound edge there — it must not
    // be reported as a leaf of ANY domain.
    let sink_lines: Vec<&str> = stdout
        .lines()
        .filter(|l| l.starts_with("l6-sink-cluster"))
        .collect();
    for line in &sink_lines {
        assert!(
            !line.contains("Hub"),
            "Hub must not appear in any sink cluster: {line}"
        );
    }
    // beta's own three leaves are still reported.
    let beta_sink = sink_lines
        .iter()
        .find(|l| l.contains("beta:"))
        .expect("beta sink cluster present");
    assert!(
        beta_sink.contains("LeafA, LeafB, LeafC"),
        "beta's sink cluster is exactly its own leaves: {beta_sink}"
    );

    // Gravity counts only locally-declared components: beta declares 4, and
    // the imported Hub must not inflate the total to 5.
    let gravity = stdout
        .lines()
        .find(|l| l.starts_with("component-type-gravity") && l.contains("beta:"))
        .expect("beta gravity line present");
    assert!(
        gravity.contains("4 of 4 components"),
        "beta's gravity total counts only locally-declared components: {gravity}"
    );

    // Clean corpus: no link-error warning.
    assert!(
        !stderr.contains(WARNING_PREFIX),
        "clean corpus must not warn: {stderr}"
    );
}

/// The patterns projection must agree with `graph`: the same corpus where
/// patterns previously claimed Hub was a beta leaf shows Hub's outbound edge
/// via `graph alpha.Hub --edge connects --direction out`.
#[test]
fn patterns_agree_with_graph_on_hub_outbound() {
    let p = two_domain_corpus(BETA_MARCH_CLEAN);
    let out = run_mast(&[
        "graph",
        "alpha.Hub",
        "--edge",
        "connects",
        "--direction",
        "out",
        "--root",
        &p.path,
    ]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        stdout.trim(),
        "alpha.Sink",
        "Hub owns an outbound edge in its declaring domain"
    );
}

// ─── Bug 2: link-broken corpus — warning + phantom exclusion/marking ─────────

#[test]
fn graph_warns_and_marks_unresolved_endpoint_on_link_broken_corpus() {
    let p = two_domain_corpus(BETA_MARCH_GHOST);
    let out = run_mast(&[
        "graph",
        "beta.Consumer",
        "--edge",
        "connects",
        "--direction",
        "out",
        "--root",
        &p.path,
    ]);
    // Exit stays 0 — projections still run on a link-broken corpus.
    assert!(
        out.status.success(),
        "graph exits 0 on a link-broken corpus; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    // stderr warning, stdout untouched by it.
    assert!(
        stderr.contains("link error(s); output may include unresolved endpoints"),
        "graph must warn on stderr: {stderr}"
    );
    assert!(
        !stdout.contains(WARNING_PREFIX),
        "the warning must not leak into stdout: {stdout}"
    );

    // The phantom endpoint is rendered distinguishably; real endpoints are not.
    assert!(
        stdout.contains("beta.Ghost (unresolved)"),
        "the dangling endpoint must be marked: {stdout}"
    );
    assert!(
        stdout.contains("alpha.Hub\n"),
        "resolved endpoints render unmarked: {stdout}"
    );
    assert!(
        !stdout.contains("alpha.Hub (unresolved)") && !stdout.contains("beta.LeafA (unresolved)"),
        "only the phantom is marked: {stdout}"
    );
}

#[test]
fn patterns_warn_and_exclude_phantom_on_link_broken_corpus() {
    let p = two_domain_corpus(BETA_MARCH_GHOST);
    let out = run_mast(&["list", "patterns", "--root", &p.path]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        stderr.contains("link error(s); output may include unresolved endpoints"),
        "list patterns must warn on stderr: {stderr}"
    );
    // Ghost is never counted as a component: not in sink clusters, and the
    // gravity total stays at beta's 4 locally-declared components.
    assert!(
        !stdout.contains("Ghost"),
        "the phantom endpoint must not appear in any pattern: {stdout}"
    );
    let gravity = stdout
        .lines()
        .find(|l| l.starts_with("component-type-gravity") && l.contains("beta:"))
        .expect("beta gravity line present");
    assert!(
        gravity.contains("4 of 4 components"),
        "the phantom must not inflate gravity totals: {gravity}"
    );
}

#[test]
fn list_components_and_connections_warn_on_link_broken_corpus() {
    let p = two_domain_corpus(BETA_MARCH_GHOST);

    let comps = run_mast(&["list", "components", "--root", &p.path]);
    assert!(comps.status.success());
    let comps_out = String::from_utf8_lossy(&comps.stdout);
    let comps_err = String::from_utf8_lossy(&comps.stderr);
    assert!(
        comps_err.contains("link error(s); output may include unresolved endpoints"),
        "list components must warn on stderr: {comps_err}"
    );
    assert!(
        !comps_out.contains("Ghost"),
        "no phantom component row: {comps_out}"
    );

    let conns = run_mast(&["list", "connections", "--root", &p.path]);
    assert!(conns.status.success());
    let conns_err = String::from_utf8_lossy(&conns.stderr);
    assert!(
        conns_err.contains("link error(s); output may include unresolved endpoints"),
        "list connections must warn on stderr: {conns_err}"
    );
}

#[test]
fn clean_corpus_read_projections_stay_silent() {
    let p = two_domain_corpus(BETA_MARCH_CLEAN);
    for args in [
        vec!["list", "patterns", "--root", &p.path],
        vec!["list", "components", "--root", &p.path],
        vec!["list", "connections", "--root", &p.path],
        vec![
            "graph",
            "beta.Consumer",
            "--edge",
            "connects",
            "--root",
            &p.path,
        ],
    ] {
        let out = run_mast(&args);
        assert!(out.status.success(), "{args:?} exits 0");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !stderr.contains(WARNING_PREFIX),
            "{args:?} must not warn on a clean corpus: {stderr}"
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            !stdout.contains("(unresolved)"),
            "{args:?} must not mark anything on a clean corpus: {stdout}"
        );
    }
}
