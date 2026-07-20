spec: lint-linker-graph
title: Dependency graph construction and cycle detection for the cross-spec linker
status: active
version: 1

uses { component:DepGraph } from lint

Targets
  $dep_graph_type @file=lint/src/lib.rs#SpecGraph
  $build_dep_graph @file=lint/src/lib.rs#build_dep_graph
  $topo_sort @file=lint/src/lib.rs#topo_sort

Define
  dep_graph:
    | the dep graph SpecGraph-adjacent edges map of type HashMap<SpecId , Vec<SpecId>> representing a reverse adjacency list where the key is an importee spec ID and the value is
    | the list of spec IDs that depend on it
  reverse_adjacency:
    | the representation in which an edge points from an importee spec ID to each of its importers ; this shape is the natural input for Kahn topological sort so that dependencies
    | drain before dependents
  kahn_sort:
    | the topological sort algorithm that seeds a queue with nodes of in-degree zero , removes a node from the queue while decrementing the in-degree of each dependent , and
    | appends removed nodes to an order slice
  cycle_detected:
    | the condition in which {kahn_sort} empties its queue before appending every node to the order slice , signaling that the graph contains a directed cycle among the remaining
    | nodes
  unlinked_spec_map:
    | the input map passed to {build_dep_graph_fn} , keyed by spec ID and carrying the ExtendsID , Deps list , UsesStatements list , and other unlinked spec metadata needed to
    | build edges
  depends_on_edge:
    | an edge added to {dep_graph} for each entry in a spec's Deps list (the Depends on entries) when the importee spec ID is present as a key in the {unlinked_spec_map}
  uses_statement_edge:
    | an edge added to {dep_graph} for each entry in a spec's UsesStatements list (the line-level uses-statement requests per lang-march R10) when the source spec ID is present as
    | a key in the {unlinked_spec_map}
  extends_edge: an edge added to {dep_graph} for each non-empty ExtendsID on a spec when the parent spec ID is present as a key in the {unlinked_spec_map}
  missing_importee_skip:
    | the rule that an edge is not added to the graph when the importee spec ID is absent from the {unlinked_spec_map} ; the missing spec surfaces later in the verify phase and not
    | here
  build_dep_graph_fn: the function build_dep_graph that consumes an {unlinked_spec_map} and produces a populated {dep_graph}
  topo_sort_fn: the function topo_sort that consumes a {dep_graph} and returns a Vec of spec IDs in dependency-first order or an error when {cycle_detected} holds
  graph_level_error:
    | a cycle error attributed to an empty SpecID at the graph level rather than to any single spec ; the linker attaches it to a LinkError with an empty SpecID field
  tie_break_order:
    | the deterministic ordering applied by {topo_sort_fn} when more than one node is eligible for enqueue at the same step ; the implementation breaks ties by byte-lexicographic
    | spec ID so the returned Order slice is reproducible across runs

Boundary
  in:
    | the shape of the dependency graph data type , the rules for adding edges from Depends on , extends , and uses-statement source IDs , the topological sort contract including
    | its seeding , termination , and {tie_break_order} , and the cycle-detection condition and attribution
  out:
    | the enclosing three-phase linker orchestration , the import version constraint enforcement , the verify-phase error emission , and the parsing of Depends on , extends , or
    | uses-statement entries from source

Compliance mast-governance
  certified: yes

Invariant I1.edge_endpoints_keyed [active]
  every edge in {dep_graph} has both endpoints present as keys in the edges map ; an importer or importee that appears in an edge but not as a top-level key is forbidden

Invariant I2.order_length_on_success [active]
  | the length of the order slice returned by {topo_sort_fn} on a non-cyclic graph equals the number of keys in the {dep_graph} edges map ; a shorter slice signals an unreported
  | cycle and MUST NOT occur

Invariant I3.deterministic_order [active]
  {topo_sort_fn} applies {tie_break_order} so the Order slice for a given input is byte-stable across invocations ; the platform map iteration order MUST NOT leak into the result

Rule R1 [active $dep_graph_type]
  Given the linker represents inter-spec dependencies during Link
  Then the representation is a {dep_graph} whose edges map implements {reverse_adjacency}
    MUST single_field: the only field on {dep_graph} is the edges map
    MUST key_preservation: every spec ID from the {unlinked_spec_map} is inserted as a key in edges even when the spec has zero dependents

Rule R2 [active $build_dep_graph]
  Given {build_dep_graph_fn} is called with an {unlinked_spec_map}
  Then
    | it returns a {dep_graph} populated with {depends_on_edge} entries for each Depends on import , {uses_statement_edge} entries for each uses-statement source , and
    | {extends_edge} entries for each ExtendsID
    MUST missing_skip: {missing_importee_skip} applies for Depends on , extends , and uses-statement sources ; a referenced spec ID not found in the map contributes no edge
    MUST keys_initialized: every spec ID in the {unlinked_spec_map} appears as a key in the returned edges map , possibly with an empty dependents slice

Rule R3 [active $topo_sort]
  Given {topo_sort_fn} is called with a {dep_graph}
  Then it returns a slice of spec IDs ordered so that every dependency appears before its dependent , computed by {kahn_sort} with {tie_break_order} applied
    MUST seed_rule: the initial queue contains exactly the spec IDs whose in-degree is zero after counting dependents
    MUST drain_order: dependents are enqueued in the order their in-degree reaches zero
    MUST tie_break:
      | when more than one node is eligible for enqueue at the same step the implementation breaks ties by byte-lexicographic spec ID per {tie_break_order} so the returned Order
      | slice is reproducible across runs

Rule R4 [active $topo_sort]
  Given {kahn_sort} empties its queue before every node has been appended to the order slice
  Then {topo_sort_fn} reports {cycle_detected} as a non-nil error whose message states the count of resolved nodes and the total node count
    MUST count_shape: the error message format reports resolved-of-total so callers can surface a useful diagnostic
    MUST partial_order_discarded: the returned order slice is nil when the error is non-nil

Rule R5 [active $build_dep_graph]
  Given the linker receives a {cycle_detected} error from {topo_sort_fn}
  Then
    | the linker surfaces it as a {graph_level_error} attributed to an empty SpecID at the graph level and short-circuits the linker , returning a spec_graph with the cycle error ,
    | an empty Specs map , and no verify pass
    MUST empty_spec_id: the LinkError carrying the cycle message uses an empty SpecID
    MUST short_circuit:
      | no resolve_spec call and no verify sub-check runs after the cycle is reported ; the consuming spec lint-linker-phases pins this short-circuit on the orchestration side
