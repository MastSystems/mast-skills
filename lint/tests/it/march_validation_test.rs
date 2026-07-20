//! L6 (`.march` / `.mtypes`) validation parity tests.
//!
//! Covers the linter fixes that brought L6 structural validation up to the
//! `.mspec` baseline:
//!   - FIX 1: deep `composes:` chains lint without aborting (no stack overflow).
//!   - FIX 2: cross-layer `uses` import of a nonexistent component errors.
//!   - FIX 3: required header fields (`title:` / `status:`) enforced on L6.
//!   - FIX 4: duplicate edge IDs within one `.march` error.
//!   - FIX 5: duplicate component names within one `.march` error.
//!   - FIX 8: a self-connection edge errors.
//!   - FIX 9: `spec:` value must match the filename.
//!   - COSMETIC-LINKER: duplicate `.mtypes` files produce an Error-severity
//!     finding via `check()` so the process exits non-zero (regression guard).
//!
//! All exercised end-to-end through `check()` on staged files, mirroring
//! `march_edge_debt_test.rs`.

use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{check, FindingCode, Severity};

fn errors(results: &[mast_lint::Result], code: FindingCode) -> Vec<&mast_lint::Result> {
    results
        .iter()
        .filter(|r| r.code == code && r.severity == Severity::Error)
        .collect()
}

// ── FIX 1: deep composes chain must not abort the linter ───────────────────

#[test]
fn deep_composes_chain_does_not_stack_overflow() {
    // A linear composes chain C0 -> C1 -> ... -> C_{N-1}. The prior recursive
    // cycle walk SIGABRT'd on ~20k; 30k here proves the iterative walk is
    // bounded. The chain is acyclic, so there must be NO composes/cycle error.
    const N: usize = 30_000;
    let mut body = String::from(
        "lang: march/1\nspec: deep\ntitle: D\nstatus: pending\nversion: 1\nroots: src/\n\n",
    );
    for i in 0..N {
        body.push_str(&format!("component C{i}\n"));
        if i + 1 < N {
            body.push_str(&format!("  composes: C{}\n", i + 1));
        }
        body.push('\n');
    }
    let proj = TempProject::new();
    write_file(&proj.path, "deep.march", &body);

    // The call must return (not abort). An acyclic chain yields no cycle error.
    let results = check(&proj.path, None);
    assert!(
        errors(&results, FindingCode::ComposesCycle).is_empty(),
        "acyclic chain must not report a composes cycle"
    );
}

#[test]
fn small_composes_cycle_still_detected() {
    // A -> B -> A is a genuine cycle and must still error after the iterative
    // rewrite.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "cyc.march",
        "lang: march/1\nspec: cyc\ntitle: C\nstatus: pending\nversion: 1\nroots: src/\n\ncomponent A\n  composes: B\n\ncomponent B\n  composes: A\n",
    );
    let results = check(&proj.path, None);
    assert!(
        !errors(&results, FindingCode::ComposesCycle).is_empty(),
        "A<->B composes cycle must error; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

// ── FIX 2: cross-layer `uses` import of a nonexistent component ─────────────

#[test]
fn uses_import_of_ghost_component_errors() {
    let proj = TempProject::new();
    // Domain with a single real component.
    write_file(
        &proj.path,
        "accounts.march",
        "lang: march/1\nspec: accounts\ntitle: A\nstatus: pending\nversion: 1\nroots: acc/\n\ncomponent Ledger\n",
    );
    // A spec importing a component that does not exist in that domain.
    write_file(
        &proj.path,
        "feature.mspec",
        "lang: mast/2\nspec: feature\ntitle: F\nstatus: active\nversion: 1\n\nuses { component:GhostComp } from accounts\n\nRule R1 [pending]\n  Given the {accounts.GhostComp} is referenced\n  Then nothing\n",
    );
    let results = check(&proj.path, None);
    assert!(
        !errors(&results, FindingCode::UnresolvedCrossLayerImport).is_empty(),
        "importing a nonexistent component must error; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn uses_import_of_real_component_passes() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "accounts.march",
        "lang: march/1\nspec: accounts\ntitle: A\nstatus: pending\nversion: 1\nroots: acc/\n\ncomponent Ledger\n",
    );
    write_file(
        &proj.path,
        "feature.mspec",
        "lang: mast/2\nspec: feature\ntitle: F\nstatus: active\nversion: 1\n\nuses { component:Ledger } from accounts\n\nRule R1 [pending]\n  Given the {accounts.Ledger} is referenced\n  Then nothing\n",
    );
    let results = check(&proj.path, None);
    assert!(
        errors(&results, FindingCode::UnresolvedCrossLayerImport).is_empty(),
        "valid import must not error; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

// ── FIX 3: required header fields enforced on L6 ───────────────────────────

#[test]
fn march_missing_title_errors() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "nomarch.march",
        "lang: march/1\nspec: nomarch\nstatus: pending\nversion: 1\nroots: src/\n\ncomponent A\n",
    );
    let results = check(&proj.path, None);
    let missing: Vec<_> = errors(&results, FindingCode::MissingRequiredField)
        .into_iter()
        .filter(|r| r.message.contains("title"))
        .collect();
    assert!(
        !missing.is_empty(),
        "missing title: on a .march must error; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn mtypes_missing_status_errors() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "vocab.mtypes",
        "lang: march-types/1\nspec: vocab\ntitle: V\nversion: 1\n\nComponentTypes\n",
    );
    let results = check(&proj.path, None);
    let missing: Vec<_> = errors(&results, FindingCode::MissingRequiredField)
        .into_iter()
        .filter(|r| r.message.contains("status"))
        .collect();
    assert!(
        !missing.is_empty(),
        "missing status: on a .mtypes must error; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn march_with_all_required_fields_passes() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "ok.march",
        "lang: march/1\nspec: ok\ntitle: OK\nstatus: pending\nversion: 1\nroots: src/\n\ncomponent A\n",
    );
    let results = check(&proj.path, None);
    assert!(
        errors(&results, FindingCode::MissingRequiredField).is_empty(),
        "complete .march must not flag missing fields; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

// ── FIX 4: duplicate edge IDs ──────────────────────────────────────────────

#[test]
fn duplicate_edge_id_errors() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "edges.march",
        "lang: march/1\nspec: edges\ntitle: E\nstatus: pending\nversion: 1\nroots: src/\n\ncomponent A\n\ncomponent B\n\ncomponent C\n\nEdges\n  edge e1: A -[]-> B\n  edge e1: B -[]-> C\n",
    );
    let results = check(&proj.path, None);
    assert!(
        !errors(&results, FindingCode::DuplicateEdgeId).is_empty(),
        "duplicate edge id must error; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn distinct_edge_ids_pass() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "edges2.march",
        "lang: march/1\nspec: edges2\ntitle: E\nstatus: pending\nversion: 1\nroots: src/\n\ncomponent A\n\ncomponent B\n\ncomponent C\n\nEdges\n  edge e1: A -[]-> B\n  edge e2: B -[]-> C\n",
    );
    let results = check(&proj.path, None);
    assert!(
        errors(&results, FindingCode::DuplicateEdgeId).is_empty(),
        "distinct edge ids must pass; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

// ── FIX 5: duplicate component names ───────────────────────────────────────

#[test]
fn duplicate_component_name_errors() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "comps.march",
        "lang: march/1\nspec: comps\ntitle: C\nstatus: pending\nversion: 1\nroots: src/\n\ncomponent Worker\n\ncomponent Worker\n",
    );
    let results = check(&proj.path, None);
    assert!(
        !errors(&results, FindingCode::DuplicateComponentName).is_empty(),
        "duplicate component name must error; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn distinct_component_names_pass() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "comps2.march",
        "lang: march/1\nspec: comps2\ntitle: C\nstatus: pending\nversion: 1\nroots: src/\n\ncomponent Worker\n\ncomponent Scheduler\n",
    );
    let results = check(&proj.path, None);
    assert!(
        errors(&results, FindingCode::DuplicateComponentName).is_empty(),
        "distinct component names must pass; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

// ── FIX 8: self-connection edge ────────────────────────────────────────────

#[test]
fn self_connection_edge_errors() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "selfedge.march",
        "lang: march/1\nspec: selfedge\ntitle: S\nstatus: pending\nversion: 1\nroots: src/\n\ncomponent A\n\nEdges\n  edge eself: A -[]-> A\n",
    );
    let results = check(&proj.path, None);
    assert!(
        !errors(&results, FindingCode::ConnectsSelfReference).is_empty(),
        "self-connection edge must error; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

// ── FIX 9: spec: value must match filename ─────────────────────────────────

#[test]
fn march_spec_id_filename_mismatch_errors() {
    let proj = TempProject::new();
    // File is accounts.march but spec: says wrongname.
    write_file(
        &proj.path,
        "accounts.march",
        "lang: march/1\nspec: wrongname\ntitle: A\nstatus: pending\nversion: 1\nroots: acc/\n\ncomponent Ledger\n",
    );
    let results = check(&proj.path, None);
    let mismatch: Vec<_> = results
        .iter()
        .filter(|r| r.severity == Severity::Error && r.code == FindingCode::MarchSpecIdMismatch)
        .collect();
    assert!(
        !mismatch.is_empty(),
        "spec: not matching filename must error with MarchSpecIdMismatch; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
    // The finding anchors to the `spec:` header key (line 2 of the fixture),
    // not the file origin Pos::default() (line 0).
    let span = mismatch[0]
        .span
        .as_ref()
        .expect("mismatch finding must carry a span");
    assert_eq!(
        span.start.line, 2,
        "span must anchor to the `spec:` header line; got {span:?}"
    );
}

#[test]
fn march_spec_id_matching_filename_passes() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "accounts.march",
        "lang: march/1\nspec: accounts\ntitle: A\nstatus: pending\nversion: 1\nroots: acc/\n\ncomponent Ledger\n",
    );
    let results = check(&proj.path, None);
    assert!(
        !results
            .iter()
            .any(|r| r.message.contains("does not match filename")),
        "matching spec id must pass; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.message))
            .collect::<Vec<_>>()
    );
}

// ── COSMETIC-LINKER: duplicate .mtypes files must exit non-zero ────────────
// Regression guard: the duplicate-`.mtypes` finding must flow into the
// `Vec<Result>` returned by `check()` at Error severity so the CLI exit-code
// aggregation produces a non-zero exit.  Prior to the `results.push()` at the
// per-file detection site, the finding was only stored in `phase1_errs` which
// feeds `graph.errors` but is NOT captured in `sorted_linker_errs` (which is
// snapshotted before the merge).  This test prevents that regression.

#[test]
fn duplicate_mtypes_check_returns_error_finding() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "vocab1.mtypes",
        "lang: march-types/1\nspec: my-vocab\ntitle: Edge Types\nstatus: active\nversion: 1\n",
    );
    write_file(
        &proj.path,
        "vocab2.mtypes",
        "lang: march-types/1\nspec: my-vocab-dup\ntitle: Edge Types Dup\nstatus: active\nversion: 1\n",
    );
    let results = check(&proj.path, None);
    let errs: Vec<_> = results
        .iter()
        .filter(|r| r.severity == Severity::Error && r.message.contains("more than one .mtypes"))
        .collect();
    assert!(
        !errs.is_empty(),
        "duplicate .mtypes must produce an Error-severity finding in check() output; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.severity, &r.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn single_mtypes_check_has_no_duplicate_error() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "vocab.mtypes",
        "lang: march-types/1\nspec: my-vocab\ntitle: Edge Types\nstatus: active\nversion: 1\n",
    );
    let results = check(&proj.path, None);
    let errs: Vec<_> = results
        .iter()
        .filter(|r| r.message.contains("more than one .mtypes"))
        .collect();
    assert!(
        errs.is_empty(),
        "single .mtypes must not produce a duplicate error; got: {:?}",
        results
            .iter()
            .map(|r| (r.code.as_str(), &r.severity, &r.message))
            .collect::<Vec<_>>()
    );
}

// ── Foreign-blind eval P4: edge-type-undeclared must teach both remedies ────
// The hint must let the reader pick between "repoint to a declared type" and
// "declare the missing type" without guessing — so it interpolates the
// actually-declared .mtypes vocabulary and names both fixes.

#[test]
fn edge_type_undeclared_hint_lists_vocabulary_and_both_remedies() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "vocab.mtypes",
        "lang: march-types/1\nspec: vocab\ntitle: V\nstatus: active\nversion: 1\n\nEdgeTypes\n  edge-type Calls\n    semantics: synchronous request into another component\n  edge-type Reads\n    semantics: data-flow read from another component\n",
    );
    write_file(
        &proj.path,
        "links.march",
        "spec: links\ntitle: Links\nstatus: active\nversion: 1\nroots: src/\n\ncomponent LinkService\ncomponent LinkStore\n\nEdges\n  edge e2: LinkService -[Publishes]-> LinkStore\n",
    );
    let results = check(&proj.path, None);
    let finding = results
        .iter()
        .find(|r| r.code == FindingCode::EdgeTypeUndeclared)
        .unwrap_or_else(|| {
            panic!(
                "undeclared edge-type must warn; got: {:?}",
                results
                    .iter()
                    .map(|r| (r.code.as_str(), &r.message))
                    .collect::<Vec<_>>()
            )
        });
    let hint = finding.hint.as_deref().unwrap_or("");
    assert!(
        hint.contains("declared edge-types: Calls, Reads"),
        "hint must interpolate the declared vocabulary; hint: {hint:?}"
    );
    assert!(
        hint.contains("repoint the edge") && hint.contains("'edge-type Publishes' entry"),
        "hint must name both remedies (repoint vs declare); hint: {hint:?}"
    );
}

#[test]
fn edge_type_undeclared_hint_with_empty_vocabulary_names_declare_remedy() {
    // No .mtypes at all: there is nothing to repoint to, so the hint must
    // collapse to the single remedy — declare the vocabulary entry.
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "links.march",
        "spec: links\ntitle: Links\nstatus: active\nversion: 1\nroots: src/\n\ncomponent LinkService\ncomponent LinkStore\n\nEdges\n  edge e2: LinkService -[Publishes]-> LinkStore\n",
    );
    let results = check(&proj.path, None);
    let finding = results
        .iter()
        .find(|r| r.code == FindingCode::EdgeTypeUndeclared)
        .expect("undeclared edge-type must warn even with no .mtypes present");
    let hint = finding.hint.as_deref().unwrap_or("");
    assert!(
        hint.contains("no .mtypes file declares any edge-types")
            && hint.contains("'edge-type Publishes' entry"),
        "empty-vocabulary hint must name the declare remedy; hint: {hint:?}"
    );
}
