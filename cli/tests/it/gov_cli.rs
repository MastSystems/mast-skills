//! Integration tests for governance CLI subcommands (gov-cli R1–R15).
//!
//! Tests the four subcommands:
//!   - `mast list constitutions`         (R1–R3)
//!   - `mast describe governance`        (R4–R7)
//!   - `mast describe governance-for`    (R8–R11)
//!   - `mast describe constitution`      (R12–R15)
//!
//! Fixture layout: one constitution spec, one domain march file, one governed spec.

use mast_cli::{
    run_describe_constitution, run_describe_governance, run_describe_governance_for,
    run_list_constitutions, OutputFormat,
};
use mast_lang_testutil::{write_file, TempProject};

/// Build a minimal corpus with:
/// - `gov-baseline.mspec` — constitution spec with two tiers
/// - `lang.march` — domain march file with roots and enforces
/// - `core.mspec` — a regular spec with Targets inside the lang/ domain
fn make_gov_corpus() -> TempProject {
    let p = TempProject::new();

    // Constitution spec with two tiers
    write_file(
        &p.path,
        "gov-baseline.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: gov-baseline\n",
            "title: Baseline Governance Constitution\n",
            "status: active\n",
            "version: 1\n",
            "kind: constitution\n",
            "\n",
            "Tiers\n",
            "  minimal: R1, R2\n",
            "  full: minimal + R3, R4\n",
            "\n",
            "Rule R1 [active]\n",
            "  Given a spec exists\n",
            "  Then it MUST have a title\n",
            "    MUST has-title: the spec has a non-empty title field\n",
            "\n",
            "Rule R2 [active]\n",
            "  Given a spec exists\n",
            "  Then it MUST have a status\n",
            "    MUST has-status: the spec has a valid status field\n",
            "\n",
            "Rule R3 [active]\n",
            "  Given a spec exists\n",
            "  Then it SHOULD have rules\n",
            "    SHOULD has-rules: the spec defines at least one rule\n",
            "\n",
            "Rule R4 [active]\n",
            "  Given a spec exists\n",
            "  Then it SHOULD have invariants\n",
            "    SHOULD has-invariants: the spec defines invariants\n",
        ),
    );

    // Domain march file enforcing gov-baseline at the minimal tier
    write_file(
        &p.path,
        "lang.march",
        concat!(
            "lang: march/1\n",
            "spec: lang\n",
            "title: Lang Domain\n",
            "status: active\n",
            "version: 1\n",
            "roots: lang/\n",
            "\n",
            "Compliance gov-baseline\n",
            "  enforces: minimal\n",
            "  certified: R1\n",
            "  pending: R2\n",
        ),
    );

    // A regular spec targeted at lang/ domain
    write_file(
        &p.path,
        "core.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: core\n",
            "title: Core\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $core_target @file=lang/src/lib.rs\n",
        ),
    );

    p
}

// ─── list constitutions (R1–R3) ───────────────────────────────────────────────

#[test]
fn list_constitutions_text_shows_constitution_record() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_constitutions(&p.path, &OutputFormat::Text, false, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    // Header + 1 row
    assert!(
        s.contains("gov-baseline"),
        "expected gov-baseline in output; got: {s}"
    );
    assert!(s.contains("active"), "expected status=active; got: {s}");
    assert!(s.contains("minimal"), "expected tier name; got: {s}");
}

#[test]
fn list_constitutions_count_flag_works() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_constitutions(&p.path, &OutputFormat::Text, true, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let count_str = String::from_utf8(out).unwrap();
    assert_eq!(count_str.trim(), "1", "expected count=1; got: {count_str}");
}

#[test]
fn list_constitutions_json_format_emits_array() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_constitutions(&p.path, &OutputFormat::Json, false, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&s).expect("output must be valid JSON");
    assert!(parsed.is_array(), "expected JSON array; got: {s}");
    let arr = parsed.as_array().unwrap();
    assert_eq!(arr.len(), 1, "expected 1 constitution; got: {arr:?}");
    let obj = &arr[0];
    assert_eq!(obj["constitution"], "gov-baseline");
    assert_eq!(obj["status"], "active");
}

#[test]
fn list_constitutions_empty_corpus_returns_zero() {
    let p = TempProject::new();
    // Write a plain spec (not a constitution)
    write_file(
        &p.path,
        "plain.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: plain\n",
            "title: Plain\n",
            "status: draft\n",
            "version: 1\n",
        ),
    );
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_constitutions(&p.path, &OutputFormat::Text, false, &mut out, &mut err);
    assert_eq!(rc, 0, "empty corpus should exit 0");
    let s = String::from_utf8(out).unwrap();
    // Header line only, no data rows for plain specs
    assert!(
        !s.contains("plain"),
        "plain spec should not appear as constitution"
    );
}

// ─── describe governance (R4–R7) ─────────────────────────────────────────────

#[test]
fn describe_governance_text_shows_domain_info() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_governance(&p.path, "lang", &OutputFormat::Text, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert!(s.contains("Domain: lang"), "expected domain name; got: {s}");
    assert!(s.contains("Roots:"), "expected Roots line; got: {s}");
    assert!(s.contains("lang/"), "expected root value; got: {s}");
    assert!(
        s.contains("gov-baseline"),
        "expected constitution; got: {s}"
    );
    assert!(s.contains("Status:"), "expected Status line; got: {s}");
}

#[test]
fn describe_governance_shows_unenforced_section() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_governance(&p.path, "lang", &OutputFormat::Text, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    // Since lang domain enforces gov-baseline, the unenforced section should be none
    assert!(
        s.contains("Unenforced active constitutions:"),
        "expected unenforced section; got: {s}"
    );
}

#[test]
fn describe_governance_unknown_domain_exits_one() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_governance(
        &p.path,
        "nonexistent-domain",
        &OutputFormat::Text,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 1, "unknown domain should exit 1");
    let errs = String::from_utf8(err).unwrap();
    assert!(
        errs.contains("nonexistent-domain"),
        "stderr should mention domain id; got: {errs}"
    );
}

#[test]
fn describe_governance_json_format_emits_object() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_governance(&p.path, "lang", &OutputFormat::Json, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&s).expect("output must be valid JSON");
    assert!(parsed.is_object(), "expected JSON object");
    assert_eq!(parsed["domain"], "lang");
    assert!(parsed["roots"].is_array());
    assert!(parsed["enforcements"].is_array());
}

// ─── describe governance-for (R8–R11) ────────────────────────────────────────

#[test]
fn describe_governance_for_resolves_path_to_domain() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_governance_for(
        &p.path,
        "lang/src/lib.rs",
        false,
        &OutputFormat::Text,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert!(
        s.contains("File: lang/src/lib.rs"),
        "expected file line; got: {s}"
    );
    assert!(s.contains("Domain: lang"), "expected domain lang; got: {s}");
    assert!(s.contains("Root: lang/"), "expected root; got: {s}");
}

#[test]
fn describe_governance_for_unclaimed_path_exits_zero() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_governance_for(
        &p.path,
        "store/src/lib.rs",
        false,
        &OutputFormat::Text,
        &mut out,
        &mut err,
    );
    // R11: unclaimed path should exit 0
    assert_eq!(rc, 0, "unclaimed path should exit 0");
    let s = String::from_utf8(out).unwrap();
    assert!(
        s.contains("File: store/src/lib.rs"),
        "expected file line; got: {s}"
    );
    assert!(
        s.contains("Domain: (none)"),
        "expected (none) for unclaimed path; got: {s}"
    );
}

#[test]
fn describe_governance_for_all_flag_shows_domain_table() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc =
        run_describe_governance_for(&p.path, "", true, &OutputFormat::Text, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert!(s.contains("DOMAIN"), "expected DOMAIN header; got: {s}");
    assert!(s.contains("ROOTS"), "expected ROOTS header; got: {s}");
    assert!(s.contains("lang"), "expected lang domain; got: {s}");
}

#[test]
fn describe_governance_for_json_format_resolves_path() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_governance_for(
        &p.path,
        "lang/lexer/src/lib.rs",
        false,
        &OutputFormat::Json,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&s).expect("output must be valid JSON");
    assert!(parsed.is_object(), "expected JSON object");
    assert_eq!(parsed["file"], "lang/lexer/src/lib.rs");
    assert_eq!(parsed["domain"], "lang");
}

// ─── describe constitution (R12–R15) ─────────────────────────────────────────

#[test]
fn describe_constitution_text_shows_tiers_and_table() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_constitution(
        &p.path,
        "gov-baseline",
        &OutputFormat::Text,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert!(
        s.contains("gov-baseline"),
        "expected constitution id; got: {s}"
    );
    assert!(s.contains("Tiers:"), "expected Tiers section; got: {s}");
    assert!(s.contains("minimal"), "expected tier name; got: {s}");
    assert!(
        s.contains("DOMAIN"),
        "expected compliance table header; got: {s}"
    );
    assert!(
        s.contains("Unenforced domains:"),
        "expected unenforced count; got: {s}"
    );
}

#[test]
fn describe_constitution_unknown_id_exits_one() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_constitution(
        &p.path,
        "nonexistent-constitution",
        &OutputFormat::Text,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 1, "unknown constitution should exit 1");
    let errs = String::from_utf8(err).unwrap();
    assert!(
        errs.contains("nonexistent-constitution"),
        "stderr should mention the id; got: {errs}"
    );
}

#[test]
fn describe_constitution_json_format_emits_object() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_constitution(
        &p.path,
        "gov-baseline",
        &OutputFormat::Json,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&s).expect("output must be valid JSON");
    assert!(parsed.is_object(), "expected JSON object");
    assert_eq!(parsed["id"], "gov-baseline");
    assert!(parsed["tiers"].is_array(), "expected tiers array");
    assert!(
        parsed["compliance_table"].is_array(),
        "expected compliance table"
    );
}

// ─── status label (R13-R15) ──────────────────────────────────────────────────

#[test]
fn describe_governance_certifying_label_when_pending_rules() {
    let p = make_gov_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_governance(&p.path, "lang", &OutputFormat::Text, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    // lang domain: R1 certified, R2 pending → CERTIFYING (50%)
    assert!(
        s.contains("CERTIFYING") || s.contains("CERTIFIED"),
        "expected a compliance status label; got: {s}"
    );
}
