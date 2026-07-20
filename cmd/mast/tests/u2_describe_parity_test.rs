//! ADR-009 Lane U / U2 byte-parity tests.
//!
//! The routed `describe` subcommands are rerouted through the unified
//! GraphQL-query + single-renderer path (`ReadTransport::InProcess` driven by
//! the real `mast_schema` executor injected at the binary entrypoint). These
//! tests assert the NEW in-process GraphQL transport produces output
//! **byte-identical** to the OLD direct-Corpus path (the `mast_cli::run_*`
//! oracle) for the default invocation and each supported flag/argument, plus
//! the error paths (unknown spec/domain/component, malformed dotted id).
//!
//! Routed (covered here):
//!   - `stats`
//!   - `status <spec-ids...>` (present + missing IDs)
//!   - `cited-by <name>` (the Define form, no cite-ref)
//!   - `component <domain>.<name>`
//!   - `attached <spec-id>`
//!   - `governance <domain>` (text)
//!   - `governance-for <path>` / `--all` (text)
//!
//! Deferred (still on the direct-Corpus path — see the U2 report / the STOP
//! guard in `dispatch_describe`), NOT covered here:
//!   - `inbound` (the `Cite` SDL type has no cite kind/name; invariant-cite
//!     `Cited by:` rows can't be reproduced byte-for-byte),
//!   - `domain` (SDL `Domain` has no `imports`/`importers`),
//!   - `graduate` (text transform, no schema field),
//!   - `constitution` (per-tier rule IDs / per-domain enforcement not exposed),
//!   - `cites` / `cited-by <ref>` (mast/3 4c in-process cite index),
//!   - `governance` / `governance-for` `--format json` (serde wire shape).

use std::process::Command;

use mast_cli::OutputFormat;
use mast_lang_testutil::{write_file, TempProject};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mast"))
}

/// Run the real `mast` binary (unified in-process GraphQL path) for
/// `describe <args...>` against `root`, asserting exit 0 and returning stdout.
fn unified(root: &str, args: &[&str]) -> String {
    let mut cmd = bin();
    cmd.args(["--root", root, "describe"]);
    cmd.args(args);
    let out = cmd.output().expect("run mast describe");
    assert!(
        out.status.success(),
        "mast describe {:?} must exit 0; stderr: {}",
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

/// Stage an `.mspec` + `.march` + `.mtypes` + constitution corpus rich enough
/// to exercise every routed `describe` facet (stats, status, cited-by,
/// component, attached, governance, governance-for).
fn stage(proj: &TempProject) {
    // ── Source files the Targets/Edges anchors point at ──────────────────
    // The direct-Corpus oracle's loader checks `@file=` existence and resolves
    // edge symbols, surfacing `load:` / `link:` warnings on stderr otherwise.
    // Staging the real files (and the `wire` symbol) keeps the corpus fully
    // lint-clean so error-path stderr is exactly the intended error line.
    write_file(&proj.path, "lang/src/alpha_impl.rs", "// alpha\n");
    write_file(&proj.path, "lang/src/beta.rs", "// beta\n");
    write_file(&proj.path, "lang/src/gamma.rs", "// gamma\n");
    write_file(&proj.path, "lang/src/lib.rs", "// core\n");
    write_file(&proj.path, "lang/src/gov.rs", "// gov\n");
    write_file(
        &proj.path,
        "lang/src/engine.rs",
        "// engine\nfn wire() {}\n",
    );

    // ── Constitution spec with two tiers ─────────────────────────────────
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

    // ── L7 specs (all active with anchored rules → fully lint-clean) ─────
    write_file(
        &proj.path,
        "alpha.mspec",
        concat!(
            "spec: alpha\n",
            "title: Alpha Spec\n",
            "status: active\n",
            "version: 2\n",
            "\n",
            "Targets\n",
            "  $AlphaImpl @file=lang/src/alpha_impl.rs\n",
            "\n",
            "Define\n",
            "  greeting: hello\n",
            "\n",
            "Rule R1 [active $AlphaImpl]\n",
            "  Given the system is ready\n",
            "  Then it works as documented in the project plan\n",
        ),
    );
    write_file(
        &proj.path,
        "beta.mspec",
        concat!(
            "spec: beta\n",
            "title: Beta Spec\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $BetaImpl @file=lang/src/beta.rs\n",
            "\n",
            "Rule R1 [active $BetaImpl]\n",
            "  Given a thing happens in the system\n",
            "  Then another thing follows from it\n",
        ),
    );
    write_file(
        &proj.path,
        "gamma.mspec",
        concat!(
            "spec: gamma\n",
            "title: Gamma Spec\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $GammaImpl @file=lang/src/gamma.rs\n",
            "\n",
            "Rule R1 [active $GammaImpl]\n",
            "  Given a thing happens in the system\n",
            "  Then another thing follows from it\n",
        ),
    );

    // ── A spec governed by the lang domain (Targets inside lang/) ────────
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

    // ── L6: a domain (.march) enforcing the constitution + vocabulary ────
    // `.march` files carry no `lang:` header; the Compliance block precedes
    // component declarations (matches specs/*.march).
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
fn describe_stats_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "stats",
        oracle(|o, e| mast_cli::run_query_stats(r, o, e)),
        r,
        &["stats"],
    );
}

#[test]
fn describe_status_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    // All three are active with an anchored [active] rule → full=true,
    // graduate=false; the unified path must reproduce the oracle's fields.
    let ids = ["alpha".to_string(), "beta".to_string(), "gamma".to_string()];
    assert_parity(
        "status alpha beta gamma",
        oracle(|o, e| mast_cli::run_inspect_status(r, &ids, o, e)),
        r,
        &["status", "alpha", "beta", "gamma"],
    );
    // Single spec.
    let one = ["beta".to_string()];
    assert_parity(
        "status beta",
        oracle(|o, e| mast_cli::run_inspect_status(r, &one, o, e)),
        r,
        &["status", "beta"],
    );
    // Unknown spec: exit 1 + `inspect status: unknown spec` stderr line, with
    // the present spec still rendered on stdout (matching the oracle).
    assert_status_unknown_parity(r);
}

/// `describe status alpha nope` must match the oracle on BOTH the stdout (the
/// present spec) and the exit-1 + stderr `unknown spec` line.
fn assert_status_unknown_parity(root: &str) {
    let ids = ["alpha".to_string(), "nope".to_string()];
    let mut oout = Vec::new();
    let mut oerr = Vec::new();
    let ocode = mast_cli::run_inspect_status(root, &ids, &mut oout, &mut oerr);
    assert_eq!(ocode, 1, "oracle must exit 1 on unknown spec");

    let mut cmd = bin();
    cmd.args(["--root", root, "describe", "status", "alpha", "nope"]);
    let out = cmd.output().expect("run mast describe status");
    assert_eq!(
        out.status.code(),
        Some(1),
        "unified must exit 1 on unknown spec"
    );
    assert_eq!(
        out.stdout, oout,
        "unified stdout must match oracle on the present spec"
    );
    assert_eq!(
        out.stderr, oerr,
        "unified stderr must match oracle `unknown spec` wording"
    );
}

#[test]
fn describe_cited_by_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    // `greeting` is a Define name in alpha; cited-by lists specs citing it
    // (empty here, which still must match the oracle byte-for-byte).
    assert_parity(
        "cited-by greeting",
        oracle(|o, e| mast_cli::run_query_cited_by(r, "greeting", o, e)),
        r,
        &["cited-by", "greeting"],
    );
}

#[test]
fn describe_component_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "component lang.Engine",
        oracle(|o, e| mast_cli::run_describe_component(r, "lang.Engine", o, e)),
        r,
        &["component", "lang.Engine"],
    );
    assert_parity(
        "component lang.Helper",
        oracle(|o, e| mast_cli::run_describe_component(r, "lang.Helper", o, e)),
        r,
        &["component", "lang.Helper"],
    );
    // Unknown component + malformed dotted id: exit 1 + matching stderr.
    assert_err_parity(r, &["component", "lang.Nope"], |o, e| {
        mast_cli::run_describe_component(r, "lang.Nope", o, e)
    });
    assert_err_parity(r, &["component", "nodot"], |o, e| {
        mast_cli::run_describe_component(r, "nodot", o, e)
    });
}

#[test]
fn describe_attached_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "attached core",
        oracle(|o, e| mast_cli::run_describe_attached(r, "core", o, e)),
        r,
        &["attached", "core"],
    );
    assert_parity(
        "attached alpha",
        oracle(|o, e| mast_cli::run_describe_attached(r, "alpha", o, e)),
        r,
        &["attached", "alpha"],
    );
    // Unknown spec.
    assert_err_parity(r, &["attached", "nope"], |o, e| {
        mast_cli::run_describe_attached(r, "nope", o, e)
    });
}

#[test]
fn describe_governance_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "governance lang (text)",
        oracle(|o, e| mast_cli::run_describe_governance(r, "lang", &OutputFormat::Text, o, e)),
        r,
        &["governance", "lang"],
    );
    // Unknown domain.
    assert_err_parity(r, &["governance", "nope"], |o, e| {
        mast_cli::run_describe_governance(r, "nope", &OutputFormat::Text, o, e)
    });
}

#[test]
fn describe_governance_for_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    assert_parity(
        "governance-for lang/src/lib.rs (text)",
        oracle(|o, e| {
            mast_cli::run_describe_governance_for(
                r,
                "lang/src/lib.rs",
                false,
                &OutputFormat::Text,
                o,
                e,
            )
        }),
        r,
        &["governance-for", "lang/src/lib.rs"],
    );
    // A path in no domain → `Domain: (none)`.
    assert_parity(
        "governance-for src/other.rs (text, unclaimed)",
        oracle(|o, e| {
            mast_cli::run_describe_governance_for(
                r,
                "src/other.rs",
                false,
                &OutputFormat::Text,
                o,
                e,
            )
        }),
        r,
        &["governance-for", "src/other.rs"],
    );
    // --all text table.
    assert_parity(
        "governance-for --all (text)",
        oracle(|o, e| {
            mast_cli::run_describe_governance_for(r, "", true, &OutputFormat::Text, o, e)
        }),
        r,
        &["governance-for", "--all"],
    );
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
    cmd.args(["--root", root, "describe"]);
    cmd.args(args);
    let out = cmd.output().expect("run mast describe");
    assert_eq!(
        out.status.code(),
        Some(1),
        "unified must exit 1 for {:?}",
        args
    );
    assert_eq!(out.stdout, oout, "{:?}: stdout must match oracle", args);
    assert_eq!(out.stderr, oerr, "{:?}: stderr must match oracle", args);
}

/// Stage an active spec whose only outstanding work is a `[pending]`
/// rules-section invariant, and drive the REAL binary (GraphQL transport) end
/// to end: `describe status` must surface the invariant in `pending=[…]` with
/// `full=false`, and `list pending` must list and count it. Regression guard for
/// the "pending invariant is invisible to every status/graduation projection"
/// bug.
#[test]
fn pending_invariant_surfaced_end_to_end() {
    let proj = TempProject::new();
    write_file(&proj.path, "src/impl.rs", "// impl\nfn do_thing() {}\n");
    write_file(
        &proj.path,
        "gamma.mspec",
        concat!(
            "spec: gamma\n",
            "title: Gamma feature\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $impl @file=src/impl.rs#do_thing\n",
            "\n",
            "Rule R1.basic [active $impl]\n",
            "  Given a\n",
            "  Then the thing happens\n",
            "    MUST happen: the thing MUST happen\n",
            "\n",
            "Invariant I1.pending-example [pending]\n",
            "  | This invariant is explicitly marked pending and should be surfaced.\n",
        ),
    );
    let r = proj.path.as_str();

    // `describe status gamma`: invariant in the pending list, full=false.
    let status_out = unified(r, &["status", "gamma"]);
    assert_eq!(
        status_out,
        "gamma\tstatus=active\tpending=[I1.pending-example]\tfull=false\tgraduate=false\n",
        "pending invariant must be surfaced in describe status"
    );

    // `list pending`: lists the invariant as `{spec}#I<n>[.name]`.
    let mut cmd = bin();
    cmd.args(["--root", r, "list", "pending"]);
    let out = cmd.output().expect("run mast list pending");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "gamma#I1.pending-example\n",
        "list pending must list the pending invariant"
    );

    // `list pending --count`: counts the invariant.
    let mut cmd = bin();
    cmd.args(["--root", r, "list", "pending", "--count"]);
    let out = cmd.output().expect("run mast list pending --count");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "1\n",
        "list pending --count must count the pending invariant"
    );
}
