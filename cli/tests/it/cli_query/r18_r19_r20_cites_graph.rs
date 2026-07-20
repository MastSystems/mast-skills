//! R18: `mast graph --edge cites` transitive citation walk.
//! R19: `mast list cites` citation inventory.
//! R20: `mast describe inbound` Cited-by section.

use mast_cli::{
    run_describe_cited_by_ref, run_describe_cites_ref, run_graph_traverse, run_list_cites,
    run_query_inbound, EdgeKind, OutputFormat,
};
use mast_lang_testutil::{write_file, TempProject};

// ── Test corpus ───────────────────────────────────────────────────────────────
//
// spec-b: two rules (R1, R2) — the cited target
// spec-a: depends on spec-b; R1 cites spec-b.R1; R2 cites spec-b.R1 and spec-b.R2
// spec-c: depends on spec-a; R1 cites spec-a.R1 (transitive: can reach spec-b.R1 in 2 hops)

fn make_corpus() -> TempProject {
    let p = TempProject::new();
    write_file(
        &p.path,
        "spec-b.mspec",
        "\
lang: mast/2
spec: spec-b
title: Spec B
status: active
version: 1

Rule R1 [active]
  Given the system runs
  Then it MUST respond

Rule R2 [active]
  Given the system is healthy
  Then it MUST return ok
",
    );
    write_file(
        &p.path,
        "spec-a.mspec",
        "\
lang: mast/2
spec: spec-a
title: Spec A
status: active
version: 1

Depends on
  spec-b >= 1

Rule R1 [active]
  Cites spec-b.R1
  Given the caller sends a request
  Then it MUST receive a response

Rule R2 [active]
  Cites spec-b.R1, spec-b.R2
  Given the caller checks health
  Then it MUST get ok
",
    );
    write_file(
        &p.path,
        "spec-c.mspec",
        "\
lang: mast/2
spec: spec-c
title: Spec C
status: active
version: 1

Depends on
  spec-a >= 1

Rule R1 [active]
  Cites spec-a.R1
  Given the outer system starts
  Then it MUST initialize
",
    );
    p
}

// ── R18: graph --edge cites --direction out ────────────────────────────────────

#[test]
fn graph_cites_out_returns_cited_rule_ids() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_graph_traverse(
        &p.path,
        "spec-a",
        &EdgeKind::Cites,
        false,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec-b.R1"),
        "expected spec-b.R1 in outbound: {stdout}"
    );
    assert!(
        stdout.contains("spec-b.R2"),
        "expected spec-b.R2 in outbound: {stdout}"
    );
}

#[test]
fn graph_cites_out_transitive_two_hops() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // spec-c.R1 cites spec-a.R1, which cites spec-b.R1 → 2-hop transitive
    let rc = run_graph_traverse(
        &p.path,
        "spec-c",
        &EdgeKind::Cites,
        false,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec-a.R1"),
        "expected spec-a.R1 at depth 1: {stdout}"
    );
    assert!(
        stdout.contains("spec-b.R1"),
        "expected spec-b.R1 at depth 2: {stdout}"
    );
}

#[test]
fn graph_cites_out_depth1_limits_to_direct() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_graph_traverse(
        &p.path,
        "spec-c",
        &EdgeKind::Cites,
        false,
        1,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec-a.R1"),
        "expected spec-a.R1 at depth=1: {stdout}"
    );
    assert!(
        !stdout.contains("spec-b.R1"),
        "spec-b.R1 must not appear at depth=1: {stdout}"
    );
}

// ── R18: graph --edge cites --direction in ─────────────────────────────────────

#[test]
fn graph_cites_in_returns_citing_rule_ids() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_graph_traverse(
        &p.path,
        "spec-b",
        &EdgeKind::Cites,
        true,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec-a.R1"),
        "expected spec-a.R1 in inbound: {stdout}"
    );
    assert!(
        stdout.contains("spec-a.R2"),
        "expected spec-a.R2 in inbound: {stdout}"
    );
}

#[test]
fn graph_cites_in_transitive_includes_indirect_citers() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // spec-b.R1 is cited by spec-a.R1; spec-a.R1 is cited by spec-c.R1 → 2 hops
    let rc = run_graph_traverse(
        &p.path,
        "spec-b",
        &EdgeKind::Cites,
        true,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec-c.R1"),
        "expected spec-c.R1 in transitive inbound: {stdout}"
    );
}

#[test]
fn graph_cites_in_depth1_excludes_indirect() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_graph_traverse(
        &p.path,
        "spec-b",
        &EdgeKind::Cites,
        true,
        1,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec-a.R1"),
        "expected spec-a.R1 at depth=1: {stdout}"
    );
    assert!(
        !stdout.contains("spec-c.R1"),
        "spec-c.R1 must not appear at depth=1: {stdout}"
    );
}

#[test]
fn graph_cites_unknown_spec_exits_1() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_graph_traverse(
        &p.path,
        "no-such",
        &EdgeKind::Cites,
        false,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 1);
    assert!(
        String::from_utf8_lossy(&err).contains("unknown spec"),
        "expected unknown spec error"
    );
}

// ── R19: list cites ────────────────────────────────────────────────────────────

#[test]
fn list_cites_all_returns_corpus_citations() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_cites(&p.path, "", "", false, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    // spec-a.R1→spec-b.R1, spec-a.R2→spec-b.R1, spec-a.R2→spec-b.R2, spec-c.R1→spec-a.R1
    assert!(
        stdout.contains("spec-a.R1"),
        "expected spec-a.R1 in list: {stdout}"
    );
    assert!(
        stdout.contains("spec-b.R1"),
        "expected spec-b.R1 in list: {stdout}"
    );
}

#[test]
fn list_cites_filter_from_spec_restricts_to_citing_spec() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_cites(&p.path, "spec-a", "", false, &mut out, &mut err);
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec-a.R1"),
        "expected spec-a.R1 in --from spec-a: {stdout}"
    );
    assert!(
        !stdout.contains("spec-c.R1"),
        "spec-c.R1 must not appear with --from spec-a: {stdout}"
    );
}

#[test]
fn list_cites_filter_from_rule_restricts_to_single_rule() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_cites(&p.path, "spec-a.R2", "", false, &mut out, &mut err);
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec-a.R2"),
        "expected spec-a.R2 in --from spec-a.R2: {stdout}"
    );
    assert!(
        !stdout.contains("spec-a.R1"),
        "spec-a.R1 must not appear with --from spec-a.R2: {stdout}"
    );
}

#[test]
fn list_cites_filter_to_spec_restricts_to_target_spec() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_cites(&p.path, "", "spec-b", false, &mut out, &mut err);
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    // All output lines point at spec-b rules; spec-a.R1 may appear as the FROM side
    assert!(
        stdout.contains("spec-b.R1"),
        "expected spec-b.R1 as target in --to spec-b: {stdout}"
    );
    // spec-c.R1 (which cites spec-a.R1, not spec-b) must not appear
    assert!(
        !stdout.contains("spec-c.R1"),
        "spec-c.R1 must not appear with --to spec-b: {stdout}"
    );
}

#[test]
fn list_cites_filter_to_rule() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_cites(&p.path, "", "spec-b.R1", false, &mut out, &mut err);
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec-b.R1"),
        "expected spec-b.R1 in --to spec-b.R1: {stdout}"
    );
    // spec-b.R2 should not appear as target
    assert!(
        !stdout.contains("spec-b.R2"),
        "spec-b.R2 must not appear with --to spec-b.R1: {stdout}"
    );
}

#[test]
fn list_cites_count_returns_integer() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_cites(&p.path, "", "", true, &mut out, &mut err);
    assert_eq!(rc, 0);
    let s = String::from_utf8_lossy(&out);
    let n: usize = s.trim().parse().expect("--count must emit integer");
    assert!(n >= 4, "expected at least 4 citations, got {n}");
}

// ── R20: describe inbound Cited-by section ─────────────────────────────────────

#[test]
fn describe_inbound_text_includes_cited_by_section() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_query_inbound(&p.path, "spec-b", &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("Cited by:"),
        "expected 'Cited by:' header: {stdout}"
    );
    assert!(
        stdout.contains("spec-a.R1 -> R1"),
        "expected spec-a.R1 -> R1 entry: {stdout}"
    );
}

#[test]
fn describe_inbound_text_cited_by_none_when_no_citations() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // spec-c has no citations pointing at it
    let rc = run_query_inbound(&p.path, "spec-c", &mut out, &mut err);
    assert_eq!(rc, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("Cited by:"),
        "Cited by: must always appear: {stdout}"
    );
    assert!(
        stdout.contains("(none)"),
        "empty cited_by must render (none): {stdout}"
    );
}

// ── mast/3 4c: describe cited-by / cites for invariant citations ────────────────
//
// b: has `Invariant I1.zero-deps` plus rule R1.
// a: depends on b; rule R5 cites the invariant b.I1.zero-deps.
fn make_invariant_cite_corpus() -> TempProject {
    let p = TempProject::new();
    write_file(
        &p.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: active\nversion: 3\n\nInvariant I1.zero-deps [active]\n  the store carries zero third-party dependencies\n\nRule R1 [active]\n  Given a base condition\n  Then something happens\n",
    );
    write_file(
        &p.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 3\n\nDepends on\n  b >= 1\n\nRule R5 [active]\n  Cites b.I1.zero-deps\n  Given a citer condition\n  Then something follows\n",
    );
    p
}

#[test]
fn describe_cited_by_invariant_lists_citing_rule() {
    let p = make_invariant_cite_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_cited_by_ref(
        &p.path,
        "b",
        "I1.zero-deps",
        &OutputFormat::Text,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("a.R5"),
        "expected citing rule a.R5 for cited-by b I1.zero-deps: {stdout}"
    );
}

#[test]
fn describe_cited_by_invariant_json() {
    let p = make_invariant_cite_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_cited_by_ref(
        &p.path,
        "b",
        "I1.zero-deps",
        &OutputFormat::Json,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let v: serde_json::Value =
        serde_json::from_slice(&out).expect("cited-by --format json must be valid JSON");
    let arr = v.as_array().expect("json array");
    assert_eq!(arr.len(), 1, "one citer: {v}");
    assert_eq!(arr[0]["from"], "a.R5");
    assert_eq!(arr[0]["to"], "b.I1.zero-deps");
}

#[test]
fn describe_cites_rule_includes_invariant_target() {
    let p = make_invariant_cite_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_cites_ref(&p.path, "a", "R5", &OutputFormat::Text, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("b.I1.zero-deps"),
        "expected invariant target b.I1.zero-deps in cites a R5: {stdout}"
    );
}

#[test]
fn describe_cited_by_rule_still_works() {
    let p = make_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // spec-b.R1 is cited by spec-a.R1 and spec-a.R2.
    let rc = run_describe_cited_by_ref(
        &p.path,
        "spec-b",
        "R1",
        &OutputFormat::Text,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec-a.R1"),
        "expected spec-a.R1 citing spec-b.R1: {stdout}"
    );
}
