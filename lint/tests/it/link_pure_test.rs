//! M8 / synthesis-notes.md §1.6 + §2 Move 5 — pure / IO split for `mast_lint::load`.
//!
//! These tests prove the pure linker [`mast_lint::link_pure`] produces
//! equivalent output to the IO shell [`mast_lint::load`] when fed equivalent
//! in-memory inputs vs. on-disk inputs. Per §1.6 (purity reflex), a pure
//! function must be substitutable: feeding the same `Vec<Spec<Parsed>>` to
//! `link_pure` must yield the same `SpecGraph` as parsing the same content
//! from disk and calling `load`.
//!
//! The test corpus deliberately omits `@file=` references so the IO-only
//! `verify_file_ref_paths` step (run by `load` but not by `link_pure`) does
//! not cause a divergence — that step is exposed separately as
//! `verify_file_refs_io` for callers who want to re-add it on top of pure
//! output.

use mast_lang_ast::AsciiBuffer;
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{link_pure, load, ImportRequest, Parsed, Spec};
use mast_lint_schema::core_schema;
use std::collections::HashMap;

/// Construct a `Spec<Parsed>` from raw mspec source. Mirrors the IO
/// shell's collection step (parse + extract exports/imports/extends)
/// without touching the filesystem.
fn build_unlinked(path: &str, content: &str) -> Spec<Parsed> {
    let buf = AsciiBuffer::parse(content.to_string()).expect("test fixture is ASCII");
    let (sf, parse_errs) = mast_lang_parser::parse(&buf);
    assert!(
        parse_errs.is_empty(),
        "fixture parse error: {:?}",
        parse_errs
    );
    let mut exports = HashMap::new();
    for d in &sf.defines {
        exports.insert(d.name.clone(), d.clone());
    }
    let imports: Vec<ImportRequest> = sf
        .deps
        .iter()
        .map(|d| ImportRequest {
            spec_id: d.spec_id.clone(),
            min_version: d.min_version,
        })
        .collect();
    let (extends_id, extends_min_version) = match &sf.extends {
        Some(c) => (c.spec_id.clone(), c.min_version.unwrap_or(0)),
        None => (Default::default(), 0),
    };
    Spec::<Parsed>::new_parsed(
        sf.spec_id.clone(),
        path.to_string(),
        sf,
        exports,
        imports,
        extends_id,
        extends_min_version,
    )
}

/// Compose the equivalence claim: `link_pure` over in-memory inputs returns
/// the same SpecGraph (modulo file-ref-existence findings) as `load` over
/// the same content on disk.
#[test]
fn link_pure_matches_load_for_same_content() {
    let alpha = "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: active\nversion: 1\n\nDefine\n  token: the token\n\nRule R1\n  Given input is present\n  Then produce a {token}\n";
    let beta = "lang: mast/2\nspec: beta\ntitle: Beta\nstatus: active\nversion: 1\n\nDepends on\n  alpha >= 1\n\nRule R1\n  Given a {token} arrives\n  Then process it\n";

    // ── IO path: write to disk, call `load`. ────────────────────────────────────
    let proj = TempProject::new();
    write_file(&proj.path, "alpha.mspec", alpha);
    write_file(&proj.path, "beta.mspec", beta);
    let (io_graph, io_results) = load(&proj.path);
    assert!(
        io_graph.errors.is_empty(),
        "unexpected IO graph errors: {:?}",
        io_graph.errors
    );

    // ── Pure path: build Spec<Parsed> in-memory, call `link_pure`. ──────────────
    let alpha_path = format!("{}/alpha.mspec", proj.path);
    let beta_path = format!("{}/beta.mspec", proj.path);
    let pure_graph = link_pure(
        vec![
            build_unlinked(&alpha_path, alpha),
            build_unlinked(&beta_path, beta),
        ],
        &proj.path,
        &core_schema(),
    );

    // ── Equivalence checks. ─────────────────────────────────────────────────────
    // Same set of resolved spec IDs.
    let mut io_ids: Vec<&mast_lang_ast::SpecId> = io_graph.specs.keys().collect();
    let mut pure_ids: Vec<&mast_lang_ast::SpecId> = pure_graph.specs.keys().collect();
    io_ids.sort();
    pure_ids.sort();
    assert_eq!(io_ids, pure_ids, "spec ID sets diverge");

    // Same topological order.
    assert_eq!(
        io_graph.order, pure_graph.order,
        "topological order diverges"
    );

    // Same error count + messages (both should be empty for this clean corpus
    // with no @file= references — the file-ref existence check is the only
    // place where IO and pure can diverge, and we excluded it deliberately).
    assert_eq!(
        io_graph.errors.len(),
        pure_graph.errors.len(),
        "graph error count diverges: io={:?} pure={:?}",
        io_graph.errors,
        pure_graph.errors,
    );
    for (io_e, pure_e) in io_graph.errors.iter().zip(pure_graph.errors.iter()) {
        assert_eq!(io_e.spec_id, pure_e.spec_id, "spec_id mismatch");
        assert_eq!(io_e.message, pure_e.message, "message mismatch");
        assert_eq!(io_e.line, pure_e.line, "line mismatch");
        assert_eq!(io_e.severity, pure_e.severity, "severity mismatch");
    }

    // The IO shell carries per-file Results (lint findings); the pure half
    // is fed already-parsed Spec<Parsed> values so it does not re-run
    // per-file lint here. Both pipelines do agree on the linker-emitted
    // findings, which are the cross-spec invariant guarded by this test.
    let _ = io_results; // unused, see above
}

/// Sanity: empty corpus is the identity case. Both pipelines return an empty
/// graph with no errors.
#[test]
fn link_pure_empty_corpus_matches_load() {
    let proj = TempProject::new();
    let (io_graph, _) = load(&proj.path);
    let pure_graph = link_pure(Vec::new(), &proj.path, &core_schema());

    assert!(io_graph.specs.is_empty(), "io graph not empty");
    assert!(pure_graph.specs.is_empty(), "pure graph not empty");
    assert_eq!(io_graph.order, pure_graph.order);
    assert!(io_graph.errors.is_empty());
    assert!(pure_graph.errors.is_empty());
}
