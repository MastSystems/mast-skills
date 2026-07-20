//! Regression tests for `detect_l6_sink_cluster` endpoint resolution.
//!
//! The `l6-sink-cluster` detector must resolve edge endpoints through the same
//! global component registry `mast graph --edge connects` walks: an endpoint
//! imported via `uses { component:X } from <domain>` belongs to its DECLARING
//! domain, leafness is computed over the GLOBAL edge set, no component appears
//! in more than one domain's sink cluster, and a dangling endpoint (no
//! component declaration) is never counted as a leaf.

use mast_inspect::patterns::detect_l6_sink_cluster;
use mast_inspect::{Participants, PatternMatch};
use mast_lang_testutil::{write_file, TempProject};
use mast_store::Corpus;

fn load_corpus(proj: &TempProject) -> Corpus {
    let (graph, _issues, root_str, specs_dir_str) =
        mast_lint::load_corpus_inputs(&proj.path).expect("load corpus inputs");
    Corpus::from_specs(&graph, &root_str, &specs_dir_str)
}

const TYPES_MTYPES: &str = "lang: march-types/1\nspec: types\ntitle: Edge types\n\
     status: pending\nversion: 1\n\nEdgeTypes\n  edge-type Connects\n    via: tcp\n";

/// Extract the sink cluster components keyed by domain id.
fn sinks_by_domain(matches: &[PatternMatch]) -> Vec<(String, Vec<String>)> {
    matches
        .iter()
        .filter_map(|m| match &m.participants {
            Participants::Sinks { domain, components } => {
                Some((domain.as_str().to_string(), components.clone()))
            }
            _ => None,
        })
        .collect()
}

/// Bug 1 (a) + (b): an endpoint imported via `uses` is attributed to its home
/// domain and its leafness reflects edges it owns in that home domain — so a
/// component that is a leaf in the CONSUMING domain but has an outbound edge in
/// its DECLARING domain is not reported as a leaf anywhere.
#[test]
fn imported_endpoint_attributed_to_home_domain_and_not_a_leaf() {
    let proj = TempProject::new();
    write_file(&proj.path, "types.mtypes", TYPES_MTYPES);
    // alpha declares Hub with an OUTBOUND edge (Hub -> Sink).
    write_file(
        &proj.path,
        "alpha.march",
        "lang: march/1\nspec: alpha\ntitle: Alpha\nstatus: pending\nversion: 1\n\n\
         component Hub\n\ncomponent Sink\n\n\
         Edges\n  edge e1: Hub -[Connects]-> Sink\n",
    );
    // beta imports Hub and points Consumer at it (plus three genuine beta leaves).
    write_file(
        &proj.path,
        "beta.march",
        "lang: march/1\nspec: beta\ntitle: Beta\nstatus: pending\nversion: 1\n\n\
         uses { component:Hub } from alpha\n\n\
         component Consumer\n\ncomponent LeafA\n\ncomponent LeafB\n\ncomponent LeafC\n\n\
         Edges\n  edge e1: Consumer -[Connects]-> Hub\n  \
         edge e2: Consumer -[Connects]-> LeafA\n  \
         edge e3: Consumer -[Connects]-> LeafB\n  \
         edge e4: Consumer -[Connects]-> LeafC\n",
    );
    let corpus = load_corpus(&proj);
    let matches = detect_l6_sink_cluster(&corpus);
    let sinks = sinks_by_domain(&matches);

    // (a) Hub is a component of alpha, never surfaced under beta.
    let beta = sinks
        .iter()
        .find(|(d, _)| d == "beta")
        .map(|(_, c)| c.clone())
        .unwrap_or_default();
    assert_eq!(
        beta,
        vec![
            "LeafA".to_string(),
            "LeafB".to_string(),
            "LeafC".to_string()
        ],
        "beta's sink cluster must be exactly its own leaves, not the imported Hub"
    );

    // (b) Hub is NOT reported as a leaf in ANY domain — it owns an outbound
    // edge in alpha, so its global out-degree is > 0.
    for (_, comps) in &sinks {
        assert!(
            !comps.contains(&"Hub".to_string()),
            "Hub owns an outbound edge in alpha and must not be a leaf: {sinks:?}"
        );
    }
}

/// Bug 1 (c): a leaf component imported by two different domains appears in at
/// most one domain's sink cluster (its declaring domain) — never duplicated
/// across the consuming domains.
#[test]
fn imported_leaf_never_duplicated_across_domains() {
    let proj = TempProject::new();
    write_file(&proj.path, "types.mtypes", TYPES_MTYPES);
    // alpha declares Shared (a leaf: no outbound) plus Sink so alpha itself has
    // >= 2 sinks and is reported. Hub fans out to both.
    write_file(
        &proj.path,
        "alpha.march",
        "lang: march/1\nspec: alpha\ntitle: Alpha\nstatus: pending\nversion: 1\n\n\
         component Hub\n\ncomponent Shared\n\ncomponent Sink\n\n\
         Edges\n  edge e1: Hub -[Connects]-> Shared\n  edge e2: Hub -[Connects]-> Sink\n",
    );
    // beta imports Shared and points at it (plus two beta leaves).
    write_file(
        &proj.path,
        "beta.march",
        "lang: march/1\nspec: beta\ntitle: Beta\nstatus: pending\nversion: 1\n\n\
         uses { component:Shared } from alpha\n\n\
         component BConsumer\n\ncomponent BLeafA\n\ncomponent BLeafB\n\n\
         Edges\n  edge e1: BConsumer -[Connects]-> Shared\n  \
         edge e2: BConsumer -[Connects]-> BLeafA\n  \
         edge e3: BConsumer -[Connects]-> BLeafB\n",
    );
    // gamma also imports Shared and points at it (plus two gamma leaves).
    write_file(
        &proj.path,
        "gamma.march",
        "lang: march/1\nspec: gamma\ntitle: Gamma\nstatus: pending\nversion: 1\n\n\
         uses { component:Shared } from alpha\n\n\
         component GConsumer\n\ncomponent GLeafA\n\ncomponent GLeafB\n\n\
         Edges\n  edge e1: GConsumer -[Connects]-> Shared\n  \
         edge e2: GConsumer -[Connects]-> GLeafA\n  \
         edge e3: GConsumer -[Connects]-> GLeafB\n",
    );
    let corpus = load_corpus(&proj);
    let matches = detect_l6_sink_cluster(&corpus);
    let sinks = sinks_by_domain(&matches);

    // Shared is a leaf whose home is alpha: it must appear exactly once across
    // every domain's sink cluster, and specifically under alpha.
    let shared_count: usize = sinks
        .iter()
        .flat_map(|(d, comps)| comps.iter().map(move |c| (d.as_str(), c.as_str())))
        .filter(|(_, c)| *c == "Shared")
        .count();
    assert_eq!(
        shared_count, 1,
        "an imported leaf must appear in exactly one domain's sink cluster: {sinks:?}"
    );
    let alpha = sinks
        .iter()
        .find(|(d, _)| d == "alpha")
        .map(|(_, c)| c.clone())
        .unwrap_or_default();
    assert!(
        alpha.contains(&"Shared".to_string()),
        "Shared belongs to its declaring domain alpha: {sinks:?}"
    );
    // The consuming domains must not claim Shared.
    for consumer in ["beta", "gamma"] {
        let comps = sinks
            .iter()
            .find(|(d, _)| d == consumer)
            .map(|(_, c)| c.clone())
            .unwrap_or_default();
        assert!(
            !comps.contains(&"Shared".to_string()),
            "consuming domain {consumer} must not claim the imported leaf Shared: {sinks:?}"
        );
    }
}

/// Bug 2: a dangling edge endpoint (an edge naming a component that no
/// declaration resolves) is NEVER counted as a leaf component — the phantom is
/// excluded from every sink cluster.
#[test]
fn dangling_endpoint_not_counted_as_leaf() {
    let proj = TempProject::new();
    write_file(&proj.path, "types.mtypes", TYPES_MTYPES);
    // beta points Consumer at three real leaves plus one undeclared Ghost.
    write_file(
        &proj.path,
        "beta.march",
        "lang: march/1\nspec: beta\ntitle: Beta\nstatus: pending\nversion: 1\n\n\
         component Consumer\n\ncomponent LeafA\n\ncomponent LeafB\n\n\
         Edges\n  edge e1: Consumer -[Connects]-> LeafA\n  \
         edge e2: Consumer -[Connects]-> LeafB\n  \
         edge e3: Consumer -[Connects]-> Ghost\n",
    );
    let corpus = load_corpus(&proj);
    // The corpus is link-broken (undeclared Ghost endpoint).
    assert!(
        corpus.link_error_count() > 0,
        "the undeclared Ghost endpoint must register a link error"
    );

    let matches = detect_l6_sink_cluster(&corpus);
    let sinks = sinks_by_domain(&matches);
    let beta = sinks
        .iter()
        .find(|(d, _)| d == "beta")
        .map(|(_, c)| c.clone())
        .unwrap_or_default();
    assert_eq!(
        beta,
        vec!["LeafA".to_string(), "LeafB".to_string()],
        "the phantom Ghost endpoint must be excluded from the sink cluster: {sinks:?}"
    );
    for (_, comps) in &sinks {
        assert!(
            !comps.contains(&"Ghost".to_string()),
            "a dangling endpoint is never a real leaf component: {sinks:?}"
        );
    }
}
