//! TDD-red tests for P2-T14 — CLI agent affordances for the mask-patch path.
//!
//! These tests verify:
//! 1. `patch_dry_run_leaves_file` — `--dry-run` returns preview + fingerprint,
//!    leaves the file byte-identical on disk.
//! 2. `spec_read_rule_json_isolates` — `mast spec read <id> --rule N --format json`
//!    returns `{"ruleText": "...", "specFingerprint": "..."}` for R<N> only.
//! 3. `patch_returns_chainable_fingerprint` — a committed (non-dry-run) mask
//!    patch prints the NEW `baseFingerprint` so the next patch can chain CAS.

use clap::Parser;
use mast_cli::{dispatch_for_test, run_mask_patch, run_spec_read_rule_with_exec, Cli};
use mast_lang_testutil::{write_file, TempProject};

/// Card F5: `spec read <id> R<n>` formats the single rule through the corpus-free
/// GraphQL `formatRuleText` resolver via the injected stateless seam. Integration
/// tests link `mast-executor` (the production binary's executor), so they inject
/// the real corpus-free executor here — exactly as `cmd/mast` does.
const STATELESS: &mast_cli::StatelessExec = &mast_executor::run_in_process_stateless;

/// Create a minimal spec with a single pending rule.
fn spec_with_rule(proj: &TempProject) {
    write_file(
        &proj.path,
        "my-spec.mspec",
        concat!(
            "spec: my-spec\n",
            "title: Original Title\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given the system receives a request\n",
            "  Then it responds correctly\n",
            "    MUST validate: the response MUST be valid\n",
        ),
    );
}

/// A fake in-process executor for tests that need the mutation path.
/// This simulates a `patchSpec` mutation that sets the title to a known value,
/// returning a MutationResult JSON.
fn fake_exec_dry_run(
    _query: &str,
    vars: serde_json::Value,
    _root: &str,
) -> Result<serde_json::Value, String> {
    let mask = vars.get("mask").cloned().unwrap_or(serde_json::Value::Null);
    let title_set = mask
        .get("title")
        .and_then(|t| t.get("set"))
        .and_then(|s| s.as_str())
        .unwrap_or("unchanged");

    // Return a dry-run MutationResult with a formattedPreview and baseFingerprint.
    Ok(serde_json::json!({
        "patchSpec": {
            "success": true,
            "message": null,
            "findings": [],
            "formattedPreview": format!("spec: my-spec\ntitle: {}\nstatus: draft\nversion: 1\n", title_set),
            "baseFingerprint": "abcdef1234567890",
            "baselineMismatch": null,
            "warnings": []
        }
    }))
}

/// A fake executor for a committed (non-dry-run) patch.
fn fake_exec_committed(
    _query: &str,
    _vars: serde_json::Value,
    _root: &str,
) -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({
        "patchSpec": {
            "success": true,
            "message": null,
            "findings": [],
            "formattedPreview": null,
            "baseFingerprint": "newfingerprint9876543210",
            "baselineMismatch": null,
            "warnings": []
        }
    }))
}

/// A fake executor for a stale fingerprint (baseline mismatch).
fn fake_exec_mismatch(
    _query: &str,
    _vars: serde_json::Value,
    _root: &str,
) -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({
        "patchSpec": {
            "success": false,
            "message": "base fingerprint mismatch: expected stale123, found current456",
            "findings": [{
                "code": "gate/baseline-mismatch",
                "severity": "error",
                "line": 0,
                "col": 0,
                "message": "base fingerprint mismatch: expected stale123, found current456",
                "entry": null
            }],
            "formattedPreview": null,
            "baseFingerprint": "current456",
            "baselineMismatch": {
                "expected": "stale123",
                "found": "current456"
            },
            "warnings": []
        }
    }))
}

// ─── patch_dry_run_leaves_file ───────────────────────────────────────────────

/// Dry-run: `run_mask_patch` with `--dry-run` should return the formatted
/// preview and a `baseFingerprint` WITHOUT modifying the file on disk.
#[test]
fn patch_dry_run_leaves_file() {
    let proj = TempProject::new();
    spec_with_rule(&proj);

    let file_path = std::path::Path::new(&proj.path).join("my-spec.mspec");
    let before = std::fs::read_to_string(&file_path).expect("file exists");

    let mask_json = r#"{"title": {"set": "Dry Run Title"}}"#;
    let mut mask_cursor = std::io::Cursor::new(mask_json.as_bytes());
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();

    let code = run_mask_patch(
        &proj.path,
        "my-spec",
        Some("some_fingerprint"),
        true,  // dry_run = true
        false, // confirm
        false, // force_no_cas
        &mut mask_cursor,
        &mut out,
        &mut err,
        &fake_exec_dry_run,
    );

    // Command must succeed (exit 0).
    assert_eq!(
        code,
        0,
        "dry-run should exit 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );

    // File must be byte-identical (dry-run must not write).
    let after = std::fs::read_to_string(&file_path).expect("file still exists");
    assert_eq!(before, after, "dry-run must not modify the file on disk");

    // Output must contain the formattedPreview (the "what would change").
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("Dry Run Title")
            || stdout.contains("formattedPreview")
            || stdout.contains("preview"),
        "dry-run output should show preview; got: {stdout}"
    );

    // Output must include a baseFingerprint for chaining.
    assert!(
        stdout.contains("abcdef1234567890") || stdout.contains("fingerprint"),
        "dry-run output should include baseFingerprint; got: {stdout}"
    );
}

// ─── spec_read_rule_json_isolates ─────────────────────────────────────────────

/// `mast spec read <id> --rule N --format json` should return a JSON object
/// `{"ruleText": "...", "specFingerprint": "..."}` containing only R<N>.
#[test]
fn spec_read_rule_json_isolates() {
    let proj = TempProject::new();
    spec_with_rule(&proj);

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();

    let code =
        run_spec_read_rule_with_exec(&proj.path, "my-spec", 1, &mut out, &mut err, STATELESS);
    assert_eq!(
        code,
        0,
        "should exit 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );

    let stdout = String::from_utf8_lossy(&out);
    // Must be valid JSON.
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout).expect("output must be valid JSON");

    // Must contain `ruleText` with the R1 content.
    let rule_text = parsed
        .get("ruleText")
        .and_then(|v| v.as_str())
        .expect("ruleText field must be present");
    assert!(
        rule_text.contains("R1"),
        "ruleText must reference R1; got: {rule_text}"
    );
    assert!(
        rule_text.contains("responds correctly"),
        "ruleText must contain rule body; got: {rule_text}"
    );

    // Must contain `specFingerprint`.
    let fp = parsed
        .get("specFingerprint")
        .and_then(|v| v.as_str())
        .expect("specFingerprint field must be present");
    assert!(!fp.is_empty(), "specFingerprint must not be empty");
}

/// `--rule N` for a non-existent rule should exit non-zero.
#[test]
fn spec_read_rule_not_found_exits_one() {
    let proj = TempProject::new();
    spec_with_rule(&proj);

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();

    let code =
        run_spec_read_rule_with_exec(&proj.path, "my-spec", 99, &mut out, &mut err, STATELESS);
    assert_ne!(code, 0, "missing rule should exit non-zero");
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        stderr.contains("R99") || stderr.contains("not found") || stderr.contains("rule"),
        "stderr should mention the missing rule; got: {stderr}"
    );
}

// ─── patch_returns_chainable_fingerprint ─────────────────────────────────────

/// A committed patch (non-dry-run) must print the new `baseFingerprint` on
/// stdout so the agent can chain the next CAS write without a re-read.
#[test]
fn patch_returns_chainable_fingerprint() {
    let proj = TempProject::new();
    spec_with_rule(&proj);

    let mask_json = r#"{"title": {"set": "Updated Title"}}"#;
    let mut mask_cursor = std::io::Cursor::new(mask_json.as_bytes());
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();

    let code = run_mask_patch(
        &proj.path,
        "my-spec",
        Some("initial_fp"),
        false, // dry_run = false (committed)
        false, // confirm
        false, // force_no_cas
        &mut mask_cursor,
        &mut out,
        &mut err,
        &fake_exec_committed,
    );

    assert_eq!(
        code,
        0,
        "committed patch should exit 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );

    // Output must contain the NEW baseFingerprint for chaining.
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("newfingerprint9876543210"),
        "committed patch must print the new baseFingerprint for chaining; got: {stdout}"
    );
}

// ─── CLI-level dispatch tests (TDD-RED for BUGFIX-2) ────────────────────────
//
// These tests exercise the CLAP dispatch path (`dispatch_for_test`) rather than
// calling `run_mask_patch` directly. Before BUGFIX-2 was wired, there was no
// `mask` subcommand under `spec patch`, so every attempt resulted in "error:
// unrecognized subcommand 'mask'" — command unreachable.

/// `mast spec patch <id> mask --dry-run` must reach the mask-patch handler —
/// i.e., clap must recognize "mask" as a valid subcommand and dispatch to it.
///
/// The dispatch path matters more than the result: `dispatch_for_test` uses the
/// default stub executor (no real schema), so the exit will be 1 (executor
/// unavailable). The test verifies that:
/// 1. Clap parses `mask` successfully (no panic on `expect`).
/// 2. The failure is from the executor stub, NOT a clap "unrecognized subcommand"
///    (which would exit 2 and print a clap error to stderr).
///
/// TDD-RED: before BUGFIX-2, clap panics at `expect` because "mask" is unknown.
#[test]
fn cli_mask_patch_spec_dispatch_reaches_executor() {
    let proj = TempProject::new();
    write_file(&proj.path, "mast.toml", "specs_dir = \".\"\n");
    write_file(
        &proj.path,
        "my-spec.mspec",
        concat!(
            "spec: my-spec\n",
            "title: Original\n",
            "status: draft\n",
            "version: 1\n",
        ),
    );

    // A mask piped via stdin: set the title.
    let mask_json = r#"{"title": {"set": "New Title"}}"#;
    let mut stdin_cursor = std::io::Cursor::new(mask_json.as_bytes());
    let mut out = Vec::<u8>::new();
    let mut err_buf = Vec::<u8>::new();

    // Before BUGFIX-2, this panics because "mask" is an unrecognized subcommand.
    let cli = Cli::try_parse_from([
        "mast",
        "--root",
        &proj.path,
        "spec",
        "patch",
        "my-spec",
        "mask",
        "--dry-run",
    ])
    .expect("clap must parse mask subcommand");

    let code = dispatch_for_test(cli, &mut out, &mut err_buf, &mut stdin_cursor);
    let stderr = String::from_utf8_lossy(&err_buf);

    // The stub executor returns "unavailable" — so exit 1 is expected.
    // Exit 2 would mean clap rejected the subcommand (NOT the mask handler).
    // What we must NOT see is exit 2 or a clap "unrecognized subcommand" message.
    assert_ne!(code, 2, "must not exit 2 (clap error); stderr: {stderr}");
    assert!(
        !stderr.contains("unrecognized subcommand"),
        "must not get clap rejection; stderr: {stderr}"
    );
    // The executor stub message confirms the mask path was reached.
    assert!(
        stderr.contains("unavailable") || stderr.contains("in-process") || code == 1,
        "dispatch must reach the mask handler; code: {code}, stderr: {stderr}"
    );
}

/// `mast spec patch <id> mask` on a `.march` file must route to `patchMarch`
/// (not `patchSpec`) — kind-dispatched.
///
/// TDD-RED: fails before kind-detection is added to `run_mask_patch`.
#[test]
fn cli_mask_patch_march_kind_dispatched() {
    let proj = TempProject::new();
    // Create a minimal mast project so corpus loads.
    write_file(&proj.path, "mast.toml", "specs_dir = \".\"\n");
    write_file(
        &proj.path,
        "arch.march",
        concat!(
            "spec: arch\n",
            "title: Architecture\n",
            "status: pending\n",
            "version: 1\n",
        ),
    );

    // Empty mask for .march (components/edges would be set here).
    let mask_json = r#"{"components": [], "edges": []}"#;
    let mut stdin_cursor = std::io::Cursor::new(mask_json.as_bytes());
    let mut out = Vec::<u8>::new();
    let mut err_buf = Vec::<u8>::new();

    let cli = Cli::try_parse_from([
        "mast",
        "--root",
        &proj.path,
        "spec",
        "patch",
        "arch",
        "mask",
        "--dry-run",
    ])
    .expect("clap must parse mask subcommand");

    // Before BUGFIX-2, this exits non-zero (unknown spec OR unreachable path).
    // After: the in-process executor stub returns an error (no schema) but the
    // dispatch itself must be reachable (not a clap error). We test that the
    // exit is NOT caused by clap rejecting "mask".
    let code = dispatch_for_test(cli, &mut out, &mut err_buf, &mut stdin_cursor);
    let stderr = String::from_utf8_lossy(&err_buf);
    // The clap "unrecognized subcommand" path exits 2 with a specific message.
    assert!(
        !stderr.contains("unrecognized subcommand"),
        "dispatch must reach mask handler (not clap reject); stderr: {stderr}"
    );
    // Exit code 1 is acceptable (in-process executor unavailable in test build);
    // what is NOT acceptable is exit 2 from clap.
    assert_ne!(code, 2, "must not exit 2 (clap error); stderr: {stderr}");
}

/// `mast spec patch <id> rule set-status --status draft` should be rejected by
/// clap — `draft` is not a valid RULE status (only `pending`, `active`,
/// `amended`, `retired` are valid).
///
/// TDD-RED: before the cosmetic fix, clap accepts `draft` and `queued`
/// because `SetStatus` used the full `StatusFilter` enum.
#[test]
fn rule_set_status_rejects_draft_at_clap_level() {
    // `rule_id` is positional in the SetStatus variant; `--status` is long.
    let result = Cli::try_parse_from([
        "mast",
        "--root",
        "/tmp",
        "spec",
        "patch",
        "my-spec",
        "rule",
        "set-status",
        "1",
        "--status",
        "draft",
    ]);
    assert!(
        result.is_err(),
        "clap must reject 'draft' as a rule status; it accepted it"
    );
}

/// `mast spec patch <id> rule set-status <N> --status queued` should also be
/// rejected — `queued` is a valid SPEC status but not a valid RULE status.
///
/// TDD-RED: same fix as `draft`.
#[test]
fn rule_set_status_rejects_queued_at_clap_level() {
    let result = Cli::try_parse_from([
        "mast",
        "--root",
        "/tmp",
        "spec",
        "patch",
        "my-spec",
        "rule",
        "set-status",
        "1",
        "--status",
        "queued",
    ]);
    assert!(
        result.is_err(),
        "clap must reject 'queued' as a rule status; it accepted it"
    );
}

/// `mast spec patch <id> rule set-status <N> --status active` must still parse
/// successfully — `active` is a valid RULE status.
///
/// Regression guard: the cosmetic fix must not accidentally remove valid values.
#[test]
fn rule_set_status_accepts_active() {
    let result = Cli::try_parse_from([
        "mast",
        "--root",
        "/tmp",
        "spec",
        "patch",
        "my-spec",
        "rule",
        "set-status",
        "1",
        "--status",
        "active",
    ]);
    assert!(result.is_ok(), "clap must accept 'active' as a rule status");
}

/// A stale fingerprint (baseline mismatch) should exit 1 with a diagnostic.
#[test]
fn patch_stale_fingerprint_exits_one() {
    let proj = TempProject::new();
    spec_with_rule(&proj);

    let mask_json = r#"{"title": {"set": "Stale Write"}}"#;
    let mut mask_cursor = std::io::Cursor::new(mask_json.as_bytes());
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();

    let code = run_mask_patch(
        &proj.path,
        "my-spec",
        Some("stale123"),
        false,
        false,
        false,
        &mut mask_cursor,
        &mut out,
        &mut err,
        &fake_exec_mismatch,
    );

    assert_eq!(
        code,
        1,
        "stale fingerprint should exit 1; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        stderr.contains("mismatch")
            || stderr.contains("baseline")
            || stderr.contains("fingerprint"),
        "stderr should describe the mismatch; got: {stderr}"
    );
}
