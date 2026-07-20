/// R10: `mast cite ack` and `mast cite list` — citation management CLI.
use clap::Parser;
use mast_cli::{run_cite_ack, run_cite_list, Cli};
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::cite::{cite_hash, load_lockfile, lockfile_path, LOCKFILE_HEADER};

// ── Fixtures ──────────────────────────────────────────────────────────────────

const SPEC_B: &str = "\
lang: mast/2
spec: spec-b
title: Spec B
status: active
version: 1

Rule R1 [active]
  Given the system is running
  Then it MUST respond
";

fn spec_a_with_dep_and_cite(cite: &str) -> String {
    format!(
        "lang: mast/2\nspec: spec-a\ntitle: Spec A\nstatus: active\nversion: 1\n\
Depends on\n  spec-b >= 1\n\n\
Rule R1 [active]\n  Cites {}\n  Given the system starts\n  Then output\n",
        cite
    )
}

/// Write a minimal lockfile row for spec-a.R1 → spec-b.R1.
fn write_lockfile_row(proj: &TempProject, hash: &str) {
    let content = format!(
        "{}\nversion = 1\n\n[[entry]]\nfrom = \"spec-a.R1\"\nto = \"spec-b.R1\"\nhash = \"{}\"\nacked_at = \"2026-04-26T00:00:00Z\"\n",
        LOCKFILE_HEADER, hash
    );
    write_file(&proj.path, "mast.lock", &content);
}

/// Compute the real hash for spec-b R1.
fn real_hash_spec_b_r1() -> String {
    let buf =
        mast_lang_ast::AsciiBuffer::parse(SPEC_B.to_string()).expect("SPEC_B fixture is ASCII");
    let (sf, _) = mast_lang_parser::parse(&buf);
    let rule = sf.rules.iter().find(|r| r.rule_id.get() == 1).unwrap();
    cite_hash(rule)
}

// ── cite list ─────────────────────────────────────────────────────────────────

#[test]
fn cite_list_empty_corpus_produces_no_output() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "no-cites.mspec",
        "\
lang: mast/2\nspec: no-cites\ntitle: No Cites\nstatus: active\nversion: 1\n\n\
Rule R1 [active]\n  Given the system runs\n  Then it works\n",
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_list(&proj.path, "", &mut out, &mut err);
    assert_eq!(code, 0);
    assert!(out.is_empty(), "no cites → no output");
}

#[test]
fn cite_list_missing_lock_when_no_lockfile() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_list(&proj.path, "", &mut out, &mut err);
    assert_eq!(code, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("missing-lock"),
        "no lockfile → missing-lock; got: {stdout}"
    );
}

#[test]
fn cite_list_fresh_when_hash_matches() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    let hash = real_hash_spec_b_r1();
    write_lockfile_row(&proj, &hash);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_list(&proj.path, "", &mut out, &mut err);
    assert_eq!(code, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("fresh"),
        "correct hash → fresh; got: {stdout}"
    );
}

#[test]
fn cite_list_stale_when_hash_differs() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    let stale_hash = format!("{}{}", mast_lint::cite::CITE_HASH_PREFIX, "0".repeat(64));
    write_lockfile_row(&proj, &stale_hash);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_list(&proj.path, "", &mut out, &mut err);
    assert_eq!(code, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("stale"),
        "wrong hash → stale; got: {stdout}"
    );
}

#[test]
fn cite_list_rule_filter_restricts_output() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_list(&proj.path, "spec-a.R1", &mut out, &mut err);
    assert_eq!(code, 0);
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("spec-a.R1"),
        "filter must include matching rule"
    );
}

#[test]
fn cite_list_rule_filter_nonexistent_rule_produces_no_output() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_list(&proj.path, "spec-a.R99", &mut out, &mut err);
    assert_eq!(code, 0);
    assert!(out.is_empty(), "no cites on R99 → no output");
}

// ── cite ack: check mode ──────────────────────────────────────────────────────

#[test]
fn cite_ack_check_exits_zero_when_fresh() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    let hash = real_hash_spec_b_r1();
    write_lockfile_row(&proj, &hash);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_ack(&proj.path, "", false, "", true, &mut out, &mut err);
    assert_eq!(
        code,
        0,
        "all fresh → check exits 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );
}

/// R13 exit_code_alignment: stale citations are warning-severity (`stale_pin`).
/// `--check` must exit 0 for stale-only, matching `mast lint ci` which also
/// exits 0 for warning-only findings per `CliOutcome::exit_code`.
#[test]
fn cite_ack_check_exits_zero_for_stale_warning_r13() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    let stale = format!("{}{}", mast_lint::cite::CITE_HASH_PREFIX, "0".repeat(64));
    write_lockfile_row(&proj, &stale);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_ack(&proj.path, "", false, "", true, &mut out, &mut err);
    assert_eq!(
        code,
        0,
        "stale is warning-severity → check exits 0 per R13; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("stale"),
        "stale state must still appear in output"
    );
}

/// R13 exit_code_alignment: missing-lock is error-severity (`missing_lock`).
/// Both `mast cite ack --check` and `mast lint ci` must exit non-zero.
#[test]
fn cite_ack_check_exits_nonzero_for_missing_lock_error_severity_r13() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    // No lockfile — missing-lock is error-severity
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_ack(&proj.path, "", false, "", true, &mut out, &mut err);
    assert_ne!(
        code, 0,
        "missing-lock is error-severity → check exits non-zero per R13"
    );
}

#[test]
fn cite_ack_check_exits_nonzero_when_missing_lock() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    // No lockfile written
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_ack(&proj.path, "", false, "", true, &mut out, &mut err);
    assert_ne!(code, 0, "missing-lock → check exits non-zero");
}

#[test]
fn cite_ack_check_does_not_write_lockfile() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    // No lockfile
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    run_cite_ack(&proj.path, "", false, "", true, &mut out, &mut err);
    // Lockfile must still not exist
    let cfg = mast_config::load(&proj.path).unwrap();
    let lf_path = lockfile_path(&cfg);
    assert!(
        !lf_path.exists(),
        "--check must not create the lockfile; path: {lf_path:?}"
    );
}

// ── cite ack: write mode ──────────────────────────────────────────────────────

#[test]
fn cite_ack_all_writes_lockfile() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_ack(&proj.path, "", true, "", false, &mut out, &mut err);
    assert_eq!(
        code,
        0,
        "ack --all must exit 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    // Lockfile must now exist with the correct hash
    let cfg = mast_config::load(&proj.path).unwrap();
    let lf_path = lockfile_path(&cfg);
    let lf = load_lockfile(&lf_path).unwrap().unwrap();
    assert_eq!(lf.rows.len(), 1, "one row written");
    assert_eq!(lf.rows[0].from, "spec-a.R1");
    assert_eq!(lf.rows[0].to, "spec-b.R1");
    assert_eq!(lf.rows[0].hash, real_hash_spec_b_r1());
}

#[test]
fn cite_ack_single_rule_writes_only_that_rule() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_ack(
        &proj.path,
        "spec-a.R1",
        false,
        "",
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(
        code,
        0,
        "ack single rule must exit 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    let cfg = mast_config::load(&proj.path).unwrap();
    let lf = load_lockfile(&lockfile_path(&cfg)).unwrap().unwrap();
    assert_eq!(lf.rows.len(), 1);
    assert_eq!(lf.rows[0].hash, real_hash_spec_b_r1());
}

#[test]
fn cite_ack_all_then_check_exits_zero() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    // First ack everything
    run_cite_ack(&proj.path, "", true, "", false, &mut vec![], &mut vec![]);
    // Then check — should be fresh
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_ack(&proj.path, "", false, "", true, &mut out, &mut err);
    assert_eq!(code, 0, "after ack --all, --check must exit 0");
}

#[test]
fn cite_ack_prunes_dangling_rows() {
    let proj = TempProject::new();
    // spec-b exists; spec-a no longer cites anything
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        "lang: mast/2\nspec: spec-a\ntitle: Spec A\nstatus: active\nversion: 1\n\n\
Rule R1 [active]\n  Given the system starts\n  Then output\n",
    );
    // Manually create a lockfile with a dangling row
    let hash = real_hash_spec_b_r1();
    write_lockfile_row(&proj, &hash);
    // ack --all should prune the dangling row
    run_cite_ack(&proj.path, "", true, "", false, &mut vec![], &mut vec![]);
    let cfg = mast_config::load(&proj.path).unwrap();
    let lf = load_lockfile(&lockfile_path(&cfg)).unwrap().unwrap();
    assert!(
        lf.rows.is_empty(),
        "dangling row must be pruned; got: {:?}",
        lf.rows
    );
}

#[test]
fn cite_ack_upstream_filter_works() {
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_ack(
        &proj.path,
        "",
        false,
        "spec-b.R1",
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(
        code,
        0,
        "ack --upstream must exit 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    let cfg = mast_config::load(&proj.path).unwrap();
    let lf = load_lockfile(&lockfile_path(&cfg)).unwrap().unwrap();
    assert_eq!(lf.rows.len(), 1);
    assert_eq!(lf.rows[0].to, "spec-b.R1");
}

fn mast_bin() -> std::path::PathBuf {
    let p = mast_lang_testutil::mast_binary();
    assert!(
        p.exists(),
        "mast binary not found at {p:?} — run `cargo build` (cargo) \
         or declare `data = [\"//cmd/mast:mast\"]` on the rust_test (bazel)"
    );
    p
}

/// R13 local_check / documentation: `mast cite ack --help` must surface the
/// CI gate distinction so users wire `mast lint ci` into CI and `--check` into
/// local pre-commit hooks only.
#[test]
fn cite_ack_help_text_mentions_mast_lint_ci_r13() {
    let output = std::process::Command::new(mast_bin())
        .args(["cite", "ack", "--help"])
        .output()
        .expect("mast must run");
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(
        help.contains("mast lint ci"),
        "`mast cite ack --help` must mention `mast lint ci` as the CI gate; got:\n{help}"
    );
}

// ── cite command parses via clap ──────────────────────────────────────────────

#[test]
fn cite_ack_all_parses() {
    Cli::try_parse_from(["mast", "cite", "ack", "--all"]).expect("cite ack --all must parse");
}

#[test]
fn cite_ack_check_parses() {
    Cli::try_parse_from(["mast", "cite", "ack", "--check"]).expect("cite ack --check must parse");
}

#[test]
fn cite_ack_single_rule_parses() {
    Cli::try_parse_from(["mast", "cite", "ack", "spec-a.R1"]).expect("cite ack <rule> must parse");
}

#[test]
fn cite_ack_upstream_parses() {
    Cli::try_parse_from(["mast", "cite", "ack", "--upstream", "spec-b.R1"])
        .expect("cite ack --upstream must parse");
}

#[test]
fn cite_list_parses() {
    Cli::try_parse_from(["mast", "cite", "list"]).expect("cite list must parse");
}

#[test]
fn cite_list_with_rule_parses() {
    Cli::try_parse_from(["mast", "cite", "list", "spec-a.R1"])
        .expect("cite list <rule> must parse");
}

#[test]
fn cite_ack_preserves_acked_at_when_hash_unchanged() {
    // R9 idempotent_write: a no-op ack must retain the existing `acked_at`
    // value verbatim instead of bumping the timestamp. Otherwise re-acking
    // unchanged citations rewrites the lockfile bytes on every run.
    let proj = TempProject::new();
    write_file(&proj.path, "spec-b.mspec", SPEC_B);
    write_file(
        &proj.path,
        "spec-a.mspec",
        &spec_a_with_dep_and_cite("spec-b.R1"),
    );
    let real_hash = real_hash_spec_b_r1();
    write_lockfile_row(&proj, &real_hash);

    let cfg = mast_config::load(&proj.path).expect("config load");
    let lf_path = lockfile_path(&cfg);
    let before = load_lockfile(&lf_path).unwrap().unwrap();
    let original_acked_at = before.rows[0].acked_at.clone();
    assert_eq!(original_acked_at, "2026-04-26T00:00:00Z");

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_cite_ack(
        &proj.path,
        "spec-a.R1",
        false,
        "",
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(
        code,
        0,
        "ack must succeed; stderr={}",
        String::from_utf8_lossy(&err)
    );

    let after = load_lockfile(&lf_path).unwrap().unwrap();
    assert_eq!(
        after.rows[0].acked_at, original_acked_at,
        "no-op ack must preserve acked_at",
    );
}
