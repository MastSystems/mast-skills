//! ADR-009 Lane U / US-B byte-parity tests.
//!
//! US-B adds the small additive scalar fields `Cite.targetKind` /
//! `Cite.targetName` and `ConstitutionTier.position` / `rules` to the GraphQL
//! SDL, which unblock rerouting three `describe` read paths through the unified
//! in-process GraphQL transport (`ReadTransport::InProcess` driven by the real
//! `mast_schema` executor injected at the binary entrypoint):
//!
//!   - `describe inbound <spec-id>` — the `Cited by:` cite-kind label
//!     (`R<n>` vs `I<n>.name`) is now reproducible via `Cite.targetKind` /
//!     `targetName`.
//!   - `describe cites <spec> R<n>` — the rule cite-ref form.
//!   - `describe cited-by <spec> R<n>` — the rule cite-ref form.
//!
//! These tests assert the NEW in-process GraphQL transport produces output
//! **byte-identical** to the OLD direct-Corpus path (the `mast_cli::run_*`
//! oracle) for text and `--format json`, plus the error path (unknown spec).
//!
//! STOPPED → US-C (NOT covered here, stays on the direct-Corpus path):
//!   - `describe cited-by <spec> I<n>.name` (the invariant cite-ref form) — the
//!     invariant cited-by index has no GraphQL field; exposing it needs a new
//!     registered catalog entry (`InvariantCitedBy`), which balloons scope.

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

/// Stage a corpus with both a rules-section invariant cite (`a.R5` cites
/// `b.I1.zero-deps`) and rule cites (`c.R1`/`c.R2` cite `b.R1`) so the
/// `describe inbound` `Cited by:` section exercises BOTH the `I<n>.name` and
/// `R<n>` target labels, and the cite-ref forms have non-empty results.
fn stage(proj: &TempProject) {
    write_file(&proj.path, "lang/src/b.rs", "// b\n");
    write_file(&proj.path, "lang/src/a.rs", "// a\n");
    write_file(&proj.path, "lang/src/c.rs", "// c\n");

    // b: has a rules-section invariant (the invariant-cite target) + R1 (the
    // rule-cite target).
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

    // a: R5 cites the invariant b.I1.zero-deps.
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

    // c: R1 and R2 both cite the rule b.R1.
    write_file(
        &proj.path,
        "c.mspec",
        concat!(
            "spec: c\n",
            "title: C Spec\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $CImpl @file=lang/src/c.rs\n",
            "\n",
            "Depends on\n",
            "  b >= 1\n",
            "\n",
            "Rule R1 [active $CImpl]\n",
            "  Cites b.R1\n",
            "  Given a citer condition holds in the system\n",
            "  Then a documented outcome follows from it\n",
            "\n",
            "Rule R2 [active $CImpl]\n",
            "  Cites b.R1\n",
            "  Given another citer condition holds in the system\n",
            "  Then a documented outcome follows from it\n",
        ),
    );

    // Seed the lockfile so every cite (rule + invariant) is fully resolved —
    // otherwise the loader emits `no lockfile row for cite to ...` warnings on
    // stderr, which would diverge between the oracle and the in-process binary.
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
fn describe_inbound_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    // b is cited by a.R5 (-> I1.zero-deps) and c.R1/c.R2 (-> R1): the
    // `Cited by:` section exercises both target-kind labels.
    assert_parity(
        "inbound b",
        oracle(|o, e| mast_cli::run_query_inbound(r, "b", o, e)),
        r,
        &["inbound", "b"],
    );
    // a spec with no inbound relationships at all (every section `(none)`).
    assert_parity(
        "inbound a",
        oracle(|o, e| mast_cli::run_query_inbound(r, "a", o, e)),
        r,
        &["inbound", "a"],
    );
    // Unknown spec: exit 1 + `describe inbound: unknown spec` stderr.
    let mut oout = Vec::new();
    let mut oerr = Vec::new();
    let ocode = mast_cli::run_query_inbound(r, "nope", &mut oout, &mut oerr);
    assert_eq!(ocode, 1, "oracle must exit 1 on unknown spec");
    let mut cmd = bin();
    cmd.args(["--root", r, "describe", "inbound", "nope"]);
    let out = cmd.output().expect("run mast describe inbound");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, oout, "inbound unknown stdout must match oracle");
    assert_eq!(out.stderr, oerr, "inbound unknown stderr must match oracle");
}

#[test]
fn describe_cites_ref_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    // c.R1 cites b.R1 (rule form).
    assert_parity(
        "cites c R1 (text)",
        oracle(|o, e| mast_cli::run_describe_cites_ref(r, "c", "R1", &OutputFormat::Text, o, e)),
        r,
        &["cites", "c", "R1"],
    );
    assert_parity(
        "cites c R1 (json)",
        oracle(|o, e| mast_cli::run_describe_cites_ref(r, "c", "R1", &OutputFormat::Json, o, e)),
        r,
        &["cites", "c", "R1", "--format", "json"],
    );
    // a.R5 cites the INVARIANT b.I1.zero-deps — the `cites` form is still the
    // rule namespace (R5 is a rule), so the unified path renders the
    // `b.I1.zero-deps` target label via targetKind/targetName.
    assert_parity(
        "cites a R5 (invariant target, text)",
        oracle(|o, e| mast_cli::run_describe_cites_ref(r, "a", "R5", &OutputFormat::Text, o, e)),
        r,
        &["cites", "a", "R5"],
    );
}

#[test]
fn describe_cited_by_ref_parity() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();
    // b.R1 is cited by c.R1 and c.R2 (rule form).
    assert_parity(
        "cited-by b R1 (text)",
        oracle(|o, e| mast_cli::run_describe_cited_by_ref(r, "b", "R1", &OutputFormat::Text, o, e)),
        r,
        &["cited-by", "b", "R1"],
    );
    assert_parity(
        "cited-by b R1 (json)",
        oracle(|o, e| mast_cli::run_describe_cited_by_ref(r, "b", "R1", &OutputFormat::Json, o, e)),
        r,
        &["cited-by", "b", "R1", "--format", "json"],
    );
}
