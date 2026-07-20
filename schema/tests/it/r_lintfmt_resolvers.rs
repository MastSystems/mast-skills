//! Resolver unit tests for the Card 1.1 narrow-waist read resolvers:
//! `lintCheck`, `format`, and `formatRule`.
//!
//! Each test stages a hermetic `TempProject`, builds the live corpus + the
//! linked-spec `GraduateContext` exactly as the in-process executor does, and
//! drives the resolver end-to-end through the assembled schema (the same
//! `build_schema()` + `execute_sync_with_graduate_ctx(...)` path the CLI read
//! transport uses). No mocks — real lint + format logic over real fixture
//! bytes.

use std::sync::Arc;

use async_graphql::Variables;
use mast_lang_testutil::{write_file, TempProject};
use mast_schema::{build_schema, execute_sync, execute_sync_with_graduate_ctx, GraduateContext};
use mast_store::Corpus;

/// A clean, lint-passing `.mspec` fixture with one rule.
///
/// The rule is `[pending]` (not `[active]`) so the spec is lint-clean without
/// declaring a `$symbol` code anchor — an `[active]`/`[amended]` rule requires
/// one (`lint-per-file-chips`). `[pending]` keeps the fixture minimal while
/// still exercising the rule-format path.
const CLEAN_SPEC: &str = concat!(
    "lang: mast/2\n",
    "spec: sample\n",
    "title: Sample spec for lint/format resolver tests\n",
    "status: active\n",
    "version: 1\n",
    "\n",
    "Define\n",
    "  thing: a sample thing\n",
    "\n",
    "Rule R1 [pending]\n",
    "  Given a {thing}\n",
    "  Then it is handled\n",
    "    MUST handled: the thing is handled\n",
);

/// Build the `(Corpus, GraduateContext)` pair for a project root the same way
/// `cmd/mast/src/in_process.rs` does — the linked-spec map rides in the
/// `GraduateContext` so `format` / `formatRule` reach the live AST without a
/// disk reload.
fn corpus_and_graduate_ctx(root: &str) -> (Arc<Corpus>, GraduateContext) {
    let (graph, _issues, root_str, specs_dir_str) =
        mast_lint::load_corpus_inputs(root).expect("load corpus inputs");
    let corpus = Arc::new(Corpus::from_specs(&graph, &root_str, &specs_dir_str));
    let graduate_inputs = mast_inspect::GraduateInputs::new(
        graph.specs,
        graph.archs.into_keys(),
        graph.vocabs.into_keys(),
    );
    let graduate_ctx = GraduateContext(Arc::new(graduate_inputs));
    (corpus, graduate_ctx)
}

#[test]
fn lint_check_reports_clean_corpus_with_zero_errors() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);

    let (corpus, _gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();
    // `lintCheck` needs only the corpus (it defaults `root` to `Corpus::root`).
    let resp = execute_sync(
        &schema,
        corpus,
        r#"{ lintCheck { errorCount warningCount findings { code severity message } } }"#,
    );
    assert!(resp.errors.is_empty(), "resolver errors: {:?}", resp.errors);

    let data = resp.data.into_json().expect("data is JSON");
    let lc = &data["lintCheck"];
    assert_eq!(lc["errorCount"], 0, "clean corpus should have zero errors");
    assert!(
        lc["findings"].as_array().is_some(),
        "findings must be a (possibly empty) array"
    );
}

#[test]
fn lint_check_surfaces_a_finding_for_a_broken_spec() {
    let project = TempProject::new();
    // An unresolved placeholder `{missing}` that no Define entry declares is a
    // per-file lint error — drives the finding-projection path.
    write_file(
        &project.path,
        "broken.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: broken\n",
            "title: Broken spec with an unresolved placeholder\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Rule R1 [active]\n",
            "  Given a {missing}\n",
            "  Then it fails\n",
            "    MUST fails: it fails\n",
        ),
    );

    let (corpus, _gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();
    let resp = execute_sync(
        &schema,
        corpus,
        r#"{ lintCheck { errorCount findings { code severity message file spec line col } } }"#,
    );
    assert!(resp.errors.is_empty(), "resolver errors: {:?}", resp.errors);

    let data = resp.data.into_json().expect("data is JSON");
    let lc = &data["lintCheck"];
    let findings = lc["findings"].as_array().expect("findings array");
    assert!(
        !findings.is_empty(),
        "broken spec should produce at least one finding"
    );
    // At least one ERROR-severity finding, and the error count agrees.
    let error_findings = findings.iter().filter(|f| f["severity"] == "ERROR").count();
    assert!(error_findings >= 1, "expected at least one ERROR finding");
    assert_eq!(
        lc["errorCount"].as_i64().expect("errorCount is int"),
        error_findings as i64,
        "errorCount must match the ERROR findings in the list"
    );
}

#[test]
fn format_returns_canonical_spec_text() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);

    let (corpus, gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();
    let resp = execute_sync_with_graduate_ctx(
        &schema,
        corpus,
        gctx,
        r#"{ format(specId: "sample") }"#,
        Variables::default(),
    );
    assert!(resp.errors.is_empty(), "resolver errors: {:?}", resp.errors);

    let data = resp.data.into_json().expect("data is JSON");
    let text = data["format"].as_str().expect("format returns a string");
    // Canonical text carries the header and the rule header.
    assert!(text.contains("spec: sample"), "got:\n{text}");
    assert!(text.contains("Rule R1"), "got:\n{text}");
    // Idempotency sanity: canonical output ends with a trailing newline.
    assert!(text.ends_with('\n'), "canonical text must end with newline");
}

#[test]
fn format_errors_on_unknown_spec() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);

    let (corpus, gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();
    let resp = execute_sync_with_graduate_ctx(
        &schema,
        corpus,
        gctx,
        r#"{ format(specId: "does-not-exist") }"#,
        Variables::default(),
    );
    assert!(
        !resp.errors.is_empty(),
        "unknown spec must produce a field error"
    );
    assert!(
        resp.errors[0].message.contains("unknown or non-mspec spec"),
        "unexpected error message: {}",
        resp.errors[0].message
    );
}

#[test]
fn format_rule_returns_single_rule_block() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);

    let (corpus, gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();
    let resp = execute_sync_with_graduate_ctx(
        &schema,
        corpus,
        gctx,
        r#"{ formatRule(specId: "sample", ruleId: 1) }"#,
        Variables::default(),
    );
    assert!(resp.errors.is_empty(), "resolver errors: {:?}", resp.errors);

    let data = resp.data.into_json().expect("data is JSON");
    let text = data["formatRule"]
        .as_str()
        .expect("formatRule returns a string");
    // The single-rule block starts at the `Rule R1` header (no leading blank
    // line) and carries the rule body, but NOT the spec header.
    assert!(text.starts_with("Rule R1"), "got:\n{text}");
    assert!(text.contains("Given a {thing}"), "got:\n{text}");
    assert!(
        !text.contains("spec: sample"),
        "single-rule text must not carry the spec header; got:\n{text}"
    );
}

#[test]
fn format_rule_errors_on_missing_rule() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);

    let (corpus, gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();
    let resp = execute_sync_with_graduate_ctx(
        &schema,
        corpus,
        gctx,
        r#"{ formatRule(specId: "sample", ruleId: 99) }"#,
        Variables::default(),
    );
    assert!(
        !resp.errors.is_empty(),
        "missing rule must produce a field error"
    );
    assert!(
        resp.errors[0].message.contains("no rule R99"),
        "unexpected error message: {}",
        resp.errors[0].message
    );
}

#[test]
fn format_rule_rejects_non_positive_rule_id() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);

    let (corpus, gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();
    let resp = execute_sync_with_graduate_ctx(
        &schema,
        corpus,
        gctx,
        r#"{ formatRule(specId: "sample", ruleId: 0) }"#,
        Variables::default(),
    );
    assert!(
        !resp.errors.is_empty(),
        "rule id 0 must produce a field error"
    );
    assert!(
        resp.errors[0].message.contains("rule ids must be >= 1"),
        "unexpected error message: {}",
        resp.errors[0].message
    );
}

// ─── Card 1.1b: lintCheck output-losslessness + formatText ───────────────────

/// A spec with an empty `Define` block trips `FindingCode::EmptyBlock`, which
/// is emitted via `error_at_range` — so it carries a hint, a multi-line
/// example, AND a span. This is the fixture that proves `lintCheck` is now
/// output-lossless (hint + example + range all survive the projection).
const EMPTY_DEFINE_SPEC: &str = concat!(
    "lang: mast/2\n",
    "spec: emptyblk\n",
    "title: Spec with an empty Define block\n",
    "status: active\n",
    "version: 1\n",
    "\n",
    "Define\n",
    "\n",
    "Rule R1 [pending]\n",
    "  Given a thing\n",
    "  Then it is handled\n",
    "    MUST handled: the thing is handled\n",
);

#[test]
fn lint_check_surfaces_hint_example_and_range() {
    let project = TempProject::new();
    write_file(&project.path, "emptyblk.mspec", EMPTY_DEFINE_SPEC);

    let (corpus, _gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();
    let resp = execute_sync(
        &schema,
        corpus,
        r#"{ lintCheck { findings {
            code message hint example
            range { startLine startCol endLine endCol }
        } } }"#,
    );
    assert!(resp.errors.is_empty(), "resolver errors: {:?}", resp.errors);

    let data = resp.data.into_json().expect("data is JSON");
    let findings = data["lintCheck"]["findings"]
        .as_array()
        .expect("findings array");

    // Locate the empty-block finding and assert the full diagnostic surface
    // round-trips: hint present, example present, range present.
    let eb = findings
        .iter()
        .find(|f| f["code"] == "empty-block")
        .unwrap_or_else(|| panic!("no empty-block finding in {findings:?}"));

    assert_eq!(
        eb["hint"], "the block was declared but has zero entries",
        "hint must survive the projection"
    );
    assert_eq!(
        eb["example"], "Define\n  term_a: a brief description",
        "multi-line example must survive verbatim"
    );
    assert!(
        eb["range"].is_object(),
        "range must be present for a span-carrying finding; got {:?}",
        eb["range"]
    );
    let range = &eb["range"];
    // EmptyBlock anchors a `Range::point(pos)`, so start == end and both are
    // the (positive) block-declaration coordinates.
    assert!(
        range["startLine"].as_i64().unwrap() >= 1,
        "startLine must be 1-based positive: {range:?}"
    );
    assert_eq!(
        range["startLine"], range["endLine"],
        "point span: lines equal"
    );
    assert_eq!(range["startCol"], range["endCol"], "point span: cols equal");
}

#[test]
fn format_text_formats_all_three_kinds() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);
    let (corpus, _gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();

    // `.mspec` — stateless, NOT the corpus member (different text).
    let mspec_text = concat!(
        "lang: mast/2\n",
        "spec: draft-only\n",
        "title: A draft never persisted to the corpus\n",
        "status: active\n",
        "version: 1\n",
        "\n",
        "Rule R1 [pending]\n",
        "  Given a thing\n",
        "  Then it is handled\n",
        "    MUST handled: the thing is handled\n",
    );
    let resp = execute_sync(
        &schema,
        corpus.clone(),
        &format!(
            r#"{{ formatText(text: {}, kind: MSPEC, width: 80) }}"#,
            serde_json::to_string(mspec_text).unwrap()
        ),
    );
    assert!(resp.errors.is_empty(), "mspec errors: {:?}", resp.errors);
    let out = resp.data.into_json().unwrap()["formatText"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(out.contains("spec: draft-only"), "got:\n{out}");
    assert!(out.ends_with('\n'), "canonical text ends with newline");

    // `.march`
    let march_text = concat!(
        "spec: draft-arch\n",
        "title: Draft arch\n",
        "status: pending\n",
        "version: 1\n",
        "roots: cfg/\n",
        "\n",
        "scanner Widget\n",
        "  port: load\n",
        "  expose: load\n",
    );
    let resp = execute_sync(
        &schema,
        corpus.clone(),
        &format!(
            r#"{{ formatText(text: {}, kind: MARCH, width: 100) }}"#,
            serde_json::to_string(march_text).unwrap()
        ),
    );
    assert!(resp.errors.is_empty(), "march errors: {:?}", resp.errors);
    let out = resp.data.into_json().unwrap()["formatText"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(out.contains("scanner Widget"), "got:\n{out}");

    // `.mtypes`
    let mtypes_text = concat!(
        "spec: draft-types\n",
        "title: Draft types\n",
        "status: pending\n",
        "version: 1\n",
        "default-edge-type: Connects\n",
        "\n",
        "EdgeTypes\n",
        "  edge-type Connects\n",
        "    semantics: a generic dependency edge\n",
    );
    let resp = execute_sync(
        &schema,
        corpus,
        &format!(
            r#"{{ formatText(text: {}, kind: MTYPES, width: 0) }}"#,
            serde_json::to_string(mtypes_text).unwrap()
        ),
    );
    assert!(resp.errors.is_empty(), "mtypes errors: {:?}", resp.errors);
    let out = resp.data.into_json().unwrap()["formatText"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(out.contains("edge-type Connects"), "got:\n{out}");
}

#[test]
fn format_text_errors_on_unparseable_input() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);
    let (corpus, _gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();

    let resp = execute_sync(
        &schema,
        corpus,
        r#"{ formatText(text: "lang: mast/2\nnot a header\n", kind: MSPEC) }"#,
    );
    assert!(
        !resp.errors.is_empty(),
        "unparseable text must produce a field error"
    );
    assert!(
        resp.errors[0].message.contains("formatText: parse error"),
        "unexpected error message: {}",
        resp.errors[0].message
    );
}

// ─── Card F2: formatRuleText (stateless single-rule resolver) ─────────────────

/// A clean two-rule `.mspec` text that is NOT a corpus member — the stateless
/// `formatRuleText` resolver parses it from scratch.
const FRT_DRAFT: &str = concat!(
    "lang: mast/2\n",
    "spec: draft-rules\n",
    "title: A draft never persisted to the corpus\n",
    "status: active\n",
    "version: 1\n",
    "\n",
    "Rule R1 [pending]\n",
    "  Given a thing\n",
    "  Then it is handled\n",
    "    MUST handled: the thing is handled\n",
    "\n",
    "Rule R2 [active]\n",
    "  Given another thing\n",
    "  Then it is also handled\n",
);

#[test]
fn format_rule_text_returns_single_rule_from_raw_text() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);
    let (corpus, _gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();

    let resp = execute_sync(
        &schema,
        corpus,
        &format!(
            r#"{{ formatRuleText(text: {}, ruleId: 2, kind: MSPEC) }}"#,
            serde_json::to_string(FRT_DRAFT).unwrap()
        ),
    );
    assert!(resp.errors.is_empty(), "resolver errors: {:?}", resp.errors);
    let out = resp.data.into_json().unwrap()["formatRuleText"]
        .as_str()
        .expect("formatRuleText returns a string")
        .to_string();
    assert!(out.starts_with("Rule R2"), "got:\n{out}");
    assert!(
        !out.contains("Rule R1"),
        "R2 block must not bleed R1:\n{out}"
    );
}

#[test]
fn format_rule_text_errors_on_missing_rule() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);
    let (corpus, _gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();

    let resp = execute_sync(
        &schema,
        corpus,
        &format!(
            r#"{{ formatRuleText(text: {}, ruleId: 99, kind: MSPEC) }}"#,
            serde_json::to_string(FRT_DRAFT).unwrap()
        ),
    );
    assert!(
        !resp.errors.is_empty(),
        "missing rule must produce a field error"
    );
    assert!(
        resp.errors[0]
            .message
            .contains("formatRuleText: no rule R99"),
        "unexpected error message: {}",
        resp.errors[0].message
    );
}

#[test]
fn format_rule_text_rejects_non_positive_rule_id() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);
    let (corpus, _gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();

    let resp = execute_sync(
        &schema,
        corpus,
        &format!(
            r#"{{ formatRuleText(text: {}, ruleId: 0, kind: MSPEC) }}"#,
            serde_json::to_string(FRT_DRAFT).unwrap()
        ),
    );
    assert!(
        !resp.errors.is_empty(),
        "ruleId 0 must produce a field error"
    );
    assert!(
        resp.errors[0]
            .message
            .contains("formatRuleText: invalid rule id 0"),
        "unexpected error message: {}",
        resp.errors[0].message
    );
}

#[test]
fn format_rule_text_errors_on_unparseable_input() {
    let project = TempProject::new();
    write_file(&project.path, "sample.mspec", CLEAN_SPEC);
    let (corpus, _gctx) = corpus_and_graduate_ctx(&project.path);
    let schema = build_schema();

    let resp = execute_sync(
        &schema,
        corpus,
        r#"{ formatRuleText(text: "lang: mast/2\nnot a header\n", ruleId: 1, kind: MSPEC) }"#,
    );
    assert!(
        !resp.errors.is_empty(),
        "unparseable text must produce a field error"
    );
    assert!(
        resp.errors[0]
            .message
            .contains("formatRuleText: parse error"),
        "unexpected error message: {}",
        resp.errors[0].message
    );
}
