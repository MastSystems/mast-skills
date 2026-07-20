spec: corpus-graph-unification
title: Corpus graph unification: typed-graph ADT for the data plane with Node/Edge sum types and a single generic walk engine
status: active
version: 2
archetype: feature

uses { component:GraphCore } from internal
uses { component:Corpus } from store

References
  $store_lib @file=store/src/lib.rs
  $cargo_workspace @file=Cargo.toml
  $archtest_dep_graph @file=BUILD.bazel

Targets
  $graph_core_lib @file=internal/graph-core/src/lib.rs
  $store_unify @file=store/src/lib.rs

Depends on
  data-plane >= 3
  lang-ast >= 1
  cites >= 1
  build-topology >= 5

Exports
  node
  edge
  node_id
  node_kind
  edge_kind
  node_payload
  edge_payload
  layer
  walk_engine
  typed_wrapper
  graph_core_crate
  by_kind_index
  out_adj
  in_adj
  cross_layer_links
  flat_types_reinterpretation
  node_kind_payload_bijection
  non_exhaustive_carveout
  store_lang_ast_ingestion_edge

Define
  graph_core_crate:
    | a new workspace-private crate at internal/graph-core/ that owns the typed-graph vocabulary , exporting {node} , {edge} , {node_id} , {node_kind} , {edge_kind} ,
    | {node_payload} , {edge_payload} , and {layer} ; depended on by mast-store and by the future L6 architecture crate but never by lang/ or cli/ ; zero third-party deps except
    | the workspace-shared serde for derive-driven Serialize impls under the {flat_types_reinterpretation} clause ; also re-exports the ast Pos type per {pos_reexport} so
    | source-line attribution flows through one place ; the broader policy of routing every lang-ast import through this crate is NOT in force -- mast-store has a narrow direct
    | ingestion-time edge to mast-lang-ast per {store_lang_ast_ingestion_edge}
  node_kind:
    | a closed sum-type enum NodeKind whose variants enumerate every kind of node the corpus can hold ; the closed-internal-view of the enum in this spec contains exactly the L7
    | variants Spec , Rule , Define , and Invariant ; the enum is declared {non_exhaustive_carveout} so downstream layer specs MAY add variants additively per Boundary > out ; Port
    | and Mixin are NOT NodeKind variants in v1 (ports are attributes on Component payloads ; mixins are dropped entirely)
  edge_kind:
    | a closed sum-type enum EdgeKind whose variants enumerate every kind of edge the corpus can hold ; the closed-internal-view of the enum in this spec contains exactly the L7
    | variants Cites , DependsOn , Extends , References , and Targets ; the enum is declared {non_exhaustive_carveout} so downstream layer specs MAY add variants additively per
    | Boundary > out ; CitesPlaceholder is NOT an EdgeKind variant -- placeholder-resolution lookups operate over rule-segment text at query time , not as stored graph edges ;
    | ImplementedBy is NOT an EdgeKind variant in v1 because no spec populates it
  non_exhaustive_carveout:
    | the forward-compatibility primitive used by this spec ; all four central enums {node_kind} , {edge_kind} , {node_payload} , and {edge_payload} are declared with Rust's
    | #[non_exhaustive] attribute so downstream layer specs MAY add variants additively without amending this spec ; pattern matches over these enums in mast-internal-graph-core
    | and mast-store remain exhaustive within the crate boundary but external consumers MUST treat the enums as open ; adding variants under this carve-out does NOT bump this
    | spec's version per R16 policy_note because spec versions track spec-text amendments , not Rust-level compile breaks
  edge_kind_payload_bijection:
    | the invariant that the variant sets of {edge_kind} and {edge_payload} declared in any single version of this spec are in one-to-one correspondence ; every {edge_kind} variant
    | V has exactly one {edge_payload} variant V and vice versa within the closed-internal-view ; the bijection MUST be preserved across downstream additive variant pairs added by
    | future layer specs (every additive EdgeKind variant lands together with its matched EdgePayload variant in the same code-landing PR) ; consequently there are no edges in the
    | corpus whose payload cannot be addressed by pattern match
  node_kind_payload_bijection:
    | the invariant that the variant sets of {node_kind} and {node_payload} declared in any single version of this spec are in one-to-one correspondence ; every {node_kind} variant
    | V has exactly one {node_payload} variant V and vice versa within the closed-internal-view ; the bijection MUST be preserved across downstream additive variant pairs added by
    | future layer specs (every additive NodeKind variant lands together with its matched NodePayload variant in the same code-landing PR) ; consequently there are no nodes in the
    | corpus whose payload cannot be addressed by pattern match
  layer:
    | a closed sum-type enum Layer with variants L7Spec , L6Arch , L5Infra ; every {node} and every {edge} carries a Layer tag ; existing records produced by mast-store are tagged
    | Layer L7Spec
  node_id:
    | a closed sum-type enum NodeId whose variants each carry the kind tag implicitly by their own variant , for example NodeId Spec carrying a SpecId , NodeId Rule carrying a
    | SpecId and a u32 , NodeId Define carrying a SpecId and a String , and NodeId Invariant carrying a SpecId and a usize , with one variant per {node_kind} variant ; there is no
    | separate runtime kind field on NodeId because the discriminant IS the kind , and pattern-matching on a NodeId yields both the kind and the payload simultaneously
  node_payload:
    | a closed sum-type enum NodePayload whose variants hold the kind-specific data formerly carried by SpecRecord , RuleRecord , DefRecord , and InvRecord , namely Spec wrapping
    | SpecData , Rule wrapping RuleData , Define wrapping DefineData , and Invariant wrapping InvariantData ; the data structs SpecData , RuleData , DefineData , and InvariantData
    | are non-recursive products of leaf types matching the existing record fields exactly so serde wire shape is preserved ; the enum is declared {non_exhaustive_carveout}
  edge_payload:
    | a closed sum-type enum EdgePayload whose variants hold the kind-specific data formerly carried by DepRecord , ExtRecord , CiteRecord , RefRecord , and TargetRecord , namely
    | DependsOn wrapping DepData , Extends wrapping ExtData , Cites wrapping CiteData , References wrapping RefData , and Targets wrapping TargetData ; the data structs are
    | non-recursive products of leaf types matching the existing record fields exactly so serde wire shape is preserved ; the bijection with {edge_kind} is enforced by
    | {edge_kind_payload_bijection} ; the enum is declared {non_exhaustive_carveout}
  node:
    | the central typed-graph node primitive , a struct with fields id of type {node_id} , layer of type {layer} , pos of type ast Pos for source-line attribution , file_path of
    | type String for the originating spec file , and payload of type {node_payload} ; replaces the four node-shaped records SpecRecord , RuleRecord , DefRecord , and InvRecord as
    | the storage primitive
  edge:
    | the central typed-graph edge primitive , a struct with fields from of type {node_id} , to of type {node_id} , kind of type {edge_kind} , pos of type ast Pos for source-line
    | attribution , file_path of type String for the originating spec file , and payload of type {edge_payload} ; replaces the five edge-shaped records DepRecord , ExtRecord ,
    | CiteRecord , RefRecord , and TargetRecord as the storage primitive ; in v1 every Edge is INTRA-layer , both endpoints share the same {layer} value ; cross-layer references
    | are stored separately in {cross_layer_links} and are NOT entries in the primary edges Vec
  cross_layer_links:
    | a separate Corpus collection typed as Vec of CrossLayerLink representing references that cross a {layer} boundary , for example an L7 spec's uses-statement name targeting an
    | L6 march file's Component ; each CrossLayerLink carries (importing_spec_id , alias , dotted_path , resolved_node_id , pos , file_path) ; cross-layer references are NOT stored
    | in the primary edges Vec because edges carry a single {layer} tag and the {walk_engine} filters by EdgeKind only , not by source-and-target layer ; this collection is queried
    | directly by typed wrapper methods such as describe_attached and cross_layer_links_for_spec
  walk_engine:
    | a single private function declared pub(crate) named walk taking a starting NodeId reference , an EdgeKind slice , a Direction value , and an optional depth integer , and
    | returning a freshly allocated Vec of NodeId values reachable by an iterative breadth-first traversal over the {edge} slice filtered by EdgeKind set and direction , optionally
    | bounded by depth ; replaces the ten-plus per-kind BFS variants in today's store with a single implementation ; every public traversal method becomes a five-line-or-shorter
    | wrapper that supplies the appropriate kinds , direction , and depth and projects NodeId results back to the typed wrapper shape
  typed_wrapper:
    | a public named method on Corpus such as all_specs , all_rules , rules_by_spec , ancestors , descendants , importers , importees , importers_within , importees_within ,
    | ancestors_within , descendants_within , cites_by_rule , rule_cited_by , specs_by_file , specs_by_status , defs_by_spec , and every other entry currently listed in
    | store/src/lib.rs , each of which becomes a thin wrapper that delegates to either by_kind_index iteration , a single by-id lookup , or the {walk_engine} and projects
    | {node_payload} variants back into the existing typed return shape such as a Vec of SpecData , a Vec of RuleData , a Vec of DepRecord , or a Vec of String for spec-id slices
  by_kind_index:
    | a HashMap keyed by NodeKind mapping each {node_kind} variant to a sorted Vec of usize indices into the primary nodes Vec , supporting constant-time browse-all per kind and
    | reusing the existing sort-once-at-load-time discipline of mast-store ; a parallel edge_by_kind HashMap keyed by EdgeKind indexes the edges Vec ; both maps' Vec values are
    | sorted by node index (respectively edge index) at construction time per {deterministic_iteration}
  out_adj:
    | a HashMap keyed by NodeId on Corpus mapping each source NodeId to a Vec of usize indices into the edges slice , supporting constant-time outbound adjacency lookup for the
    | {walk_engine} ; the Vec for each key is sorted by edge index at construction time per {deterministic_iteration}
  in_adj:
    | a HashMap keyed by NodeId on Corpus mapping each target NodeId to a Vec of usize indices into the edges slice , supporting constant-time inbound adjacency lookup for the
    | {walk_engine} ; the Vec for each key is sorted by edge index at construction time per {deterministic_iteration}
  node_by_id:
    | a HashMap keyed by NodeId on Corpus mapping each NodeId to its index in the primary nodes slice for constant-time single-node lookup that replaces today's spec_by_id and the
    | per-kind by-id structures
  deterministic_iteration:
    | the discipline that every Vec value inside {by_kind_index} , the edge_by_kind sibling map , {out_adj} , and {in_adj} is sorted at Corpus construction time by its natural
    | index (node index or edge index , both of which are monotonic over the load-time sort order) ; the {walk_engine} iterates these pre-sorted Vec values rather than relying on
    | HashMap iteration order , which is non-deterministic ; consequence -- the walk-engine result order is reproducible across processes and Rust versions
  flat_types_reinterpretation:
    | the explicit reinterpretation of data-plane R2 invariant flat_types under this spec ; data-plane R2 reads no exported struct in store/ embeds another struct and was authored
    | when the only sum types in the project were enums like RuleSegment and Lifecycle ; under this spec the rule is re-read as banning OO-style nested struct embedding and
    | recursive product structures , NOT banning closed sum types whose variants are non-recursive products of leaf types ; the project already uses sum types throughout , the
    | {node_payload} and {edge_payload} variants are flat products of leaf fields , and the existing serde wire shape is preserved field-for-field ; the reinterpretation is BINDING
    | within this spec's scope (the new {graph_core_crate} and the rewritten mast-store code obey the narrower reading) and a follow-up amendment to data-plane (the explicit driver
    | of {data_plane_v2_follow_up}) will record the project-wide change to its R2 text
  data_plane_v2_follow_up:
    | the upstream data-plane amendment that quotes the {flat_types_reinterpretation} text verbatim and updates data-plane R2 from no struct embedding to the narrower OO-only ban ;
    | that patch landed in data-plane v2 alongside this spec via the L6 architecture work in this PR
  serde_byte_parity:
    | the property that the serialized JSON wire shape of every typed wrapper return value remains byte-identical to today's mast-store output after this refactor ; preserved by
    | keeping SpecData , RuleData , and the other payload structs as exact field-for-field copies of today's SpecRecord , RuleRecord , and so on , including the existing serde-skip
    | and serde-skip-if-empty field-level annotations
  spec_data_counts_derivation:
    | the requirement that SpecData int counts rule_count , ref_count , target_count , dep_count , def_count , and inv_count are computed at Corpus construction time from node and
    | edge counts adjacent to the spec's NodeId , not stored as duplicate state ; the typed wrapper all_specs constructs a fresh SpecData per call whose count fields are populated
    | by len lookups on {by_kind_index} (for the NodeKind-shaped counts rule_count , def_count , and inv_count) and on {out_adj} (for the EdgeKind-shaped counts ref_count ,
    | target_count , and dep_count) , preserving today's wire-shape values without introducing a new source of truth
  retained_indices:
    | the set of existing mast-store indices that remain unchanged in shape and purpose under this refactor , namely file_index , target_file_index , symbol_index , and the
    | lifecycle filter helpers ; files are NOT promoted to a {node_kind} in this spec and remain path-string attributes on {edge_payload} and inside the existing path-string
    | indices
  walk_visibility:
    | the architectural decision that {walk_engine} is pub(crate) and is never re-exported as a generic public traversal primitive ; this preserves data-plane
    | invariant.typed_facet_only because the only public surface remains the named typed wrapper methods , and no caller can construct an ad-hoc edge-kind set or predicate over the
    | graph through the public API
  record_type_aliases:
    | the source-compatibility shim that names every existing public record type as a Rust type alias over its payload data struct ; explicitly: type SpecRecord = SpecData ; type
    | RuleRecord = RuleData ; type DefRecord = DefineData ; type InvRecord = InvariantData ; type DepRecord = DepData ; type ExtRecord = ExtData ; type CiteRecord = CiteData ; type
    | RefRecord = RefData ; type TargetRecord = TargetData ; aliases ONLY , not wrapper structs , so consumer source code compiles unchanged and {serde_byte_parity} holds by
    | construction
  pos_reexport:
    | the architectural decision that {graph_core_crate} re-exports the ast Pos type as pub use mast_lang_ast Pos so the Node and Edge structs carry source-line attribution sourced
    | from a single place ; this is the ONLY symbol re-exported from mast-lang-ast through {graph_core_crate} ; mast-store separately holds a narrow direct ingestion-time edge to
    | mast-lang-ast per {store_lang_ast_ingestion_edge} for inputs to from_specs and for the identity types SpecId , RuleId , and Lifecycle that flow through payload structs
  store_lang_ast_ingestion_edge:
    | the narrow direct dependency edge from mast-store to mast-lang-ast that supplies ingestion-time inputs to from_specs (the SpecFile parse tree and the RuleSegment sum type) ,
    | the helper functions file_ref_path and is_core_header_key used during ingestion , and the identity newtypes SpecId , RuleId , and Lifecycle that flow through payload data
    | structs ; build-topology v4 R8 store_lang_ast_edge_narrow names this edge alongside the in-workspace edge through mast-internal-graph-core ; the architectural intent of the
    | original R12 pos_reexport_admitted was no query-layer reach into AST internals from store , not no edge at all -- ingestion-time consumption of AST inputs is a different
    | concern that this Define names explicitly

Boundary
  in:
    | the two sum types {node_kind} and {edge_kind} and their L7 variant catalogs as declared in this spec ; the four node-shaped record types SpecRecord , RuleRecord , DefRecord ,
    | and InvRecord migrating to {node_payload} variants ; the five edge-shaped record types DepRecord , ExtRecord , CiteRecord , RefRecord , and TargetRecord migrating to
    | {edge_payload} variants ; the {non_exhaustive_carveout} declaration on all four central enums as the forward-compat primitive ; the Corpus storage layout pivoting onto a Vec
    | of Node and a Vec of Edge with the {by_kind_index} , {out_adj} , {in_adj} , {node_by_id} , and {cross_layer_links} adjacency , lookup , and cross-layer tables ; the
    | consolidation of the ten-plus per-kind BFS variants into the single {walk_engine} with public methods as thin wrappers ; the creation of the new {graph_core_crate}
    | workspace-private crate at internal/graph-core/ , the corresponding build-topology amendment to add it to the allowed-imports list of mast-store and the future L6 store crate
    | , and the {pos_reexport} of ast Pos through {graph_core_crate} ; the explicit {flat_types_reinterpretation} of data-plane R2 binding within this spec's scope ; the
    | {edge_kind_payload_bijection} and {node_kind_payload_bijection} invariants ; the {deterministic_iteration} discipline for walk-engine determinism ; the {record_type_aliases}
    | catalog for source-compatibility ; the {serde_byte_parity} guarantee across the refactor ; the {spec_data_counts_derivation} rule for SpecData int counts ; the preservation
    | of every named public method on Corpus as a {typed_wrapper} delegating to the new engine ; the {walk_visibility} restriction that keeps {walk_engine} private
  out:
    | future additive variant pairs to {node_kind} , {edge_kind} , {node_payload} , and {edge_payload} (anticipated for L6 architecture , L5 infrastructure , and beyond) -- these
    | are introduced by layer-specific specs without amending this spec , under the {non_exhaustive_carveout} ; the bodies of any L6 or L5 variants and their payload struct shapes
    | , which are deferred to lang-march and future layer specs respectively ; the march file format and its parser ; the migration of inspect/ or cli/ to consume any new generic
    | surface , since the public {typed_wrapper} signatures are preserved and no consumer change is required ; the promotion of files to a {node_kind} which is reserved for a
    | future layer if at all ; any mutation API or writeback path , which remains forbidden per data-plane R14 ; any topological-ordering change to from_specs , which remains
    | lex-sorted per the existing byte-parity contract ; any change to the closed verb set in cli/ ; behavioral Invariants blocks inside future layer files , deferred to the layer
    | specs that own those file formats ; bidirectional edges in the corpus graph or in any layer's source syntax , deferred until the ADT lowering is specified ; mast.lock-style
    | content-pinned identity for cross-layer references , deferred to v2 in the spirit of cites.mspec

Compliance mast-governance
  certified: yes

Invariant I1.zero_deps_preserved [active]
  | the {graph_core_crate} introduces no third-party crate beyond the workspace-shared serde already permitted by data-plane invariant.zero_deps under the existing serialization
  | carve-out ; mast-store gains exactly two new in-workspace dependency edges -- one to mast-internal-graph-core for the typed-graph vocabulary and Pos , and one to mast-lang-ast
  | per {store_lang_ast_ingestion_edge} for ingestion-time inputs and identity types -- and no third-party crate edge

Invariant I2.typed_facet_only_preserved [active]
  | data-plane invariant.typed_facet_only continues to hold after this refactor ; {walk_engine} is pub(crate) and there is no public generic predicate callback , query builder , or
  | raw graph handle exported from store/ ; the public API surface of mast-store remains the named typed wrapper catalog

Invariant I3.public_api_preserved [active]
  | every public named method on Corpus listed under the existing data-plane spec and visible in store/src/lib.rs continues to exist with the same name and the same typed return
  | shape after this refactor ; consumers of mast-store in cli/ , inspect/ , and tests compile and link without source-level changes

Invariant I4.deterministic_order_preserved [active]
  | every typed wrapper that returns more than one record returns records in the same deterministic order as before this refactor , defined by the existing natural-key sort
  | discipline at load time ; the new {by_kind_index} slices are sorted at construction time by the same keys per {deterministic_iteration}

Invariant I5.fresh_vec_preserved [active]
  | every typed wrapper that returns a Vec returns a freshly allocated Vec per data-plane invariant.fresh_slices and the data-plane fresh_slice MUST clause ; callers cannot mutate
  | internal graph state through any returned slice

Invariant I6.one_walk_engine [active]
  | there is exactly one breadth-first traversal implementation in mast-store , the {walk_engine} ; no kind-specific BFS loop survives the refactor in the public or private surface
  | of store/src/lib.rs except inline within the {walk_engine} body itself

Invariant I7.no_trait_objects [active]
  | the implementation contains no boxed trait object , no reference-to-dyn-trait , and no dyn-dispatched generic ; pattern-matching on {node_id} , {node_payload} , and
  | {edge_payload} is the dispatch primitive throughout

Invariant I8.serde_byte_parity [active]
  | the JSON serialization of every typed wrapper return value is byte-identical to its pre-refactor output for every fixture in the existing store/ and cli/ test suites ; SpecData
  | , RuleData , and the other payload structs reproduce SpecRecord , RuleRecord and the other record structs field-for-field including all serde-skip and serde-skip-if-empty
  | annotations ; preserved by construction via {record_type_aliases}

Invariant I9.layer_tag_present [active]
  | every {node} and every {edge} carries a {layer} tag ; nodes and edges produced by mast-store today are tagged Layer L7Spec at construction time so the future L6 store can
  | co-exist in a shared Corpus without ambiguity

Invariant I10.files_not_promoted [active]
  | file paths remain String attributes on {edge_payload} and inside {retained_indices} ; no {node_kind} variant for files is introduced by this spec ; promotion of files-as-nodes
  | is deferred to a future spec

Invariant I11.intra_layer_edges_only [active]
  | every Edge in the primary edges Vec has both endpoints in the same {layer} ; cross-layer references are NOT stored as Edge entries , they live in {cross_layer_links} ; this
  | dissolves the cross-layer-direction-filter problem in the {walk_engine}

Invariant I12.edge_kind_payload_bijection [active]
  | per {edge_kind_payload_bijection} , the variant sets of {edge_kind} and {edge_payload} declared in this spec are in one-to-one correspondence , the bijection MUST be preserved
  | across downstream additive variant pairs , and pattern-matching on a payload variant always yields a non-empty data struct

Invariant I13.node_kind_payload_bijection [active]
  | per {node_kind_payload_bijection} , the variant sets of {node_kind} and {node_payload} declared in this spec are in one-to-one correspondence , the bijection MUST be preserved
  | across downstream additive variant pairs , and pattern-matching on a payload variant always yields a non-empty data struct

Rule R1 [active $graph_core_lib $cargo_workspace]
  Given the mast-spec workspace before this refactor
  Then a new workspace-private crate named mast-internal-graph-core is created at internal/graph-core/ owning the typed-graph vocabulary
    MUST crate_path: the crate root is internal/graph-core/Cargo.toml with the package name mast-internal-graph-core and the library entry at internal/graph-core/src/lib.rs
    MUST exports:
      | the crate publicly exports the type names Node , Edge , NodeId , NodeKind , EdgeKind , NodePayload , EdgePayload , Layer , SpecData , RuleData , DefineData , InvariantData
      | , DepData , ExtData , CiteData , RefData , TargetData , Direction , CrossLayerLink , and a pub use of mast_lang_ast Pos per {pos_reexport}
    MUST consumers:
      | the only intra-workspace consumers of mast-internal-graph-core are mast-store today and the future L6 store crate later ; mast-cli , mast-inspect , mast-index , and every
      | crate under lang/ MUST NOT depend on mast-internal-graph-core
    MUST forbid_unsafe: the crate root carries forbid-unsafe-code and the prohibition is verified by internal/archtest/tests/forbid_unsafe.rs
    MUST zero_deps:
      | the crate Cargo.toml declares only the workspace-shared serde dependency for derive-driven Serialize and Deserialize on the payload structs and the in-workspace edge to
      | mast-lang-ast required by {pos_reexport} ; no other third-party crate is permitted
    MUST pos_reexport:
      | the crate root declares pub use mast_lang_ast Pos so source-line attribution on Node and Edge flows through {graph_core_crate} per {pos_reexport} ; Pos is the ONLY symbol
      | the crate re-exports from mast-lang-ast ; mast-store's separate narrow direct edge to mast-lang-ast for ingestion-time inputs is contracted by
      | {store_lang_ast_ingestion_edge}

Rule R2 [active $graph_core_lib]
  Given the {graph_core_crate} is created
  Then the {node_kind} enum is defined as a closed sum type whose closed-internal-view enumerates exactly the L7 variants known to this spec
    MUST l7_variants: NodeKind contains the variants Spec , Rule , Define , and Invariant covering today's L7 surface
    MUST non_exhaustive:
      | the NodeKind enum is declared #[non_exhaustive] so downstream layer specs MAY add variants additively without amending this spec per {non_exhaustive_carveout} ; the
      | closed-internal-view today contains exactly {Spec , Rule , Define , Invariant}
    MUST closed: NodeKind is a non-exhaustive enum from outside the crate but a closed match exhaustive check is required inside mast-internal-graph-core and inside mast-store
    MUST derive: NodeKind derives Debug , Clone , Copy , Eq , Hash , PartialEq , and Serialize ; the Serialize impl emits the variant name as a string for wire-shape determinism

Rule R3 [active $graph_core_lib]
  Given the {graph_core_crate} is created
  Then the {edge_kind} enum is defined as a closed sum type whose closed-internal-view enumerates exactly the L7 variants known to this spec
    MUST l7_variants:
      | EdgeKind contains the variants Cites , DependsOn , Extends , References , and Targets covering today's L7 surface ; CitesPlaceholder is NOT an EdgeKind variant in v1 --
      | citation-placeholder resolution operates over rule-segment text at query time , not as stored edges ; ImplementedBy is NOT an EdgeKind variant in v1 because no spec
      | populates it
    MUST non_exhaustive:
      | the EdgeKind enum is declared #[non_exhaustive] so downstream layer specs MAY add variants additively without amending this spec per {non_exhaustive_carveout} ; the
      | closed-internal-view today contains exactly {Cites , DependsOn , Extends , References , Targets} ; the negative carve-outs (CitesPlaceholder NOT , ImplementedBy NOT) are
      | decisions , not reservations
    MUST closed: EdgeKind is a non-exhaustive enum from outside the crate ; closed match exhaustive check is required inside mast-internal-graph-core and inside mast-store
    MUST derive: EdgeKind derives Debug , Clone , Copy , Eq , Hash , PartialEq , and Serialize
    MUST payload_bijection:
      | the variant sets of {edge_kind} and {edge_payload} as declared in this spec are in bijection per invariant.edge_kind_payload_bijection ; downstream specs that add variants
      | MUST add them as matched pairs (EdgeKind variant V together with EdgePayload variant V in the same code-landing PR) to preserve the bijection over the growing closure ; an
      | exhaustive match on EdgeKind in mast-internal-graph-core is mirrored by an exhaustive match on EdgePayload within the closed-internal-view

Rule R4 [active $graph_core_lib]
  Given the {graph_core_crate} is created
  Then the {layer} enum is defined and every {node} and every {edge} carries a Layer tag
    MUST variants: Layer has exactly the variants L7Spec , L6Arch , and L5Infra
    MUST node_field: the Node struct contains a layer field of type Layer per invariant.layer_tag_present
    MUST edge_field:
      | the Edge struct contains a layer field of type Layer ; both endpoints of every Edge share that Layer per invariant.intra_layer_edges_only ; cross-layer relationships are
      | stored in {cross_layer_links} , not in the primary edges Vec
    MUST l7_default: every Node and Edge produced today by mast-store is constructed with layer Layer L7Spec
    MUST cross_layer_separate:
      | a reference from a node of one Layer to a node of another Layer is represented as a CrossLayerLink in {cross_layer_links} and NOT as an entry in the primary edges Vec

Rule R5 [active $graph_core_lib]
  Given the {graph_core_crate} defines {node_id}
  Then NodeId is itself a sum type whose variants each carry their kind tag implicitly
    MUST variant_per_kind:
      | NodeId has exactly one variant per NodeKind variant ; the L7 variants are NodeId Spec carrying a SpecId , NodeId Rule carrying a SpecId and a u32 , NodeId Define carrying a
      | SpecId and a String , and NodeId Invariant carrying a SpecId and a usize
    MUST no_runtime_tag:
      | NodeId carries no separate runtime kind field ; the kind is statically determined by the chosen variant , or -- when NodeId is nested by an axis orthogonal to kind (such as
      | the Scoped/Global ownership split that admits an infallible owner accessor on the Scoped sub-enum) -- by the pair of variant choices across the outer and inner enums ; the
      | kind accessor uses pattern matching with no runtime tag lookup
    MUST hashable: NodeId derives Eq , Hash , and PartialEq so it can key the {node_by_id} , {out_adj} , and {in_adj} HashMap structures
    MUST serializable:
      | NodeId derives Serialize ; the wire shape may be a tagged enum form provided the existing record-level wire shape on payload structs is unaffected per
      | invariant.serde_byte_parity

Rule R6 [active $graph_core_lib]
  Given the {graph_core_crate} defines {node_payload} and {edge_payload}
  Then each payload enum variant carries kind-specific data as a non-recursive product of leaf types matching today's record fields exactly
    MUST node_variants:
      | NodePayload has the variants Spec wrapping SpecData , Rule wrapping RuleData , Define wrapping DefineData , and Invariant wrapping InvariantData covering today's L7 surface
    MUST edge_variants:
      | EdgePayload has the variants DependsOn wrapping DepData , Extends wrapping ExtData , Cites wrapping CiteData , References wrapping RefData , and Targets wrapping TargetData
      | covering today's L7 surface
    MUST field_parity:
      | SpecData , RuleData , DefineData , InvariantData , DepData , ExtData , CiteData , RefData , and TargetData each contain exactly the fields of today's SpecRecord ,
      | RuleRecord , DefRecord , InvRecord , DepRecord , ExtRecord , CiteRecord , RefRecord , and TargetRecord respectively , in the same order , with the same types , and with the
      | same serde-skip and serde-skip-if-empty annotations per invariant.serde_byte_parity
    MUST flat: no payload data struct embeds another struct ; every field is a leaf type or a collection of leaf types per {flat_types_reinterpretation}
    MUST kind_payload_bijection:
      | the variant set of {edge_payload} as declared in this spec is exactly the variant set of {edge_kind} as declared in this spec ; the bijection holds per
      | invariant.edge_kind_payload_bijection and the analogous invariant.node_kind_payload_bijection for the node side

Rule R7 [active $graph_core_lib]
  Given the {graph_core_crate} defines {node} and {edge}
  Then Node and Edge are concrete structs each carrying source-line attribution , an originating file path , and a Layer tag
    MUST node_shape:
      | the Node struct has the fields id of type NodeId , layer of type Layer , pos of type Pos , file_path of type String , and payload of type NodePayload in this order
    MUST edge_shape:
      | the Edge struct has the fields from of type NodeId , to of type NodeId , kind of type EdgeKind , layer of type Layer , pos of type Pos , file_path of type String , and
      | payload of type EdgePayload in this order ; per invariant.intra_layer_edges_only both endpoints share the layer value
    MUST pos_type:
      | the pos field on Node and Edge has type ast Pos exactly , re-exported from mast-lang-ast through mast-internal-graph-core per {pos_reexport} so that downstream consumers do
      | not need a separate dependency edge on lang-ast
    MUST flat: neither Node nor Edge embeds another struct beyond the named payload sum-type field ; the structure satisfies {flat_types_reinterpretation}
    MUST cross_layer_link_shape:
      | CrossLayerLink is a separate struct with fields importing_spec_id of type SpecId , alias of type String , dotted_path of type Vec of String , resolved_node_id of type
      | NodeId , pos of type Pos , and file_path of type String ; it is NOT a variant of Edge

Rule R8 [active $store_unify]
  Cites data-plane.R2
  Given the new {graph_core_crate} is available
  Then
    | mast-store pivots its storage layout from the eight per-record Vec slices to a primary nodes Vec plus a primary edges Vec with the {by_kind_index} , {out_adj} , {in_adj} ,
    | {node_by_id} , and {cross_layer_links} adjacency , lookup , and cross-layer tables
    MUST nodes_vec: the Corpus struct carries a private field nodes typed as a Vec of Node as the sole storage of node-shaped state
    MUST edges_vec: the Corpus struct carries a private field edges typed as a Vec of Edge as the sole storage of intra-layer edge-shaped state
    MUST cross_layer_vec:
      | the Corpus struct carries a private field cross_layer_links typed as a Vec of CrossLayerLink as the sole storage of cross-layer reference state ; per
      | invariant.intra_layer_edges_only these are not stored in the edges Vec
    MUST by_kind:
      | the Corpus struct carries a private field by_kind typed as a HashMap from NodeKind to a sorted Vec of usize and a private field edge_by_kind typed as a HashMap from
      | EdgeKind to a sorted Vec of usize ; both maps' Vec values are sorted by index at construction time per {deterministic_iteration}
    MUST adjacency:
      | the Corpus struct carries a private field out_adj typed as a HashMap from NodeId to a Vec of usize and a private field in_adj typed as a HashMap from NodeId to a Vec of
      | usize ; both maps' Vec values are sorted by edge index at construction time per {deterministic_iteration}
    MUST node_lookup: the Corpus struct carries a private field node_by_id typed as a HashMap from NodeId to a usize index
    MUST removed_fields:
      | the per-record fields specs , rules , refs , targets , deps , defs , invs , exts , and the per-spec maps rules_by_spec , refs_by_spec , targets_by_spec , deps_by_spec ,
      | defs_by_spec , invs_by_spec , exts_by_spec are no longer separate stored slices ; per-spec views are computed by indexing into {out_adj} and {by_kind_index} at query time
    MUST retained: file_index , target_file_index , symbol_index , and lifecycle filter helpers remain in the same shape and purpose per {retained_indices}
    MUST sort_at_construction:
      | every Vec value inside by_kind , edge_by_kind , out_adj , and in_adj is sorted at construction time per {deterministic_iteration} ; the walk-engine iteration order is
      | reproducible across processes and Rust versions

Rule R9 [active $store_unify]
  Cites data-plane.R7
  Given the {walk_engine} replaces today's ten-plus BFS variants
  Then exactly one private breadth-first traversal function exists on Corpus and every public traversal method is a thin wrapper
    MUST signature:
      | the walk engine is defined as pub-crate named walk taking a starting NodeId reference , an EdgeKind slice , a Direction value , and an optional depth integer , and
      | returning a freshly allocated Vec of NodeId values
    MUST iterative: the walk engine uses an index-into-Vec queue and a HashSet visited set per data-plane invariant.reach_termination ; no recursion is permitted
    MUST direction: Direction is a closed sum type with variants Outbound and Inbound , and the walk dispatches over {out_adj} for Outbound and over {in_adj} for Inbound
    MUST depth_zero: depth zero or a negative depth returns an empty non-nil Vec ; an absent depth value means unbounded traversal
    MUST unknown_start:
      | the {walk_engine} called with a starting NodeId that does not exist in {node_by_id} returns an empty non-nil Vec per data-plane invariant.unknown_id_safe ; no panic , no
      | error , just an empty result
    MUST deterministic_order:
      | the {walk_engine} iterates {out_adj} and {in_adj} entries in the sorted order established at construction time per {deterministic_iteration} ; the returned Vec of NodeId is
      | then sorted by the natural key of each variant to preserve invariant.deterministic_order_preserved
    MUST sorted_result: the returned Vec of NodeId values is sorted by the natural key of each variant to preserve invariant.deterministic_order_preserved
    MUST wrapper_size:
      | every public traversal wrapper method is five lines or fewer of body code excluding the function signature line and the final brace ; counted by visual inspection of
      | store/src/lib.rs
    MUST kind_count:
      | today's per-kind BFS variants ancestors , descendants , importers , importees , importers_within , importees_within , ancestors_within , descendants_within , cites_outbound
      | , and cites_inbound are all reimplemented as wrappers ; no second BFS loop survives outside the walk engine body

Rule R10 [active $store_unify $store_lib]
  Cites data-plane.R3
  Given the public API of mast-store
  Then every named method listed in today's store/src/lib.rs survives this refactor with the same name and the same typed return shape
    MUST type_aliases_not_wrappers:
      | source-compatibility is preserved by Rust type aliases EXCLUSIVELY , not by wrapper structs ; the catalog is exactly type SpecRecord = SpecData ; type RuleRecord = RuleData
      | ; type DefRecord = DefineData ; type InvRecord = InvariantData ; type DepRecord = DepData ; type ExtRecord = ExtData ; type CiteRecord = CiteData ; type RefRecord = RefData
      | ; type TargetRecord = TargetData per {record_type_aliases} ; no wrapper-struct alternative is permitted
    MUST browse_all:
      | all_specs , all_rules , all_refs , all_targets , all_deps , all_defs , all_invs , and all_extends each return the existing typed Vec of records ; the record names resolve
      | to their underlying payload data type through the {record_type_aliases} catalog so consumer source code compiles unchanged
    MUST by_spec:
      | rules_by_spec , refs_by_spec , targets_by_spec , deps_by_spec , defs_by_spec , invs_by_spec , and extends_by_spec each return the same typed Vec as before , projecting from
      | {out_adj} and {by_kind_index} indices
    MUST by_id: spec_by_id returns an Option of SpecRecord with the same field-for-field shape ; the lookup goes through {node_by_id}
    MUST cite_methods:
      | cites_by_rule , rule_cited_by , cites_outbound , cites_inbound , all_cites , cites_from_spec , and cites_to_spec each return the same typed shape with the same sort order
      | per the cites spec
    MUST file_methods:
      | specs_by_file , specs_targeting_file , specs_by_file_prefix , specs_by_symbol , and specs_by_symbol_prefix continue to use the {retained_indices} unchanged and return a Vec
      | of String spec IDs
    MUST status_methods:
      | specs_by_status , specs_by_status_typed , rules_by_status , rules_by_status_typed , and pending_rules each return the same typed shape ; the lifecycle filter helpers
      | iterate over {by_kind_index} entries projecting NodePayload variants to typed return shapes
    MUST custom_field: specs_by_custom_field continues to return a Vec of SpecRecord per the data-plane spec
    MUST generic_dispatchers:
      | the seven generic facet methods specs , rules , refs , targets , deps , defines , and invariants taking a FacetSel reference continue to exist with their pre-refactor
      | signatures and dispatch tables
    MUST search_methods:
      | search_specs , search_defs , search_refs , and search_targets continue to perform linear case-insensitive substring scans over the {by_kind_index} entries and return the
      | same typed shape
    MUST stats_method: the stats method returns the same CorpusStats wire shape ; entity counts are computed from len lookups on {by_kind_index} and edge_by_kind

Rule R11 [active $store_unify]
  Cites data-plane.R11
  Given the typed wrapper methods project NodePayload and EdgePayload variants back into the existing record shapes
  When a caller invokes all_specs or spec_by_id
  Then SpecData int counts are derived from edge counts at construction or query time , never stored as separate state
    MUST counts_derivation:
      | SpecData rule_count is the length of the Rule slice in {by_kind_index} filtered to nodes whose NodeId first component equals the spec's SpecId ; ref_count is the length of
      | the {out_adj} slice for the NodeId Spec entry filtered to edges of kind References ; target_count similarly for Targets ; dep_count similarly for DependsOn ; def_count is
      | the length of the Define slice in {by_kind_index} filtered to nodes whose NodeId first component equals the spec's SpecId (Define is a NodeKind per R2 , not an EdgeKind ,
      | so it is counted via {by_kind_index} just like rule_count) ; inv_count is the length of the Invariant slice in {by_kind_index} similarly filtered (Invariant is a NodeKind
      | per R2 , not an EdgeKind) per {spec_data_counts_derivation}
    MUST single_source:
      | the per-spec counts on SpecData are not stored as fields on Node payload state ; they are computed at typed wrapper invocation time so there is one source of truth which is
      | the edge list
    MUST byte_parity: the int values produced match today's mast-store output exactly , preserving the existing JSON wire shape per invariant.serde_byte_parity
    MUST cheap_compute:
      | per-spec count derivation is constant time average over the adjacency HashMap lookups plus linear in the matching slice ; the cost is comparable to today's direct field
      | read because the adjacency slices are pre-sorted at load time

Rule R12 [active $archtest_dep_graph]
  Given the introduction of the new {graph_core_crate}
  Then
    | the build-topology spec is amended to admit the new crate as an allowed import edge of mast-store and the future L6 store crate , and to forbid it as an import edge of every
    | other crate
    MUST add_edge:
      | a build-topology v3+ revision lists mast-internal-graph-core in the allowed-imports set of mast-store and in the allowed-imports set of the future L6 store crate ; this
      | spec depends on build-topology >= 4 to record both the graph-core admission (v3) and the v4 store_lang_ast_ingestion_edge carve-out as prerequisites for landing the
      | implementation
    MUST forbid_others:
      | the same revision forbids mast-internal-graph-core in the imports list of every crate under lang/ , under index/ , under lint/ , under cli/ , under cmd/ , and under
      | inspect/
    MUST archtest: BUILD.bazel gains a test graph_core_imports_required_edges that asserts the allowed and forbidden edges
    MUST acyclic:
      | the introduction of mast-internal-graph-core preserves the acyclic property of the internal import graph per the build-topology acyclic invariant ; the new crate has zero
      | internal dependencies other than mast-lang-ast through the {pos_reexport} ; mast-store's separate direct edge to mast-lang-ast per {store_lang_ast_ingestion_edge} is also
      | acyclic because lang-ast does not depend back on store or on graph-core
    MUST pos_reexport_admitted:
      | build-topology v4 records two narrow lang-ast access paths from mast-store -- (a) {pos_reexport} on mast-internal-graph-core delivers the Pos type for source-line
      | attribution on Node and Edge , and (b) {store_lang_ast_ingestion_edge} permits a direct mast-store to mast-lang-ast edge solely for ingestion-time inputs to from_specs
      | (SpecFile , RuleSegment , the helpers file_ref_path and is_core_header_key) and for the identity types SpecId , RuleId , and Lifecycle that flow through payload structs ;
      | archtest enforces that both edges are present in mast-store's Cargo.toml and that no other lang-ast item leaks into mast-internal-graph-core's public surface

Rule R13 [active $store_unify $graph_core_lib]
  Given the data-plane invariant flat_types in its v1 form
  Then
    | this spec records the {flat_types_reinterpretation} as BINDING within its own scope and names the upstream {data_plane_v2_follow_up} as the canonical landing place for the
    | project-wide R2 amendment
    MUST reinterpretation_in_scope:
      | within this spec's scope (the new {graph_core_crate} and the rewritten mast-store code) , the data-plane R2 phrasing no exported struct in store embeds another struct is
      | re-read as banning OO-style struct embedding and recursive product types only ; closed sum types over non-recursive products of leaf types are explicitly permitted
    MUST precedent: the project already uses sum types throughout , including RuleSegment , Lifecycle , Direction , and FacetSel ; the typed-graph ADT follows the same precedent
    MUST wire_shape_unchanged:
      | the reinterpretation preserves the existing JSON wire shape field-for-field per invariant.serde_byte_parity ; no consumer of a typed wrapper observes a change in record
      | shape
    MUST data_plane_v2_follow_up:
      | this spec depends on data-plane >= 2 ; the upstream amendment landed alongside this spec via the L6 architecture work and data-plane R2 now records the
      | {flat_types_reinterpretation} project-wide
    MUST no_unilateral_amendment:
      | this spec does NOT rewrite the text of data-plane R2 directly ; the project-wide change to data-plane R2's text was landed in data-plane v2 in this PR

Rule R14 [active $store_unify]
  Given the layered architecture vision of L7 Spec , L6 Arch , and L5 Infra layers sharing one Corpus
  When future layer specs add additive NodeKind and EdgeKind variant pairs under the {non_exhaustive_carveout}
  Then today's mast-store output is tagged Layer L7Spec and the storage layout is forward-compatible with adding layer-specific variants additively without amending this spec
    MUST l7_tagged: every Node and every Edge produced by mast-store from today's mspec corpus is constructed with layer Layer L7Spec per invariant.layer_tag_present
    MUST additive_l6:
      | adding layer-specific NodeKind variants and EdgeKind variants in downstream layer specs touches only {graph_core_crate} payload definitions and the new layer store crate ;
      | mast-store and its typed wrappers do not need to change to accommodate the new variants because the existing wrappers match only on their L7 NodeKind and EdgeKind variants
    MUST surface_delta:
      | a downstream layer spec contributes on the order of ten new items , namely its NodeKind variant additions , its EdgeKind variant additions , its payload struct shapes , and
      | its layer store crate construction logic ; without this unification the naive delta would be on the order of forty items , so the typed-graph foundation reduces the
      | per-layer surface by a factor of four to seven
    MUST no_layer_payload_here:
      | this spec defines only the L7 NodeKind and EdgeKind variants ; the bodies and variant names of any downstream layer (L6 architecture , L5 infrastructure , and beyond) are
      | deferred to the spec that introduces that layer , landed additively under the {non_exhaustive_carveout}

Rule R15 [active $store_unify]
  Given the refactor preserves invariant.typed_facet_only and invariant.fresh_vec_preserved
  Then the {walk_engine} stays pub(crate) and every public typed wrapper returns freshly allocated record slices
    MUST walk_private:
      | the walk engine is declared pub(crate) so it is not part of the public surface of mast-store ; no consumer of mast-store can construct an ad-hoc EdgeKind set , Direction ,
      | or NodeId start point through the public API per {walk_visibility}
    MUST no_predicate_export:
      | mast-store exposes no public function or method accepting a closure predicate over Node or Edge ; the typed wrapper catalog is the only public query surface per data-plane
      | invariant.typed_facet_only
    MUST fresh_vec:
      | every public typed wrapper returns a freshly allocated Vec , including the Vec of SpecRecord browse-all return , the Vec of RuleRecord per-spec return , the Vec of String
      | spec-id slice return , and the Vec of CiteRecord citation return , per data-plane invariant.fresh_slices
    MUST no_internal_handle:
      | no public typed wrapper returns a slice reference into Node or Edge storage , a HashMap reference , or any other reference into Corpus internal state ; every return is by
      | value and freshly allocated

Rule R16 [active $graph_core_lib]
  Given the {non_exhaustive_carveout} as the forward-compat primitive for adding layer-specific variants additively
  Then
    | this spec commits to a closed CI-level forward-compat policy that does not land a bijection archtest today and never bumps this spec's version for downstream additive
    | variants
    MUST non_exhaustive_all_four: NodeKind , EdgeKind , NodePayload , and EdgePayload are all declared #[non_exhaustive] in {graph_core_crate} per {non_exhaustive_carveout}
    MUST archtest_conditional:
      | an archtest at internal/archtest/tests/payload_bijection.rs enforcing variant-set bijection across NodeKind to NodePayload and EdgeKind to EdgePayload lands ONLY when the
      | first downstream layer spec adds an additive variant pair ; this spec MUST NOT land that archtest while its variant sets are trivially in bijection on day one
    MUST archtest_may_be_obsoleted:
      | if a downstream layer spec restructures the payloads into nested closed-per-layer enums (per lang-march's type-safety tightening rule) , the structural bijection eliminates
      | the need for this archtest entirely ; the archtest is therefore a conditional , potentially-obsoleted artifact , not a permanent obligation
    MUST policy_note:
      | adding variants to #[non_exhaustive] enums in downstream layer specs does NOT trigger a version bump on this spec ; spec versions track spec-text amendments , not
      | Rust-level compile breaks for external consumers ; this policy is recorded here as binding within this spec's scope and is named to land in release-conventions.mspec via a
      | follow-up patch so downstream contributors can rely on it without re-reading this rule
