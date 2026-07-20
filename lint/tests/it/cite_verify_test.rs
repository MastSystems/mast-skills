/// R7: linker cite verify — 6 sub-checks in fixed order.
///
/// Exercises: unknown_target, missing_lock, stale_pin, dangling_pin,
/// retired-rule skip, and the no-findings clean path. unknown_prefix and
/// needs_reack are not exercised here because the lockfile parser
/// already validates hash format strictly and no older prefix versions
/// exist yet; both are covered by the forward-compat guard in
/// verify_cite_checks.
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::cite::{canonical_body, cite_hash, LOCKFILE_HEADER};
use mast_lint::{link, FindingCode, Severity};

// ── Spec fixtures ─────────────────────────────────────────────────────────────

const SPEC_B: &str = "\
lang: mast/2
spec: spec-b
title: Spec B
status: active
version: 1

Rule R1 [active]
  Given the input is valid
  Then the output is produced
";

fn spec_a_citing(cite_entry: &str, with_dep: bool) -> String {
    let deps = if with_dep {
        "\nDepends on\n  spec-b >= 1\n"
    } else {
        ""
    };
    format!(
        "lang: mast/2\nspec: spec-a\ntitle: Spec A\nstatus: active\nversion: 1\n{deps}\
Rule R1 [active]\n  Cites {cite}\n  Given the system starts\n  Then output\n",
        deps = deps,
        cite = cite_entry,
    )
}

fn lockfile_with_row(from: &str, to: &str, hash: &str) -> String {
    format!(
        "{header}\nversion = 1\n\n[[entry]]\nfrom = \"{from}\"\nto = \"{to}\"\nhash = \"{hash}\"\nacked_at = \"2026-04-26T00:00:00Z\"\n",
        header = LOCKFILE_HEADER,
        from = from,
        to = to,
        hash = hash,
    )
}

/// Compute the correct hash for spec-b R1 by parsing the spec.
fn correct_hash_for_spec_b_r1() -> String {
    let buf =
        mast_lang_ast::AsciiBuffer::parse(SPEC_B.to_string()).expect("SPEC_B fixture is ASCII");
    let (sf, _) = mast_lang_parser::parse(&buf);
    let rule = sf
        .rules
        .iter()
        .find(|r| r.rule_id.get() == 1)
        .expect("R1 must exist");
    cite_hash(rule)
}

// ── Invariant-citation fixtures (F12: `Cites spec.I<n>.name`) ──────────────────

/// Spec B with an `Invariant I3.zero-deps` rules-section entry plus a rule, so
/// invariant cites and rule cites can be exercised against the same spec.
const SPEC_B_WITH_INVARIANT: &str = "\
lang: mast/2
spec: spec-b
title: Spec B
status: active
version: 1

Rule R1 [active]
  Given the input is valid
  Then the output is produced

Invariant I3.zero-deps [active]
  the store crate MUST NOT take any third-party dependency
";

/// Compute the correct invariant-cite hash for spec-b I3.zero-deps.
fn correct_hash_for_spec_b_i3() -> String {
    let buf = mast_lang_ast::AsciiBuffer::parse(SPEC_B_WITH_INVARIANT.to_string())
        .expect("fixture is ASCII");
    let (sf, _) = mast_lang_parser::parse(&buf);
    let inv = sf
        .invariant_entries
        .iter()
        .find(|i| i.id.n == 3)
        .expect("I3 must exist");
    mast_lint::cite::invariant_cite_hash(inv)
}

#[test]
fn invariant_cite_resolves_clean() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B_WITH_INVARIANT);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_citing("spec-b.I3.zero-deps", true),
    );
    let hash = correct_hash_for_spec_b_i3();
    write_file(
        &proj.path,
        "mast.lock",
        &lockfile_with_row("spec-a.R1", "spec-b.I3.zero-deps", &hash),
    );

    let graph = link(&proj.path);
    let cite_errs: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| {
            matches!(
                e.code,
                FindingCode::CiteUnknownTarget
                    | FindingCode::CiteMissingLock
                    | FindingCode::CiteStalePin
                    | FindingCode::CiteDanglingPin
                    | FindingCode::CiteInvariantNeedsName
            )
        })
        .collect();
    assert!(
        cite_errs.is_empty(),
        "clean invariant cite must produce no cite findings; got: {:?}",
        cite_errs
    );
}

#[test]
fn invariant_cite_without_name_is_error() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B_WITH_INVARIANT);
    // bare `spec-b.I3` with no `.name` — F12 requires the name suffix.
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_citing("spec-b.I3", true),
    );

    let graph = link(&proj.path);
    let needs_name: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::CiteInvariantNeedsName)
        .collect();
    assert!(
        !needs_name.is_empty(),
        "bare invariant cite must emit CiteInvariantNeedsName; got: {:?}",
        graph.errors
    );
    assert_eq!(needs_name[0].severity, Severity::Error);
    assert_eq!(needs_name[0].code.as_str(), "cite/invariant-needs-name");
}

#[test]
fn invariant_cite_unknown_target_fires() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B_WITH_INVARIANT);
    // I9.nope does not exist in spec-b.
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_citing("spec-b.I9.nope", true),
    );

    let graph = link(&proj.path);
    let cite_errs: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::CiteUnknownTarget)
        .collect();
    assert!(
        !cite_errs.is_empty(),
        "expected CiteUnknownTarget for missing invariant; got: {:?}",
        graph.errors
    );
    assert_eq!(cite_errs[0].severity, Severity::Error);
    assert!(cite_errs[0].message.contains("I9"));
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[test]
fn unknown_target_fires_for_missing_spec() {
    let proj = TempProject::new();
    // spec-a cites "ghost.R1" which doesn't exist
    write_file(&proj.path, "spec-a.mspec", &spec_a_citing("ghost.R1", true));
    // note: no spec-b or ghost spec written

    let graph = link(&proj.path);
    let cite_errs: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::CiteUnknownTarget)
        .collect();
    assert!(
        !cite_errs.is_empty(),
        "expected CiteUnknownTarget; got: {:?}",
        graph.errors
    );
    assert_eq!(cite_errs[0].severity, Severity::Error);
    assert!(cite_errs[0].message.contains("ghost"));
}

#[test]
fn unknown_target_fires_for_missing_rule() {
    let proj = TempProject::new();
    // spec-b has R1 only; spec-a cites R99 which doesn't exist
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_citing("spec-b.R99", true),
    );

    let graph = link(&proj.path);
    let cite_errs: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::CiteUnknownTarget)
        .collect();
    assert!(
        !cite_errs.is_empty(),
        "expected CiteUnknownTarget for missing rule; got: {:?}",
        graph.errors
    );
    assert!(cite_errs[0].message.contains("R99"));
}

#[test]
fn cite_without_depends_on_is_allowed() {
    // Cites are content-pinning (BLAKE3 hash) and do NOT drive resolution
    // order; only `Depends on` does. A `Cites` entry that names a spec
    // outside the citing spec's `Depends on` block MUST NOT produce any
    // dep-related finding. (Other cite checks like missing-lock still
    // apply — this test only asserts the absence of the legacy
    // `cite-missing-dep` finding.)
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    // spec-a cites spec-b.R1 but has no Depends on
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_citing("spec-b.R1", false),
    );

    let graph = link(&proj.path);
    // No finding should mention "is not declared in 'Depends on'".
    let dep_errs: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.message.contains("is not declared in 'Depends on'"))
        .collect();
    assert!(
        dep_errs.is_empty(),
        "cite without Depends on must not emit any 'not declared in Depends on' finding; got: {:?}",
        dep_errs
    );
}

#[test]
fn missing_lock_fires_when_no_lockfile() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_citing("spec-b.R1", true),
    );
    // no mast.lock written

    let graph = link(&proj.path);
    let lock_errs: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::CiteMissingLock)
        .collect();
    assert!(
        !lock_errs.is_empty(),
        "expected CiteMissingLock when no lockfile; got: {:?}",
        graph.errors
    );
    assert_eq!(lock_errs[0].severity, Severity::Error);
    // Foreign-blind eval P4: the error itself must carry the remedy with the
    // real IDs interpolated — the ack argument is the *citing* rule.
    let hint = lock_errs[0].hint.as_deref().unwrap_or("");
    assert!(
        hint.contains("mast cite ack spec-a.R1")
            && hint.contains("mast cite ack --all")
            && hint.contains("mast.lock row"),
        "cite-missing-lock must name 'mast cite ack <from>.R<n>' with the real citing rule ID; hint: {hint:?}"
    );
}

#[test]
fn missing_lock_fires_when_row_absent() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_citing("spec-b.R1", true),
    );
    // lockfile exists but row is for a different citation
    let hash = correct_hash_for_spec_b_r1();
    write_file(
        &proj.path,
        "mast.lock",
        &lockfile_with_row("other.R1", "spec-b.R1", &hash),
    );

    let graph = link(&proj.path);
    let lock_errs: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::CiteMissingLock)
        .collect();
    assert!(
        !lock_errs.is_empty(),
        "expected CiteMissingLock when row absent; got: {:?}",
        graph.errors
    );
}

#[test]
fn stale_pin_fires_when_hash_mismatch() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_citing("spec-b.R1", true),
    );
    // lockfile row has a wrong hash (all zeros)
    let stale_hash = format!("{}{}", mast_lint::cite::CITE_HASH_PREFIX, "0".repeat(64));
    write_file(
        &proj.path,
        "mast.lock",
        &lockfile_with_row("spec-a.R1", "spec-b.R1", &stale_hash),
    );

    let graph = link(&proj.path);
    let stale_errs: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::CiteStalePin)
        .collect();
    assert!(
        !stale_errs.is_empty(),
        "expected CiteStalePin for wrong hash; got: {:?}",
        graph.errors
    );
    assert_eq!(stale_errs[0].severity, Severity::Warning);
}

#[test]
fn dangling_pin_fires_for_orphaned_row() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    // spec-a has no Cites clause at all
    write_file(
        &proj.path,
        "spec-a.mspec",
        "lang: mast/2\nspec: spec-a\ntitle: Spec A\nstatus: active\nversion: 1\n\nDepends on\n  spec-b >= 1\n\nRule R1 [active]\n  Given the system starts\n  Then output\n",
    );
    let hash = correct_hash_for_spec_b_r1();
    // lockfile row references a cite that doesn't exist in any spec
    write_file(
        &proj.path,
        "mast.lock",
        &lockfile_with_row("spec-a.R1", "spec-b.R1", &hash),
    );

    let graph = link(&proj.path);
    let dangling: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::CiteDanglingPin)
        .collect();
    assert!(
        !dangling.is_empty(),
        "expected CiteDanglingPin for orphaned row; got: {:?}",
        graph.errors
    );
    assert_eq!(dangling[0].severity, Severity::Warning);
    // dangling_pin is attributed to the cited spec
    assert_eq!(dangling[0].spec_id.as_str(), "spec-b");
}

#[test]
fn retired_rule_cites_are_skipped() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    // spec-a R1 is retired and has a Cites clause — no findings expected
    write_file(
        &proj.path,
        "spec-a.mspec",
        "lang: mast/2\nspec: spec-a\ntitle: Spec A\nstatus: active\nversion: 1\n\nDepends on\n  spec-b >= 1\n\nRule R1 [retired]\n  Cites spec-b.R1\n  Given the system starts\n  Then output\n",
    );
    // no lockfile

    let graph = link(&proj.path);
    let cite_errs: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| {
            matches!(
                e.code,
                FindingCode::CiteUnknownTarget
                    | FindingCode::CiteMissingLock
                    | FindingCode::CiteStalePin
                    | FindingCode::CiteDanglingPin
            )
        })
        .collect();
    assert!(
        cite_errs.is_empty(),
        "retired rule cites must produce no findings; got: {:?}",
        cite_errs
    );
}

#[test]
fn clean_setup_produces_no_cite_findings() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_citing("spec-b.R1", true),
    );
    let hash = correct_hash_for_spec_b_r1();
    write_file(
        &proj.path,
        "mast.lock",
        &lockfile_with_row("spec-a.R1", "spec-b.R1", &hash),
    );

    let graph = link(&proj.path);
    let cite_errs: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| {
            matches!(
                e.code,
                FindingCode::CiteUnknownTarget
                    | FindingCode::CiteMissingLock
                    | FindingCode::CiteUnknownPrefix
                    | FindingCode::CiteStalePin
                    | FindingCode::CiteNeedsReack
                    | FindingCode::CiteDanglingPin
            )
        })
        .collect();
    assert!(
        cite_errs.is_empty(),
        "clean setup must produce no cite findings; got: {:?}",
        cite_errs
    );
}

// ── Phase 1 L1 tracer: cite hash stability over pipe-block constraints ────────
//
// `cite_pipe_hash` verifies: given a rule whose constraint carries a pipe-block
// (`multiline: true`) value, `cite_hash(rule)` is stable across re-parse of
// the canonical spec source. We parse the same spec source twice and assert
// both hashes agree. This tests that `cite_hash` is deterministic over a
// pipe-block constraint — a necessary (but not sufficient) precondition for
// the fmt-v2 hash bump in Phase 3. The further check (formatter + cite.rs
// agree on the canonical body) is done via `canonical_body` directly.
#[test]
fn cite_pipe_hash_stable_across_reparse() {
    // A rule with a pipe-block constraint. The `| ` lines are at the constraint
    // indent (6 spaces); the lexer gathers them into a single PipeString token.
    let spec_src = "\
lang: mast/2
spec: spec-pipe
title: Pipe hash tracer
status: active
version: 1

Rule R1 [active]
  Given a request arrives
  Then the rule holds
    MUST pipe-constraint:
      | first body line
      | second body line
";
    // First parse.
    let buf1 =
        mast_lang_ast::AsciiBuffer::parse(spec_src.to_string()).expect("spec_src fixture is ASCII");
    let (sf1, errs1) = mast_lang_parser::parse(&buf1);
    assert!(errs1.is_empty(), "parse errors on first pass: {:?}", errs1);

    let rule1 = sf1
        .rules
        .iter()
        .find(|r| r.rule_id.get() == 1)
        .expect("R1 must exist in spec-pipe");
    let hash1 = mast_lint::cite::cite_hash(rule1);

    // Second parse of the same source — hash must be identical.
    let buf2 = mast_lang_ast::AsciiBuffer::parse(spec_src.to_string())
        .expect("spec_src fixture is ASCII (second)");
    let (sf2, errs2) = mast_lang_parser::parse(&buf2);
    assert!(errs2.is_empty(), "parse errors on second pass: {:?}", errs2);

    let rule2 = sf2
        .rules
        .iter()
        .find(|r| r.rule_id.get() == 1)
        .expect("R1 must exist after second parse");
    let hash2 = mast_lint::cite::cite_hash(rule2);

    assert_eq!(
        hash1, hash2,
        "cite_hash must be stable across re-parse of a pipe-block constraint\nhash1={}\nhash2={}",
        hash1, hash2
    );

    // Probe: the `canonical_body` rendered for R1 must contain the pipe block
    // body text so we can verify the cite.rs rendering path handles multiline.
    let body = canonical_body(rule1);
    assert!(
        body.contains("first body line"),
        "canonical_body must include pipe-block content; got:\n{}",
        body
    );
    assert!(
        body.contains("second body line"),
        "canonical_body must include second pipe-block line; got:\n{}",
        body
    );
}
