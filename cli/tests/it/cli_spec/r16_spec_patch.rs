use mast_cli::run_spec_patch_with_exec;
use mast_lang_ast::Lifecycle;
use mast_lang_testutil::{write_file, TempProject};

/// Real corpus-loading in-process GraphQL executor. Cards D+E+F routed
/// `run_spec_patch` through the `patchSpec` mask, so this direct-call test
/// injects the real executor instead of the engine-free default stub.
const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;

/// Real corpus-free stateless GraphQL executor (Card F6 signature symmetry; the
/// `RuleSetStatus` patch this path builds carries no rule body, so the stateless
/// exec is never actually invoked here).
const STATELESS_EXEC: &mast_cli::StatelessExec = &mast_executor::run_in_process_stateless;

/// 7-arg `run_spec_patch` shim preserving the prior call shape; threads `EXEC`
/// and the stateless exec.
#[allow(clippy::too_many_arguments)]
fn run_spec_patch(
    root: &str,
    spec_id: &str,
    rule_id: u32,
    new_status: Lifecycle,
    anchors: &[String],
    out: &mut dyn std::io::Write,
    err: &mut dyn std::io::Write,
) -> i32 {
    run_spec_patch_with_exec(
        root,
        spec_id,
        rule_id,
        new_status,
        anchors,
        out,
        err,
        EXEC,
        STATELESS_EXEC,
    )
}

/// Stage a minimal spec with a single `[pending]` rule and a `References`
/// block declaring `$anchor-sym`, so a post-patch lint that requires a
/// code anchor on `[active]` rules can attach `$anchor-sym` and pass.
/// The lint gate inside `run_spec_patch` (R8 `lint_gate_uniform`) is
/// what motivates carrying a real References block here — tests cannot
/// pretend the gate is absent any more.
fn spec_with_new_rule(root: &str, spec_id: &str, rule_n: u32) {
    write_file(
        root,
        &format!("{}.mspec", spec_id),
        &format!(
            concat!(
                "lang: mast/2\n",
                "spec: {}\n",
                "title: Test Spec\n",
                "status: pending\n",
                "version: 1\n",
                "\n",
                "References\n",
                "  $anchor-sym @file=src/lib.rs#anchor\n",
                "\n",
                "Rule R{} [pending]\n",
                "  Given something\n",
                "  Then it works\n",
                "    open: undecided detail\n",
            ),
            spec_id, rule_n
        ),
    );
}

// R16 success.three_doors: spec patch subcommand surfaces apply-typed-patch provenance.
#[test]
fn spec_patch_update_rule_status_active() {
    let proj = TempProject::new();
    spec_with_new_rule(&proj.path, "my-spec", 1);

    // R8 lint_gate_uniform: flipping a rule to [active] requires at least
    // one code anchor; pass `anchor-sym` (declared in the fixture's
    // References block) so the post-patch lint passes.
    let anchors = vec!["anchor-sym".to_string()];
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_patch(
        &proj.path,
        "my-spec",
        1,
        Lifecycle::Active,
        &anchors,
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("my-spec.mspec"),
        "stdout contains path: {}",
        stdout
    );

    let content = std::fs::read_to_string(std::path::Path::new(&proj.path).join("my-spec.mspec"))
        .expect("file exists");
    assert!(
        content.contains("[active $anchor-sym]"),
        "rule chip flipped to [active] with anchor: {}",
        content
    );
    // When the only rule is active, spec status flips from [pending] to [active]
    assert!(
        content.contains("status: active"),
        "spec status flipped to active: {}",
        content
    );
}

#[test]
fn spec_patch_update_rule_status_with_anchor() {
    let proj = TempProject::new();
    // The fixture declares `$anchor-sym` in a References block so the
    // post-patch lint gate (R8 `lint_gate_uniform`) passes — `[active]`
    // rules require a declared code anchor.
    spec_with_new_rule(&proj.path, "anchored", 1);

    let anchors = vec!["anchor-sym".to_string()];
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_patch(
        &proj.path,
        "anchored",
        1,
        Lifecycle::Active,
        &anchors,
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    let content = std::fs::read_to_string(std::path::Path::new(&proj.path).join("anchored.mspec"))
        .expect("file exists");
    assert!(
        content.contains("[active $anchor-sym]"),
        "anchor attached: {}",
        content
    );
}

#[test]
fn spec_patch_partial_rules_no_spec_status_flip() {
    let proj = TempProject::new();
    // The auto-flip logic (`if !any_new && sf.status == New { sf.status = Active }`)
    // must NOT alter the spec status when some rules remain [pending]. We use an
    // already-active spec with two [pending] rules and graduate only R1 — the
    // spec MUST stay [active] (the auto-flip's `status == New` precondition
    // does not fire) and R2 MUST stay [pending]. Pre-lint-gate the fixture used
    // a [pending] spec with two [pending] rules and graduated only R1, but with the
    // R8 lint gate in place that produces a structurally invalid post-patch
    // state ("spec is [pending] but rule R1 is [active]") and the linter rejects
    // it correctly. The current scenario preserves the partial-graduation
    // intent under a structurally valid pre/post-patch state.
    write_file(
        &proj.path,
        "multi.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: multi\n",
            "title: Multi\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "References\n",
            "  $anchor-sym @file=src/lib.rs#anchor\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given rule 1\n",
            "  Then ok\n",
            "    open: undecided detail\n",
            "\n",
            "Rule R2 [pending]\n",
            "  Given rule 2\n",
            "  Then ok\n",
            "    open: undecided detail\n",
        ),
    );

    // Only flip R1; R2 stays [pending]. Spec is already [active], so the
    // auto-flip code path is bypassed entirely; the assertion is that
    // run_spec_patch does not spuriously rewrite the spec status.
    let anchors = vec!["anchor-sym".to_string()];
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_patch(
        &proj.path,
        "multi",
        1,
        Lifecycle::Active,
        &anchors,
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    let content = std::fs::read_to_string(std::path::Path::new(&proj.path).join("multi.mspec"))
        .expect("file exists");
    assert!(
        content.contains("status: active"),
        "spec stays active (no spurious rewrite): {}",
        content
    );
    assert!(
        content.contains("Rule R1 [active $anchor-sym]"),
        "R1 graduated to active with anchor: {}",
        content
    );
    assert!(
        content.contains("Rule R2 [pending]"),
        "R2 stays [pending] while only R1 was patched: {}",
        content
    );
}

#[test]
fn spec_patch_unknown_spec_returns_exit1() {
    let proj = TempProject::new();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_patch(
        &proj.path,
        "no-such-spec",
        1,
        Lifecycle::Active,
        &[],
        &mut out,
        &mut err,
    );
    assert_eq!(code, 1);
    assert!(
        String::from_utf8_lossy(&err).contains("unknown spec"),
        "error message: {}",
        String::from_utf8_lossy(&err)
    );
}

#[test]
fn spec_patch_unknown_rule_returns_exit1() {
    let proj = TempProject::new();
    spec_with_new_rule(&proj.path, "my-spec", 1);

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_patch(
        &proj.path,
        "my-spec",
        99,
        Lifecycle::Active,
        &[],
        &mut out,
        &mut err,
    );
    assert_eq!(code, 1);
    assert!(
        String::from_utf8_lossy(&err).contains("unknown rule"),
        "error message: {}",
        String::from_utf8_lossy(&err)
    );
}

// R16 patch_subcommand: spec patch is the apply-typed-patch door.
// Verify the clap command tree parses the nested `spec patch <id> rule
// set-status <RULE_ID>` surface without error (replaces the flat
// `update-rule-status` subcommand per spec-access R10).
#[test]
fn spec_patch_clap_parse_succeeds() {
    use clap::Parser;
    use mast_cli::Cli;

    let result = Cli::try_parse_from([
        "mast",
        "spec",
        "patch",
        "my-spec",
        "rule",
        "set-status",
        "16",
        "--status",
        "active",
    ]);
    assert!(result.is_ok(), "clap parse failed: {:?}", result.err());
}

// R16 no_fourth_mutating_provenance: spec patch subcommand appears in spec help
// alongside create and write as exactly three content-producing doors.
#[test]
fn spec_patch_subcommand_visible_in_spec_help() {
    use clap::CommandFactory;
    use mast_cli::Cli;

    // Build the clap command and verify 'patch' is a subcommand of 'spec'
    let cmd = Cli::command();
    let spec_cmd = cmd
        .get_subcommands()
        .find(|s| s.get_name() == "spec")
        .expect("spec subcommand exists");

    let has_patch = spec_cmd.get_subcommands().any(|s| s.get_name() == "patch");
    assert!(has_patch, "'patch' must be a subcommand of 'spec'");

    // Verify the three content-producing doors are all present
    let spec_sub_names: Vec<&str> = spec_cmd.get_subcommands().map(|s| s.get_name()).collect();
    assert!(spec_sub_names.contains(&"create"), "create must exist");
    assert!(spec_sub_names.contains(&"write"), "write must exist");
    assert!(spec_sub_names.contains(&"patch"), "patch must exist");
}
