//! Integration tests for `mast explain` — the binary-embedded teaching
//! reference over lint finding codes and curated language topics.
//!
//! Exercises the full clap → dispatch path via `dispatch_for_test` (no
//! subprocess): bare listing, one finding code, one topic, `--format json`
//! on every form, and the unknown-entry teaching error.

use clap::Parser;
use mast_cli::{dispatch_for_test, Cli};

fn run(args: &[&str]) -> (i32, String, String) {
    let cli = Cli::try_parse_from(args).expect("args must parse");
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let mut inn = std::io::empty();
    let code = dispatch_for_test(cli, &mut out, &mut err, &mut inn);
    (
        code,
        String::from_utf8(out).expect("stdout is utf-8"),
        String::from_utf8(err).expect("stderr is utf-8"),
    )
}

// ─── bare listing ──────────────────────────────────────────────────────────────

#[test]
fn bare_explain_lists_codes_and_topics() {
    let (code, out, err) = run(&["mast", "explain"]);
    assert_eq!(code, 0, "bare explain must exit 0; stderr: {err}");
    // Finding-code section: registry-derived entries with severity + gate.
    assert!(
        out.contains("Finding codes ("),
        "missing code section:\n{out}"
    );
    assert!(
        out.contains("unresolved-reference"),
        "listing must include linker codes:\n{out}"
    );
    assert!(
        out.contains("weasel-word"),
        "listing must include per-file codes:\n{out}"
    );
    assert!(
        out.contains("schema/empty-element"),
        "listing must include schema sub-codes:\n{out}"
    );
    // Topic section: all six curated topics.
    for topic in [
        "pipe-blocks",
        "placeholders",
        "cites",
        "graduation",
        "statuses",
        "file-kinds",
    ] {
        assert!(
            out.contains(topic),
            "listing must include topic {topic}:\n{out}"
        );
    }
}

#[test]
fn bare_listing_shows_severity_and_gate_columns() {
    let (_, out, _) = run(&["mast", "explain"]);
    let stale = out
        .lines()
        .find(|l| l.trim_start().starts_with("cite-stale-pin"))
        .expect("cite-stale-pin row present");
    assert!(
        stale.contains("warning") && stale.contains("link"),
        "cite-stale-pin row must show warning severity and link gate: {stale}"
    );
    let conflict = out
        .lines()
        .find(|l| l.trim_start().starts_with("target-conflict"))
        .expect("target-conflict row present");
    assert!(
        conflict.contains("report"),
        "target-conflict must show the report-only gate: {conflict}"
    );
}

// ─── one finding code ──────────────────────────────────────────────────────────

#[test]
fn explain_finding_code_renders_full_entry() {
    let (code, out, err) = run(&["mast", "explain", "unresolved-placeholder"]);
    assert_eq!(code, 0, "known code must exit 0; stderr: {err}");
    assert!(
        out.starts_with("unresolved-placeholder (error)"),
        "header must carry the code and severity:\n{out}"
    );
    assert!(
        out.contains("gate: write-gate"),
        "must state the gate:\n{out}"
    );
    // Registry-derived hint and example (single source of truth).
    assert!(
        out.contains("what it means / why it fires:"),
        "must render the hint section:\n{out}"
    );
    assert!(out.contains("example:"), "must render the example:\n{out}");
    // Curated remedy with exact commands.
    assert!(out.contains("remedy:"), "must render a remedy:\n{out}");
    assert!(
        out.contains("Define"),
        "the unresolved-placeholder remedy names the Define escape hatch:\n{out}"
    );
}

#[test]
fn explain_schema_sub_code_resolves() {
    let (code, out, _) = run(&["mast", "explain", "schema/empty-element"]);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("schema/empty-element (error)"),
        "schema codes route through FromStr into the registry:\n{out}"
    );
}

// ─── one topic ─────────────────────────────────────────────────────────────────

#[test]
fn explain_topic_renders_reference_body() {
    let (code, out, err) = run(&["mast", "explain", "statuses"]);
    assert_eq!(code, 0, "known topic must exit 0; stderr: {err}");
    assert!(
        out.contains("draft") && out.contains("queued") && out.contains("retired"),
        "statuses topic must cover the six spec statuses:\n{out}"
    );
    assert!(
        out.contains("pending/active/amended/retired")
            || (out.contains("[pending]") && out.contains("[retired]")),
        "statuses topic must cover the four rule chips:\n{out}"
    );
}

// ─── json mode ─────────────────────────────────────────────────────────────────

#[test]
fn explain_json_forms_are_valid_json() {
    // Bare listing.
    let (code, out, _) = run(&["mast", "explain", "--format", "json"]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&out).expect("bare json parses");
    assert!(
        v["codes"].as_array().map(|a| a.len()).unwrap_or(0) > 100,
        "codes array carries the full registry: {v}"
    );
    assert_eq!(
        v["topics"].as_array().map(|a| a.len()),
        Some(6),
        "topics array carries the six curated topics: {v}"
    );

    // One code.
    let (code, out, _) = run(&["mast", "explain", "cite-stale-pin", "--format", "json"]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&out).expect("code json parses");
    assert_eq!(v["kind"], "finding-code");
    assert_eq!(v["code"], "cite-stale-pin");
    assert_eq!(v["severity"], "warning");
    assert_eq!(v["barrier"], "link");
    assert!(v["hint"].is_string() && v["example"].is_string() && v["remedy"].is_string());

    // One topic.
    let (code, out, _) = run(&["mast", "explain", "pipe-blocks", "--format", "json"]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&out).expect("topic json parses");
    assert_eq!(v["kind"], "topic");
    assert_eq!(v["topic"], "pipe-blocks");
    assert!(
        v["body"].as_str().unwrap_or("").contains("line_width"),
        "pipe-blocks body must name the line_width budget: {v}"
    );
}

// ─── unknown entry ─────────────────────────────────────────────────────────────

#[test]
fn unknown_entry_teaches_bare_explain() {
    let (code, out, err) = run(&["mast", "explain", "definitely-not-a-thing"]);
    assert_eq!(code, 1, "unknown entry is a user error (exit 1)");
    assert!(out.is_empty(), "nothing on stdout for an unknown entry");
    assert!(
        err.contains("definitely-not-a-thing"),
        "error must echo the entry: {err}"
    );
    assert!(
        err.contains("mast explain"),
        "error must point at the bare listing: {err}"
    );
}

#[test]
fn near_miss_topic_gets_a_suggestion() {
    let (code, _, err) = run(&["mast", "explain", "graduate"]);
    assert_eq!(code, 1);
    assert!(
        err.contains("mast explain graduation"),
        "near-miss must suggest the graduation topic: {err}"
    );
}

// ─── discoverability wiring ────────────────────────────────────────────────────

#[test]
fn explain_parses_at_top_level() {
    Cli::try_parse_from(["mast", "explain"]).expect("bare explain must parse");
    Cli::try_parse_from(["mast", "explain", "weasel-word"]).expect("explain <code> must parse");
    Cli::try_parse_from(["mast", "explain", "cites", "--format", "json"])
        .expect("explain <topic> --format json must parse");
}
