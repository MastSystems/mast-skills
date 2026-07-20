//! `Corpus::blocking_specs` — the transitive (`Depends on` ∪ `extends`)
//! closure filtered to non-`Active` specs, backing `Spec.blockedBy` per
//! `projection-schema` R2 `blocked_by_semantics`. The filter happens here
//! at the facet boundary; the catalog entry and resolver are pass-through.

use mast_lang_testutil::{write_file, TempProject};
use mast_store::Corpus;

/// 4-spec mixed-status corpus exercising both edge kinds:
///   - `leaf-active` : active, no deps
///   - `leaf-new`    : new,    no deps
///   - `mid-active`  : active, extends `leaf-new`
///   - `root-new`    : new,    Depends on `leaf-active`, extends `mid-active`
///
/// `blocking_specs("root-new")` walks DependsOn ∪ Extends outbound. The
/// transitive reach is {leaf-active, mid-active, leaf-new}. After the
/// non-Active filter only `leaf-new` survives.
fn mixed_corpus() -> Corpus {
    let p = TempProject::new();
    for f in ["la.go", "ln.go", "ma.go", "rn.go"] {
        write_file(&p.path, f, "package x\n");
    }
    write_file(
        &p.path,
        "leaf-active.mspec",
        "lang: mast/2\n\
         spec: leaf-active\n\
         title: Leaf Active\n\
         status: active\n\
         version: 1\n\
         \n\
         Targets\n  $la @file=la.go\n\
         \n\
         Define\n  thing: a thing\n\
         \n\
         Rule R1 [active $la]\n  Given a {thing}\n  Then done\n",
    );
    write_file(
        &p.path,
        "leaf-new.mspec",
        "lang: mast/2\n\
         spec: leaf-new\n\
         title: Leaf New\n\
         status: pending\n\
         version: 1\n\
         \n\
         Define\n  thing: a thing\n\
         \n\
         Rule R1 [pending]\n  Given a {thing}\n  Then done\n    open: pending design\n",
    );
    write_file(
        &p.path,
        "mid-active.mspec",
        "lang: mast/2\n\
         spec: mid-active\n\
         title: Mid Active\n\
         status: active\n\
         version: 1\n\
         \n\
         extends: leaf-new >= 1\n\
         \n\
         Targets\n  $ma @file=ma.go\n\
         \n\
         Define\n  thing: a thing\n\
         \n\
         Rule R1 [active $ma]\n  Given a {thing}\n  Then done\n",
    );
    write_file(
        &p.path,
        "root-new.mspec",
        "lang: mast/2\n\
         spec: root-new\n\
         title: Root New\n\
         status: pending\n\
         version: 1\n\
         \n\
         extends: mid-active >= 1\n\
         \n\
         Depends on\n  leaf-active >= 1\n\
         \n\
         Define\n  thing: a thing\n\
         \n\
         Rule R1 [pending]\n  Given a {thing}\n  Then done\n    open: pending design\n",
    );
    let (corpus, _issues) = crate::load_corpus(&p.path).expect("mixed corpus load");
    corpus
}

#[test]
fn blocking_specs_filters_active_from_transitive_closure() {
    let corpus = mixed_corpus();
    let blockers: Vec<String> = corpus
        .blocking_specs("root-new")
        .into_iter()
        .map(|s| s.spec_id.into_inner())
        .collect();
    // leaf-active is Active and gets filtered out; mid-active is Active and
    // gets filtered out; only leaf-new (reachable via mid-active's extends)
    // remains as a blocker.
    assert_eq!(blockers, vec!["leaf-new".to_string()]);
}

#[test]
fn blocking_specs_empty_for_active_leaf() {
    let corpus = mixed_corpus();
    assert!(corpus.blocking_specs("leaf-active").is_empty());
}

#[test]
fn blocking_specs_includes_parent_blockers() {
    // mid-active itself is Active but its extends parent leaf-new is New.
    // Even an Active spec can have blockers among its ancestors.
    let corpus = mixed_corpus();
    let blockers: Vec<String> = corpus
        .blocking_specs("mid-active")
        .into_iter()
        .map(|s| s.spec_id.into_inner())
        .collect();
    assert_eq!(blockers, vec!["leaf-new".to_string()]);
}

#[test]
fn blocking_specs_unknown_id_returns_empty() {
    let corpus = mixed_corpus();
    assert!(corpus.blocking_specs("does-not-exist").is_empty());
}

#[test]
fn blocking_specs_seed_status_not_self_blocking() {
    // The walk does NOT include the seed itself — a New spec with no deps
    // reports zero blockers even though it is itself non-Active.
    let corpus = mixed_corpus();
    assert!(corpus.blocking_specs("leaf-new").is_empty());
}
