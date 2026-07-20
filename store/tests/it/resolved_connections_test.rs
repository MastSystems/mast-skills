//! `Corpus::resolved_connections` and `Corpus::link_error_count` tests.
//!
//! `resolved_connections` is the single-source facet that resolves each L6
//! `Connects` edge endpoint to its home domain — the same resolution `mast
//! graph --edge connects` walks — and flags dangling endpoints. Cross-spec
//! analytics (`mast_inspect::patterns`) read it instead of the raw per-file
//! `connections` so they never mint a phantom endpoint as a real component.
//!
//! `link_error_count` is the by-product of construction read projections use to
//! warn that their output may include unresolved endpoints.

use mast_lang_testutil::{write_file, TempProject};
use mast_store::SpecId;

const TYPES_MTYPES: &str = "lang: march-types/1\nspec: types\ntitle: Edge types\n\
     status: active\nversion: 1\n\nEdgeTypes\n  edge-type Connects\n    via: tcp\n";

/// An imported endpoint resolves to its declaring domain, and both endpoints of
/// a locally-declared edge are flagged resolved. A clean corpus reports zero
/// link errors.
#[test]
fn imported_endpoint_resolves_to_home_domain() {
    let proj = TempProject::new();
    write_file(&proj.path, "types.mtypes", TYPES_MTYPES);
    write_file(
        &proj.path,
        "alpha.march",
        "lang: march/1\nspec: alpha\ntitle: Alpha\nstatus: active\nversion: 1\n\n\
         component Hub\n\ncomponent Sink\n\n\
         Edges\n  edge e1: Hub -[Connects]-> Sink\n",
    );
    write_file(
        &proj.path,
        "beta.march",
        "lang: march/1\nspec: beta\ntitle: Beta\nstatus: active\nversion: 1\n\n\
         uses { component:Hub } from alpha\n\n\
         component Consumer\n\n\
         Edges\n  edge e1: Consumer -[Connects]-> Hub\n",
    );
    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");

    assert_eq!(
        corpus.link_error_count(),
        0,
        "a corpus whose edges all resolve carries no link errors"
    );

    let resolved = corpus.resolved_connections();

    // beta's edge to the imported Hub attributes the `to` endpoint to alpha.
    let beta_edge = resolved
        .iter()
        .find(|c| c.declaring_domain == SpecId::new("beta") && c.id == "e1")
        .expect("beta e1 present");
    assert_eq!(beta_edge.from_domain, SpecId::new("beta"));
    assert_eq!(beta_edge.from_component, "Consumer");
    assert!(beta_edge.from_resolved);
    assert_eq!(
        beta_edge.to_domain,
        SpecId::new("alpha"),
        "the imported Hub endpoint resolves to its declaring domain alpha"
    );
    assert_eq!(beta_edge.to_component, "Hub");
    assert!(
        beta_edge.to_resolved,
        "Hub is a real component of alpha, so the endpoint resolves"
    );

    // alpha's own edge stays wholly within alpha, both endpoints resolved.
    let alpha_edge = resolved
        .iter()
        .find(|c| c.declaring_domain == SpecId::new("alpha") && c.id == "e1")
        .expect("alpha e1 present");
    assert_eq!(alpha_edge.from_domain, SpecId::new("alpha"));
    assert_eq!(alpha_edge.to_domain, SpecId::new("alpha"));
    assert!(alpha_edge.from_resolved && alpha_edge.to_resolved);
}

/// A dangling endpoint (an edge naming an undeclared component) is flagged
/// `*_resolved == false`, and the corpus reports a nonzero link-error count.
#[test]
fn dangling_endpoint_flagged_unresolved() {
    let proj = TempProject::new();
    write_file(&proj.path, "types.mtypes", TYPES_MTYPES);
    write_file(
        &proj.path,
        "beta.march",
        "lang: march/1\nspec: beta\ntitle: Beta\nstatus: active\nversion: 1\n\n\
         component Consumer\n\ncomponent LeafA\n\n\
         Edges\n  edge e1: Consumer -[Connects]-> LeafA\n  \
         edge e2: Consumer -[Connects]-> Ghost\n",
    );
    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");

    assert!(
        corpus.link_error_count() > 0,
        "the undeclared Ghost endpoint registers a link error"
    );

    let resolved = corpus.resolved_connections();

    let good = resolved.iter().find(|c| c.id == "e1").expect("e1 present");
    assert!(
        good.from_resolved && good.to_resolved,
        "the LeafA endpoint is a real component"
    );

    let ghost = resolved.iter().find(|c| c.id == "e2").expect("e2 present");
    assert!(ghost.from_resolved, "Consumer is a real component");
    assert!(
        !ghost.to_resolved,
        "no Ghost declaration exists, so the endpoint is unresolved"
    );
    assert_eq!(ghost.to_component, "Ghost");
}
