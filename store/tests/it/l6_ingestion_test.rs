//! Wave B3 (`lang-march` R13) — `Corpus::from_specs` L6 ingestion tests.
//!
//! Each test pins exactly one MUST clause from R13's emission contract:
//!   * `domain_node_emission`           — Domain node from each Arch
//!   * `component_and_connection_emission` — Component nodes + Connection
//!     node + `Connects` edge per EdgeDecl
//!   * `edge_type_emission`             — EdgeType node from each
//!     `EdgeTypeDecl` in a Vocab
//!   * `exposes_emission`               — local + cross-domain Exposes
//!     edges, unresolved entries produce no edge
//!   * `cross_layer_link_projection`    — L7 → L6 references projected
//!     into the corpus's `cross_layer_links` Vec
//!
//! Plus walk-engine and facet-disjointness checks pinning R13's
//! `single_walk_engine`, `domain_facet`, `component_facet`,
//! `connection_facet`, `edge_type_facet`, and `invariant.disjoint_facets`
//! / `invariant.l6_facets_populated`.

use mast_internal_graph_core::{ChildNodeId, Direction, EdgeKind, L6EdgeKind, NodeId};
use mast_lang_testutil::{write_file, TempProject};
use mast_store::{Corpus, SpecId};

// ── Fixtures ─────────────────────────────────────────────────────────────────

const DOMAIN_USERS_MARCH: &str = "lang: march/1\n\
                                  spec: users\n\
                                  title: Users Domain\n\
                                  status: active\n\
                                  version: 1\n\
                                  \n\
                                  component UserService\n  \
                                  port: list_users\n  \
                                  port: get_user\n\
                                  \n\
                                  component AuthGateway\n  \
                                  port: authenticate\n";

const DOMAIN_BILLING_MARCH: &str = "lang: march/1\n\
                                    spec: billing\n\
                                    title: Billing Domain\n\
                                    status: active\n\
                                    version: 1\n\
                                    \n\
                                    component PaymentService\n  \
                                    port: payments\n";

const ARCH_MTYPES: &str = "lang: march-types/1\n\
                           spec: edge-vocab\n\
                           title: Edge Vocabulary\n\
                           status: active\n\
                           version: 1\n\
                           \n\
                           EdgeTypes\n  \
                           edge-type HTTP\n  \
                           edge-type gRPC\n";

// ── R13 domain_node_emission ────────────────────────────────────────────────

#[test]
fn domain_node_emission_one_per_march() {
    let proj = TempProject::new();
    write_file(&proj.path, "users.march", DOMAIN_USERS_MARCH);

    let (corpus, _issues) = crate::load_corpus(&proj.path).expect("load");
    let domains = corpus.domains();
    assert_eq!(domains.len(), 1, "expected exactly one Domain node");
    assert_eq!(domains[0].spec_id.as_str(), "users");
    assert_eq!(domains[0].title, "Users Domain");
    assert_eq!(domains[0].version, 1);
    assert_eq!(domains[0].component_count, 2);
    assert_eq!(domains[0].edge_count, 0);
}

// ── R13 component_and_connection_emission (part 1) ──────────────────────────

#[test]
fn component_emission_sorted_by_name() {
    let proj = TempProject::new();
    write_file(&proj.path, "users.march", DOMAIN_USERS_MARCH);

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let components = corpus.components();
    // Two components in users.march: AuthGateway, UserService (sorted by name
    // within the single domain).
    assert_eq!(components.len(), 2);
    assert_eq!(components[0].name, "AuthGateway");
    assert_eq!(components[1].name, "UserService");
    assert_eq!(components[0].domain_id.as_str(), "users");
    assert_eq!(components[1].domain_id.as_str(), "users");
    // Ports are projected as a Vec<String> per R5 component_struct_shape.
    assert_eq!(components[1].ports, vec!["list_users", "get_user"]);
}

// ── R13 component_and_connection_emission (part 2) — Connection node +
//      `Connects` edge per EdgeDecl, with walk traversal. ────────────────────

#[test]
fn connection_and_connects_edge_emission_walk_engine_traverses() {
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
    write_file(&proj.path, "arch.mtypes", ARCH_MTYPES);

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let connections = corpus.connections();
    assert_eq!(connections.len(), 1);
    assert_eq!(connections[0].id, "e1");
    assert_eq!(connections[0].from, "A");
    assert_eq!(connections[0].to, "B");
    assert_eq!(connections[0].edge_type.as_deref(), Some("HTTP"));

    // Walk engine traverses the L6 Connects edge from A to B.
    let reachable =
        corpus.connected_components(&SpecId::new("users"), "A", Direction::Outbound, None);
    let names: Vec<String> = reachable
        .iter()
        .filter_map(|nid| match nid {
            NodeId::Child(ChildNodeId::Component(_, name)) => Some(name.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(names, vec!["B".to_string()]);
}

// ── mast/3 PR4d: edge-debt projection into the connection facet ─────────────
//
// An edge carrying a `!<type>[(status)]` annotation (plus optional `reason:`)
// surfaces that debt on the `ConnectionData` record; a clean edge carries no
// debt and `has_reason == false`.

#[test]
fn connection_facet_surfaces_edge_debt() {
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
         component C\n  \
         port: in\n\
         \n\
         Edges\n  \
         edge dirty: A -[HTTP]-> B !dep-inversion(pending)\n    \
         reason: A imports B against the intended flow\n  \
         edge clean: A -[HTTP]-> C\n",
    );
    write_file(&proj.path, "arch.mtypes", ARCH_MTYPES);

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let connections = corpus.connections();
    assert_eq!(connections.len(), 2);

    // Sorted by (domain_id, edge_id): "clean" before "dirty".
    let clean = &connections[0];
    assert_eq!(clean.id, "clean");
    assert!(clean.debt.is_empty(), "clean edge must carry no debt");
    assert!(!clean.has_reason, "clean edge has no reason continuation");

    let dirty = &connections[1];
    assert_eq!(dirty.id, "dirty");
    assert_eq!(dirty.debt.len(), 1);
    assert_eq!(dirty.debt[0].kind, "dep-inversion");
    assert_eq!(dirty.debt[0].status, "pending");
    assert!(dirty.has_reason, "dirty edge carries a reason continuation");
}

// ── R13 component_and_connection_emission — cross-domain Connects edges ─────
//
// When domain A writes `uses { component:X } from B` and then
// `edge e1: Local -[T]-> X`, the Connects edge's `to` must resolve to
// `B.X` (the home domain), not `A.X`.  The walk engine must reach `B.X`
// from `A.Local` outbound, and `A.Local` from `B.X` inbound.

#[test]
fn connects_cross_domain_resolves_to_home_domain() {
    let proj = TempProject::new();
    write_file(&proj.path, "billing.march", DOMAIN_BILLING_MARCH);
    write_file(
        &proj.path,
        "frontend.march",
        "lang: march/1\n\
         spec: frontend\n\
         title: Frontend\n\
         status: active\n\
         version: 1\n\
         \n\
         uses { component:PaymentService } from billing\n\
         \n\
         component Checkout\n  \
         port: submit\n\
         \n\
         Edges\n  \
         edge e1: Checkout -[HTTP]-> PaymentService\n",
    );
    write_file(&proj.path, "arch.mtypes", ARCH_MTYPES);

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let frontend = SpecId::new("frontend");
    let billing = SpecId::new("billing");

    // Outbound from frontend.Checkout must reach billing.PaymentService.
    let outbound = corpus.connected_components(&frontend, "Checkout", Direction::Outbound, None);
    let targets: Vec<(String, String)> = outbound
        .iter()
        .filter_map(|nid| match nid {
            NodeId::Child(ChildNodeId::Component(d, n)) => {
                Some((d.as_str().to_string(), n.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        targets,
        vec![("billing".to_string(), "PaymentService".to_string())],
        "cross-domain Connects edge must resolve to the target's home domain"
    );

    // Inbound to billing.PaymentService must reach frontend.Checkout.
    let inbound = corpus.connected_components(&billing, "PaymentService", Direction::Inbound, None);
    let sources: Vec<(String, String)> = inbound
        .iter()
        .filter_map(|nid| match nid {
            NodeId::Child(ChildNodeId::Component(d, n)) => {
                Some((d.as_str().to_string(), n.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        sources,
        vec![("frontend".to_string(), "Checkout".to_string())],
        "inbound walk from the home domain must find the importing domain's component"
    );
}

// ── R13 cross-domain Connects — aggregate round-trip ────────────────────────
//
// The uses-component resolution must survive to_aggregates → from_aggregates
// so that `mast sync` + `mast serve` (the SQLite path) produces the same
// graph as the live-parse path.

#[test]
fn connects_cross_domain_survives_aggregate_round_trip() {
    let proj = TempProject::new();
    write_file(&proj.path, "billing.march", DOMAIN_BILLING_MARCH);
    write_file(
        &proj.path,
        "frontend.march",
        "lang: march/1\n\
         spec: frontend\n\
         title: Frontend\n\
         status: active\n\
         version: 1\n\
         \n\
         uses { component:PaymentService } from billing\n\
         \n\
         component Checkout\n  \
         port: submit\n\
         \n\
         Edges\n  \
         edge e1: Checkout -[HTTP]-> PaymentService\n",
    );
    write_file(&proj.path, "arch.mtypes", ARCH_MTYPES);

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");

    // Round-trip through aggregates (simulates sync → serve).
    let (specs, domains, edge_types) = corpus.to_aggregates();
    let cross_layer_links = corpus.cross_layer_links().to_vec();
    let rebuilt = Corpus::from_aggregates(
        specs,
        domains,
        edge_types,
        cross_layer_links,
        &proj.path,
        ".",
    );

    let billing = SpecId::new("billing");

    // The rebuilt corpus must resolve cross-domain edges the same way.
    let outbound = rebuilt.connected_components(
        &SpecId::new("frontend"),
        "Checkout",
        Direction::Outbound,
        None,
    );
    let targets: Vec<(String, String)> = outbound
        .iter()
        .filter_map(|nid| match nid {
            NodeId::Child(ChildNodeId::Component(d, n)) => {
                Some((d.as_str().to_string(), n.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        targets,
        vec![("billing".to_string(), "PaymentService".to_string())],
        "aggregate round-trip must preserve cross-domain Connects edge resolution"
    );

    // Inbound also works on the rebuilt corpus.
    let inbound =
        rebuilt.connected_components(&billing, "PaymentService", Direction::Inbound, None);
    let sources: Vec<(String, String)> = inbound
        .iter()
        .filter_map(|nid| match nid {
            NodeId::Child(ChildNodeId::Component(d, n)) => {
                Some((d.as_str().to_string(), n.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        sources,
        vec![("frontend".to_string(), "Checkout".to_string())],
        "aggregate round-trip must preserve inbound cross-domain resolution"
    );
}

// ── `uses` imports/importers facets ─────────────────────────────────────────
//
// The declared `uses { component:X } from <domain>` relationship must be
// queryable directly (not only reconstructable from resolved edges), so that
// `describe domain` and `spec read` can surface imports/importers. Covers both
// the live parse path and the aggregate round-trip path.

#[test]
fn domain_imports_and_importers_surface_the_uses_relationship() {
    let proj = TempProject::new();
    write_file(&proj.path, "billing.march", DOMAIN_BILLING_MARCH);
    write_file(
        &proj.path,
        "frontend.march",
        "lang: march/1\n\
         spec: frontend\n\
         title: Frontend\n\
         status: active\n\
         version: 1\n\
         \n\
         uses { component:PaymentService } from billing\n\
         \n\
         component Checkout\n  \
         port: submit\n\
         \n\
         Edges\n  \
         edge e1: Checkout -[HTTP]-> PaymentService\n",
    );
    write_file(&proj.path, "arch.mtypes", ARCH_MTYPES);

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let billing = SpecId::new("billing");
    let frontend = SpecId::new("frontend");

    // frontend imports billing.PaymentService via `uses`.
    let imports = corpus.domain_imports(&frontend);
    assert_eq!(imports.len(), 1, "one uses import: {imports:?}");
    assert_eq!(imports[0].source_domain, billing);
    assert_eq!(imports[0].component, "PaymentService");

    // billing declares no `uses`, so it imports nothing.
    assert!(
        corpus.domain_imports(&billing).is_empty(),
        "billing has no uses imports"
    );

    // billing is imported BY frontend (the reverse view).
    let importers = corpus.domain_importers(&billing);
    assert_eq!(importers.len(), 1, "one importer: {importers:?}");
    assert_eq!(importers[0].importer_domain, frontend);
    assert_eq!(importers[0].component, "PaymentService");

    // frontend is imported by nobody.
    assert!(
        corpus.domain_importers(&frontend).is_empty(),
        "frontend has no importers"
    );

    // Unknown domains are safe (empty).
    let unknown = SpecId::new("no-such-domain");
    assert!(corpus.domain_imports(&unknown).is_empty());
    assert!(corpus.domain_importers(&unknown).is_empty());
}

#[test]
fn domain_imports_survive_aggregate_round_trip() {
    let proj = TempProject::new();
    write_file(&proj.path, "billing.march", DOMAIN_BILLING_MARCH);
    write_file(
        &proj.path,
        "frontend.march",
        "lang: march/1\n\
         spec: frontend\n\
         title: Frontend\n\
         status: active\n\
         version: 1\n\
         \n\
         uses { component:PaymentService } from billing\n\
         \n\
         component Checkout\n  \
         port: submit\n\
         \n\
         Edges\n  \
         edge e1: Checkout -[HTTP]-> PaymentService\n",
    );
    write_file(&proj.path, "arch.mtypes", ARCH_MTYPES);

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let (specs, domains, edge_types) = corpus.to_aggregates();
    let cross_layer_links = corpus.cross_layer_links().to_vec();
    let rebuilt = Corpus::from_aggregates(
        specs,
        domains,
        edge_types,
        cross_layer_links,
        &proj.path,
        ".",
    );

    let billing = SpecId::new("billing");
    let frontend = SpecId::new("frontend");

    let imports = rebuilt.domain_imports(&frontend);
    assert_eq!(imports.len(), 1, "round-trip preserves import: {imports:?}");
    assert_eq!(imports[0].source_domain, billing);
    assert_eq!(imports[0].component, "PaymentService");

    let importers = rebuilt.domain_importers(&billing);
    assert_eq!(
        importers.len(),
        1,
        "round-trip preserves importer: {importers:?}"
    );
    assert_eq!(importers[0].importer_domain, frontend);
}

// ── R13 edge_type_emission ──────────────────────────────────────────────────

#[test]
fn edge_type_emission_one_per_decl() {
    let proj = TempProject::new();
    write_file(&proj.path, "arch.mtypes", ARCH_MTYPES);

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let edge_types = corpus.edge_types();
    assert_eq!(edge_types.len(), 2);
    // Sorted alphabetically by edge-type name.
    assert_eq!(edge_types[0].name, "HTTP");
    assert_eq!(edge_types[1].name, "gRPC");
}

// ── R13 exposes_emission — local same-domain ────────────────────────────────

#[test]
fn exposes_local_same_domain_emits_primary_edge() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "users.march",
        "lang: march/1\n\
         spec: users\n\
         title: Users\n\
         status: active\n\
         version: 1\n\
         \n\
         component Inner\n  \
         port: hello\n\
         \n\
         component Outer\n  \
         expose: Inner.hello\n",
    );

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let domain = SpecId::new("users");
    let reachable = corpus.exposed_components(&domain, "Outer", Direction::Outbound, None);
    // Outer → Inner via the Exposes edge.
    let names: Vec<String> = reachable
        .iter()
        .filter_map(|nid| match nid {
            NodeId::Child(ChildNodeId::Component(d, n)) if d == &domain => Some(n.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        names,
        vec!["Inner".to_string()],
        "local same-domain expose must emit an Exposes edge from Outer to Inner"
    );
}

// ── R13 exposes_emission — cross-domain ─────────────────────────────────────

#[test]
fn exposes_cross_domain_emits_primary_edge() {
    let proj = TempProject::new();
    write_file(&proj.path, "billing.march", DOMAIN_BILLING_MARCH);
    write_file(
        &proj.path,
        "frontend.march",
        "lang: march/1\n\
         spec: frontend\n\
         title: Frontend\n\
         status: active\n\
         version: 1\n\
         \n\
         uses { component:PaymentService } from billing\n\
         \n\
         component Checkout\n  \
         expose: PaymentService.payments\n",
    );

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let frontend_dom = SpecId::new("frontend");
    let billing_dom = SpecId::new("billing");
    let reachable = corpus.exposed_components(&frontend_dom, "Checkout", Direction::Outbound, None);
    let crossings: Vec<(String, String)> = reachable
        .iter()
        .filter_map(|nid| match nid {
            NodeId::Child(ChildNodeId::Component(d, n)) => {
                Some((d.as_str().to_string(), n.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        crossings,
        vec![("billing".to_string(), "PaymentService".to_string())],
        "cross-domain expose must emit a primary Exposes edge crossing the domain boundary, \
         got: {:?}",
        crossings
    );

    // Sanity: the corpus's L6 component facet sees Checkout and PaymentService
    // (Component nodes live in different domains but are both L6Arch-tagged).
    let all_components = corpus.components();
    let names: Vec<String> = all_components.iter().map(|c| c.name.clone()).collect();
    assert!(names.contains(&"Checkout".to_string()));
    assert!(names.contains(&"PaymentService".to_string()));

    // No CrossLayerLink entry is produced for this cross-DOMAIN
    // (still intra-LAYER) reference per R13.
    let links = corpus.cross_layer_links();
    assert!(
        links.iter().all(|l| l.importing_spec_id != frontend_dom),
        "cross-domain links must NOT appear in the corpus cross_layer_links Vec — they are \
         intra-layer primary Edges; got: {:?}",
        links
    );
    let _ = billing_dom;
}

// ── R13 exposes_emission — unresolved produces no edge ──────────────────────

#[test]
fn unresolved_expose_no_edge() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "users.march",
        "lang: march/1\n\
         spec: users\n\
         title: Users\n\
         status: active\n\
         version: 1\n\
         \n\
         component Outer\n  \
         expose: Nonexistent.port\n",
    );

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let users = SpecId::new("users");
    let reachable = corpus.exposed_components(&users, "Outer", Direction::Outbound, None);
    assert!(
        reachable.is_empty(),
        "unresolved expose targets MUST NOT emit an Exposes edge, got: {:?}",
        reachable
    );
}

// ── R13 cross_layer_link_projection — L7 .mspec → L6 component ──────────────

#[test]
fn cross_layer_link_projection_l7_to_l6_component() {
    let proj = TempProject::new();
    write_file(&proj.path, "users.march", DOMAIN_USERS_MARCH);
    write_file(
        &proj.path,
        "feature.mspec",
        "lang: mast/2\n\
         spec: feature-x\n\
         title: Feature X\n\
         status: active\n\
         version: 1\n\
         \n\
         uses { component:UserService } from users\n\
         \n\
         Define\n  \
         scope: a description\n\
         \n\
         Rule R1 [active]\n  \
         Given a request\n  \
         Then call list_users\n    \
         MUST works: it works\n",
    );

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let links = corpus.cross_layer_links();
    let feature_links: Vec<_> = links
        .iter()
        .filter(|l| l.importing_spec_id.as_str() == "feature-x")
        .collect();
    // mast/3 Phase 4a: attachment derives from the `uses` import; the linker
    // emits exactly one Component CrossLayerLink for the imported component.
    assert_eq!(
        feature_links.len(),
        1,
        "expected one CrossLayerLink for feature-x, got {:?}",
        links
    );
    let link = feature_links[0];
    assert_eq!(link.importing_spec_id.as_str(), "feature-x");
    match &link.resolved_node_id {
        NodeId::Child(ChildNodeId::Component(d, n)) => {
            assert_eq!(d.as_str(), "users");
            assert_eq!(n, "UserService");
        }
        other => panic!("expected resolved_node_id Component, got {:?}", other),
    }
}

// ── R13 invariant.disjoint_facets / l6_facets_populated ─────────────────────

#[test]
fn l6_facets_disjoint_from_l7() {
    let proj = TempProject::new();
    write_file(&proj.path, "users.march", DOMAIN_USERS_MARCH);
    write_file(
        &proj.path,
        "feature.mspec",
        "lang: mast/2\n\
         spec: feature-x\n\
         title: Feature X\n\
         status: active\n\
         version: 1\n\
         \n\
         Define\n  \
         scope: a description\n\
         \n\
         Rule R1 [active]\n  \
         Given a {scope}\n  \
         Then ok\n",
    );

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let l7_ids: Vec<String> = corpus
        .all_specs()
        .iter()
        .map(|s| s.spec_id.as_str().to_string())
        .collect();
    let l6_ids: Vec<String> = corpus
        .domains()
        .iter()
        .map(|d| d.spec_id.as_str().to_string())
        .collect();
    // Layer-disjoint invariant: a single corpus entity belongs to exactly
    // one layer.
    for id in &l6_ids {
        assert!(
            !l7_ids.contains(id),
            "L6 domain id {:?} must NOT appear in all_specs (L7)",
            id
        );
    }
    assert!(
        l7_ids.contains(&"feature-x".to_string()),
        "expected L7 spec feature-x in all_specs"
    );
    assert!(
        l6_ids.contains(&"users".to_string()),
        "expected L6 domain users in domains()"
    );
}

// ── R13 single_walk_engine — generic walk_nodes wrapper over L6 edges ──────

#[test]
fn walk_nodes_traverses_l6_connects_edges() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "users.march",
        "lang: march/1\n\
         spec: users\n\
         title: Users\n\
         status: active\n\
         version: 1\n\
         \n\
         component A\n  \
         port: out\n\
         \n\
         component B\n  \
         port: bridge\n\
         \n\
         component C\n  \
         port: leaf\n\
         \n\
         Edges\n  \
         edge e1: A -[HTTP]-> B\n  \
         edge e2: B -[HTTP]-> C\n",
    );
    write_file(&proj.path, "arch.mtypes", ARCH_MTYPES);

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let start = NodeId::component(SpecId::new("users"), "A".to_string());
    let reachable = corpus.walk_nodes(
        &[start],
        &[EdgeKind::L6(L6EdgeKind::Connects)],
        Direction::Outbound,
        None,
    );
    let names: Vec<String> = reachable
        .iter()
        .filter_map(|nid| match nid {
            NodeId::Child(ChildNodeId::Component(_, n)) => Some(n.clone()),
            _ => None,
        })
        .collect();
    // BFS from A over Connects reaches B then C.
    assert!(
        names.contains(&"B".to_string()),
        "A→B expected, got {:?}",
        names
    );
    assert!(
        names.contains(&"C".to_string()),
        "A→C expected, got {:?}",
        names
    );
}

// ── R13 components_by_domain — per-domain facet filter ──────────────────────

#[test]
fn components_by_domain_filters_to_one_domain() {
    let proj = TempProject::new();
    write_file(&proj.path, "users.march", DOMAIN_USERS_MARCH);
    write_file(&proj.path, "billing.march", DOMAIN_BILLING_MARCH);

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let billing = SpecId::new("billing");
    let by_billing = corpus.components_by_domain(&billing);
    assert_eq!(by_billing.len(), 1);
    assert_eq!(by_billing[0].name, "PaymentService");
    assert_eq!(by_billing[0].domain_id, billing);

    // Sanity: the global facet sees all three (UserService, AuthGateway,
    // PaymentService) so the per-domain filter is the only knob.
    let all = corpus.components();
    assert_eq!(all.len(), 3);
}

// ── R13 fresh_vec_returns — every facet returns a fresh allocation ──────────

#[test]
fn l6_facets_return_fresh_vecs() {
    let proj = TempProject::new();
    write_file(&proj.path, "users.march", DOMAIN_USERS_MARCH);
    write_file(&proj.path, "arch.mtypes", ARCH_MTYPES);

    let (corpus, _) = crate::load_corpus(&proj.path).expect("load");
    let mut domains = corpus.domains();
    domains.clear();
    assert_eq!(
        corpus.domains().len(),
        1,
        "domains() must return a fresh Vec"
    );

    let mut components = corpus.components();
    components.clear();
    assert_eq!(
        corpus.components().len(),
        2,
        "components() must return a fresh Vec"
    );

    let mut edge_types = corpus.edge_types();
    edge_types.clear();
    assert_eq!(
        corpus.edge_types().len(),
        2,
        "edge_types() must return a fresh Vec"
    );
}

// ── Live-corpus governance enforcement regression (block-sourced) ────────────
//
// Regression guard for the latent bug where `.march` domain enforcement was
// read from removed `enforces:` / `certify-<C>:` headers instead of the
// `Compliance <C>` block (`mf.compliance`). Before the fix, every domain's
// enforcement set was EMPTY — domain-enforcement validation was a silent
// no-op on the entire corpus. This test loads the REAL `specs/` corpus and
// asserts the enforcement is now non-empty AND validated against the
// constitution's `baseline` tier.
// Fixture reproduction of the real corpus shape: a constitution with a
// `baseline` tier = R1..R12 and a `.march` domain whose `Compliance` block
// certifies exactly R1..R12 (mirroring every `.march` in `specs/`). Runs
// identically under `cargo test` and the sandboxed `bazel test //...` (no
// dependency on the real `specs/` tree, which bazel's sandbox does not stage).
#[test]
fn march_enforcement_is_block_sourced_and_nonempty() {
    let p = TempProject::new();
    let mut tiers = String::from("Tiers\n  baseline: ");
    tiers.push_str(
        &(1..=12)
            .map(|n| format!("R{n}"))
            .collect::<Vec<_>>()
            .join(", "),
    );
    tiers.push('\n');
    let mut constitution = String::from(
        "lang: mast/2\nspec: governance\ntitle: Governance\nstatus: active\nversion: 1\nkind: constitution\n\n",
    );
    constitution.push_str(&tiers);
    for n in 1..=12 {
        constitution.push_str(&format!(
            "\nRule R{n} [active]\n  Given a crate\n  Then it holds\n    MUST a{n}: rule {n}\n"
        ));
    }
    write_file(&p.path, "governance.mspec", &constitution);

    let certified = (1..=12)
        .map(|n| format!("R{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let march = format!(
        "lang: march/1\nspec: agent-experience\ntitle: AX\nstatus: active\nversion: 1\nroots: plugins/\n\nCompliance governance\n  enforces: baseline\n  certified: {certified}\n\ncoordinator C\n  port: run\n"
    );
    write_file(&p.path, "agent-experience.march", &march);

    let (corpus, _issues) = crate::load_corpus(&p.path).expect("load fixture corpus");

    let records = corpus.domain_enforcements_for(&SpecId::new("agent-experience"));
    assert!(
        !records.is_empty(),
        "agent-experience domain must carry block-sourced enforcement records; \
         empty means the .march Compliance block is not being read (the bug)"
    );

    let baseline = records
        .iter()
        .find(|r| r.constitution_id == "governance" && r.tier_name == "baseline")
        .expect("agent-experience must enforce governance at the baseline tier");

    // baseline tier = R1..R12; the .march certifies exactly that set.
    for rule in 1..=12u32 {
        assert!(
            baseline
                .certified
                .contains(mast_lang_ast::RuleId::new(rule)),
            "baseline enforcement must certify R{rule}; got certified={:?}",
            baseline.certified
        );
    }
}

// Live-corpus variant: same assertion against the REAL `specs/` tree. Skips
// gracefully when the tree is not reachable (e.g. the sandboxed bazel test
// runner, which does not stage `specs/`); under `cargo test` it exercises the
// actual `specs/agent-experience.march` block-sourced enforcement.
#[test]
fn live_corpus_march_enforcement_is_block_sourced_when_available() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("store/ has a parent (repo root)")
        .to_path_buf();
    let specs = repo_root.join("specs");
    if !specs.join("agent-experience.march").is_file() {
        // Real corpus not staged (sandboxed runner) — the fixture test above
        // carries the regression guard.
        return;
    }
    let (corpus, _issues) =
        crate::load_corpus(specs.to_str().unwrap()).expect("load real specs/ corpus");

    let records = corpus.domain_enforcements_for(&SpecId::new("agent-experience"));
    assert!(
        !records.is_empty(),
        "real agent-experience domain must carry block-sourced enforcement records"
    );
    let baseline = records
        .iter()
        .find(|r| r.constitution_id == "mast-governance" && r.tier_name == "baseline")
        .expect("agent-experience must enforce mast-governance at the baseline tier");
    for rule in 1..=12u32 {
        assert!(
            baseline
                .certified
                .contains(mast_lang_ast::RuleId::new(rule)),
            "baseline enforcement must certify R{rule}; got certified={:?}",
            baseline.certified
        );
    }
}
