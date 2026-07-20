//! `mast doctor` — phase diagnosis, output shapes, --fix, and the
//! diagnostic-not-a-gate exit contract (doctor R1, R4, R5, R6).

use clap::Parser;
use mast_cli::{Cli, Commands};
use mast_lang_testutil::{write_file, TempProject};
use std::cell::RefCell;

/// The real in-process executor. Card 2.5a routes doctor's corpus-backed lint
/// pass through the GraphQL `lintCheck` resolver via the `InProcessExec` seam,
/// so the doctor tests must drive `run_doctor` with the real executor (the same
/// pattern the `lint check` / `lint ci` integration tests use). `mast-cli`'s
/// `default_in_process_exec` is a stub that errs by design — only `cmd/mast`
/// (and tests, via this dev-dep) link the real `mast_executor`.
const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;

fn doctor(root: &str, extra: &[&str]) -> (i32, String, String) {
    let mut argv = vec!["mast", "--root", root, "doctor"];
    argv.extend_from_slice(extra);
    let cli = Cli::try_parse_from(argv).expect("doctor args parse");
    let args = match cli.command {
        Commands::Doctor(args) => args,
        _ => unreachable!("doctor helper always parses a `doctor` invocation"),
    };
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = mast_cli::run_doctor(
        &cli.root,
        args.format == "json",
        args.fix,
        args.list_phases,
        &mut out,
        &mut err,
        EXEC,
    );
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

/// R4 `always_zero_on_success` + R1 `no_hang`: doctor on a bare repo reports
/// P0 and exits 0 (a bare repo is a valid state, not an error), pointing at
/// `mast spec init`.
#[test]
fn bare_repo_reports_p0_exits_zero() {
    let dir = std::env::temp_dir().join(format!("mast_doctor_p0_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("readme.md"), "x").unwrap();

    let (code, out, _err) = doctor(dir.to_str().unwrap(), &[]);
    assert_eq!(code, 0, "doctor is diagnostic, not a gate — always exits 0");
    assert!(out.contains("P0") && out.contains("Bare"), "out:\n{out}");
    assert!(
        out.contains("mast spec init"),
        "must point at init; out:\n{out}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// R6 `narrow-fix` + `fix_idempotent`: `--fix` on a bare repo runs `spec init`
/// and re-diagnoses to P1; a second `--fix` is idempotent and still exits 0.
#[test]
fn fix_advances_p0_to_p1_idempotently() {
    let dir = std::env::temp_dir().join(format!("mast_doctor_fix_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let root = dir.to_str().unwrap();

    let (code, out, _err) = doctor(root, &["--fix"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("P1") && out.contains("Initialized"),
        "out:\n{out}"
    );
    assert!(dir.join("mast.toml").exists(), "fix must create mast.toml");
    // R6 `fix_idempotent`: --fix's P0→P1 `spec init` also scaffolds a
    // placeholder `.mastignore` at the repo root.
    assert!(
        dir.join(".mastignore").exists(),
        "fix must scaffold a .mastignore"
    );

    // Idempotent: second --fix still exits 0 and the repo is still P1.
    let (code2, out2, _e2) = doctor(root, &["--fix"]);
    assert_eq!(code2, 0);
    assert!(out2.contains("P1"), "second fix out:\n{out2}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// R1 short-circuit alignment: an initialized-but-specless repo is P1 (a
/// legitimate empty project, not P0).
#[test]
fn initialized_empty_repo_reports_p1() {
    let proj = TempProject::new(); // seeds mast.toml (specs_dir = ".")
    let (code, out, _err) = doctor(&proj.path, &[]);
    assert_eq!(code, 0);
    assert!(out.contains("P1"), "initialized repo is P1; out:\n{out}");
}

/// R4 short-circuit through P4: a repo with a feature spec but no attachment
/// is Specified (P4), still exit 0.
#[test]
fn specified_repo_reports_p4() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "spec: a\ntitle: A\nstatus: pending\nversion: 1\n",
    );
    let (code, out, _err) = doctor(&proj.path, &[]);
    assert_eq!(code, 0);
    assert!(
        out.contains("P4") && out.contains("Specified"),
        "out:\n{out}"
    );
}

/// R5 `json_via_serde` + `shape_invariance`: the json branch is valid JSON
/// with the stable key set, regardless of phase.
#[test]
fn json_output_is_valid_and_shape_stable() {
    let proj = TempProject::new();
    // Seed a .mastignore so the mastignore-present advisory stays silent and
    // this fully-initialized P1 repo has an empty findings array. Also create
    // the default `docs/` dir so the docs-dir advisory stays silent, and an
    // onboarded AGENTS.md so the agents-present / sentinel-zone advisories
    // stay silent too.
    write_file(&proj.path, ".mastignore", "# discovery ignore patterns\n");
    std::fs::create_dir_all(std::path::Path::new(&proj.path).join("docs")).unwrap();
    write_file(
        &proj.path,
        "AGENTS.md",
        "# Agents\n\n<!-- MAST:BEGIN -->\n<!-- MAST:PLACEHOLDER -->\n<!-- MAST:END -->\n",
    );
    let (code, out, _err) = doctor(&proj.path, &["--format", "json"]);
    assert_eq!(code, 0);
    let v: serde_json::Value =
        serde_json::from_str(&out).expect("doctor --format json is valid JSON");
    for key in [
        "phase",
        "phaseName",
        "phaseOrdinal",
        "healthy",
        "warningCount",
        "errorCount",
        "signals",
        "nextCommand",
        "findings",
    ] {
        assert!(v.get(key).is_some(), "json must carry `{key}`; got:\n{out}");
    }
    assert_eq!(v["phase"], "P1");
    assert_eq!(v["signals"]["mspec_count"], 0);
    // R5 `shape_invariance`: `findings` is present at every phase; on a clean
    // P1 repo it is the empty array, never omitted.
    assert_eq!(v["findings"], serde_json::json!([]), "got:\n{out}");
    assert_eq!(v["warningCount"], 0);
    assert_eq!(v["errorCount"], 0);
}

/// R7 `corpus-findings-projection` / `success.stale_target_surfaced`: a spec
/// whose `@file=path#symbol` target names a missing symbol surfaces the
/// linker's `FileRefMethodNotFound` finding (a projection of `mast_lint::check`,
/// not a re-derived check). P8: the finding is warning-severity, so it counts
/// in `warningCount` but no longer flips `healthy` — `healthy` reflects
/// blockers/errors only (a warnings-only corpus that `lint ci` passes is not
/// a trap). Doctor still exits 0 — findings are diagnostic, not a gate (R4).
#[test]
fn stale_target_surfaces_as_finding_not_healthy() {
    let proj = TempProject::new();
    // A real file the target resolves to, deliberately lacking the symbol the
    // spec references — so the linker emits FileRefMethodNotFound (a warning),
    // not FileRefPathMissing.
    write_file(&proj.path, "target.rs", "pub fn real_symbol() {}\n");
    write_file(
        &proj.path,
        "a.mspec",
        "spec: a\ntitle: A\nstatus: active\nversion: 1\n\n\
         Targets\n  $x @file=target.rs#NoSuchSymbol\n\n\
         Rule R1.r [active $x]\n  Given a precondition\n  Then an outcome\n\
         \u{20}   MUST m: the outcome MUST hold\n",
    );

    let (code, out, _err) = doctor(&proj.path, &["--format", "json"]);
    assert_eq!(code, 0, "advisory findings never gate the exit code (R4)");
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
    assert_eq!(
        v["healthy"], true,
        "a warning-severity finding must NOT flip healthy (P8: blockers/errors only); out:\n{out}"
    );
    assert!(
        v["warningCount"].as_i64().unwrap_or(0) >= 1,
        "the stale target must be counted in warningCount; out:\n{out}"
    );
    let findings = v["findings"].as_array().expect("findings array");
    assert!(
        findings
            .iter()
            .any(|f| f["code"] == "file-ref-method-not-found"),
        "stale @file=#symbol target must surface as a projected FileRefMethodNotFound \
         finding (R7 single_pass / inherits_drift); got:\n{out}"
    );
}

/// I1 `accumulating-diagnosis`: a malformed `mast.toml` is a blocker, but
/// doctor accumulates it into the finding set instead of aborting — it still
/// exits 0 (diagnostic-not-a-gate) and reports the blocker as a finding.
#[test]
fn malformed_config_accumulates_blocker_finding() {
    let proj = TempProject::new();
    // Corrupt the seeded mast.toml so config load fails with a parse error
    // (distinct from NoConfigFound, which is the legitimate P0 bare state).
    std::fs::write(
        std::path::Path::new(&proj.path).join("mast.toml"),
        "= not valid toml =",
    )
    .unwrap();

    let (code, out, _err) = doctor(&proj.path, &["--format", "json"]);
    assert_eq!(
        code, 0,
        "a config blocker is still a diagnosis, not a gate (R4); out:\n{out}"
    );
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
    assert_eq!(
        v["healthy"], false,
        "a blocker means not healthy; out:\n{out}"
    );
    let findings = v["findings"].as_array().expect("findings array");
    assert!(
        !findings.is_empty(),
        "the config blocker accumulates as one finding among many (I1); got:\n{out}"
    );
    assert!(
        v["blocker"]
            .as_str()
            .unwrap_or_default()
            .contains("config error"),
        "the blocker string is still surfaced; out:\n{out}"
    );
}

/// R8 `success.sentinel_missing_surfaced`: a repo whose `AGENTS.md` lacks the
/// mast sentinel zone yields exactly one advisory finding whose `hint` names
/// `mast context onboard`. Doctor still exits 0 (advisory, not a gate).
#[test]
fn sentinel_missing_surfaces_one_advisory() {
    let proj = TempProject::new(); // seeds mast.toml
    write_file(
        &proj.path,
        "AGENTS.md",
        "# Agents\n\nno sentinel zone here\n",
    );

    let (code, out, _err) = doctor(&proj.path, &["--format", "json"]);
    assert_eq!(code, 0, "advisory findings never gate the exit code (R4)");
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
    let findings = v["findings"].as_array().expect("findings array");
    let sentinel: Vec<_> = findings
        .iter()
        .filter(|f| {
            f["hint"]
                .as_str()
                .map(|h| h.contains("mast context onboard"))
                .unwrap_or(false)
        })
        .collect();
    assert_eq!(
        sentinel.len(),
        1,
        "an unmarked AGENTS.md yields exactly one `mast context onboard` advisory (R8 \
         success.sentinel_missing_surfaced); got:\n{out}"
    );
}

/// R8 `advisory_severity` / R4: a repo that produces an advisory finding still
/// exits 0 — advisory severity never affects doctor's exit code.
#[test]
fn advisory_finding_does_not_gate_exit() {
    let proj = TempProject::new();
    write_file(&proj.path, "AGENTS.md", "# Agents\n\nunmarked\n");

    let (code, _out, _err) = doctor(&proj.path, &["--format", "json"]);
    assert_eq!(
        code, 0,
        "advisory severity must never flip the exit code (R8 advisory_severity / R4)"
    );
}

/// I1 `accumulating-diagnosis`: a malformed `mast.toml` (degraded config tier)
/// PLUS a present-but-unmarked `AGENTS.md` yields BOTH the config blocker
/// finding AND the fs-tier sentinel finding in one run — proving the degraded
/// config tier did not abort the filesystem tier. Exit 0.
#[test]
fn degraded_config_tier_does_not_abort_fs_tier() {
    let proj = TempProject::new();
    write_file(&proj.path, "AGENTS.md", "# Agents\n\nunmarked\n");
    // Corrupt the seeded mast.toml: config load fails (a blocker), but the
    // fs-tier sentinel check must still run.
    std::fs::write(
        std::path::Path::new(&proj.path).join("mast.toml"),
        "= not valid toml =",
    )
    .unwrap();

    let (code, out, _err) = doctor(&proj.path, &["--format", "json"]);
    assert_eq!(code, 0, "diagnostic, not a gate (R4); out:\n{out}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
    let findings = v["findings"].as_array().expect("findings array");

    let has_config_blocker = findings.iter().any(|f| {
        f["message"]
            .as_str()
            .map(|m| m.contains("config error"))
            .unwrap_or(false)
    });
    let has_sentinel = findings.iter().any(|f| {
        f["hint"]
            .as_str()
            .map(|h| h.contains("mast context onboard"))
            .unwrap_or(false)
    });
    assert!(
        has_config_blocker,
        "the malformed-config blocker must accumulate as a finding (I1); got:\n{out}"
    );
    assert!(
        has_sentinel,
        "the fs-tier sentinel check must still run despite the degraded config tier \
         (I1 accumulating-diagnosis); got:\n{out}"
    );
}

/// P2 (foreign-blind eval): an initialized repo with NO AGENTS.md anywhere
/// yields the `agents-present` advisory whose hint names `mast context
/// onboard` — the cold-start state is never silent past P1.
#[test]
fn missing_agents_md_surfaces_onboard_advisory() {
    let proj = TempProject::new(); // seeds mast.toml, no AGENTS.md

    let (code, out, _err) = doctor(&proj.path, &["--format", "json"]);
    assert_eq!(code, 0, "advisory findings never gate the exit code (R4)");
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
    let findings = v["findings"].as_array().expect("findings array");
    let onboard: Vec<_> = findings
        .iter()
        .filter(|f| {
            f["message"]
                .as_str()
                .map(|m| m.contains("no AGENTS.md found"))
                .unwrap_or(false)
                && f["hint"]
                    .as_str()
                    .map(|h| h.contains("mast context onboard"))
                    .unwrap_or(false)
        })
        .collect();
    assert_eq!(
        onboard.len(),
        1,
        "a P1+ repo without AGENTS.md yields exactly one agents-present advisory; got:\n{out}"
    );
}

/// P8 discoverability: `mast doctor --list-phases` enumerates the full ladder
/// (every ordinal P0..P7, name, entry criteria, next command) without probing
/// the repo, in both text and JSON.
#[test]
fn list_phases_enumerates_full_ladder() {
    let proj = TempProject::new();

    let (code, out, _err) = doctor(&proj.path, &["--list-phases"]);
    assert_eq!(code, 0);
    for token in [
        "P0",
        "P1",
        "P2",
        "P3",
        "P4",
        "P5",
        "P6",
        "P7",
        "Bare",
        "Initialized",
        "Architecture",
        "Vocabulary",
        "Specified",
        "Attached",
        "Governed",
        "Linked",
        "next:",
    ] {
        assert!(
            out.contains(token),
            "ladder must show `{token}`; out:\n{out}"
        );
    }

    let (code_j, out_j, _err_j) = doctor(&proj.path, &["--list-phases", "--format", "json"]);
    assert_eq!(code_j, 0);
    let v: serde_json::Value = serde_json::from_str(&out_j).expect("valid JSON");
    let phases = v["phases"].as_array().expect("phases array");
    assert_eq!(phases.len(), 8, "all 8 phases enumerated; got:\n{out_j}");
    for (i, p) in phases.iter().enumerate() {
        assert_eq!(p["phaseOrdinal"], i as u64, "ladder order; got:\n{out_j}");
        for key in ["phase", "phaseName", "entryCriteria", "nextCommand"] {
            assert!(
                p.get(key)
                    .and_then(|x| x.as_str())
                    .is_some_and(|s| !s.is_empty()),
                "phase {i} must carry non-empty `{key}`; got:\n{out_j}"
            );
        }
    }
}

/// R8 `mastignore-present`: a repo with no `.mastignore` at its root yields one
/// advisory finding whose `hint` points at `mast spec init` / `.mastignore`.
/// Doctor still exits 0 (advisory, not a gate).
#[test]
fn missing_mastignore_surfaces_one_advisory() {
    let proj = TempProject::new(); // seeds mast.toml, but no .mastignore
    let root_path = std::path::Path::new(&proj.path);
    assert!(
        !root_path.join(".mastignore").exists(),
        "fresh TempProject must not seed a .mastignore"
    );

    let (code, out, _err) = doctor(&proj.path, &["--format", "json"]);
    assert_eq!(code, 0, "advisory findings never gate the exit code (R4)");
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
    let findings = v["findings"].as_array().expect("findings array");
    let mastignore: Vec<_> = findings
        .iter()
        .filter(|f| {
            f["hint"]
                .as_str()
                .map(|h| h.contains(".mastignore") || h.contains("mast spec init"))
                .unwrap_or(false)
                && f["message"]
                    .as_str()
                    .map(|m| m.contains(".mastignore"))
                    .unwrap_or(false)
        })
        .collect();
    assert_eq!(
        mastignore.len(),
        1,
        "a repo without .mastignore yields exactly one mastignore-present advisory \
         (R8); got:\n{out}"
    );
}

/// Config-tier `required-config-keys`: a repo whose resolved `docs_dir` (the
/// implicit `<root>/docs` default, which `mast_config::load` does NOT
/// stat-verify) is missing yields exactly one advisory naming the docs
/// directory. Doctor still exits 0 (advisory, not a gate).
#[test]
fn missing_docs_dir_surfaces_one_advisory() {
    let proj = TempProject::new(); // seeds mast.toml, no docs/ dir
    assert!(
        !std::path::Path::new(&proj.path).join("docs").exists(),
        "fresh TempProject must not seed a docs/ dir"
    );

    let (code, out, _err) = doctor(&proj.path, &["--format", "json"]);
    assert_eq!(code, 0, "advisory findings never gate the exit code (R4)");
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
    let findings = v["findings"].as_array().expect("findings array");
    let docs: Vec<_> = findings
        .iter()
        .filter(|f| {
            f["message"]
                .as_str()
                .map(|m| m.contains("docs directory does not exist"))
                .unwrap_or(false)
        })
        .collect();
    assert_eq!(
        docs.len(),
        1,
        "a repo whose docs_dir is missing yields exactly one docs-dir advisory; got:\n{out}"
    );
}

/// Config-tier `required-config-keys` (negative): a repo whose `docs/` dir
/// exists yields no docs-dir advisory.
#[test]
fn present_docs_dir_yields_no_advisory() {
    let proj = TempProject::new();
    std::fs::create_dir_all(std::path::Path::new(&proj.path).join("docs")).unwrap();

    let (code, out, _err) = doctor(&proj.path, &["--format", "json"]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
    let findings = v["findings"].as_array().expect("findings array");
    let docs: Vec<_> = findings
        .iter()
        .filter(|f| {
            f["message"]
                .as_str()
                .map(|m| m.contains("docs directory does not exist"))
                .unwrap_or(false)
        })
        .collect();
    assert!(
        docs.is_empty(),
        "a repo with a docs/ dir emits no docs-dir advisory; got:\n{out}"
    );
}

/// R8 `mastignore-present` (negative): a repo that already has a `.mastignore`
/// at its root yields no mastignore advisory.
#[test]
fn present_mastignore_yields_no_advisory() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        ".mastignore",
        "# discovery ignore patterns\nvendor/\n",
    );

    let (code, out, _err) = doctor(&proj.path, &["--format", "json"]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
    let findings = v["findings"].as_array().expect("findings array");
    let mastignore: Vec<_> = findings
        .iter()
        .filter(|f| {
            f["message"]
                .as_str()
                .map(|m| m.contains(".mastignore"))
                .unwrap_or(false)
        })
        .collect();
    assert!(
        mastignore.is_empty(),
        "a repo with a .mastignore emits no mastignore advisory; got:\n{out}"
    );
}

/// Card 2.5a (narrow waist, transport only): doctor's corpus-backed lint pass
/// routes through the GraphQL `lintCheck` resolver via the injected
/// `InProcessExec` seam, NOT a direct `mast_lint::check` call. A *recording*
/// fake exec that delegates to the real `run_in_process` proves the lint query
/// genuinely flows through the seam (it observes a `lintCheck` query), while the
/// findings stay genuine (no mock data) and the diagnosis still exits 0.
///
/// A P4 repo (a feature spec with a stale `@file=#symbol` target, no
/// attachment) is the first phase where the lint pass runs, so the seam must be
/// hit exactly there and the projected `FileRefMethodNotFound` finding must
/// still surface — byte-identical to the pre-routing direct call.
#[test]
fn doctor_lint_routes_through_lintcheck_seam() {
    let proj = TempProject::new();
    // A real target file lacking the referenced symbol → the linker emits
    // FileRefMethodNotFound, exercising the corpus-backed lint pass at P4.
    write_file(&proj.path, "target.rs", "pub fn real_symbol() {}\n");
    write_file(
        &proj.path,
        "a.mspec",
        "spec: a\ntitle: A\nstatus: active\nversion: 1\n\n\
         Targets\n  $x @file=target.rs#NoSuchSymbol\n\n\
         Rule R1.r [active $x]\n  Given a precondition\n  Then an outcome\n\
         \u{20}   MUST m: the outcome MUST hold\n",
    );

    // Recording fake: records every query string it is handed, then delegates
    // to the real in-process executor so the findings are genuine.
    let queries: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let recording = |query: &str, vars: serde_json::Value, root: &str| {
        queries.borrow_mut().push(query.to_string());
        mast_executor::run_in_process(query, vars, root)
    };
    let recording_exec: &mast_cli::InProcessExec = &recording;

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = mast_cli::run_doctor(
        &proj.path,
        true,  // json
        false, // fix
        false, // list_phases
        &mut out,
        &mut err,
        recording_exec,
    );
    assert_eq!(
        code,
        0,
        "doctor is diagnostic, not a gate — always exits 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );

    // The lint pass genuinely flowed through the seam: a `lintCheck` query was
    // observed by the recording exec.
    let saw_lint_check = queries.borrow().iter().any(|q| q.contains("lintCheck"));
    assert!(
        saw_lint_check,
        "doctor's corpus-backed lint pass must route a `lintCheck` query through the \
         InProcessExec seam (Card 2.5a); observed queries: {:?}",
        queries.borrow()
    );

    // The findings projected via `lintCheck` are byte-identical to the prior
    // direct `mast_lint::check` call: the stale @file=#symbol target still
    // surfaces as FileRefMethodNotFound and counts as a warning (P8: healthy
    // reflects blockers/errors only, so it stays true here).
    let out_str = String::from_utf8_lossy(&out);
    let v: serde_json::Value = serde_json::from_str(&out_str).expect("valid JSON");
    assert_eq!(
        v["healthy"], true,
        "a warning-severity stale target must not flip healthy (P8); out:\n{out_str}"
    );
    assert!(
        v["warningCount"].as_i64().unwrap_or(0) >= 1,
        "the stale target must count in warningCount; out:\n{out_str}"
    );
    let findings = v["findings"].as_array().expect("findings array");
    assert!(
        findings
            .iter()
            .any(|f| f["code"] == "file-ref-method-not-found"),
        "the stale target finding must survive the lintCheck routing unchanged; got:\n{out_str}"
    );
}
