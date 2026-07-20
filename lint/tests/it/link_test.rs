/// R14: lint linker topo-order + LinkError parity.
///
/// Tests verify all three MUSTs:
///   topo-order: SpecGraph.order is a valid topological ordering.
///   deterministic-comparator: byte-lexicographic tie-breaking via BTreeSet.
///   error-parity: key link errors (severity, spec_id, line, message) match Go.
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{link, FindingCode, Severity};

// ── MUST topo-order ───────────────────────────────────────────────────────────

#[test]
fn single_spec_no_errors() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "single.mspec",
        "lang: mast/2\nspec: single\ntitle: Single spec\nstatus: active\nversion: 1\n\nRule R1\n  Given input is provided\n  Then produce output\n",
    );
    let graph = link(&proj.path);
    assert!(
        graph.errors.is_empty(),
        "unexpected errors: {:?}",
        graph.errors
    );
    assert_eq!(graph.specs.len(), 1);
    assert!(graph.specs.contains_key("single"));
    assert_eq!(graph.order, vec!["single"]);
}

#[test]
fn topo_order_dependency_before_dependent() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "base.mspec",
        "lang: mast/2\nspec: base\ntitle: Base\nstatus: active\nversion: 1\n\nDefine\n  term: the base term\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "consumer.mspec",
        "lang: mast/2\nspec: consumer\ntitle: Consumer\nstatus: active\nversion: 1\n\nDepends on\n  base >= 1\n\nRule R1\n  Given a {term} is provided\n  Then process it\n",
    );
    let graph = link(&proj.path);
    assert!(
        graph.errors.is_empty(),
        "unexpected errors: {:?}",
        graph.errors
    );
    // base must come before consumer in the topo order.
    let base_pos = graph.order.iter().position(|s| s == "base").unwrap();
    let consumer_pos = graph.order.iter().position(|s| s == "consumer").unwrap();
    assert!(
        base_pos < consumer_pos,
        "base must precede consumer in order; got {:?}",
        graph.order
    );
}

// ── MUST deterministic-comparator ─────────────────────────────────────────────

#[test]
fn topo_order_lex_tie_breaking() {
    // Two independent specs (no deps) — both are roots. BTreeSet seeds them lex.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "zebra.mspec",
        "lang: mast/2\nspec: zebra\ntitle: Zebra\nstatus: active\nversion: 1\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "alpha.mspec",
        "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: active\nversion: 1\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "middle.mspec",
        "lang: mast/2\nspec: middle\ntitle: Middle\nstatus: active\nversion: 1\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    assert!(
        graph.errors.is_empty(),
        "unexpected errors: {:?}",
        graph.errors
    );
    // All three are independent, so they should appear in lex order.
    assert_eq!(
        graph.order,
        vec!["alpha", "middle", "zebra"],
        "independent specs must appear in byte-lexicographic order"
    );
}

// ── march-typing R5: component kinds and composes refs ──────────────────────

#[test]
fn march_component_type_undeclared_is_warning() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "app.march",
        "lang: march/1\nspec: app\ntitle: App\nstatus: pending\nversion: 1\n\nservice Api\n",
    );
    let graph = link(&proj.path);
    let findings: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::ComponentTypeUndeclared)
        .collect();
    assert_eq!(findings.len(), 1, "findings: {:?}", graph.errors);
    assert_eq!(findings[0].severity, Severity::Warning);
}

#[test]
fn march_component_type_declared_is_silent() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "types.mtypes",
        "lang: march-types/1\nspec: types\ntitle: Types\nstatus: pending\nversion: 1\n\nComponentTypes\n  component-type service\n    description: handles requests\n",
    );
    write_file(
        &proj.path,
        "app.march",
        "lang: march/1\nspec: app\ntitle: App\nstatus: pending\nversion: 1\n\nservice Api\n",
    );
    let graph = link(&proj.path);
    assert!(
        graph.errors.is_empty(),
        "unexpected errors: {:?}",
        graph.errors
    );
}

#[test]
fn march_composes_unresolved_is_error() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "app.march",
        "lang: march/1\nspec: app\ntitle: App\nstatus: pending\nversion: 1\n\ncomponent Api\n  composes: Missing\n",
    );
    let graph = link(&proj.path);
    let finding = graph
        .errors
        .iter()
        .find(|e| e.code == FindingCode::ComposesUnresolved)
        .expect("expected composes/unresolved");
    assert_eq!(finding.severity, Severity::Error);
}

#[test]
fn march_composes_self_reference_is_error() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "app.march",
        "lang: march/1\nspec: app\ntitle: App\nstatus: pending\nversion: 1\n\ncomponent Api\n  composes: Api\n",
    );
    let graph = link(&proj.path);
    let finding = graph
        .errors
        .iter()
        .find(|e| e.code == FindingCode::ComposesSelfReference)
        .expect("expected composes/self-reference");
    assert_eq!(finding.severity, Severity::Error);
}

#[test]
fn march_composes_cycle_is_error() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "app.march",
        "lang: march/1\nspec: app\ntitle: App\nstatus: pending\nversion: 1\n\ncomponent A\n  composes: B\n\ncomponent B\n  composes: A\n",
    );
    let graph = link(&proj.path);
    let finding = graph
        .errors
        .iter()
        .find(|e| e.code == FindingCode::ComposesCycle)
        .expect("expected composes/cycle");
    assert_eq!(finding.severity, Severity::Error);
}

#[test]
fn march_composes_imported_component_is_silent() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "remote.march",
        "lang: march/1\nspec: remote\ntitle: Remote\nstatus: pending\nversion: 1\n\ncomponent Remote\n",
    );
    write_file(
        &proj.path,
        "app.march",
        "lang: march/1\nspec: app\ntitle: App\nstatus: pending\nversion: 1\n\nuses { component:Remote } from remote\n\ncomponent Api\n  composes: Remote\n",
    );
    let graph = link(&proj.path);
    assert!(
        graph.errors.is_empty(),
        "unexpected errors: {:?}",
        graph.errors
    );
}

// ── MUST error-parity ─────────────────────────────────────────────────────────

#[test]
fn cycle_detection_error() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 1\n\nDepends on\n  b >= 1\n\nRule R1\n  Given something\n  Then something else\n",
    );
    write_file(
        &proj.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: active\nversion: 1\n\nDepends on\n  a >= 1\n\nRule R1\n  Given something\n  Then something else\n",
    );
    let graph = link(&proj.path);
    assert!(!graph.errors.is_empty(), "expected cycle error");
    let has_cycle = graph.errors.iter().any(|e| e.message.contains("cycle"));
    assert!(
        has_cycle,
        "no error mentions cycle; got: {:?}",
        graph.errors
    );
}

#[test]
fn cross_spec_resolution() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "base.mspec",
        "lang: mast/2\nspec: base\ntitle: Base\nstatus: active\nversion: 2\n\nDefine\n  token_stream: the sequence of tokens\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "consumer.mspec",
        "lang: mast/2\nspec: consumer\ntitle: Consumer\nstatus: active\nversion: 1\n\nDepends on\n  base >= 1\n\nRule R1\n  Given a {token_stream} is provided\n  Then process it\n",
    );
    let graph = link(&proj.path);
    assert!(
        graph.errors.is_empty(),
        "unexpected errors: {:?}",
        graph.errors
    );
    let consumer = graph.specs.get("consumer").expect("consumer not in graph");
    let sym = consumer
        .resolved()
        .get("token_stream")
        .expect("placeholder not resolved");
    assert_eq!(sym.origin, "base");
}

#[test]
fn dotted_reference() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "lib.mspec",
        "lang: mast/2\nspec: lib\ntitle: Library\nstatus: active\nversion: 1\n\nDefine\n  max_retries: maximum number of retry attempts\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "app.mspec",
        "lang: mast/2\nspec: app\ntitle: App\nstatus: active\nversion: 1\n\nDepends on\n  lib >= 1\n\nRule R1\n  Given retry count exceeds {lib.max_retries}\n  Then reject the request\n",
    );
    let graph = link(&proj.path);
    assert!(
        graph.errors.is_empty(),
        "unexpected errors: {:?}",
        graph.errors
    );
    let app = graph.specs.get("app").expect("app not in graph");
    let sym = app
        .resolved()
        .get("lib.max_retries")
        .expect("dotted ref not resolved");
    assert_eq!(sym.origin, "lib");
}

#[test]
fn missing_import_error_with_line() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "app.mspec",
        "lang: mast/2\nspec: app\ntitle: App\nstatus: active\nversion: 1\n\nDepends on\n  ghost >= 1\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    assert!(!graph.errors.is_empty(), "expected missing spec error");
    let found = graph.errors.iter().find(|e| e.message.contains("ghost"));
    assert!(
        found.is_some(),
        "no error mentions ghost; got: {:?}",
        graph.errors
    );
    // "Depends on\n  ghost >= 1" — the dep entry is on line 8.
    assert_eq!(found.unwrap().line, 8, "expected line 8 for Depends entry");
    assert_eq!(found.unwrap().severity, Severity::Error);
}

#[test]
fn target_conflict_is_warning() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 1\n\nTargets\n  $output @file=shared/output.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: active\nversion: 1\n\nTargets\n  $output @file=shared/output.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let conflict = graph
        .errors
        .iter()
        .find(|e| e.message.contains("target conflict") && e.message.contains("shared/output.go"));
    assert!(
        conflict.is_some(),
        "expected target conflict Warning; got: {:?}",
        graph.errors
    );
    assert_eq!(
        conflict.unwrap().severity,
        Severity::Warning,
        "target conflict must be Warning, not Error"
    );
    // Target entry in "a" (sorted first) is on line 8.
    assert_eq!(
        conflict.unwrap().line,
        8,
        "expected line 8 for Target entry in a"
    );
    // Foreign-blind eval P4: the finding must teach the repair, not just
    // report the collision — narrow one anchor to a `#symbol` or split.
    let hint = conflict.unwrap().hint.as_deref().unwrap_or("");
    assert!(
        hint.contains("narrow one anchor to a specific symbol")
            && hint.contains("#createLink")
            && hint.contains("split the file"),
        "target-conflict must carry the narrow-to-#symbol remedy; hint: {hint:?}"
    );
}

#[test]
fn target_conflict_suppressed_with_depends_on() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "base.mspec",
        "lang: mast/2\nspec: base\ntitle: Base\nstatus: active\nversion: 1\n\nTargets\n  $output @file=shared/output.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "ext.mspec",
        "lang: mast/2\nspec: ext\ntitle: Extension\nstatus: active\nversion: 1\n\nDepends on\n  base >= 1\n\nTargets\n  $output @file=shared/output.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let conflict = graph
        .errors
        .iter()
        .find(|e| e.message.contains("target conflict"));
    assert!(
        conflict.is_none(),
        "no target conflict when Depends on exists; got: {:?}",
        graph.errors
    );
}

#[test]
fn ref_target_overlap_is_warning() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "reader.mspec",
        "lang: mast/2\nspec: reader\ntitle: Reader\nstatus: active\nversion: 1\n\nReferences\n  $data @file=shared/data.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "writer.mspec",
        "lang: mast/2\nspec: writer\ntitle: Writer\nstatus: active\nversion: 1\n\nTargets\n  $data @file=shared/data.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let overlap = graph
        .errors
        .iter()
        .find(|e| e.message.contains("overlap") && e.message.contains("shared/data.go"));
    assert!(
        overlap.is_some(),
        "expected ref/target overlap Warning; got: {:?}",
        graph.errors
    );
    assert_eq!(overlap.unwrap().severity, Severity::Warning);
    // Foreign-blind eval P4: same narrow-to-#symbol remedy as target-conflict,
    // phrased for the referenced-vs-targeted pair.
    let hint = overlap.unwrap().hint.as_deref().unwrap_or("");
    assert!(
        hint.contains("narrow one anchor to a specific symbol")
            && hint.contains("#createLink")
            && hint.contains("split the file"),
        "ref/target-overlap must carry the narrow-to-#symbol remedy; hint: {hint:?}"
    );
}

#[test]
fn ref_target_overlap_suppressed_with_depends_on() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "reader.mspec",
        "lang: mast/2\nspec: reader\ntitle: Reader\nstatus: active\nversion: 1\n\nDepends on\n  writer >= 1\n\nReferences\n  $data @file=shared/data.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "writer.mspec",
        "lang: mast/2\nspec: writer\ntitle: Writer\nstatus: active\nversion: 1\n\nTargets\n  $data @file=shared/data.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let overlap = graph.errors.iter().find(|e| e.message.contains("overlap"));
    assert!(
        overlap.is_none(),
        "no overlap when Depends on exists; got: {:?}",
        graph.errors
    );
}

#[test]
fn duplicate_symbol_error() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "dup.mspec",
        "lang: mast/2\nspec: dup\ntitle: Dup\nstatus: active\nversion: 1\n\nDefine\n  foo: first definition\n  foo: second definition\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let dup_err = graph
        .errors
        .iter()
        .find(|e| e.message.contains("duplicate") && e.message.contains("foo"));
    assert!(
        dup_err.is_some(),
        "expected duplicate symbol error; got: {:?}",
        graph.errors
    );
}

#[test]
fn shadowing_warning() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "lib.mspec",
        "lang: mast/2\nspec: lib\ntitle: Library\nstatus: active\nversion: 1\n\nDefine\n  max_size: maximum allowed size\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "app.mspec",
        "lang: mast/2\nspec: app\ntitle: App\nstatus: active\nversion: 1\n\nDepends on\n  lib >= 1\n\nDefine\n  lib: local definition that shadows import\n\nRule R1\n  Given the {lib} is provided\n  Then process it\n",
    );
    let graph = link(&proj.path);
    let shadow = graph
        .errors
        .iter()
        .find(|e| e.severity == Severity::Warning && e.message.contains("shadows"));
    assert!(
        shadow.is_some(),
        "expected shadowing Warning; got: {:?}",
        graph.errors
    );
}

#[test]
fn unresolved_ref_error() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "spec.mspec",
        "lang: mast/2\nspec: spec\ntitle: Spec\nstatus: active\nversion: 1\n\nextends: missing-parent\n\nRule R1\n  Given a {phantom} value\n  Then process it\n",
    );
    let graph = link(&proj.path);
    // Should have errors about unresolved reference and/or missing extends target.
    assert!(!graph.errors.is_empty(), "expected linker errors; got none");
}

#[test]
fn version_mismatch_error() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "old.mspec",
        "lang: mast/2\nspec: old\ntitle: Old\nstatus: active\nversion: 1\n\nDefine\n  term: old term\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "new.mspec",
        "lang: mast/2\nspec: new\ntitle: New\nstatus: active\nversion: 1\n\nDepends on\n  old >= 5\n\nRule R1\n  Given a {term} is provided\n  Then process it\n",
    );
    let graph = link(&proj.path);
    let ver_err = graph
        .errors
        .iter()
        .find(|e| e.message.contains("requires version >= 5"));
    assert!(
        ver_err.is_some(),
        "expected version mismatch error; got: {:?}",
        graph.errors
    );
    assert_eq!(ver_err.unwrap().severity, Severity::Error);
}

#[test]
fn empty_dir_produces_empty_graph() {
    let proj = TempProject::new();
    let graph = link(&proj.path);
    assert!(graph.errors.is_empty());
    assert!(graph.specs.is_empty());
    assert!(graph.order.is_empty());
}

// Note: corpus_link_parity (Go-vs-Rust live oracle over specs/) was removed
// as part of the Go-to-Rust cutover. Equivalent coverage now comes from
// rust/cmd/rust-spec/tests/oracle_diff_test.rs (frozen Go-oracle output
// fixtures, captured in Phase 0) plus the corpus_sweep certificate at
// docs/superpowers/plans/2026-04-25-corpus-sweep-certificate.txt.

// (assert_valid_topo_order helper deleted with corpus_link_parity — its sole caller)

// ── M10 / synthesis-notes.md §1.2 + §2 Move 4 ────────────────────────────
//
// Suppression now matches on `FindingCode` enum, not substring of `message`.
// These tests pin the structural discipline so future message-text drift
// cannot break the dep-aware suppression path.

#[test]
fn suppression_uses_finding_code_not_message_substring() {
    use mast_lint::FindingCode;

    // Two specs targeting the same file; one Depends on the other → suppression
    // must fire and emit ZERO target-conflict findings.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "base.mspec",
        "lang: mast/2\nspec: base\ntitle: Base\nstatus: active\nversion: 1\n\nTargets\n  $output @file=shared/output.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "ext.mspec",
        "lang: mast/2\nspec: ext\ntitle: Extension\nstatus: active\nversion: 1\n\nDepends on\n  base >= 1\n\nTargets\n  $output @file=shared/output.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    // No finding has FindingCode::TargetConflict — the enum match in the
    // suppression post-pass dropped it.
    let count = graph
        .errors
        .iter()
        .filter(|e| matches!(e.code, FindingCode::TargetConflict))
        .count();
    assert_eq!(
        count, 0,
        "TargetConflict must be suppressed by Depends-on edge; got: {:?}",
        graph.errors
    );

    // Without the dep edge, the suppression must NOT fire and the typed code
    // is set on the emitted finding.
    let proj2 = TempProject::new();
    write_file(
        &proj2.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 1\n\nTargets\n  $output @file=shared/output.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj2.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: active\nversion: 1\n\nTargets\n  $output @file=shared/output.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph2 = link(&proj2.path);
    let conflict = graph2
        .errors
        .iter()
        .find(|e| matches!(e.code, FindingCode::TargetConflict));
    assert!(
        conflict.is_some(),
        "TargetConflict expected when no dep edge; got: {:?}",
        graph2.errors
    );
    let c = conflict.unwrap();
    assert_eq!(c.severity, Severity::Warning);
    // Message is still byte-equal to Go for R13/R14 — the enum-based
    // suppression doesn't change the wire text.
    assert!(
        c.message.contains("target conflict"),
        "message contains 'target conflict' (Go-byte-equal): {}",
        c.message
    );
}

#[test]
fn ref_target_overlap_uses_finding_code_in_emission() {
    use mast_lint::FindingCode;

    // A reads, B targets — overlap warning must carry FindingCode::RefTargetOverlap.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "reader.mspec",
        "lang: mast/2\nspec: reader\ntitle: Reader\nstatus: active\nversion: 1\n\nReferences\n  $data @file=shared/data.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "writer.mspec",
        "lang: mast/2\nspec: writer\ntitle: Writer\nstatus: active\nversion: 1\n\nTargets\n  $data @file=shared/data.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let overlap = graph
        .errors
        .iter()
        .find(|e| matches!(e.code, FindingCode::RefTargetOverlap));
    assert!(
        overlap.is_some(),
        "RefTargetOverlap expected; got: {:?}",
        graph.errors
    );
    assert_eq!(overlap.unwrap().severity, Severity::Warning);
}

#[test]
fn linker_findings_carry_typed_codes() {
    use mast_lint::FindingCode;

    // Cycle detection: two specs depending on each other → CycleDetected with
    // empty SpecId (graph-level finding).
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 1\n\nDepends on\n  b >= 1\n\nRule R1\n  Given something\n  Then something else\n",
    );
    write_file(
        &proj.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: active\nversion: 1\n\nDepends on\n  a >= 1\n\nRule R1\n  Given something\n  Then something else\n",
    );
    let graph = link(&proj.path);
    let cycle = graph
        .errors
        .iter()
        .find(|e| matches!(e.code, FindingCode::CycleDetected));
    assert!(
        cycle.is_some(),
        "CycleDetected expected on a↔b cycle; got: {:?}",
        graph.errors
    );

    // Missing import: `app` depends on a non-existent `ghost` → UndeclaredImport.
    let proj2 = TempProject::new();
    write_file(
        &proj2.path,
        "app.mspec",
        "lang: mast/2\nspec: app\ntitle: App\nstatus: active\nversion: 1\n\nDepends on\n  ghost >= 1\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph2 = link(&proj2.path);
    let undeclared = graph2
        .errors
        .iter()
        .find(|e| matches!(e.code, FindingCode::UndeclaredImport));
    assert!(
        undeclared.is_some(),
        "UndeclaredImport expected; got: {:?}",
        graph2.errors
    );
}

// ── L4: SpecId Display (not Debug) in linker error messages ─────────────────
//
// Pre-fix three sites in `lint/src/lib.rs` formatted `SpecId` via `{:?}`,
// producing `SpecId("name")` instead of just `name` in the message text.
// Switch to `{}` (Display) for clean output.
#[test]
fn l4_undeclared_import_uses_display_for_spec_id() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "app.mspec",
        "lang: mast/2\nspec: app\ntitle: App\nstatus: active\nversion: 1\n\nDepends on\n  ghost >= 1\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let undeclared = graph
        .errors
        .iter()
        .find(|e| e.message.contains("imports unknown spec"))
        .expect("expected undeclared import error");
    // Must NOT contain `SpecId(...)`.
    assert!(
        !undeclared.message.contains("SpecId("),
        "message must use Display not Debug for SpecId; got: {}",
        undeclared.message
    );
    assert!(
        undeclared.message.contains("ghost"),
        "message should mention 'ghost'; got: {}",
        undeclared.message
    );
}

#[test]
fn l4_extends_unknown_uses_display_for_spec_id() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "child.mspec",
        "lang: mast/2\nspec: child\ntitle: Child\nstatus: active\nversion: 1\nextends: nonexistent\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let extends_err = graph
        .errors
        .iter()
        .find(|e| e.message.contains("extends unknown spec"))
        .expect("expected extends unknown error");
    assert!(
        !extends_err.message.contains("SpecId("),
        "extends-unknown message must use Display not Debug; got: {}",
        extends_err.message
    );
    assert!(
        extends_err.message.contains("nonexistent"),
        "message should mention nonexistent; got: {}",
        extends_err.message
    );
}

#[test]
fn l4_extends_duplicates_depends_uses_display_for_spec_id() {
    use mast_lang_ast::AsciiBuffer;
    use mast_lint::lint;

    let content = "lang: mast/2\nspec: child\ntitle: Child\nstatus: active\nversion: 1\nextends: parent\n\nDepends on\n  parent >= 1\n\nRule R1\n  Given input\n  Then output\n";
    let buf = AsciiBuffer::parse(content.to_string()).expect("ASCII fixture");
    let (sf, _) = mast_lang_parser::parse(&buf);
    let results = lint(&sf);
    let dup_err = results
        .iter()
        .find(|r| r.message.contains("extends and Depends on both reference"))
        .expect("expected extends/depends conflict");
    assert!(
        !dup_err.message.contains("SpecId("),
        "message must use Display not Debug for SpecId; got: {}",
        dup_err.message
    );
    assert!(
        dup_err.message.contains("parent"),
        "message should mention parent; got: {}",
        dup_err.message
    );
}

// ── M7: target-conflict suppression must be PAIRWISE, not cluster-wide ──────
//
// Pre-fix the suppression for `target-conflict` was cluster-wide via
// `any_depends_on(g, &ids)`: if ANY pair within the conflict cluster had a
// `Depends on` edge, the entire warning was dropped — including for cluster
// members with NO dep edge to the others. Per AGENTS, suppression should be
// pairwise: only the pair `(a, b)` is suppressed; `c` vs `(a, b)` should
// still warn.
#[test]
fn m7_target_conflict_pairwise_suppression_not_cluster_wide() {
    use mast_lint::FindingCode;

    // a, b, c all target shared/output.go; only b -> a has Depends on.
    // Suppression should drop only the (a, b) pair; c should still trigger
    // a warning against (a, b).
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 1\n\nTargets\n  $output @file=shared/output.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    // PARSE_ORDER: References → Targets → Depends — so Targets MUST come
    // before Depends in source.
    write_file(
        &proj.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: active\nversion: 1\n\nTargets\n  $output @file=shared/output.go\n\nDepends on\n  a >= 1\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "c.mspec",
        "lang: mast/2\nspec: c\ntitle: C\nstatus: active\nversion: 1\n\nTargets\n  $output @file=shared/output.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let conflicts: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| matches!(e.code, FindingCode::TargetConflict))
        .collect();
    assert!(
        !conflicts.is_empty(),
        "c is unrelated to a/b — its target conflict against them must NOT be suppressed; got: {:?}",
        graph.errors
    );
    // The conflict message should mention `c` (the unsuppressed pair).
    let mentions_c = conflicts.iter().any(|e| {
        e.message
            .split(|ch: char| !ch.is_alphanumeric())
            .any(|w| w == "c")
    });
    assert!(
        mentions_c,
        "expected conflict mentioning c; got: {:?}",
        conflicts
    );
}

// ── T4.A: fragment-granular conflict and overlap semantics ──────────────────
//
// Bug 5a: the old code was file-granular — `@file=f.rs#FuncA` and
// `@file=f.rs#FuncB` produced a spurious target-conflict warning because both
// map to `f.rs`. The fix makes conflicts fragment-aware:
//   • two specs conflict only if they claim the SAME fragment, or at least one
//     of them is fragment-less (whole-file claim);
//   • a fragment-less reference overlaps any target on that file;
//   • a fragment-bearing reference overlaps only same-fragment or fragment-less
//     targets.

#[test]
fn different_fragments_same_file_no_conflict() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 1\n\nTargets\n  $funcA @file=shared/output.go#FuncA\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: active\nversion: 1\n\nTargets\n  $funcB @file=shared/output.go#FuncB\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let conflicts: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.message.contains("target conflict"))
        .collect();
    assert!(
        conflicts.is_empty(),
        "different fragments on same file must NOT conflict; got: {:?}",
        graph.errors
    );
}

#[test]
fn same_fragment_conflicts() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 1\n\nTargets\n  $funcA @file=shared/output.go#FuncA\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: active\nversion: 1\n\nTargets\n  $funcA @file=shared/output.go#FuncA\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let conflict = graph
        .errors
        .iter()
        .find(|e| e.message.contains("target conflict"));
    assert!(
        conflict.is_some(),
        "same fragment on same file MUST conflict; got: {:?}",
        graph.errors
    );
    assert_eq!(conflict.unwrap().severity, Severity::Warning);
    // Message should include the fragment in the path.
    assert!(
        conflict.unwrap().message.contains("FuncA"),
        "conflict message should mention the fragment; got: {}",
        conflict.unwrap().message
    );
}

#[test]
fn fragmentless_claims_conflict_with_fragment() {
    let proj = TempProject::new();
    // spec a: whole-file claim; spec b: fragment claim — they conflict because
    // a whole-file claim covers everything on that file.
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 1\n\nTargets\n  $out @file=shared/output.go\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: active\nversion: 1\n\nTargets\n  $funcA @file=shared/output.go#FuncA\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let conflict = graph
        .errors
        .iter()
        .find(|e| e.message.contains("target conflict"));
    assert!(
        conflict.is_some(),
        "whole-file claim vs fragment claim MUST conflict; got: {:?}",
        graph.errors
    );
    assert_eq!(conflict.unwrap().severity, Severity::Warning);
}

#[test]
fn different_fragments_ref_overlap_no_conflict() {
    // Reference with fragment #FuncA does NOT overlap a target on #FuncB.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "reader.mspec",
        "lang: mast/2\nspec: reader\ntitle: Reader\nstatus: active\nversion: 1\n\nReferences\n  $funcA @file=shared/data.go#FuncA\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "writer.mspec",
        "lang: mast/2\nspec: writer\ntitle: Writer\nstatus: active\nversion: 1\n\nTargets\n  $funcB @file=shared/data.go#FuncB\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let overlaps: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.message.contains("overlap"))
        .collect();
    assert!(
        overlaps.is_empty(),
        "reference on #FuncA must NOT overlap target on #FuncB; got: {:?}",
        graph.errors
    );
}

#[test]
fn same_fragment_ref_overlaps_target() {
    // Reference with fragment #FuncA DOES overlap a target on #FuncA.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "reader.mspec",
        "lang: mast/2\nspec: reader\ntitle: Reader\nstatus: active\nversion: 1\n\nReferences\n  $funcA @file=shared/data.go#FuncA\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "writer.mspec",
        "lang: mast/2\nspec: writer\ntitle: Writer\nstatus: active\nversion: 1\n\nTargets\n  $funcA @file=shared/data.go#FuncA\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let overlap = graph.errors.iter().find(|e| e.message.contains("overlap"));
    assert!(
        overlap.is_some(),
        "reference on #FuncA MUST overlap target on #FuncA; got: {:?}",
        graph.errors
    );
    assert_eq!(overlap.unwrap().severity, Severity::Warning);
}

// ── T4.B: constitution-kind spec footprint exemption ────────────────────────
//
// Bug 5b: a spec whose kind resolves to Constitution should have its targets
// and references excluded from conflict/overlap set formation entirely.
// Constitutions intentionally span the repo; their footprint is not a conflict.

#[test]
fn constitution_targets_exempt_from_conflicts() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "gov.mspec",
        "lang: mast/2\nspec: gov\ntitle: Governance\nkind: constitution\nstatus: active\nversion: 1\n\nTargets\n  $out @file=x.rs\n\nRule R1\n  Given the codebase\n  Then it is governed\n",
    );
    write_file(
        &proj.path,
        "feat.mspec",
        "lang: mast/2\nspec: feat\ntitle: Feature\nstatus: active\nversion: 1\n\nTargets\n  $out @file=x.rs\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let conflicts: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.message.contains("target conflict"))
        .collect();
    assert!(
        conflicts.is_empty(),
        "constitution spec targets must be exempt from conflict warnings; got: {:?}",
        graph.errors
    );
}

#[test]
fn feature_conflicts_still_fire() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 1\n\nTargets\n  $out @file=x.rs\n\nRule R1\n  Given input\n  Then output\n",
    );
    write_file(
        &proj.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: active\nversion: 1\n\nTargets\n  $out @file=x.rs\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let conflict = graph
        .errors
        .iter()
        .find(|e| e.message.contains("target conflict"));
    assert!(
        conflict.is_some(),
        "feature vs feature conflict must still fire; got: {:?}",
        graph.errors
    );
    assert_eq!(conflict.unwrap().severity, Severity::Warning);
}

#[test]
fn constitution_references_exempt_from_overlap() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "gov.mspec",
        "lang: mast/2\nspec: gov\ntitle: Governance\nkind: constitution\nstatus: active\nversion: 1\n\nReferences\n  $out @file=x.rs\n\nRule R1\n  Given the codebase\n  Then it is governed\n",
    );
    write_file(
        &proj.path,
        "feat.mspec",
        "lang: mast/2\nspec: feat\ntitle: Feature\nstatus: active\nversion: 1\n\nTargets\n  $out @file=x.rs\n\nRule R1\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let overlaps: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.message.contains("overlap"))
        .collect();
    assert!(
        overlaps.is_empty(),
        "constitution spec references must be exempt from overlap warnings; got: {:?}",
        graph.errors
    );
}

// ── H8: @file= path-traversal must be rejected ──────────────────────────────
//
// `@file=/etc/passwd` (absolute) and `@file=../../../etc/passwd` (traverses
// up out of the project root) and `@file=` (empty) all currently pass lint
// silently. The fix introduces an `enum FileRefPath { Project, Absolute,
// TraversesUp, Empty }` returned by a normalizer and dispatches the
// validator on the variant.
#[test]
fn h8_file_ref_absolute_path_rejected() {
    use mast_lint::FindingCode;

    let proj = TempProject::new();
    write_file(
        &proj.path,
        "evil.mspec",
        "lang: mast/2\nspec: evil\ntitle: Evil\nstatus: active\nversion: 1\n\nReferences\n  $f @file=/etc/passwd\n\nRule R1 [active /etc/passwd#main]\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let abs_err = graph.errors.iter().find(|e| {
        matches!(
            e.code,
            FindingCode::FileRefPathMissing | FindingCode::FileIo
        ) && (e.message.contains("absolute") || e.message.contains("/etc/passwd"))
    });
    assert!(
        abs_err.is_some(),
        "absolute @file= path must be rejected; got: {:?}",
        graph.errors
    );
}

#[test]
fn h8_file_ref_traverses_up_rejected() {
    use mast_lint::FindingCode;

    let proj = TempProject::new();
    write_file(
        &proj.path,
        "evil.mspec",
        "lang: mast/2\nspec: evil\ntitle: Evil\nstatus: active\nversion: 1\n\nReferences\n  $f @file=../../../etc/passwd\n\nRule R1 [active ../../../etc/passwd#main]\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    // Must surface a finding that explicitly mentions the path-traversal /
    // outside-project-root condition (not just NotFound which can fire for
    // an unrelated reason).
    let trav_err = graph.errors.iter().find(|e| {
        matches!(
            e.code,
            FindingCode::FileRefPathMissing | FindingCode::FileIo
        ) && (e.message.contains("traverse") || e.message.contains("outside"))
    });
    assert!(
        trav_err.is_some(),
        "@file= path traversing outside project root must be explicitly rejected (not just NotFound); got: {:?}",
        graph.errors
    );
}

#[test]
fn h8_file_ref_empty_path_rejected() {
    use mast_lint::FindingCode;

    let proj = TempProject::new();
    write_file(
        &proj.path,
        "evil.mspec",
        "lang: mast/2\nspec: evil\ntitle: Evil\nstatus: active\nversion: 1\n\nReferences\n  $f @file=\n\nRule R1 [active foo#main]\n  Given input\n  Then output\n",
    );
    let graph = link(&proj.path);
    let empty_err = graph.errors.iter().find(|e| {
        matches!(
            e.code,
            FindingCode::FileRefPathMissing | FindingCode::FileIo
        ) && (e.message.contains("empty") || e.message.contains("\"\""))
    });
    assert!(
        empty_err.is_some(),
        "empty @file= path must be rejected; got: {:?}",
        graph.errors
    );
}

// ── mast/3 Phase 4b (PR11): rule-chip component bindings vs. `uses` scope ────

/// A `store` domain `.march` with a `Corpus` component (port `load`) and an
/// edge `e1`, shared by the component-binding tests below.
const STORE_MARCH: &str = concat!(
    "lang: march/1\nspec: store\ntitle: Store\nstatus: pending\nversion: 1\n\n",
    "repository Corpus\n  port: load\n\n",
    "Edges\n  edge e1: Corpus -[Reads]-> Corpus\n",
);

#[test]
fn binding_component_in_uses_scope_is_silent() {
    // A spec that `uses { component:Corpus } from store` and binds a rule
    // chip to `store.Corpus` is in scope -> no binding finding.
    let proj = TempProject::new();
    write_file(&proj.path, "store.march", STORE_MARCH);
    write_file(
        &proj.path,
        "dp.mspec",
        concat!(
            "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 1\n\n",
            "uses { component:Corpus } from store\n\n",
            "Rule R1 [active store.Corpus]\n",
            "  Given the corpus is constructed\n",
            "  Then it carries records\n",
        ),
    );
    let graph = link(&proj.path);
    let findings: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::BindingOutsideUses)
        .collect();
    assert!(
        findings.is_empty(),
        "imported component binding must be silent; got: {:?}",
        graph.errors
    );
}

#[test]
fn binding_component_port_in_uses_scope_is_silent() {
    // `store.Corpus.load` (port) needs a `component:Corpus` import.
    let proj = TempProject::new();
    write_file(&proj.path, "store.march", STORE_MARCH);
    write_file(
        &proj.path,
        "dp.mspec",
        concat!(
            "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 1\n\n",
            "uses { component:Corpus } from store\n\n",
            "Rule R1 [active store.Corpus.load]\n",
            "  Given a caller invokes load\n",
            "  Then load runs once\n",
        ),
    );
    let graph = link(&proj.path);
    let findings: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::BindingOutsideUses)
        .collect();
    assert!(
        findings.is_empty(),
        "imported component.port binding must be silent; got: {:?}",
        graph.errors
    );
}

#[test]
fn binding_edge_in_uses_scope_is_silent() {
    // `store.e1` resolves as an edge ref when the spec imports `edge:e1`.
    let proj = TempProject::new();
    write_file(&proj.path, "store.march", STORE_MARCH);
    write_file(
        &proj.path,
        "dp.mspec",
        concat!(
            "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 1\n\n",
            "uses { edge:e1 } from store\n\n",
            "Rule R1 [active store.e1]\n",
            "  Given an edge exists\n",
            "  Then it is reachable\n",
        ),
    );
    let graph = link(&proj.path);
    let findings: Vec<_> = graph
        .errors
        .iter()
        .filter(|e| e.code == FindingCode::BindingOutsideUses)
        .collect();
    assert!(
        findings.is_empty(),
        "imported edge binding must be silent; got: {:?}",
        graph.errors
    );
}

#[test]
fn binding_outside_uses_is_error() {
    // A rule chip binds to `store.Corpus` but the spec does NOT import it ->
    // `ref/binding-outside-uses` Error.
    let proj = TempProject::new();
    write_file(&proj.path, "store.march", STORE_MARCH);
    write_file(
        &proj.path,
        "dp.mspec",
        concat!(
            "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 1\n\n",
            "Rule R1 [active store.Corpus]\n",
            "  Given the corpus is constructed\n",
            "  Then it carries records\n",
        ),
    );
    let graph = link(&proj.path);
    let finding = graph
        .errors
        .iter()
        .find(|e| e.code == FindingCode::BindingOutsideUses)
        .expect("expected ref/binding-outside-uses");
    assert_eq!(finding.code, FindingCode::BindingOutsideUses);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.spec_id.as_str(), "dp");
}

#[test]
fn binding_port_without_component_import_is_error() {
    // An edge import does NOT bring a port into scope: `store.Corpus.load`
    // requires a `component:Corpus` import, not `edge:Corpus`.
    let proj = TempProject::new();
    write_file(&proj.path, "store.march", STORE_MARCH);
    write_file(
        &proj.path,
        "dp.mspec",
        concat!(
            "lang: mast/2\nspec: dp\ntitle: DP\nstatus: active\nversion: 1\n\n",
            "uses { edge:Corpus } from store\n\n",
            "Rule R1 [active store.Corpus.load]\n",
            "  Given a caller invokes load\n",
            "  Then load runs once\n",
        ),
    );
    let graph = link(&proj.path);
    let finding = graph
        .errors
        .iter()
        .find(|e| e.code == FindingCode::BindingOutsideUses)
        .expect("port binding needs a component import");
    assert_eq!(finding.severity, Severity::Error);
}
