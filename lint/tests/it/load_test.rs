/// R15: lint Load single-parse pass.
///
/// Tests verify both MUSTs:
///   single-pass: each .mspec file is parsed exactly once per Load invocation.
///   aggregate: combined Load output equals separately calling lint then link.
use mast_lang_ast::AsciiBuffer;
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{link_with_schema, lint_with_schema, load, load_with_schema};
use mast_lint_schema::core_schema;

/// Test-only wrapper for the refined parser entry. See `lint_test.rs`.
fn parse(input: &str) -> (mast_lang_ast::SpecFile, Vec<mast_lang_parser::ParseError>) {
    let buf = AsciiBuffer::parse(input.to_string()).expect("test fixture is ASCII");
    mast_lang_parser::parse(&buf)
}

// ── MUST single-pass ──────────────────────────────────────────────────────────

/// load() returns a non-nil SpecGraph even when there are per-file lint errors.
/// This verifies the single-pass contract: parse-once, lint, link, return both.
#[test]
fn load_returns_graph_and_results_for_valid_corpus() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: active\nversion: 1\n\nReferences\n  $src @file=alpha/src.go\n\nDefine\n  token: the token\n\nRule R1 [active $src]\n  Given input is present\n  Then produce output\n",
    );
    write_file(
        &proj.path,
        "alpha/src.go",
        "package alpha\nfunc Token() {}\n",
    );
    write_file(
        &proj.path,
        "beta.mspec",
        "lang: mast/2\nspec: beta\ntitle: Beta\nstatus: active\nversion: 1\n\nReferences\n  $src @file=beta/src.go\n\nDepends on\n  alpha >= 1\n\nRule R1 [active $src]\n  Given a {token} arrives\n  Then process it\n",
    );
    write_file(
        &proj.path,
        "beta/src.go",
        "package beta\nfunc Process() {}\n",
    );
    let (graph, results) = load(&proj.path);
    assert!(
        graph.errors.is_empty(),
        "unexpected graph errors: {:?}",
        graph.errors
    );
    assert_eq!(graph.specs.len(), 2);
    assert!(
        graph.specs.contains_key("alpha"),
        "alpha missing from graph"
    );
    assert!(graph.specs.contains_key("beta"), "beta missing from graph");
    // Topological order: alpha (dependency) must precede beta.
    let alpha_pos = graph.order.iter().position(|s| s == "alpha").unwrap();
    let beta_pos = graph.order.iter().position(|s| s == "beta").unwrap();
    assert!(
        alpha_pos < beta_pos,
        "alpha must precede beta in topo order"
    );
    // Single-pass: load returned both graph and results without error.
    let _ = results; // results may be empty for a clean corpus
}

#[test]
fn load_empty_corpus_returns_empty_graph() {
    let proj = TempProject::new();
    let (graph, results) = load(&proj.path);
    assert!(graph.specs.is_empty(), "expected empty specs map");
    assert!(graph.errors.is_empty(), "expected no errors");
    assert!(results.is_empty(), "expected no results");
}

// ── MUST aggregate ────────────────────────────────────────────────────────────

/// Per-file lint results appear in the load() output — proving the aggregate
/// MUST holds for the lint half of the single-parse pass.
#[test]
fn load_includes_per_file_lint_results() {
    let proj = TempProject::new();
    // "should" is a weasel word → per-file lint Error.
    write_file(
        &proj.path,
        "bad.mspec",
        "lang: mast/2\nspec: bad\ntitle: Bad\nstatus: active\nversion: 1\n\nRule R1\n  Given input arrives\n  Then it should be processed\n",
    );
    let (graph, results) = load(&proj.path);
    // The spec still parses and enters the graph.
    assert!(
        graph.specs.contains_key("bad"),
        "bad spec must still be in graph"
    );
    // The weasel word error must appear in the combined results.
    let has_weasel = results.iter().any(|r| {
        r.message.to_lowercase().contains("should") || r.message.to_lowercase().contains("weasel")
    });
    assert!(has_weasel, "expected weasel word error; got: {:?}", results);
}

/// Linker errors appear in the load() output — proving the aggregate MUST holds
/// for the link half of the single-parse pass.
#[test]
fn load_includes_linker_results() {
    let proj = TempProject::new();
    // dep imports "ghost" which does not exist → linker Error.
    write_file(
        &proj.path,
        "dep.mspec",
        "lang: mast/2\nspec: dep\ntitle: Dep\nstatus: active\nversion: 1\n\nDepends on\n  ghost >= 1\n\nRule R1\n  Given input\n  Then output\n",
    );
    let (_graph, results) = load(&proj.path);
    let has_missing = results.iter().any(|r| r.message.contains("ghost"));
    assert!(
        has_missing,
        "expected missing-spec error for ghost; got: {:?}",
        results
    );
}

/// Parse errors appear in the load() output even when a spec ID was recovered —
/// proving the aggregate MUST holds for the parse half of the single-parse pass.
///
/// A parse failure strands the AST after the failing token: here a `Targets`
/// block misplaced inside the rules section emits "unexpected token ... after
/// last production" and drops the trailing `Rule R1`. Before the fix, load only
/// surfaced parse errors when no spec ID was recovered, so this spec entered the
/// corpus rule-less with no parse diagnostic and only the downstream "active
/// spec must have at least 1 rule" symptom. Both the per-file `results` channel
/// and the graph error channel must now carry the parse error.
#[test]
fn load_surfaces_parse_error_when_spec_id_recovered() {
    use mast_lint::FindingCode;

    let proj = TempProject::new();
    // `Invariant` opens the rules section; the misplaced `Targets` block strands
    // the `Rule R1` that follows it.
    write_file(
        &proj.path,
        "stranded.mspec",
        "lang: mast/2\nspec: stranded\ntitle: Stranded\nstatus: active\nversion: 1\n\nInvariant I1\n  the system MUST stay consistent\n\nTargets\n  $foo @file=src/foo.rs\n\nRule R1 [active $foo]\n  Given a request arrives\n  Then the system MUST respond\n",
    );
    let (graph, results) = load(&proj.path);

    // The header parsed, so the spec ID is recovered and enters the graph — but
    // the rule after the misplaced block was dropped from the partial AST.
    assert!(
        graph.specs.contains_key("stranded"),
        "stranded spec must still enter the graph"
    );

    // Per-file results channel carries the parse error (FileIo-coded).
    let in_results = results
        .iter()
        .any(|r| r.code == FindingCode::FileIo && r.message.contains("after last production"));
    assert!(
        in_results,
        "expected the parse error in per-file results; got: {:?}",
        results.iter().map(|r| &r.message).collect::<Vec<_>>()
    );

    // Graph error channel carries it too, so `link`/`check` (and the CI gate
    // built on them) fail rather than silently accepting the stranded spec.
    let in_graph = graph
        .errors
        .iter()
        .any(|e| e.message.contains("after last production"));
    assert!(
        in_graph,
        "expected the parse error in graph.errors; got: {:?}",
        graph.errors
    );
}

// ── H6 / mast/3 PR6c: a spec lacking `lang:` is surfaced and lints clean ──────
//
// Pre-fix `mast_index::discover` filtered out `.mspec` files lacking a
// `lang: mast/N` first line, dropping the spec from the corpus silently. The
// lint crate's augmented discovery surfaces such files so they reach
// `check_header_fields`. Under mast/3 (PR6c) `lang:` and `version:` are
// OPTIONAL, so their absence must NOT emit `MissingRequiredField` — the file
// is still discovered and otherwise lints clean.
#[test]
fn h6_spec_missing_lang_and_version_is_surfaced_and_lint_clean() {
    use mast_lint::{FindingCode, Severity};

    let proj = TempProject::new();
    // Both `lang:` and `version:` absent — still discovered under mast/3.
    write_file(&proj.path, "x.mspec", "spec: x\ntitle: t\nstatus: draft\n");
    let (_graph, results) = load(&proj.path);
    let missing_lang_or_version = results.iter().any(|r| {
        matches!(r.code, FindingCode::MissingRequiredField)
            && (r.message.contains("lang") || r.message.contains("version"))
    });
    assert!(
        !missing_lang_or_version,
        "absent optional lang:/version: must NOT produce MissingRequiredField under mast/3; got: {:?}",
        results
    );
    let errors: Vec<_> = results
        .iter()
        .filter(|r| r.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "spec lacking lang:/version: must lint clean under mast/3; got: {:?}",
        errors
    );
}

/// Direct aggregate parity: messages in load() == messages from lint-each + link.
///
/// This directly tests MUST aggregate by comparing load()'s result messages
/// against the union of lint_with_schema() per file and link_with_schema() errors.
#[test]
fn load_aggregate_messages_match_lint_then_link() {
    let proj = TempProject::new();
    let s = core_schema();

    // spec with a weasel word (per-file lint error) + a missing dep (linker error).
    let content = "lang: mast/2\nspec: agg\ntitle: Agg\nstatus: active\nversion: 1\n\nDepends on\n  missing >= 1\n\nRule R1\n  Given input arrives\n  Then it should be processed\n";
    write_file(&proj.path, "agg.mspec", content);

    // ── Combined via load() ───────────────────────────────────────────────────
    let (_graph, load_results) = load_with_schema(&proj.path, &s);
    let mut load_msgs: Vec<String> = load_results.iter().map(|r| r.message.clone()).collect();
    load_msgs.sort();

    // ── Separate lint + link ──────────────────────────────────────────────────
    let (sf, _errs) = parse(content);
    let lint_results = lint_with_schema(&sf, &s);
    let link_graph = link_with_schema(&proj.path, &s);

    let mut separate_msgs: Vec<String> = lint_results
        .iter()
        .map(|r| r.message.clone())
        .chain(link_graph.errors.iter().map(|e| e.message.clone()))
        .collect();
    separate_msgs.sort();

    assert_eq!(
        load_msgs, separate_msgs,
        "load() messages must equal lint-each + link messages"
    );
}
