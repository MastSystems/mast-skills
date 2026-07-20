//! Wave 2 closure FIX 3 — `mast_store::catalog::Traverse` and
//! `mast_store::catalog::Connected` edge×direction coverage.
//!
//! Per `projection-schema` v5 R9 the `Traverse` catalog entry exposes
//! depth-bounded walks over the four L7+L6 edge sets (DependsOn, Extends,
//! Cites, Connects). Until this test landed the catalog layer had no
//! direct edge×direction unit coverage — the Extends `In/Out` inversion
//! caught in Wave 2 QA only fired through CLI integration tests. This
//! file fills that gap at the lowest layer: every test builds a tiny
//! fixture via `TempProject`, loads a `Corpus`, and calls the catalog
//! entry's `read` body directly through the `CatalogEntry` trait. A
//! future inversion of a direction or edge dispatch fails here first.

use mast_internal_catalog_core::CatalogEntry;
use mast_lang_testutil::{write_file, TempProject};
use mast_store::catalog::{Connected, TraversalArgs, TraversalDirection, TraversalEdge, Traverse};
use mast_store::{Corpus, SpecId};

// ── Helpers ─────────────────────────────────────────────────────────────────

/// Build a TraversalArgs payload. `depth = None` means unbounded.
fn args(edge: TraversalEdge, direction: TraversalDirection, depth: Option<u32>) -> TraversalArgs {
    TraversalArgs {
        edge,
        depth,
        direction,
    }
}

/// 3-spec dep + extends chain: a → b → c (b depends on / extends a; c
/// depends on / extends b). Returns the loaded corpus.
///
/// The fixture pins file paths so each spec's `$tgt @file=*.go` target
/// keeps lint happy. R1 carries an active chip + target so the spec is
/// well-formed under the v2 grammar.
fn chain_corpus() -> Corpus {
    let p = TempProject::new();
    write_file(&p.path, "a.go", "package a\n");
    write_file(&p.path, "b.go", "package b\n");
    write_file(&p.path, "c.go", "package c\n");
    write_file(
        &p.path,
        "a.mspec",
        "lang: mast/2\n\
         spec: a\n\
         title: A\n\
         status: active\n\
         version: 1\n\
         \n\
         Targets\n  $a @file=a.go\n\
         \n\
         Define\n  thing: a thing\n\
         \n\
         Rule R1 [active $a]\n  Given a {thing}\n  Then done\n",
    );
    write_file(
        &p.path,
        "b.mspec",
        "lang: mast/2\n\
         spec: b\n\
         title: B\n\
         status: active\n\
         version: 1\n\
         \n\
         extends: a >= 1\n\
         \n\
         Depends on\n  a >= 1\n\
         \n\
         Targets\n  $b @file=b.go\n\
         \n\
         Define\n  thing: a thing\n\
         \n\
         Rule R1 [active $b]\n  Given a {thing}\n  Then done\n",
    );
    write_file(
        &p.path,
        "c.mspec",
        "lang: mast/2\n\
         spec: c\n\
         title: C\n\
         status: active\n\
         version: 1\n\
         \n\
         extends: b >= 1\n\
         \n\
         Depends on\n  b >= 1\n\
         \n\
         Targets\n  $c @file=c.go\n\
         \n\
         Define\n  thing: a thing\n\
         \n\
         Rule R1 [active $c]\n  Given a {thing}\n  Then done\n",
    );
    let (corpus, _issues) = crate::load_corpus(&p.path).expect("chain corpus load");
    corpus
}

/// Run `Traverse::read(corpus, seed, args)` and return a sorted Vec for
/// stable assertions.
fn traverse_sorted(corpus: &Corpus, seed: &SpecId, args: &TraversalArgs) -> Vec<String> {
    let mut out = Traverse::read(corpus, seed, args);
    out.sort();
    out
}

// ── DependsOn × Direction ───────────────────────────────────────────────────

#[test]
fn traverse_deps_out_returns_transitive_importees() {
    // c depends on b depends on a. Out from c walks downward through the
    // dependency chain — the importees of c are b and a.
    let corpus = chain_corpus();
    let seed = SpecId::new("c");
    let got = traverse_sorted(
        &corpus,
        &seed,
        &args(TraversalEdge::DependsOn, TraversalDirection::Out, None),
    );
    assert_eq!(got, vec!["a".to_string(), "b".to_string()]);
}

#[test]
fn traverse_deps_in_returns_transitive_importers() {
    // a is imported by b, which is imported by c. In from a walks upward
    // through the dependency chain — the importers of a are b and c.
    let corpus = chain_corpus();
    let seed = SpecId::new("a");
    let got = traverse_sorted(
        &corpus,
        &seed,
        &args(TraversalEdge::DependsOn, TraversalDirection::In, None),
    );
    assert_eq!(got, vec!["b".to_string(), "c".to_string()]);
}

// ── Extends × Direction ─────────────────────────────────────────────────────

#[test]
fn traverse_extends_out_returns_descendants() {
    // c extends b extends a. Per `projection-schema` v5 R9 facet_delegation
    // (post-commit 03cbb6f Extends-direction fix): Out walks the descendant
    // chain via `corpus.descendants_within`. From a (the root) Out yields
    // the children/grandchildren b and c.
    //
    // Regression guard: the Wave 2 IMPL fixed an In/Out inversion here.
    // If a future refactor flips the dispatch, this test fires.
    let corpus = chain_corpus();
    let seed = SpecId::new("a");
    let got = traverse_sorted(
        &corpus,
        &seed,
        &args(TraversalEdge::Extends, TraversalDirection::Out, None),
    );
    assert_eq!(got, vec!["b".to_string(), "c".to_string()]);
}

#[test]
fn traverse_extends_in_returns_ancestors() {
    // c extends b extends a. In from c walks the ancestor chain via
    // `corpus.ancestors_within` — the parents/grandparents b and a.
    let corpus = chain_corpus();
    let seed = SpecId::new("c");
    let got = traverse_sorted(
        &corpus,
        &seed,
        &args(TraversalEdge::Extends, TraversalDirection::In, None),
    );
    assert_eq!(got, vec!["a".to_string(), "b".to_string()]);
}

// ── Cites × Direction ───────────────────────────────────────────────────────

/// Build a 2-spec corpus where citer.R1 cites cited.R1, used to exercise
/// outbound and inbound citation walks.
fn cites_corpus() -> Corpus {
    let p = TempProject::new();
    write_file(&p.path, "cited.go", "package cited\n");
    write_file(&p.path, "citer.go", "package citer\n");
    write_file(
        &p.path,
        "cited.mspec",
        "lang: mast/2\n\
         spec: cited\n\
         title: Cited\n\
         status: active\n\
         version: 1\n\
         \n\
         Targets\n  $cited @file=cited.go\n\
         \n\
         Define\n  thing: a thing\n\
         \n\
         Rule R1 [active $cited]\n  Given a {thing}\n  Then done\n",
    );
    write_file(
        &p.path,
        "citer.mspec",
        "lang: mast/2\n\
         spec: citer\n\
         title: Citer\n\
         status: active\n\
         version: 1\n\
         \n\
         Targets\n  $citer @file=citer.go\n\
         \n\
         Define\n  thing: a thing\n\
         \n\
         Rule R1 [active $citer]\n  Cites cited.R1\n  Given a {thing}\n  Then done\n",
    );
    let (corpus, _issues) = crate::load_corpus(&p.path).expect("cites corpus load");
    corpus
}

#[test]
fn traverse_cites_out_returns_outbound_rule_refs() {
    // citer.R1 cites cited.R1. Out from "citer" yields the rule ref it
    // cites, in `<spec>.R<n>` dotted form (per `cites_walk`).
    let corpus = cites_corpus();
    let seed = SpecId::new("citer");
    let got = Traverse::read(
        &corpus,
        &seed,
        &args(TraversalEdge::Cites, TraversalDirection::Out, None),
    );
    assert_eq!(got, vec!["cited.R1".to_string()]);
}

#[test]
fn traverse_cites_in_returns_inbound_rule_refs() {
    // cited.R1 is cited by citer.R1. In from "cited" yields the rule ref
    // that cites it, in `<spec>.R<n>` dotted form.
    let corpus = cites_corpus();
    let seed = SpecId::new("cited");
    let got = Traverse::read(
        &corpus,
        &seed,
        &args(TraversalEdge::Cites, TraversalDirection::In, None),
    );
    assert_eq!(got, vec!["citer.R1".to_string()]);
}

// ── Depth-bound contracts ───────────────────────────────────────────────────

#[test]
fn traverse_depth_bound_caps_walk_distance() {
    // a → b → c chain. From c with depth=1, only b should appear — the
    // depth bound stops the walk at one hop. This pins the
    // `importees_within(depth=1)` dispatch.
    let corpus = chain_corpus();
    let seed = SpecId::new("c");
    let got = traverse_sorted(
        &corpus,
        &seed,
        &args(TraversalEdge::DependsOn, TraversalDirection::Out, Some(1)),
    );
    assert_eq!(
        got,
        vec!["b".to_string()],
        "depth=1 from c MUST yield only the direct importee b, not the transitive a"
    );
}

#[test]
fn traverse_unbounded_returns_full_transitive_closure() {
    // Compare bounded vs unbounded. depth=None walks the full chain
    // (a, b from c); depth=Some(very-large-number) walks the same chain.
    // The test pins that None and a large bound produce identical
    // results — i.e., the unbounded code path is reached and dispatches
    // to `corpus.importees` (no _within).
    let corpus = chain_corpus();
    let seed = SpecId::new("c");
    let unbounded = traverse_sorted(
        &corpus,
        &seed,
        &args(TraversalEdge::DependsOn, TraversalDirection::Out, None),
    );
    let large_bound = traverse_sorted(
        &corpus,
        &seed,
        &args(TraversalEdge::DependsOn, TraversalDirection::Out, Some(99)),
    );
    assert_eq!(
        unbounded,
        vec!["a".to_string(), "b".to_string()],
        "unbounded walk MUST return the full transitive closure"
    );
    assert_eq!(
        unbounded, large_bound,
        "depth=None must match depth=large; both reach the unbounded path"
    );
}

// ── Connected (L6) × Direction ──────────────────────────────────────────────

/// Build a small L6 corpus with one domain "users" carrying components
/// A and B connected by edge `e1: A -[HTTP]-> B`.
fn l6_connected_corpus() -> Corpus {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "users.march",
        "lang: march/1\n\
         spec: users\n\
         title: Users Domain\n\
         status: active\n\
         version: 1\n\
         \n\
         component A\n  \
         port: out\n\
         \n\
         component B\n  \
         port: in\n\
         \n\
         Edges\n  \
         edge e1: A -[HTTP]-> B\n",
    );
    write_file(
        &proj.path,
        "arch.mtypes",
        "lang: march-types/1\n\
         spec: edge-vocab\n\
         title: Edge Vocabulary\n\
         status: active\n\
         version: 1\n\
         \n\
         EdgeTypes\n  \
         edge-type HTTP\n",
    );
    let (corpus, _issues) = crate::load_corpus(&proj.path).expect("l6 corpus load");
    corpus
}

#[test]
fn connected_out_walks_outbound_connections() {
    // edge e1: A -[HTTP]-> B. Out from A yields B in `domain/name` form.
    let corpus = l6_connected_corpus();
    let components = corpus.components();
    let a = components
        .iter()
        .find(|c| c.name == "A")
        .expect("component A");
    let got = Connected::read(
        &corpus,
        a,
        &args(TraversalEdge::Connects, TraversalDirection::Out, None),
    );
    assert_eq!(got, vec!["users/B".to_string()]);
}

#[test]
fn connected_in_walks_inbound_connections() {
    // edge e1: A -[HTTP]-> B. In from B yields A in `domain/name` form.
    let corpus = l6_connected_corpus();
    let components = corpus.components();
    let b = components
        .iter()
        .find(|c| c.name == "B")
        .expect("component B");
    let got = Connected::read(
        &corpus,
        b,
        &args(TraversalEdge::Connects, TraversalDirection::In, None),
    );
    assert_eq!(got, vec!["users/A".to_string()]);
}
