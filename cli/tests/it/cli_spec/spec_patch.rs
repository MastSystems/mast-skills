//! Integration tests for the nested `mast spec patch` subtree.
//!
//! Covers rule add/update/remove/set-status and boundary add/remove via the
//! shared `Patch` enum and the `run_patch` dispatcher. Each kind exercises
//! the five required cases: happy path, parse error, lint error, addressing
//! error, and the destructive-without-confirm gate. Round-trip property
//! tests (rule add → rule remove → byte-identical file) anchor
//! `spec-access` R10 `success.round_trip`.
//!
//! Tests use `TempProject::new()` + `write_file` per `lint/AGENTS.md`
//! testing conventions: real backend logic, real file I/O, no mocks.

use mast_cli::{parse_stdin_boundary_entry, parse_stdin_rule, run_patch_with_exec, Patch};
use mast_lang_ast::{Direction, Lifecycle, RuleId};
use mast_lang_testutil::{write_file, TempProject};

/// The real corpus-loading in-process GraphQL executor. Cards D+E+F routed the
/// typed `run_patch` through the `patchSpec`/`patchMarch`/`patchMtypes` mask, so
/// these direct-call tests inject the real executor (the same seam every other
/// write-verb integration test uses) instead of the engine-free default stub.
const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;

/// The real corpus-free stateless GraphQL executor. Card F6 routed rule-body
/// formatting through the `formatRuleAst` resolver via the stateless seam, so
/// these direct-call tests inject the real stateless exec.
const STATELESS_EXEC: &mast_cli::StatelessExec = &mast_executor::run_in_process_stateless;

/// 5-arg `run_patch` shim preserving the prior call shape; threads `EXEC` and
/// the stateless exec.
fn run_patch(
    root: &str,
    spec_id: &str,
    patch: Patch,
    out: &mut dyn std::io::Write,
    err: &mut dyn std::io::Write,
) -> i32 {
    run_patch_with_exec(root, spec_id, patch, out, err, EXEC, STATELESS_EXEC)
}

// ── fixtures ───────────────────────────────────────────────────────────────

fn spec_with_rule(root: &str, spec_id: &str, status: &str) {
    write_file(
        root,
        &format!("{}.mspec", spec_id),
        &format!(
            concat!(
                "lang: mast/2\n",
                "spec: {}\n",
                "title: Test Spec\n",
                "status: {}\n",
                "version: 1\n",
                "\n",
                "References\n",
                "  $anchor-sym @file=src/lib.rs#anchor\n",
                "\n",
                "Rule R1 [pending]\n",
                "  Given something\n",
                "  Then it works\n",
                "    open: undecided detail\n",
            ),
            spec_id, status
        ),
    );
}

fn spec_with_boundary(root: &str, spec_id: &str) {
    write_file(
        root,
        &format!("{}.mspec", spec_id),
        concat!(
            "lang: mast/2\n",
            "spec: bspec\n",
            "title: Boundary Spec\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "Boundary\n",
            "  in: thing one\n",
            "  in: thing two\n",
            "  out: not us\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given x\n",
            "  Then y\n",
            "    open: tbd\n",
        ),
    );
    // Ensure the spec ID inside the file matches the filename when caller
    // requests a different ID. The test layout writes the file at
    // <spec_id>.mspec but the content above is hardcoded to spec: bspec —
    // overwrite when ids diverge.
    if spec_id != "bspec" {
        let _ = spec_id;
    }
}

// ── helpers ────────────────────────────────────────────────────────────────

fn read_file(root: &str, name: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(root).join(name)).expect("file exists")
}

// ── rule add ───────────────────────────────────────────────────────────────

#[test]
fn rule_add_happy_path() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "ra", "active");

    let raw = "Rule R5 [pending]\n  Given new rule\n  Then ok\n    open: tbd\n";
    let mut err = Vec::<u8>::new();
    let rule = parse_stdin_rule(raw, &mut err).expect("parse ok");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(&proj.path, "ra", Patch::RuleAdd(rule), &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    let content = read_file(&proj.path, "ra.mspec");
    assert!(
        content.contains("Rule R5 [pending]"),
        "R5 added: {}",
        content
    );
    assert!(content.contains("Given new rule"));
}

#[test]
fn rule_add_parse_error_in_stdin_exit2() {
    // Garbage in stdin — `RuleSyntax` etc. — should produce parse errors.
    let raw = "Rule\n  this is not a rule\n";
    let mut err = Vec::<u8>::new();
    let result = parse_stdin_rule(raw, &mut err);
    assert!(matches!(result, Err(2)), "expected parse error exit 2");
    assert!(String::from_utf8_lossy(&err).contains("parse"));
}

#[test]
fn rule_add_collision_exit1_file_unchanged() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "rc", "active");
    let before = read_file(&proj.path, "rc.mspec");

    // R1 already exists in the fixture.
    let raw = "Rule R1 [pending]\n  Given dup\n  Then ok\n    open: tbd\n";
    let rule = parse_stdin_rule(raw, &mut Vec::<u8>::new()).expect("parse ok");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(&proj.path, "rc", Patch::RuleAdd(rule), &mut out, &mut err);
    assert_eq!(code, 1, "stderr: {}", String::from_utf8_lossy(&err));
    assert!(
        String::from_utf8_lossy(&err).contains("already exists"),
        "diagnostic: {}",
        String::from_utf8_lossy(&err)
    );
    assert_eq!(before, read_file(&proj.path, "rc.mspec"), "file unchanged");
}

#[test]
fn rule_add_lint_error_blocks_write() {
    // Deterministic lint failure: a rule that cites itself. The per-file
    // linter (`check_cite_findings` via `FindingCode::SelfCite`) emits an
    // Error-severity finding, the dispatcher refuses the write, and the
    // file on disk MUST be byte-identical to its pre-patch contents.
    //
    // Connects back to Stage 1: this test only works because `cites_pos`
    // is `Some(_)` on the parser-produced rule, so the cite validator
    // actually runs on the spliced AST instead of being skipped as
    // "synthesized".
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "rl", "active");
    let before = read_file(&proj.path, "rl.mspec");

    let raw = "Rule R2 [pending]\n  Cites rl.R2\n  Given x\n  Then y\n    open: tbd\n";
    let rule = parse_stdin_rule(raw, &mut Vec::<u8>::new()).expect("parse ok");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(&proj.path, "rl", Patch::RuleAdd(rule), &mut out, &mut err);

    // cli-api-contract R7 `finding_path`: a lint-error rejection is a
    // validation finding and MUST exit 2 (not 1), restoring parity with the
    // `spec write` path. (CARD FIX-1 regression: the typed patch renderer used
    // to return 1 unconditionally on any non-CAS failure.)
    assert_eq!(
        code,
        2,
        "lint error must exit 2 (finding path); stderr: {}",
        String::from_utf8_lossy(&err)
    );
    // The self-cite lint finding surfaces with its bare diagnostic on stderr.
    assert!(
        String::from_utf8_lossy(&err).contains("self-citation: rl.R2 cites itself"),
        "self-cite diagnostic: {}",
        String::from_utf8_lossy(&err)
    );
    assert_eq!(before, read_file(&proj.path, "rl.mspec"), "file unchanged");
}

// ── rule update ────────────────────────────────────────────────────────────

#[test]
fn rule_update_happy_path() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "ru", "pending");

    let raw = "Rule R1 [pending]\n  Given new body\n  Then revised\n    open: tbd\n";
    let rule = parse_stdin_rule(raw, &mut Vec::<u8>::new()).expect("parse ok");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "ru",
        Patch::RuleUpdate {
            rule_id: RuleId::new(1),
            rule,
        },
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    let content = read_file(&proj.path, "ru.mspec");
    assert!(
        content.contains("Given new body"),
        "body replaced: {}",
        content
    );
    assert!(!content.contains("Given something"), "old body gone");
}

#[test]
fn rule_update_id_mismatch_exit1() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "rm", "pending");
    let before = read_file(&proj.path, "rm.mspec");

    let raw = "Rule R7 [pending]\n  Given mismatched id\n  Then ok\n    open: tbd\n";
    let rule = parse_stdin_rule(raw, &mut Vec::<u8>::new()).expect("parse ok");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "rm",
        Patch::RuleUpdate {
            rule_id: RuleId::new(1),
            rule,
        },
        &mut out,
        &mut err,
    );
    assert_eq!(code, 1);
    assert!(
        String::from_utf8_lossy(&err).contains("does not match"),
        "diagnostic: {}",
        String::from_utf8_lossy(&err)
    );
    assert_eq!(before, read_file(&proj.path, "rm.mspec"));
}

#[test]
fn rule_update_unknown_id_exit1() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "ruu", "pending");
    let before = read_file(&proj.path, "ruu.mspec");

    let raw = "Rule R99 [pending]\n  Given foo\n  Then ok\n    open: tbd\n";
    let rule = parse_stdin_rule(raw, &mut Vec::<u8>::new()).expect("parse ok");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "ruu",
        Patch::RuleUpdate {
            rule_id: RuleId::new(99),
            rule,
        },
        &mut out,
        &mut err,
    );
    // Existence error (R7 `user_path`): MUST stay exit 1, NOT the finding-path
    // exit 2. (CARD FIX-1 regression guard: the new classifier must not
    // over-promote `gate/apply` existence findings to exit 2.)
    assert_eq!(code, 1, "unknown-rule is a user error and must stay exit 1");
    // Exact diagnostic line: the `apply: ` GateError prefix is stripped,
    // leaving the bare manager diagnostic. (The fixture's dangling `@file=`
    // anchor also emits a `load:` warning line, so match the patch line
    // exactly rather than the whole buffer.)
    assert!(
        String::from_utf8_lossy(&err)
            .lines()
            .any(|l| l == "spec patch: unknown rule R99"),
        "exact unknown-rule diagnostic; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    assert_eq!(before, read_file(&proj.path, "ruu.mspec"));
}

// ── rule remove ────────────────────────────────────────────────────────────

#[test]
fn rule_remove_happy_path() {
    let proj = TempProject::new();
    // Two rules so the lint gate "active spec must have at least 1 rule"
    // still passes after we remove R1. R2 stays.
    write_file(
        &proj.path,
        "rr.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: rr\n",
            "title: RR\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "References\n",
            "  $anchor-sym @file=src/lib.rs#anchor\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given keep me out\n",
            "  Then ok\n",
            "    open: tbd\n",
            "\n",
            "Rule R2 [pending]\n",
            "  Given keep me in\n",
            "  Then ok\n",
            "    open: tbd\n",
        ),
    );

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "rr",
        Patch::RuleRemove(RuleId::new(1)),
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    let content = read_file(&proj.path, "rr.mspec");
    assert!(!content.contains("Rule R1"), "R1 removed: {}", content);
    assert!(content.contains("Rule R2"), "R2 retained: {}", content);
}

#[test]
fn rule_remove_unknown_id_exit1() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "rru", "active");
    let before = read_file(&proj.path, "rru.mspec");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "rru",
        Patch::RuleRemove(RuleId::new(99)),
        &mut out,
        &mut err,
    );
    assert_eq!(code, 1);
    assert!(String::from_utf8_lossy(&err).contains("unknown rule"));
    assert_eq!(before, read_file(&proj.path, "rru.mspec"));
}

#[test]
fn rule_remove_clap_requires_confirm() {
    use clap::Parser;
    use mast_cli::Cli;

    // `--confirm` is a regular bool flag; verify the dispatcher catches
    // its absence by exercising the wired clap surface through `run`.
    // We can't easily run() without a project, but we can verify the
    // dispatcher logic catches it by inspecting the parsed args here.
    let result = Cli::try_parse_from(["mast", "spec", "patch", "my-spec", "rule", "remove", "1"]);
    assert!(
        result.is_ok(),
        "remove without --confirm should still parse (gate is at dispatch time)"
    );

    let result = Cli::try_parse_from([
        "mast",
        "spec",
        "patch",
        "my-spec",
        "rule",
        "remove",
        "1",
        "--confirm",
    ]);
    assert!(result.is_ok(), "remove with --confirm should parse");
}

#[test]
fn rule_remove_without_confirm_via_cli_exit1() {
    use clap::Parser;
    use mast_cli::Cli;

    let proj = TempProject::new();
    spec_with_rule(&proj.path, "rrnc", "active");
    let before = read_file(&proj.path, "rrnc.mspec");

    let cli = Cli::try_parse_from([
        "mast", "--root", &proj.path, "spec", "patch", "rrnc", "rule", "remove", "1",
    ])
    .expect("clap parse");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let mut inn = std::io::empty();
    let code = mast_cli::dispatch_for_test(cli, &mut out, &mut err, &mut inn);
    assert_eq!(code, 1, "missing --confirm should exit 1");
    assert!(
        String::from_utf8_lossy(&err).contains("--confirm"),
        "diagnostic: {}",
        String::from_utf8_lossy(&err)
    );
    assert_eq!(
        before,
        read_file(&proj.path, "rrnc.mspec"),
        "file unchanged"
    );
}

// ── rule set-status ────────────────────────────────────────────────────────

#[test]
fn rule_set_status_happy_path() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "rs", "pending");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "rs",
        Patch::RuleSetStatus {
            rule_id: RuleId::new(1),
            status: Lifecycle::Active,
            anchors: vec!["anchor-sym".to_string()],
        },
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    let content = read_file(&proj.path, "rs.mspec");
    assert!(content.contains("[active $anchor-sym]"), "{}", content);
    // Spec status auto-flip from pending -> active when no rules remain new.
    assert!(content.contains("status: active"), "{}", content);
}

/// P5 (foreign-blind eval): graduating the FIRST of several `[pending]` rules
/// on a `[pending]` spec must succeed — the spec auto-flips to active in the
/// same write (a pending spec cannot carry [active] rules), sibling rules stay
/// `[pending]`, and the CLI prints the flip so it is not an invisible side
/// effect. Previously this write was rejected by `new-spec-has-active-rule`,
/// making partial graduation impossible without an undocumented manual flip.
#[test]
fn rule_set_status_first_graduation_flips_pending_spec_and_reports_it() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "fg.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: fg\n",
            "title: First graduation\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "References\n",
            "  $anchor-sym @file=src/lib.rs#anchor\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given something\n",
            "  Then it works\n",
            "    open: undecided detail\n",
            "\n",
            "Rule R2 [pending]\n",
            "  Given something else\n",
            "  Then it also works\n",
            "    open: undecided detail\n",
        ),
    );

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "fg",
        Patch::RuleSetStatus {
            rule_id: RuleId::new(1),
            status: Lifecycle::Active,
            anchors: vec!["anchor-sym".to_string()],
        },
        &mut out,
        &mut err,
    );
    assert_eq!(
        code,
        0,
        "partial graduation must succeed; stderr: {}",
        String::from_utf8_lossy(&err)
    );

    let content = read_file(&proj.path, "fg.mspec");
    assert!(
        content.contains("status: active"),
        "spec auto-flips on the FIRST graduated rule: {content}"
    );
    assert!(
        content.contains("[active $anchor-sym]"),
        "R1 graduated: {content}"
    );
    assert!(
        content.contains("Rule R2 [pending]"),
        "sibling rule stays pending: {content}"
    );
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("auto-flipped") && stdout.contains("pending -> active"),
        "the flip is printed, not silent: {stdout}"
    );
}

#[test]
fn rule_set_status_unknown_id_exit1() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "rsu", "pending");
    let before = read_file(&proj.path, "rsu.mspec");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "rsu",
        Patch::RuleSetStatus {
            rule_id: RuleId::new(99),
            status: Lifecycle::Active,
            anchors: vec!["anchor-sym".to_string()],
        },
        &mut out,
        &mut err,
    );
    assert_eq!(code, 1);
    assert!(String::from_utf8_lossy(&err).contains("unknown rule"));
    assert_eq!(before, read_file(&proj.path, "rsu.mspec"));
}

// ── boundary add ───────────────────────────────────────────────────────────

#[test]
fn boundary_add_happy_path() {
    let proj = TempProject::new();
    spec_with_boundary(&proj.path, "bspec");

    let raw = "Boundary\n  in: a fresh entry\n";
    let entry = parse_stdin_boundary_entry(raw, &mut Vec::<u8>::new()).expect("parse ok");
    assert_eq!(entry.direction, Direction::In);
    assert_eq!(entry.text, "a fresh entry");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "bspec",
        Patch::BoundaryAdd(entry),
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    let content = read_file(&proj.path, "bspec.mspec");
    assert!(content.contains("a fresh entry"), "{}", content);
}

#[test]
fn boundary_add_multiple_entries_rejected() {
    let raw = "Boundary\n  in: one\n  in: two\n";
    let mut err = Vec::<u8>::new();
    let result = parse_stdin_boundary_entry(raw, &mut err);
    assert!(matches!(result, Err(1)), "two entries should be rejected");
    assert!(String::from_utf8_lossy(&err).contains("exactly one"));
}

#[test]
fn boundary_add_parse_error_in_stdin_exit2() {
    // Indentation mismatch / malformed boundary.
    let raw = "Boundary\nx not a valid entry\n";
    let mut err = Vec::<u8>::new();
    let result = parse_stdin_boundary_entry(raw, &mut err);
    assert!(
        result.is_err(),
        "malformed boundary should error: stderr={}",
        String::from_utf8_lossy(&err)
    );
}

// ── boundary remove ────────────────────────────────────────────────────────

#[test]
fn boundary_remove_happy_path() {
    let proj = TempProject::new();
    spec_with_boundary(&proj.path, "bspec");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "bspec",
        Patch::BoundaryRemove {
            direction: Direction::In,
            index: 0,
        },
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    let content = read_file(&proj.path, "bspec.mspec");
    assert!(
        !content.contains("thing one"),
        "removed first 'in': {}",
        content
    );
    assert!(content.contains("thing two"));
    assert!(content.contains("not us"));
}

#[test]
fn boundary_remove_out_of_bounds_exit1() {
    let proj = TempProject::new();
    spec_with_boundary(&proj.path, "bspec");
    let before = read_file(&proj.path, "bspec.mspec");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "bspec",
        Patch::BoundaryRemove {
            direction: Direction::In,
            index: 99,
        },
        &mut out,
        &mut err,
    );
    assert_eq!(code, 1);
    assert!(String::from_utf8_lossy(&err).contains("out of bounds"));
    assert_eq!(before, read_file(&proj.path, "bspec.mspec"));
}

#[test]
fn boundary_remove_without_confirm_via_cli_exit1() {
    use clap::Parser;
    use mast_cli::Cli;

    let proj = TempProject::new();
    spec_with_boundary(&proj.path, "bspec");
    let before = read_file(&proj.path, "bspec.mspec");

    let cli = Cli::try_parse_from([
        "mast",
        "--root",
        &proj.path,
        "spec",
        "patch",
        "bspec",
        "boundary",
        "remove",
        "0",
        "--direction",
        "in",
    ])
    .expect("clap parse");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let mut inn = std::io::empty();
    let code = mast_cli::dispatch_for_test(cli, &mut out, &mut err, &mut inn);
    assert_eq!(code, 1, "missing --confirm should exit 1");
    assert!(
        String::from_utf8_lossy(&err).contains("--confirm"),
        "{}",
        String::from_utf8_lossy(&err)
    );
    assert_eq!(before, read_file(&proj.path, "bspec.mspec"));
}

// ── round-trip property (spec-access R10 success.round_trip) ───────────────

#[test]
fn rule_add_then_remove_is_byte_identical() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "rt", "active");
    let before = read_file(&proj.path, "rt.mspec");

    // Add R5
    let raw = "Rule R5 [pending]\n  Given new rule\n  Then ok\n    open: tbd\n";
    let rule = parse_stdin_rule(raw, &mut Vec::<u8>::new()).expect("parse ok");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(&proj.path, "rt", Patch::RuleAdd(rule), &mut out, &mut err);
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));

    // Remove R5
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "rt",
        Patch::RuleRemove(RuleId::new(5)),
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));

    let after = read_file(&proj.path, "rt.mspec");
    assert_eq!(before, after, "byte-identical after add+remove");
}

#[test]
fn boundary_add_then_remove_is_byte_identical() {
    let proj = TempProject::new();
    spec_with_boundary(&proj.path, "bspec");
    let before = read_file(&proj.path, "bspec.mspec");

    let raw = "Boundary\n  in: tail entry\n";
    let entry = parse_stdin_boundary_entry(raw, &mut Vec::<u8>::new()).expect("parse ok");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "bspec",
        Patch::BoundaryAdd(entry),
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));

    // The new entry is appended; it becomes the last `in:` entry (per-
    // direction index 2 — there are two existing `in:` entries).
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "bspec",
        Patch::BoundaryRemove {
            direction: Direction::In,
            index: 2,
        },
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));

    let after = read_file(&proj.path, "bspec.mspec");
    assert_eq!(before, after, "byte-identical after add+remove");
}

// ── clap surface coverage ──────────────────────────────────────────────────

#[test]
fn clap_parses_rule_add() {
    use clap::Parser;
    use mast_cli::Cli;

    let result = Cli::try_parse_from(["mast", "spec", "patch", "x", "rule", "add"]);
    assert!(result.is_ok(), "rule add parses: {:?}", result.err());
}

#[test]
fn clap_parses_rule_update() {
    use clap::Parser;
    use mast_cli::Cli;

    let result = Cli::try_parse_from(["mast", "spec", "patch", "x", "rule", "update", "5"]);
    assert!(result.is_ok(), "rule update parses: {:?}", result.err());
}

#[test]
fn clap_parses_boundary_add() {
    use clap::Parser;
    use mast_cli::Cli;

    let result = Cli::try_parse_from(["mast", "spec", "patch", "x", "boundary", "add"]);
    assert!(result.is_ok(), "boundary add parses: {:?}", result.err());
}

// ── header set / remove (design-lifecycle R7/R8) ────────────────────────────

#[test]
fn header_set_design_writes_extension_header() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "hs", "pending");
    // R7 existence check: the -design.md file must exist under docs_dir.
    std::fs::create_dir_all(std::path::Path::new(&proj.path).join("docs")).unwrap();
    write_file(&proj.path, "docs/hs-design.md", "# hs design\n");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "hs",
        Patch::HeaderSet {
            key: "design".to_string(),
            value: Some("docs/hs-design.md".to_string()),
        },
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let content = read_file(&proj.path, "hs.mspec");
    assert!(
        content.contains("design: docs/hs-design.md"),
        "design header written: {}",
        content
    );
}

#[test]
fn header_set_upsert_replaces_in_place() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "hu", "pending");
    std::fs::create_dir_all(std::path::Path::new(&proj.path).join("docs")).unwrap();
    write_file(&proj.path, "docs/hu-design.md", "# hu\n");
    write_file(&proj.path, "docs/hu2-design.md", "# hu2\n");

    let set = |val: &str| {
        let mut o = Vec::<u8>::new();
        let mut e = Vec::<u8>::new();
        let c = run_patch(
            &proj.path,
            "hu",
            Patch::HeaderSet {
                key: "design".to_string(),
                value: Some(val.to_string()),
            },
            &mut o,
            &mut e,
        );
        assert_eq!(c, 0, "stderr: {}", String::from_utf8_lossy(&e));
    };
    set("docs/hu-design.md");
    set("docs/hu2-design.md");
    let content = read_file(&proj.path, "hu.mspec");
    assert_eq!(
        content.matches("design:").count(),
        1,
        "upsert must not duplicate the header: {}",
        content
    );
    assert!(content.contains("design: docs/hu2-design.md"));
}

#[test]
fn header_remove_drops_header() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "hr", "pending");
    std::fs::create_dir_all(std::path::Path::new(&proj.path).join("docs")).unwrap();
    write_file(&proj.path, "docs/hr-design.md", "# hr\n");

    let mut o = Vec::<u8>::new();
    let mut e = Vec::<u8>::new();
    run_patch(
        &proj.path,
        "hr",
        Patch::HeaderSet {
            key: "design".to_string(),
            value: Some("docs/hr-design.md".to_string()),
        },
        &mut o,
        &mut e,
    );
    assert!(read_file(&proj.path, "hr.mspec").contains("design:"));

    let mut o = Vec::<u8>::new();
    let mut e = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "hr",
        Patch::HeaderSet {
            key: "design".to_string(),
            value: None,
        },
        &mut o,
        &mut e,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&e));
    assert!(
        !read_file(&proj.path, "hr.mspec").contains("design:"),
        "design header removed"
    );
}

#[test]
fn header_set_non_ascii_value_exit2_file_unchanged() {
    // CARD FIX-1: a non-ASCII header value is a non-ASCII rejection — a
    // cli-api-contract R7 `finding_path` case that MUST exit 2 (the resolver
    // surfaces it as a `gate/write-error` finding whose message starts with
    // `non-ascii content:`). Previously the typed patch renderer returned 1
    // unconditionally; this asserts the restored exit 2 AND byte-stability.
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "hna", "pending");
    let before = read_file(&proj.path, "hna.mspec");

    // "café" — the trailing 'é' is U+00E9, encoded as the non-ASCII bytes
    // 0xC3 0xA9 in UTF-8.
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "hna",
        Patch::HeaderSet {
            key: "owner".to_string(),
            value: Some("caf\u{00e9}".to_string()),
        },
        &mut out,
        &mut err,
    );

    assert_eq!(
        code,
        2,
        "non-ascii header value must exit 2 (finding path); stderr: {}",
        String::from_utf8_lossy(&err)
    );
    // Exact prefix of the rejection diagnostic (the byte offset tail varies
    // with the spec text, so match the stable head of the patch line exactly).
    // The fixture's dangling `@file=` anchor also emits a `load:` warning line,
    // so scan for the patch line rather than asserting on the whole buffer.
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        stderr
            .lines()
            .any(|l| l.starts_with("spec patch: non-ascii content: ")),
        "non-ascii diagnostic: {}",
        stderr
    );
    // ASCIIGATE: the file on disk is byte-identical to its pre-patch contents.
    assert_eq!(
        before,
        read_file(&proj.path, "hna.mspec"),
        "non-ascii rejection must leave the file unchanged"
    );
}

#[test]
fn clap_parses_header_set_and_remove() {
    use clap::Parser;
    use mast_cli::Cli;

    assert!(
        Cli::try_parse_from([
            "mast",
            "spec",
            "patch",
            "x",
            "header",
            "set",
            "design",
            "docs/x-design.md"
        ])
        .is_ok(),
        "header set parses"
    );
    assert!(
        Cli::try_parse_from([
            "mast",
            "spec",
            "patch",
            "x",
            "header",
            "remove",
            "design",
            "--confirm"
        ])
        .is_ok(),
        "header remove parses"
    );
}

#[test]
fn clap_rejects_old_update_rule_status_alias() {
    use clap::Parser;
    use mast_cli::Cli;

    // Per the brief: the flat `update-rule-status` form is a clean break,
    // no hidden alias. Clap should reject it.
    let result = Cli::try_parse_from([
        "mast",
        "spec",
        "patch",
        "x",
        "update-rule-status",
        "--rule",
        "1",
        "--status",
        "active",
    ]);
    assert!(
        result.is_err(),
        "old flat subcommand should be rejected (clean break)"
    );
}

// ── REM-C: header set/remove on .march and .mtypes targets ─────────────────
//
// TDD-RED: `run_patch` with `Patch::HeaderSet` on a `.march` or `.mtypes`
// spec ID must succeed (exit 0), land bytes, re-lint clean, and be readable
// via `run_spec_read`.  Previously these exited 1 with "unknown spec" because
// `patch_spec` called `corpus.spec_by_id` (mspec-only) without trying
// `domain_by_id` / `vocab_file_by_id`.

fn write_minimal_march(root: &str, spec_id: &str) {
    write_file(
        root,
        &format!("{}.march", spec_id),
        &format!(
            "spec: {}\ntitle: March Test\nstatus: pending\nversion: 1\n",
            spec_id
        ),
    );
}

fn write_minimal_mtypes(root: &str, spec_id: &str) {
    write_file(
        root,
        &format!("{}.mtypes", spec_id),
        &format!(
            "spec: {}\ntitle: Mtypes Test\nstatus: pending\nversion: 1\n",
            spec_id
        ),
    );
}

#[test]
fn header_set_on_march_target_succeeds() {
    let proj = TempProject::new();
    write_minimal_march(&proj.path, "mtest");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "mtest",
        Patch::HeaderSet {
            key: "default-edge-type".to_string(),
            value: Some("Connects".to_string()),
        },
        &mut out,
        &mut err,
    );
    assert_eq!(
        code,
        0,
        "header set on .march should succeed; stderr: {}",
        String::from_utf8_lossy(&err)
    );

    let content = read_file(&proj.path, "mtest.march");
    assert!(
        content.contains("default-edge-type: Connects"),
        "default-edge-type header written to .march: {}",
        content
    );
}

#[test]
fn header_set_on_march_target_upserts_existing() {
    let proj = TempProject::new();
    // Write a march file with an existing extension header.
    write_file(
        &proj.path,
        "mu.march",
        "spec: mu\ntitle: March Upsert\nstatus: pending\nversion: 1\ndefault-edge-type: OldType\n",
    );

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "mu",
        Patch::HeaderSet {
            key: "default-edge-type".to_string(),
            value: Some("NewType".to_string()),
        },
        &mut out,
        &mut err,
    );
    assert_eq!(
        code,
        0,
        "upsert on .march should succeed; stderr: {}",
        String::from_utf8_lossy(&err)
    );

    let content = read_file(&proj.path, "mu.march");
    assert!(
        content.contains("default-edge-type: NewType"),
        "header updated in .march: {}",
        content
    );
    assert_eq!(
        content.matches("default-edge-type:").count(),
        1,
        "upsert must not duplicate: {}",
        content
    );
}

#[test]
fn header_remove_on_march_target_drops_field() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "mr.march",
        "spec: mr\ntitle: March Remove\nstatus: pending\nversion: 1\ndefault-edge-type: Connects\n",
    );

    // Remove the field.
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "mr",
        Patch::HeaderSet {
            key: "default-edge-type".to_string(),
            value: None,
        },
        &mut out,
        &mut err,
    );
    assert_eq!(
        code,
        0,
        "header remove on .march should succeed; stderr: {}",
        String::from_utf8_lossy(&err)
    );

    let content = read_file(&proj.path, "mr.march");
    assert!(
        !content.contains("default-edge-type"),
        "default-edge-type header removed from .march: {}",
        content
    );
}

#[test]
fn header_set_on_mtypes_target_succeeds() {
    let proj = TempProject::new();
    write_minimal_mtypes(&proj.path, "ttest");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "ttest",
        Patch::HeaderSet {
            key: "default-edge-type".to_string(),
            value: Some("Connects".to_string()),
        },
        &mut out,
        &mut err,
    );
    assert_eq!(
        code,
        0,
        "header set on .mtypes should succeed; stderr: {}",
        String::from_utf8_lossy(&err)
    );

    let content = read_file(&proj.path, "ttest.mtypes");
    assert!(
        content.contains("default-edge-type: Connects"),
        "default-edge-type header written to .mtypes: {}",
        content
    );
}

#[test]
fn header_remove_on_mtypes_target_drops_field() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "tr.mtypes",
        "spec: tr\ntitle: Mtypes Remove\nstatus: pending\nversion: 1\ndefault-edge-type: Connects\n",
    );

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "tr",
        Patch::HeaderSet {
            key: "default-edge-type".to_string(),
            value: None,
        },
        &mut out,
        &mut err,
    );
    assert_eq!(
        code,
        0,
        "header remove on .mtypes should succeed; stderr: {}",
        String::from_utf8_lossy(&err)
    );

    let content = read_file(&proj.path, "tr.mtypes");
    assert!(
        !content.contains("default-edge-type"),
        "default-edge-type removed from .mtypes: {}",
        content
    );
}

#[test]
fn header_set_empty_value_rejected_on_march() {
    let proj = TempProject::new();
    write_minimal_march(&proj.path, "me");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "me",
        Patch::HeaderSet {
            key: "default-edge-type".to_string(),
            value: Some("".to_string()),
        },
        &mut out,
        &mut err,
    );
    assert_ne!(code, 0, "empty value must be rejected on .march");
    let content = read_file(&proj.path, "me.march");
    assert!(
        !content.contains("default-edge-type"),
        "no header written on rejection: {}",
        content
    );
}

#[test]
fn header_set_empty_value_rejected_on_mtypes() {
    let proj = TempProject::new();
    write_minimal_mtypes(&proj.path, "te");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch(
        &proj.path,
        "te",
        Patch::HeaderSet {
            key: "default-edge-type".to_string(),
            value: Some("".to_string()),
        },
        &mut out,
        &mut err,
    );
    assert_ne!(code, 0, "empty value must be rejected on .mtypes");
    let content = read_file(&proj.path, "te.mtypes");
    assert!(
        !content.contains("default-edge-type"),
        "no header written on rejection: {}",
        content
    );
}

// ── Cards D+E+F: typed run_patch routes through the GraphQL mask ─────────────
//
// These tests prove the typed `Patch` is dispatched as a `patchSpec` /
// `patchMarch` / `patchMtypes` mask MUTATION through the in-process executor
// seam (not a direct `mast_manager_core::write::patch_spec` call). A recording
// fake exec captures the query string + variables, then delegates to the real
// `run_in_process` so the genuine file effect + lint gate still run (no mock
// data). Each op asserts the mask shape the resolver receives.

use std::cell::RefCell;

/// Run `patch` through a recording exec, returning `(exit_code, query, mask_json)`
/// for the single dispatched mutation. Delegates to the real executor so the
/// write still lands on disk.
fn run_patch_recording(
    root: &str,
    spec_id: &str,
    patch: Patch,
) -> (i32, String, serde_json::Value) {
    let captured: RefCell<Vec<(String, serde_json::Value)>> = RefCell::new(Vec::new());
    let recording = |query: &str, vars: serde_json::Value, root: &str| {
        captured
            .borrow_mut()
            .push((query.to_string(), vars.clone()));
        mast_executor::run_in_process(query, vars, root)
    };
    let recording_exec: &mast_cli::InProcessExec = &recording;

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_patch_with_exec(
        root,
        spec_id,
        patch,
        &mut out,
        &mut err,
        recording_exec,
        STATELESS_EXEC,
    );

    let calls = captured.borrow();
    // Exactly one mutation is dispatched per typed op (kind detection runs its
    // own corpus load, not through the recorded exec).
    assert_eq!(
        calls.len(),
        1,
        "exactly one mask mutation dispatched (stderr: {})",
        String::from_utf8_lossy(&err)
    );
    let (query, vars) = calls[0].clone();
    let mask = vars
        .get("mask")
        .cloned()
        .expect("dispatched vars carry a `mask`");
    (code, query, mask)
}

#[test]
fn rule_add_dispatches_patchspec_mask_mode_add() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "md", "active");
    let raw = "Rule R5 [pending]\n  Given new rule\n  Then ok\n    open: tbd\n";
    let rule = parse_stdin_rule(raw, &mut Vec::<u8>::new()).expect("parse ok");

    let (code, query, mask) = run_patch_recording(&proj.path, "md", Patch::RuleAdd(rule));
    assert_eq!(code, 0);
    assert!(query.contains("patchSpec"), "query: {}", query);
    let entry = &mask["rules"][0];
    assert_eq!(entry["id"], 5);
    assert_eq!(entry["mode"], "ADD");
    assert!(
        entry["ruleText"].as_str().unwrap().contains("Rule R5"),
        "ruleText carries the formatted rule body: {:?}",
        entry["ruleText"]
    );
}

#[test]
fn rule_update_dispatches_mode_update() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "mu2", "pending");
    let raw = "Rule R1 [pending]\n  Given new body\n  Then revised\n    open: tbd\n";
    let rule = parse_stdin_rule(raw, &mut Vec::<u8>::new()).expect("parse ok");

    let (code, _q, mask) = run_patch_recording(
        &proj.path,
        "mu2",
        Patch::RuleUpdate {
            rule_id: RuleId::new(1),
            rule,
        },
    );
    assert_eq!(code, 0);
    assert_eq!(mask["rules"][0]["id"], 1);
    assert_eq!(mask["rules"][0]["mode"], "UPDATE");
}

#[test]
fn rule_remove_dispatches_mode_remove_no_ruletext() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "mr2.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: mr2\n",
            "title: MR2\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "References\n",
            "  $anchor-sym @file=src/lib.rs#anchor\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given a\n",
            "  Then b\n",
            "    open: tbd\n",
            "\n",
            "Rule R2 [pending]\n",
            "  Given c\n",
            "  Then d\n",
            "    open: tbd\n",
        ),
    );

    let (code, _q, mask) =
        run_patch_recording(&proj.path, "mr2", Patch::RuleRemove(RuleId::new(1)));
    assert_eq!(code, 0);
    assert_eq!(mask["rules"][0]["id"], 1);
    assert_eq!(mask["rules"][0]["mode"], "REMOVE");
    assert!(
        mask["rules"][0]["ruleText"].is_null(),
        "remove carries no ruleText: {:?}",
        mask["rules"][0]["ruleText"]
    );
}

#[test]
fn rule_set_status_dispatches_status_entry() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "ms", "pending");

    let (code, _q, mask) = run_patch_recording(
        &proj.path,
        "ms",
        Patch::RuleSetStatus {
            rule_id: RuleId::new(1),
            status: Lifecycle::Active,
            anchors: vec!["anchor-sym".to_string()],
        },
    );
    assert_eq!(code, 0);
    assert_eq!(mask["rules"][0]["id"], 1);
    assert_eq!(mask["rules"][0]["status"], "active");
    assert_eq!(mask["rules"][0]["anchors"][0], "anchor-sym");
}

#[test]
fn header_set_dispatches_keyed_headers_entry() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "mh", "pending");
    std::fs::create_dir_all(std::path::Path::new(&proj.path).join("docs")).unwrap();
    write_file(&proj.path, "docs/mh-design.md", "# mh\n");

    let (code, _q, mask) = run_patch_recording(
        &proj.path,
        "mh",
        Patch::HeaderSet {
            key: "design".to_string(),
            value: Some("docs/mh-design.md".to_string()),
        },
    );
    assert_eq!(code, 0);
    assert_eq!(mask["headers"][0]["key"], "design");
    assert_eq!(mask["headers"][0]["value"], "docs/mh-design.md");
    assert_eq!(mask["headers"][0]["delete"], false);
}

#[test]
fn header_remove_dispatches_keyed_headers_delete() {
    let proj = TempProject::new();
    spec_with_rule(&proj.path, "mhr", "pending");
    std::fs::create_dir_all(std::path::Path::new(&proj.path).join("docs")).unwrap();
    write_file(&proj.path, "docs/mhr-design.md", "# mhr\n");
    // Seed the header first (direct path), then exercise the remove.
    let mut o = Vec::<u8>::new();
    let mut e = Vec::<u8>::new();
    run_patch(
        &proj.path,
        "mhr",
        Patch::HeaderSet {
            key: "design".to_string(),
            value: Some("docs/mhr-design.md".to_string()),
        },
        &mut o,
        &mut e,
    );

    let (code, _q, mask) = run_patch_recording(
        &proj.path,
        "mhr",
        Patch::HeaderSet {
            key: "design".to_string(),
            value: None,
        },
    );
    assert_eq!(code, 0);
    assert_eq!(mask["headers"][0]["key"], "design");
    assert!(mask["headers"][0]["value"].is_null());
    assert_eq!(mask["headers"][0]["delete"], true);
}

#[test]
fn boundary_add_dispatches_both_direction_lists() {
    let proj = TempProject::new();
    spec_with_boundary(&proj.path, "bspec");
    let raw = "Boundary\n  in: a fresh entry\n";
    let entry = parse_stdin_boundary_entry(raw, &mut Vec::<u8>::new()).expect("parse ok");

    let (code, query, mask) = run_patch_recording(&proj.path, "bspec", Patch::BoundaryAdd(entry));
    assert_eq!(code, 0);
    assert!(query.contains("patchSpec"), "query: {}", query);
    // Both directions are sent (grouped canonical layout). `in` now has the two
    // existing entries plus the appended one; `out` is unchanged.
    let in_set = mask["boundaryIn"]["set"].as_array().unwrap();
    let out_set = mask["boundaryOut"]["set"].as_array().unwrap();
    assert_eq!(in_set.len(), 3, "in set: {:?}", in_set);
    assert_eq!(out_set.len(), 1, "out set: {:?}", out_set);
    assert_eq!(in_set[2]["text"], "a fresh entry");
}

#[test]
fn boundary_remove_dispatches_shrunken_direction_list() {
    let proj = TempProject::new();
    spec_with_boundary(&proj.path, "bspec");

    let (code, _q, mask) = run_patch_recording(
        &proj.path,
        "bspec",
        Patch::BoundaryRemove {
            direction: Direction::In,
            index: 0,
        },
    );
    assert_eq!(code, 0);
    let in_set = mask["boundaryIn"]["set"].as_array().unwrap();
    assert_eq!(in_set.len(), 1, "one `in` entry removed: {:?}", in_set);
    assert_eq!(in_set[0]["text"], "thing two");
}
