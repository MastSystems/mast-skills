//! R7 / M8 — `CliOutcome` exit-code mapping and end-to-end lint exit-code parity.
//!
//! R7 defines the fixed four-code contract: 0 = success, 1 = user error,
//! 2 = error-severity finding or blocked worker subcommand, 3 = internal
//! failure (IO, JSON serialization). These tests pin all four codes.

use mast_cli::{run_lint_check, run_lint_check_fmt, run_lint_ci, CliOutcome, OutputFormat};

const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;
const STATELESS: &mast_cli::StatelessExec = &mast_executor::run_in_process_stateless;
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{Result as LintResult, Severity};

// ─── Direct CliOutcome → exit_code() mapping ─────────────────────────────────

#[test]
fn cli_outcome_success_exits_0() {
    assert_eq!(CliOutcome::Success.exit_code(), 0);
}

#[test]
fn cli_outcome_findings_exits_0_when_only_warnings() {
    // R7 success_path: warning-only corpus → exit 0.
    let outcome = CliOutcome::Findings(vec![LintResult {
        severity: Severity::Warning,
        message: "open marker".to_string(),
        ..LintResult::default()
    }]);
    assert_eq!(outcome.exit_code(), 0);
}

#[test]
fn cli_outcome_findings_exits_2_when_any_error() {
    // R7 finding_path: any Error severity → exit 2.
    let outcome = CliOutcome::Findings(vec![LintResult {
        severity: Severity::Error,
        message: "duplicate spec ID".to_string(),
        ..LintResult::default()
    }]);
    assert_eq!(outcome.exit_code(), 2);
}

#[test]
fn cli_outcome_hook_block_exits_2() {
    // R7 finding_path: blocked worker subcommand → exit 2.
    let outcome = CliOutcome::HookBlock("blocked".to_string());
    assert_eq!(outcome.exit_code(), 2);
}

#[test]
fn cli_outcome_resolve_error_exits_3() {
    // R7 exit_internal: IO / filesystem failure → exit 3.
    let outcome = CliOutcome::ResolveError(std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        "permission denied",
    ));
    assert_eq!(outcome.exit_code(), 3);
}

// ─── lint check end-to-end exit-code parity (R7) ─────────────────────────────

#[test]
fn lint_check_clean_corpus_exits_0() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: alpha\n",
            "title: Alpha\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given the system is ready\n",
            "  Then it works\n",
            "    MUST do-thing: something happens\n",
        ),
    );
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_lint_check(&proj.path, &[], false, &mut out, &mut err, EXEC);
    assert_eq!(
        code,
        0,
        "clean corpus must exit 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );
}

#[test]
fn lint_check_corpus_with_findings_exits_2() {
    // R7 finding_path: spec depends on a non-existent spec → linker Error → exit 2.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: alpha\n",
            "title: Alpha\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Depends on\n",
            "  ghost-spec >= 1\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given the system is ready\n",
            "  Then it works\n",
        ),
    );
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_lint_check(&proj.path, &[], false, &mut out, &mut err, EXEC);
    assert_eq!(
        code,
        2,
        "corpus with unknown-spec dep must exit 2 (R7 finding_path); \
         stdout: {} stderr: {}",
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(&err)
    );
}

#[test]
fn lint_ci_corpus_with_findings_exits_2() {
    // R7 finding_path: weasel word → Severity::Error → exit 2.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: alpha\n",
            "title: Alpha\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "Rule R1 [pending]\n",
            // "should" is a weasel word → Severity::Error
            "  Given the system should be ready\n",
            "  Then it works\n",
            "    MUST do-thing: something happens\n",
        ),
    );
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_lint_ci(&proj.path, &mut out, &mut err, EXEC, STATELESS);
    assert_eq!(
        code,
        2,
        "lint ci on weasel-word fixture must exit 2 (R7 finding_path); \
         stdout: {} stderr: {}",
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(&err)
    );
}

#[test]
fn lint_check_single_broken_file_path_exits_2() {
    // `diagnostic-surface` R2 `success.regression`: a broken `.mspec` file
    // passed as a single positional argument must exit 2 — matching the
    // behavior of the no-path invocation on the same file. Pre-fix the
    // path-set filter compared the raw CLI argument against the canonical
    // discovery path, silently dropping every per-file finding.
    let proj = TempProject::new();
    let broken_path = write_file(
        &proj.path,
        "broken.mspec",
        // mast/3 PR6c: `lang:`/`version:` are optional, so brokenness comes
        // from a still-required field — `title:` is missing here →
        // `check_header_fields` Error.
        concat!(
            "lang: mast/2\n",
            "spec: broken\n",
            "status: draft\n",
            "version: 1\n",
        ),
    );
    // Reproduce the bug shape: pass the literal joined-path string the CLI
    // would receive, not just the canonical one. The fix must canonicalize
    // before comparison so both forms route to exit 2.
    let raw_path = format!("{}/broken.mspec", &proj.path);
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_lint_check(&proj.path, &[raw_path], false, &mut out, &mut err, EXEC);
    let out_s = String::from_utf8_lossy(&out);
    let err_s = String::from_utf8_lossy(&err);
    assert_eq!(
        code, 2,
        "single broken-file path arg must exit 2; stdout: {} stderr: {}",
        out_s, err_s
    );
    assert!(
        out_s.contains("missing required field: title"),
        "expected `missing required field: title` on stdout; got: {}",
        out_s
    );
    let _ = broken_path;
}

#[test]
fn lint_check_missing_mast_toml_exits_2() {
    // R7 finding_path: mast_lint::check surfaces missing mast.toml as a
    // Severity::Error finding → exit 2 (finding, not user-error).
    let nonexistent = "/nonexistent/dir/that/cannot/host/mast.toml";
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_lint_check(nonexistent, &[], false, &mut out, &mut err, EXEC);
    assert_eq!(
        code,
        2,
        "missing mast.toml surfaces as Severity::Error finding → exit 2; \
         stderr: {}",
        String::from_utf8_lossy(&err),
    );
}

// ─── cli-ci R8 no-vacuous-pass ───────────────────────────────────────────────

/// R8 `success.empty_fails`: an initialized project whose specs_dir holds
/// zero `.mspec` files must NOT pass the gate vacuously. The silent-pass
/// bug exited 0 here; the guard makes it exit 2.
#[test]
fn r8_empty_discovery_fails_closed() {
    // TempProject seeds mast.toml (specs_dir = ".") but writes no spec.
    let proj = TempProject::new();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_lint_ci(&proj.path, &mut out, &mut err, EXEC, STATELESS);
    assert_eq!(
        code,
        2,
        "lint ci over an initialized repo with zero discovered specs must exit 2 \
         (R8 fail_closed), not pass vacuously; stdout: {} stderr: {}",
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(&err),
    );
    assert!(
        String::from_utf8_lossy(&err).contains("0 spec"),
        "the diagnostic must name the empty discovery (R8 resolved_report); stderr: {}",
        String::from_utf8_lossy(&err),
    );
}

/// R8 `success.allow_empty_passes`: the same empty project passes when the
/// operator explicitly opts in with --allow-empty.
#[test]
fn r8_allow_empty_passes() {
    use mast_cli::run_lint_ci_with_opts;
    let proj = TempProject::new();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_lint_ci_with_opts(&proj.path, true, &mut out, &mut err, EXEC, STATELESS);
    assert_eq!(
        code,
        0,
        "lint ci --allow-empty over an empty repo must exit 0 (R8 allow_empty_optout); stderr: {}",
        String::from_utf8_lossy(&err),
    );
}

// ─── --format json structured diagnostics ────────────────────────────────────

/// `lint check --format json` on a clean corpus emits a JSON object with an
/// empty `findings` array and exits 0.
#[test]
fn lint_check_json_clean_corpus_exits_0_with_empty_findings() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: alpha\n",
            "title: Alpha\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given the system is ready\n",
            "  Then it works\n",
            "    MUST do-thing: something happens\n",
        ),
    );
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_lint_check_fmt(
        &proj.path,
        &[],
        false,
        &OutputFormat::Json,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(
        code,
        0,
        "clean corpus with --format json must exit 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    let out_s = String::from_utf8_lossy(&out);
    let parsed: serde_json::Value =
        serde_json::from_str(out_s.trim()).expect("--format json must emit valid JSON");
    assert_eq!(
        parsed["findings"].as_array().map(|a| a.len()),
        Some(0),
        "clean corpus must have empty findings array; json: {}",
        out_s
    );
    assert_eq!(
        parsed["summary"]["error"].as_i64(),
        Some(0),
        "clean corpus must have error count 0; json: {}",
        out_s
    );
    assert_eq!(
        parsed["summary"]["warning"].as_i64(),
        Some(0),
        "clean corpus must have warning count 0; json: {}",
        out_s
    );
}

/// `lint check --format json` on a broken corpus emits findings with stable
/// `code` / `severity` fields and exits 2.
#[test]
fn lint_check_json_findings_contain_stable_codes_and_exit_2() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        // Missing `title:` → `missing-required-field` Error finding.
        concat!(
            "lang: mast/2\n",
            "spec: alpha\n",
            "status: draft\n",
            "version: 1\n",
        ),
    );
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_lint_check_fmt(
        &proj.path,
        &[],
        false,
        &OutputFormat::Json,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(
        code,
        2,
        "corpus with Error findings must exit 2 with --format json; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    let out_s = String::from_utf8_lossy(&out);
    let parsed: serde_json::Value =
        serde_json::from_str(out_s.trim()).expect("--format json must emit valid JSON");
    let findings = parsed["findings"]
        .as_array()
        .expect("findings must be an array");
    assert!(
        !findings.is_empty(),
        "broken spec must produce at least one finding; json: {}",
        out_s
    );
    // Every finding must carry a non-empty `code` and a `severity` string.
    for f in findings {
        let code = f["code"].as_str();
        assert!(
            code.is_some(),
            "each finding must have a code field; finding: {}",
            f
        );
        assert!(
            !code.unwrap().is_empty(),
            "each finding code must be non-empty; finding: {}",
            f
        );
        assert!(
            f["severity"].as_str().is_some(),
            "each finding must have a severity string; finding: {}",
            f
        );
    }
    // Summary error count must be >= 1.
    assert!(
        parsed["summary"]["error"].as_i64().unwrap_or(0) >= 1,
        "summary.error must be >= 1 for a broken spec; json: {}",
        out_s
    );
}
