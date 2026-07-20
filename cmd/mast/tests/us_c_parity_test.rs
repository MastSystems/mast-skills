//! ADR-009 Lane U / US-C byte-parity tests.
//!
//! US-C adds new catalog-backed GraphQL fields that close the remaining
//! deferred read subcommands, rerouting them through the unified in-process
//! GraphQL transport (`ReadTransport::InProcess` driven by the real
//! `mast_schema` executor injected at the binary entrypoint):
//!
//!   - `describe domain <id>` — `Domain.imports`/`importers` (cross-domain
//!     `Exposes` walk) make the `imports:`/`importers:` lines reproducible.
//!   - `describe constitution <id>` — `Constitution.enforcingDomains`
//!     (`[DomainComplianceEntry!]!`) + `unenforcedDomains` supply the per-domain
//!     compliance table and the unenforced count (text + json).
//!   - `graph <c> --edge composes` — a distinct `TraversalEdge::Composes`
//!     (backed by `Corpus::composes_components`) un-collapses the prior fold
//!     onto `CONNECTS`.
//!   - `describe cited-by <spec> I<n>.name` — `Invariant.citedBy` (the new
//!     `InvariantCitedBy` catalog entry) reproduces the invariant cite-ref form.
//!
//! Each test asserts the NEW in-process GraphQL transport produces output
//! **byte-identical** to the OLD direct-Corpus path (the `mast_cli::run_*`
//! oracle), for text, `--format json`, and the error path where applicable.
//!
//! STOPPED → NOT covered here (stays on the direct-Corpus path):
//!   - `list patterns --format json` — reproducing the lossless
//!     `#[serde(tag = "shape")]` `Participants` tagged union byte-for-byte
//!     needs a faithful 17-variant GraphQL union (heterogeneous fields, tuple
//!     arrays, bare-float `Confidence`), a data-model-sized surface beyond a
//!     single catalog entry + field.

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

fn assert_parity(label: &str, oracle: String, root: &str, args: &[&str]) {
    let actual = unified(root, args);
    assert_eq!(
        actual, oracle,
        "{}: in-process GraphQL output must be byte-identical to direct-Corpus\n\
         --- expected (oracle) ---\n{}\n--- actual (unified) ---\n{}",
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

// ── Item 1: describe domain — over the project's own corpus ───────────────────

#[test]
fn describe_domain_parity() {
    // Run against the project's own specs (`.`) so every real domain — incl.
    // any with cross-domain `Exposes` edges — exercises the imports/importers
    // catalog walks. Parity holds field-for-field with the direct oracle.
    let root = ".";
    let list = unified(root, &["list", "domains"]);
    let domain_ids: Vec<&str> = list.lines().filter_map(|l| l.split('\t').next()).collect();
    assert!(
        !domain_ids.is_empty(),
        "project must declare at least one domain"
    );
    // Bound the per-domain loop: each invocation reloads the full corpus; the
    // imports/importers renderer is uniform, so a prefix suffices.
    for id in domain_ids.iter().take(6) {
        let id = *id;
        assert_parity(
            &format!("domain {id}"),
            oracle(|o, e| mast_cli::run_describe_domain(root, id, o, e)),
            root,
            &["describe", "domain", id],
        );
    }
    // Unknown domain: exit 1 + matching stderr.
    let mut oout = Vec::new();
    let mut oerr = Vec::new();
    let ocode = mast_cli::run_describe_domain(root, "no-such-domain", &mut oout, &mut oerr);
    assert_eq!(ocode, 1, "oracle must exit 1 on unknown domain");
    let out = bin()
        .args(["--root", root, "describe", "domain", "no-such-domain"])
        .output()
        .expect("run mast describe domain");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, oout, "unknown-domain stdout must match oracle");
    assert_eq!(out.stderr, oerr, "unknown-domain stderr must match oracle");
}

// ── Item 2: describe constitution — over the project's own corpus ─────────────

#[test]
fn describe_constitution_parity() {
    let root = ".";
    let list = unified(root, &["list", "constitutions"]);
    // `list constitutions` text shape: first column (tab-separated) is the id,
    // skipping the header row (`CONSTITUTION\t...`).
    let ids: Vec<&str> = list
        .lines()
        .filter_map(|l| l.split('\t').next())
        .filter(|id| *id != "CONSTITUTION")
        .collect();
    assert!(
        !ids.is_empty(),
        "project must declare at least one constitution"
    );
    for id in ids {
        assert_parity(
            &format!("constitution {id} (text)"),
            oracle(|o, e| mast_cli::run_describe_constitution(root, id, &OutputFormat::Text, o, e)),
            root,
            &["describe", "constitution", id],
        );
        assert_parity(
            &format!("constitution {id} (json)"),
            oracle(|o, e| mast_cli::run_describe_constitution(root, id, &OutputFormat::Json, o, e)),
            root,
            &["describe", "constitution", id, "--format", "json"],
        );
    }
    // Unknown constitution: exit 1 + matching stderr.
    let mut oout = Vec::new();
    let mut oerr = Vec::new();
    let ocode = mast_cli::run_describe_constitution(
        root,
        "no-such-constitution",
        &OutputFormat::Text,
        &mut oout,
        &mut oerr,
    );
    assert_eq!(ocode, 1, "oracle must exit 1 on unknown constitution");
    let out = bin()
        .args([
            "--root",
            root,
            "describe",
            "constitution",
            "no-such-constitution",
        ])
        .output()
        .expect("run mast describe constitution");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        out.stdout, oout,
        "unknown-constitution stdout must match oracle"
    );
    assert_eq!(
        out.stderr, oerr,
        "unknown-constitution stderr must match oracle"
    );
}

// ── Item 3: graph --edge composes — over the project's own corpus ─────────────

#[test]
fn graph_composes_parity() {
    // Walk `composes` from every component in the project's domains. The
    // direct oracle is `mast_cli::run_graph_traverse` with `EdgeKind::Composes`.
    let root = ".";
    let comps = unified(root, &["list", "components"]);
    // `list components` text shape: `{domain}\t{name}\t...`.
    let dotted: Vec<String> = comps
        .lines()
        .filter_map(|l| {
            let mut cols = l.split('\t');
            let domain = cols.next()?;
            let name = cols.next()?;
            Some(format!("{domain}.{name}"))
        })
        .collect();
    assert!(
        !dotted.is_empty(),
        "project must declare at least one component"
    );
    // Sample a bounded prefix — each invocation reloads the full corpus, and
    // the composes-walk renderer is identical across components, so a handful
    // exercises the unified path (incl. empty-result rows) without N full
    // corpus loads.
    for c in dotted.iter().take(8) {
        // out direction, unbounded.
        let oracle_out = oracle(|o, e| {
            mast_cli::run_graph_traverse(root, c, &mast_cli::EdgeKind::Composes, false, 0, o, e)
        });
        assert_parity(
            &format!("graph {c} --edge composes --direction out"),
            oracle_out,
            root,
            &["graph", c, "--edge", "composes", "--direction", "out"],
        );
    }
    // Unknown component: exit 1 + matching stderr.
    let mut oout = Vec::new();
    let mut oerr = Vec::new();
    let ocode = mast_cli::run_graph_traverse(
        root,
        "no-domain.no-comp",
        &mast_cli::EdgeKind::Composes,
        false,
        0,
        &mut oout,
        &mut oerr,
    );
    assert_eq!(ocode, 1, "oracle must exit 1 on unknown component");
    let out = bin()
        .args([
            "--root",
            root,
            "graph",
            "no-domain.no-comp",
            "--edge",
            "composes",
        ])
        .output()
        .expect("run mast graph composes");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        out.stderr, oerr,
        "unknown-component stderr must match oracle"
    );
}

// ── Item 4: describe cited-by <spec> I<n>.name — synthetic invariant cite ─────

/// Stage a corpus where `a.R5` cites the invariant `b.I1.zero-deps`, so the
/// invariant cited-by index has a non-empty entry to reproduce.
fn stage_invariant_cite(proj: &TempProject) {
    write_file(&proj.path, "lang/src/b.rs", "// b\n");
    write_file(&proj.path, "lang/src/a.rs", "// a\n");

    write_file(
        &proj.path,
        "b.mspec",
        concat!(
            "spec: b\n",
            "title: B Spec\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $BImpl @file=lang/src/b.rs\n",
            "\n",
            "Invariant I1.zero-deps [active]\n",
            "  the store carries zero third-party dependencies\n",
            "\n",
            "Rule R1 [active $BImpl]\n",
            "  Given a base condition holds in the system\n",
            "  Then a documented outcome follows from it\n",
        ),
    );

    write_file(
        &proj.path,
        "a.mspec",
        concat!(
            "spec: a\n",
            "title: A Spec\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $AImpl @file=lang/src/a.rs\n",
            "\n",
            "Depends on\n",
            "  b >= 1\n",
            "\n",
            "Rule R5 [active $AImpl]\n",
            "  Cites b.I1.zero-deps\n",
            "  Given a citer condition holds in the system\n",
            "  Then a documented outcome follows from it\n",
        ),
    );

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

#[test]
fn describe_cited_by_invariant_ref_parity() {
    let proj = TempProject::new();
    stage_invariant_cite(&proj);
    let r = proj.path.as_str();
    // b.I1.zero-deps is cited by a.R5 (invariant form).
    assert_parity(
        "cited-by b I1.zero-deps (text)",
        oracle(|o, e| {
            mast_cli::run_describe_cited_by_ref(r, "b", "I1.zero-deps", &OutputFormat::Text, o, e)
        }),
        r,
        &["describe", "cited-by", "b", "I1.zero-deps"],
    );
    assert_parity(
        "cited-by b I1.zero-deps (json)",
        oracle(|o, e| {
            mast_cli::run_describe_cited_by_ref(r, "b", "I1.zero-deps", &OutputFormat::Json, o, e)
        }),
        r,
        &[
            "describe",
            "cited-by",
            "b",
            "I1.zero-deps",
            "--format",
            "json",
        ],
    );
    // An unknown invariant name yields an empty cite set (exit 0) on both paths.
    assert_parity(
        "cited-by b I1.no-such (empty, text)",
        oracle(|o, e| {
            mast_cli::run_describe_cited_by_ref(r, "b", "I1.no-such", &OutputFormat::Text, o, e)
        }),
        r,
        &["describe", "cited-by", "b", "I1.no-such"],
    );
}
