spec: data-plane
title: Queryable data plane: zero-dependency in-memory store with named facet methods , pre-built indices , text search , graph traversal , corpus stats over seven entity kinds
status: active
version: 3

uses { component:Corpus, component:Catalog } from store

Targets
  $store @file=store/src/lib.rs
  $store_load @file=store/src/lib.rs

Depends on
  lint-load >= 1
  lint-check >= 1
  lint-linker-phases >= 1
  lang-ast >= 1

Exports
  corpus
  load
  entity
  spec_record
  facet_method
  serialization_carveout
  sum_type_carveout
  catalog_entry
  catalog_module
  catalog_args_single_owned
  catalog_pending_reconciliation

Define
  store:
    | the new store/ Go package that loads spec corpus state via lint.Load and exposes it as a set of named facet methods backed by Go maps and sorted slices with zero third-party
    | dependencies
  entity: one of the seven first-class domain types promoted by the {store} , namely Spec , Rule , Ref , Target , Dep , Def , and Inv
  spec_record:
    | a plain Go struct under store/ containing the spec ID , title string extracted from the spec header , file path , status , version , extends-ID , rule count , ref count ,
    | target count , dep count , def count , and inv count as individual int fields , a CustomFields map[string]string exposing every extension header field value as a raw string
    | per custom-headers R9 , and a pointer to the original LinkedSpec for consumers that need AST access ; the LinkedSpec pointer is a read-only escape hatch not a primary query
    | surface
  rule_record:
    | a plain Go struct under store/ containing the rule's numeric ID , owning spec ID , status chip , constraint count , and a pointer to the original ast.Rule for consumers that
    | need constraint text or Given/When/Then clauses
  ref_record: a plain Go struct under store/ containing the symbol name , file path , method suffix , and owning spec ID , derived from an ast.RefEntry in a References block
  target_record: a plain Go struct under store/ containing the symbol name , file path , method suffix , and owning spec ID , derived from an ast.RefEntry in a Targets block
  dep_record: a plain Go struct under store/ containing the importing spec ID , the imported spec ID , and the minimum version constraint
  def_record: a plain Go struct under store/ containing the define entry's name , value , owning spec ID , and whether the term is exported
  inv_record:
    | a plain Go struct under store/ containing the invariant's ordinal position , owning spec ID , and the concatenation of the invariant entry's segment text with placeholders
    | preserved in their original curly-brace form
  corpus:
    | the central read-only handle returned by store.Load holding every successfully loaded spec and all pre-built indices ; the {corpus} is a plain Go struct whose exported
    | methods use only stdlib and project-internal types
  facet_method:
    | a named method on {corpus} that answers a domain question via a map lookup , binary search , or linear scan over a pre-built index and returns a materialized slice of plain
    | Go record structs ; named methods are preferred over a generic predicate builder because the query catalog is finite and known , the implementation is directly auditable ,
    | and no generics or reflection machinery is needed
  browse_method:
    | a {facet_method} that returns all records of a given {entity} kind or all records of a given kind belonging to a specific spec ; browse methods are the starting point for
    | exploration when a caller does not yet know spec IDs , symbol names , or file paths ; every {entity} kind has at least one {browse_method}
  text_search:
    | substring matching across text fields of records using case-insensitive strings.Contains at query time ; at 10 to 100 specs a linear scan over all records is sub-microsecond
    | and no full-text index is needed ; the {text_search} capability lets callers discover specs and defines by partial keyword when they do not know exact names
  corpus_stats:
    | a plain Go struct returned by a Stats method on {corpus} containing a total spec count , a map from status string to spec count , a total rule count , a map from rule status
    | string to rule count , and individual int fields for total ref count , target count , dep count , def count , and inv count ; this is a cheap rollup derived from len calls on
    | existing index maps , not a generic aggregation engine
  load_issue:
    | a plain Go struct under store/ containing Severity , Message , File , and SpecID fields derived from lint.Result ; the {load_issue} type exists so that store/ does not export
    | lint.Result in its public API and callers of store.Load do not need to import lint/
  file_index:
    | a map[string][]string inside {corpus} keyed by normalized file path whose values are slices of spec IDs that reference or target the file , built once during {load} ;
    | satisfies ADR-005 file searchability for exact match ; a companion sorted slice of file paths supports prefix queries via binary search
  symbol_index:
    | a map[string][]string inside {corpus} keyed by symbol name whose values are slices of spec IDs that declare the symbol , built once during {load} ; satisfies ADR-005 symbol
    | searchability for exact match ; a companion sorted slice of symbol names supports prefix queries via binary search
  lifecycle_index:
    | a map[string][]*{rule_record} inside {corpus} partitioned by status value that powers Pending , Active , Amended , and Retired queries via O(1) map lookup followed by a slice
    | copy
  extends_index:
    | a pair of map[string]string for child-to-parent and map[string][]string for parent-to-children that encodes the extends relation for O(1) direct lookups and iterative
    | ancestor and descendant chain walks
  dependent_index:
    | a pair of map[string][]string for importer-to-importees and map[string][]string for importee-to-importers that encodes the Depends on relation for O(1) direct lookups and
    | iterative transitive walks
  citation_index:
    | a map[string][]string keyed by the placeholder name as it appears in curly braces in rule text that maps each term to the spec-qualified rule identifiers whose Given , When ,
    | or Then text contains that placeholder ; built at load time by scanning rule segments for placeholder references ; if a placeholder resolves to a define in an ancestor or
    | imported spec the index key is still the placeholder name as written in the consuming spec not the resolved origin
  target_file_index:
    | a map[string][]string inside {corpus} keyed by normalized file path whose values are slices of spec IDs that target the file in a Targets block ; this is a subset of
    | {file_index} built separately so that consumers requiring the distinction between referencing and targeting a file can query each independently ; the inspector Scope
    | migration uses {target_file_index} via SpecsTargetingFile to determine the target-touched reason
  load:
    | the store.Load function that accepts a repository root , calls lint.Load exactly once , promotes the returned SpecGraph and Result slice into {corpus} indices , and returns
    | the {corpus} plus a {load_issue} slice ; no transaction is needed because all state is built in-memory in a single goroutine before the handle is returned
  load_issues: the slice of {load_issue} values returned alongside the {corpus} from {load} to surface per-file parse failures and linker warnings without aborting the load
  reach_walk:
    | the capability to compute transitive reachability over the {extends_index} and {dependent_index} at query time via an iterative breadth-first traversal using a queue and a
    | visited set ; no SQL CTE is needed because an iterative BFS over adjacency maps completes in microseconds at repository scale and is idiomatic Go
  radius_walk:
    | a bounded variant of {reach_walk} that accepts a maximum depth parameter and returns only spec IDs reachable within that many hops from the starting spec ; depth 1 returns
    | direct neighbors , depth 2 returns neighbors of neighbors , and depth 0 or negative returns an empty result ; the walk uses the same iterative BFS and visited set as
    | unbounded {reach_walk} but stops enqueuing at the depth limit
  read_model: the v1 posture of the {corpus} in which callers may read records through {facet_method} calls but may not write , mutate , or delete records through any exposed API
  zero_deps:
    | the architectural property that the store/ package imports only Go standard library packages and packages within the github.com/MastSystems/mast-skills module , with the single
    | carve-out described in {serialization_carveout} ; no third-party module beyond that carve-out is added to go.mod by this spec
  serialization_carveout:
    | the narrow exception to {zero_deps} permitting a single family of serialization framework crates , namely serde and serde_derive , as third-party direct dependencies of any
    | data-plane implementation , whether the Go store/ package or its Rust mast-store port ; the carve-out is restricted to derive-driven Serialize and Deserialize trait
    | implementations on data-plane record types ; the carve-out does NOT permit the data-plane to perform runtime input or output , parse external data formats such as JSON or
    | YAML on its own , spawn threads or coroutines , introduce async runtimes , or expose any new API surface beyond the derived trait impls ; format-specific serializers such as
    | serde_json and serde_yaml are caller-supplied and remain outside the data-plane crate
  sum_type_carveout:
    | the explicit reinterpretation of R2's flat_types clause introduced in v2 to record that closed sum types (Rust `enum`) over plain product variants ARE permitted and have
    | always been used throughout the workspace -- examples include `RuleSegment` , `Lifecycle` , `Direction` , and `FacetSel` ; the intent of flat_types is to ban OO-style struct
    | embedding and trait-object polymorphism , NOT to ban algebraic sum types over named variants whose payloads are non-recursive products of leaf-typed fields ; the
    | `internal/graph-core` `Node` / `Edge` ADT introduced by corpus-graph-unification (with its `NodeKind` , `EdgeKind` , `NodePayload` , and `EdgePayload` enums) exemplifies the
    | permitted shape ; this carveout is BINDING within the data-plane scope and is mirrored in R2's flat_types MUST clause
  inspect_migration:
    | the migration of the inspect/ package off of direct lint.SpecGraph walking and onto {corpus} consumption for its Scope , Pending , and Status entry points ; Graduate
    | continues to accept a LinkedSpec value as an explicit function parameter supplied by its caller through the {spec_record} LinkedSpec pointer for canonical text emission via
    | lang/format
  spec_file_node:
    | the ast.SpecFile value that Graduate needs for canonical text emission ; callers obtain this value by navigating from a {spec_record} through its LinkedSpec pointer to the
    | AST field ; no {facet_method} returns an ast.SpecFile directly
  catalog_entry:
    | the `CatalogEntry` trait owned by the workspace-private crate mast-catalog-core (introduced by build-topology v5) and implemented in `pub mod catalog` submodules of
    | mast-store and mast-inspect ; the trait carries four associated types -- `Parent` (default `()` for root-bound entries , `SpecData` or `ComponentData` for object-bound
    | entries) , `Args` (a single owned struct shared by both CLI and GraphQL deserialization per {catalog_args_single_owned}) , `Output` (the Rust-typed return value , with the
    | trait bound `Output: Into<GqlOutput>`) , and `GqlOutput` (the GraphQL-typed return value , bound by `async_graphql::OutputType`) -- and a single function `fn read(corpus:
    | &Corpus, parent: &Self::Parent, args: &Self::Args) -> Self::Output` ; the body is a pure compute over `&Corpus` with no IO , no `&mut` self , and no interior mutability ; the
    | trait is the SINGLE read primitive the workspace exposes to both consumers (the in-process CLI and the HTTP-served GraphQL schema) ; in-process callers invoke `<E as
    | CatalogEntry>::read` directly , HTTP callers reach the same impl through the registry macro emitted at the mast-schema crate root per projection-schema v4
  catalog_module:
    | the `pub mod catalog` submodule discipline on mast-store and mast-inspect introduced by this spec ; every `pub struct` declared inside this module is a {catalog_entry}
    | implementer ; the module is FLAT -- no nested `pub mod` submodules and no re-exports of items from sibling submodules ; the flat-struct enumeration is what makes the
    | registry-totality archtest mechanically possible per projection-schema v4 invariant.catalog_registry_totality , because the test walks `pub struct` declarations under the
    | module path and checks each one appears in the `register_catalog_entries!` invocation
  catalog_args_single_owned:
    | the discipline that every {catalog_entry} implementation declares its `Args` associated type as a SINGLE owned struct shared by both the CLI dispatcher and the GraphQL
    | resolver path ; the CLI deserializer constructs the struct from the argv string slice and the GraphQL deserializer constructs the same struct from the resolver's
    | `&Context<'_>` argument map ; no RustArgs / GqlArgs split is permitted ; rationale -- the CLI pays one `String::from` per query argument at corpus scale , which is bounded at
    | low microseconds and acceptable in exchange for a single typed surface across the two consumers ; this discipline is recorded so a future agent does not reintroduce a split
    | for premature optimization ; the {parity_compile_enforced} chain in projection-schema v4 relies on a single `Args` type because the SchemaField derive bound references one
    | associated type
  catalog_pending_reconciliation:
    | the resolution of the existing v2 overlap where `Corpus::pending_rules` and `mast_inspect::pending` return different shapes ; the canonical Pending {catalog_entry} lives in
    | `mast-inspect::catalog` and returns the inspect-side view struct (the typed projection consumed by the CLI `mast list pending` subcommand and the GraphQL Pending field) ; the
    | store-side helper that backed the v2 `Corpus::pending_rules` method becomes a `pub(crate)` function that the inspect-side catalog entry calls into to retrieve the underlying
    | rule records ; the store-side method is REMOVED from the public surface of mast-store at v3 because retaining two read paths for the same projection violates the
    | single-source-of-truth posture of the catalog layer

Boundary
  in:
    | the seven {entity} kinds promoted by the {corpus} and their record struct shapes ; the use of Go maps and sorted slices as the sole storage and index primitives ; the catalog
    | of seven index structures namely {file_index} , {target_file_index} , {symbol_index} , {lifecycle_index} , {extends_index} , {dependent_index} , and {citation_index} ; the
    | exposure of transitive reachability as a {reach_walk} method using iterative BFS rather than SQL CTEs ; the scoping of ADR-005 file and symbol searchability to exact and
    | prefix matching via binary search with glob interpretation left to consumers ; the contract of the {load} function including its reuse of lint.Load as the single-parse source
    | of resolved state ; the {read_model} posture of v1 ; the {zero_deps} property that no third-party runtime dependency is introduced ; the deterministic iteration order driven
    | by natural-key sorting of all record slices at load time ; the named-method shape of every {facet_method} with no generic predicate builder ; the {browse_method} surface
    | providing list-all and per-spec access for every entity kind ; the {text_search} capability for substring discovery across spec IDs , spec titles , define names , and define
    | values ; the {citation_index} query surface via CitedBy ; the {corpus_stats} summary ; the {load_issue} wrapper type and {load_issues} partial-success surface ; the scope of
    | {inspect_migration} including the use of {target_file_index} for reason attribution ; the LOC budget of 600 to 1000 lines of non-test Go for the store/ package ; the decision
    | to retain LinkedSpec pointers on {spec_record} as a read-only AST escape hatch ; the {sum_type_carveout} clarifying which structural shapes the R2 flat_types clause permits ;
    | the v3 introduction of the {catalog_entry} trait as the single typed read primitive of the workspace and the {catalog_module} discipline on mast-store and mast-inspect that
    | hosts the implementations ; the {catalog_args_single_owned} discipline forbidding a RustArgs / GqlArgs split ; the {catalog_pending_reconciliation} resolution of the v2
    | Pending overlap
  out:
    | any ORM , code generator , or SQL engine ; a composable predicate builder or generic Query[T] type which is deferred until the named-method catalog proves insufficient ; an
    | expression compiler or query DSL which is deferred until ad-hoc CLI filtering is needed ; GroupBy , Histogram , and Reduce aggregation over arbitrary dimensions which is
    | deferred ; ShortestPath graph traversal which has no known consumer ; any write-through or mutation API ; the git-walking intertemporal layer of ADR-006 which remains
    | deferred ; the migration of lint/ off of its internal SpecGraph representation ; any persistence layer beyond in-memory state ; Go generics and interfaces in the store/
    | public API ; the CLI surface that exposes these facets to the command line , which is contracted by cli-api-contract and per-namespace CLI specs ; the shape of the registry
    | macro and the parity-enforcement chain consumed at mast-schema , which are owned by projection-schema v4 ; the build-topology rules governing the new crates
    | `mast-catalog-core` and `mast-catalog-macros` (allowed imports , allowed importers , archtest enforcement) , which are owned by build-topology v5 R9 and R10 ; write , update
    | , and delete operations on the corpus which remain outside the {catalog_entry} surface per {invariant.catalog_scope_reads_only}

Compliance mast-governance
  certified: yes

Invariant I1.single_source [active]
  | every record in the {corpus} is derived from the output of lint.Load executed against the repository root and no record originates from a parallel parse , a parallel walk , or
  | a cached side file

Invariant I2.index_derivability [active]
  | every index in the {corpus} is recomputable from the primary record slices alone , so the index catalog carries no state that is not a pure function of the Spec , Rule , Ref ,
  | Target , Dep , Def , and Inv record sets

Invariant I3.zero_deps [active]
  | the store/ package and every file within it imports only Go standard library packages and other packages within the github.com/MastSystems/mast-skills module , with the sole
  | exception described in {serialization_carveout} for ports that derive Serialize and Deserialize on record types ; go.mod gains no new direct or transitive third-party
  | dependency from this spec beyond that carve-out ; the binary size increase attributable to store/ is bounded by the compiled size of the store/ package itself plus the small
  | fixed cost of the permitted derive macro crates when the carve-out is exercised

Invariant I4.no_writeback [active]
  | the v1 {corpus} exposes no mutation API ; no {facet_method} writes , updates , or deletes a record , and graduation , rename , and spec authoring continue to flow through the
  | existing AST round-trip path

Invariant I5.load_once [active]
  | each .mspec file under the root passed to {load} is parsed exactly once per invocation across the full load stack ; the parse occurs inside lint.Load and {load} performs no
  | additional parse , walk , or discovery

Invariant I6.typed_facet_only [active]
  | the public API of the {corpus} exposes named {facet_method} calls only ; no generic scan , no predicate callback , no query builder , no raw map handle , and no internal data
  | structure is exported from store/

Invariant I7.eager_materialization [active]
  | every {facet_method} that returns more than one record returns an already-materialized slice of plain Go structs and never returns a lazy iterator , channel , or cursor whose
  | liveness depends on mutable internal state

Invariant I8.deterministic_order [active]
  | every {facet_method} that returns more than one record returns records in a deterministic order defined by the natural key of the record kind sorted at load time ; two
  | successive calls to the same {facet_method} on the same {corpus} return records in identical order

Invariant I9.reach_termination [active]
  | every {reach_walk} invocation terminates in O(V + E) time where V is the number of specs and E is the number of extends or dependency edges , because the iterative BFS
  | maintains a visited set that prevents revisiting any spec

Invariant I10.plain_go_types [active]
  | every exported type in store/ is a plain Go struct , slice , map , or primitive ; no interface , no generic type parameter , no reflection , and no code generation ; the entire
  | package is auditable by reading the source directly

Invariant I11.fresh_slices [active]
  every {facet_method} that returns a slice returns a freshly allocated copy so that callers cannot mutate the internal index state of the {corpus}

Invariant I12.every_entity_queryable [active]
  | every {entity} kind has at least one {browse_method} that lists all records of that kind and at least one method that filters records by owning spec ID ; no entity kind is
  | built at load time without a corresponding query surface

Invariant I13.unknown_id_safe [active]
  | every {facet_method} that accepts a spec ID returns an empty non-nil slice or a zero-value result when the spec ID is not present in the {corpus} ; no method panics or returns
  | an error on an unknown spec ID

Invariant I14.catalog_scope_reads_only [active]
  | the {catalog_entry} surface covers reads over the indexed {corpus} only ; writes (mast spec write / patch / create / delete , mast lint fmt --write , mast context import /
  | onboard) , the mast loop event stream (events.jsonl) , and mast lint check findings (which are computed analyses , not corpus reads) are explicitly NOT {catalog_entry}
  | implementations ; each of those concerns is a separate plane with its own contract ; a new read-side facet lands as a {catalog_entry} impl and a new write-side or analysis-side
  | capability does NOT

Invariant I15.facet_methods_back_catalog_entries [active]
  | every {catalog_entry} implementation's `read` body delegates to one or more named {facet_method} calls on the `&Corpus` argument ; touching the underlying adjacency tables ,
  | prebuilt indexes (see {file_index} , {symbol_index} , {lifecycle_index} , {extends_index} , {dependent_index} , {citation_index} , {target_file_index}) , or any raw collection
  | inside `Corpus` directly from a `CatalogEntry::read` body is FORBIDDEN ; the facet layer stays the named API of the corpus and the catalog layer is its typed projection ;
  | rationale -- preserves the invariant.typed_facet_only contract at the catalog boundary so introducing a typed read surface does not erode the named-method API

Invariant I16.catalog_module_shape [active]
  | every `pub struct` declared in mast-store::catalog and mast-inspect::catalog implements {catalog_entry} ; declaring a `pub struct` in either module without a matching `impl
  | CatalogEntry for X` is FORBIDDEN ; the {catalog_module} discipline is enforced by the registry-totality archtest in projection-schema v4 -- the test enumerates `pub struct`
  | declarations under both module paths and fails the build if any item lacks a `CatalogEntry` impl or fails to appear in the `register_catalog_entries!` invocation at the
  | mast-schema crate root

Rule R1 [active $store_load]
  Cites lint-load.R1
  Given a caller invokes {load} with a repository root
  Then
    | {load} calls lint.Load exactly once , promotes the returned SpecGraph into {corpus} by iterating SpecGraph.Specs , builds all index maps and sorted slices , and returns the
    | {corpus} plus {load_issues}
    MUST load_reuse: {load} calls lint.Load exactly once per invocation to obtain the resolved SpecGraph and the per-file Result slice
    MUST no_reparse: {load} does not call lang/parser.Parse , lang/parser.ParseFile , lint.Link , or lint.Check ; all parsing and linking occur inside lint.Load
    MUST no_rewalk: {load} does not invoke index.Discover or walk the filesystem ; discovery is delegated to lint.Load
    MUST atomic_construction:
      | the {corpus} handle is fully constructed before it is returned to the caller ; no lazy initialization , no background goroutine , and no deferred index build occurs after
      | the handle is returned
    MUST single_entry: store.Load is the only way to construct a {corpus} ; there is no New , Open , Connect , or builder pattern
    MUST no_options:
      | store.Load accepts only a root string and returns a {corpus} pointer plus a {load_issues} slice plus an error ; there are no option structs , functional options , or
      | configuration types

Rule R2 [active $store]
  Cites lang-ast.R2
  Given the {corpus} is constructed
  Then the {corpus} carries exactly nine record types , seven index structures , and every entity kind has query surface per invariant.every_entity_queryable
    MUST type_catalog:
      | the exported record types in store/ are SpecRecord , RuleRecord , RefRecord , TargetRecord , DepRecord , DefRecord , InvRecord , ExtRecord , and CiteRecord ; the corpus
      | meta types are Corpus , CorpusStats , and LoadIssue and no others beyond standard error types
    MUST index_catalog:
      | the {corpus} carries {file_index} , {target_file_index} , {symbol_index} , {lifecycle_index} , {extends_index} , {dependent_index} , and {citation_index} and no other
      | pre-built index in v1
    MUST no_generic_query: the {corpus} exposes no generic filter , no predicate callback , no query builder , and no raw data structure handle per invariant.typed_facet_only
    MUST no_interface: no exported type in store/ is a Go interface ; every type is a concrete struct
    MUST no_generics: no exported type or function in store/ uses Go type parameters ; the query catalog is served entirely by named methods with concrete signatures
    MUST flat_types:
      | no exported struct in store/ embeds another struct in an OO-inheritance sense ; all product-type fields are leaf types or slices and maps of leaf types ; child entity
      | counts on {spec_record} are individual int fields not a nested struct ; closed sum types (Rust `enum`) over plain product variants ARE permitted per {sum_type_carveout} and
      | are already used throughout the workspace (for example `RuleSegment` , `Lifecycle` , `Direction` , and `FacetSel`) ; the intent of this clause is to ban OO struct embedding
      | and trait-object polymorphism , not algebraic sum types over named variants with leaf-typed payload fields ; the `internal/graph-core` `Node` / `Edge` ADT introduced by
      | corpus-graph-unification (with its `NodeKind` , `EdgeKind` , `NodePayload` , and `EdgePayload` enums) exemplifies the permitted shape

Rule R3 [active $store]
  Cites lang-ast.R5
  Given a caller wants to browse or list entities without knowing specific identifiers
  Then {corpus} provides list-all methods for every entity kind , per-spec filtered methods for every child entity kind , and single-spec lookup
    MUST all_specs: AllSpecs returns a sorted slice of all SpecRecord values in the {corpus}
    MUST all_rules: AllRules returns a sorted slice of all RuleRecord values across all specs
    MUST all_refs: AllRefs returns a sorted slice of all RefRecord values across all specs
    MUST all_targets: AllTargets returns a sorted slice of all TargetRecord values across all specs
    MUST all_deps: AllDeps returns a sorted slice of all DepRecord values representing the full dependency graph
    MUST all_defs: AllDefs returns a sorted slice of all DefRecord values across all specs
    MUST all_invs: AllInvs returns a sorted slice of all InvRecord values across all specs
    MUST all_extends: AllExtends returns a sorted slice of all ExtRecord values across all specs
    MUST spec_by_id:
      | SpecByID accepts a spec ID and returns a SpecRecord and a bool indicating whether the spec was found ; on miss the bool is false and the SpecRecord is a zero value per
      | invariant.unknown_id_safe
    MUST rules_by_spec: RulesBySpec accepts a spec ID and returns a sorted slice of RuleRecord values belonging to that spec
    MUST refs_by_spec: RefsBySpec accepts a spec ID and returns a sorted slice of RefRecord values for that spec
    MUST targets_by_spec: TargetsBySpec accepts a spec ID and returns a sorted slice of TargetRecord values for that spec
    MUST deps_by_spec: DepsBySpec accepts a spec ID and returns a sorted slice of DepRecord values where the given spec is the importer
    MUST defs_by_spec: DefsBySpec accepts a spec ID and returns a sorted slice of DefRecord values for that spec
    MUST defs_by_name: DefsByName accepts a define name and returns a sorted slice of DefRecord values across all specs that define that name
    MUST invs_by_spec: InvsBySpec accepts a spec ID and returns a sorted slice of InvRecord values for that spec
    MUST cited_by:
      | CitedBy accepts a define-entry name as it appears in curly braces in rule text and returns a sorted slice of spec-qualified rule identifiers whose text contains that
      | placeholder , using the {citation_index}
    MUST unknown_id: every per-spec method returns an empty non-nil slice when the spec ID is not present in the {corpus} per invariant.unknown_id_safe

Rule R4 [active $store]
  Given a caller wants to find specs that touch a given file path
  Then
    | {corpus} provides SpecsByFile for combined reference and target lookup , SpecsTargetingFile for target-only lookup , and prefix variants of each using sorted file-path slices
    | with binary search
    MUST exact_file: SpecsByFile accepts a path string and returns a sorted slice of spec IDs that reference or target the given path , or nil if no match
    MUST exact_target_file:
      | SpecsTargetingFile accepts a path string and returns a sorted slice of spec IDs that target the given path in a Targets block , using the {target_file_index}
    MUST prefix_file:
      | SpecsByFilePrefix accepts a prefix string and returns a sorted deduplicated slice of spec IDs whose file index keys start with the prefix , using binary search to find the
      | first matching key then scanning forward
    MUST adr_005_file:
      | the combination of SpecsByFile and SpecsByFilePrefix satisfies ADR-005 file searchability ; glob interpretation is left to consumers that apply filepath.Match over
      | SpecsByFilePrefix results

Rule R5 [active $store]
  Given a caller wants to find specs that declare a given symbol
  Then {corpus} provides SpecsBySymbol for exact match and SpecsBySymbolPrefix for prefix match using a sorted symbol slice with binary search
    MUST exact_symbol: SpecsBySymbol accepts a symbol string and returns a sorted slice of spec IDs , or nil if no match
    MUST prefix_symbol: SpecsBySymbolPrefix accepts a prefix string and returns a sorted deduplicated slice of spec IDs
    MUST adr_005_symbol: the combination of SpecsBySymbol and SpecsBySymbolPrefix satisfies ADR-005 symbol searchability

Rule R6 [active $store]
  Given a caller wants to query specs or rules by lifecycle status
  Then {corpus} provides SpecsByStatus for spec-level filtering and RulesByStatus for rule-level filtering with a PendingRules convenience shorthand
    MUST specs_by_status: SpecsByStatus accepts a status string and returns a sorted slice of SpecRecord values whose status matches
    MUST rules_by_status:
      | RulesByStatus accepts a status string and returns a sorted slice of RuleRecord values where each entry carries the owning spec ID , rule ID , status chip , and constraint
      | count
    MUST pending_shorthand: PendingRules is equivalent to RulesByStatus with the new status value and exists as a convenience method
    MUST empty_on_miss: both SpecsByStatus and RulesByStatus return an empty non-nil slice when no records match the given status

Rule R7 [active $store]
  Given a caller wants to walk the extends or dependency graph
  Then
    | {corpus} provides Ancestors , Descendants , Importers , and Importees methods that compute transitive closure via iterative BFS with a visited set over the {extends_index}
    | and {dependent_index}
    MUST ancestors: Ancestors accepts a spec ID and returns the ordered slice of ancestor spec IDs from the immediate parent to the root of the extends chain
    MUST descendants: Descendants accepts a spec ID and returns the sorted slice of spec IDs that directly or transitively extend the given spec
    MUST importers: Importers accepts a spec ID and returns the sorted slice of spec IDs that directly or transitively depend on the given spec
    MUST importees: Importees accepts a spec ID and returns the sorted slice of spec IDs that the given spec directly or transitively imports
    MUST cycle_safe:
      | all transitive walks terminate on cycle detection by tracking visited nodes in a map ; the result excludes the starting node from the closure unless a self-loop exists
    MUST iterative_bfs: the implementation uses a queue and a visited map , not recursion , to traverse the graph per {reach_walk}
    MUST result_order: every returned slice of reachable spec IDs is sorted lexicographically for deterministic output regardless of BFS traversal order

Rule R8 [active $store]
  Given a caller does not know exact spec IDs , define names , or other identifiers and wants to explore the corpus by keyword
  Then {corpus} provides {text_search} methods that match a substring against text fields of records using case-insensitive strings.Contains
    MUST search_specs: SearchSpecs accepts a query string and returns all SpecRecord values whose spec ID or title contains the query as a case-insensitive substring
    MUST search_defs: SearchDefs accepts a query string and returns all DefRecord values whose define name or define value contains the query as a case-insensitive substring
    MUST search_refs: SearchRefs accepts a query string and returns all RefRecord values whose symbol name contains the query as a case-insensitive substring
    MUST search_targets: SearchTargets accepts a query string and returns all TargetRecord values whose symbol name contains the query as a case-insensitive substring
    MUST linear_scan:
      | {text_search} methods perform a linear scan over the relevant record slice ; no full-text index is built because at 10 to 100 specs the scan completes in microseconds
    MUST empty_on_miss: all search methods return an empty non-nil slice when no records match

Rule R9 [active $store]
  Given a caller wants a high-level summary of the corpus
  Then {corpus} provides a Stats method returning a {corpus_stats} value with counts of each entity kind and per-status breakdowns
    MUST stats_method: Stats returns a CorpusStats struct computed from len calls on existing internal slices and index maps
    MUST spec_counts: CorpusStats contains a SpecCount int field and a SpecsByStatus map from status string to int
    MUST rule_counts: CorpusStats contains a RuleCount int field and a RulesByStatus map from rule status string to int
    MUST entity_totals: CorpusStats contains RefCount , TargetCount , DepCount , DefCount , and InvCount int fields
    MUST cheap: Stats performs no iteration beyond map and slice length lookups ; it may cache the result at construction time

Rule R10 [active $store_load]
  Cites lint-load.R4
  Given a root directory contains one or more .mspec files and one or more of them fails to parse or fails to link
  Then
    | {load} returns a non-nil {corpus} populated with records from the specs that loaded cleanly plus a {load_issues} slice describing every per-file parse failure and every
    | linker error or warning
    MUST partial_success:
      | {load} does not abort on a per-spec parse or link failure surfaced by lint.Load ; the returned {corpus} is populated from the subset of LinkedSpec values that lint.Load
      | produced successfully ; because construction is in-memory Go there is no transaction to roll back and partial success is the natural mode
    MUST issue_fidelity: each {load_issue} carries Severity , Message , File , and SpecID fields copied from the corresponding lint.Result without rewriting Severity
    MUST issue_wrapping: the {load_issue} type is a store-owned struct not a re-export of lint.Result ; callers of store.Load do not need to import lint/
    MUST empty_on_clean: when no spec fails to parse and no linker error fires , {load_issues} is an empty non-nil slice

Rule R11 [active $store_load]
  Given a caller iterates the results of any {facet_method}
  Then the results are sorted by a documented composite key and two successive calls to the same method on the same {corpus} return entries in identical order
    MUST deterministic: all multi-element returns are sorted by their documented key per invariant.deterministic_order
    MUST natural_key_spec: Spec records are ordered by spec ID lexicographically
    MUST natural_key_rule: Rule records are ordered by spec ID then rule ID numerically
    MUST natural_key_ref: Ref and Target records are ordered by spec ID then symbol lexicographically
    MUST natural_key_dep: Dep records are ordered by importing spec ID then imported spec ID lexicographically
    MUST natural_key_def: Def records are ordered by spec ID then define name lexicographically
    MUST natural_key_inv: Inv records are ordered by spec ID then ordinal position numerically
    MUST load_time_sort: all record slices and index slices are sorted once at load time ; facet methods do not re-sort on each call
    MUST fresh_slice: every method that returns a slice returns a freshly allocated copy per invariant.fresh_slices

Rule R12 [retired]
  Given the {corpus} is available as the data plane
  Then
    | the inspect/ package completes {inspect_migration} such that Scope , Pending , and Status read from {corpus} methods and no longer range over ast.SpecFile.Rules or walk
    | lint.SpecGraph to filter by status
    MUST scope_migration:
      | inspect.Scope accepts a {corpus} pointer instead of a lint.SpecGraph pointer and uses AllSpecs to match changed .mspec file paths for spec-touched detection and
      | SpecsTargetingFile for target-touched detection ; reference-only file changes do not trigger scope because they cannot break the spec
    MUST pending_migration: inspect.Pending accepts a spec ID and a {corpus} pointer and calls RulesBySpec filtered to the given spec then selects rules with new status
    MUST status_migration: inspect.Status accepts a spec ID and a {corpus} pointer and derives FullyImplemented and GraduationEligible from RulesBySpec filtered to the given spec
    MUST graduate_preserved:
      | inspect.Graduate continues to accept a LinkedSpec parameter for canonical text emission via lang/format ; the caller obtains the LinkedSpec from the {spec_record}
      | LinkedSpec pointer via SpecByID
    MUST no_spec_graph_walk: after migration inspect/ does not range over lint.SpecGraph.Specs or read lint.LinkedSpec.AST.Rules to implement Scope , Pending , or Status

Rule R13 [active $store]
  Given the store/ package is added to the project
  Then
    | go.mod gains zero new direct third-party dependencies beyond the {serialization_carveout} and the store/ package compiles with only stdlib , project-internal , and
    | carve-out-permitted imports
    MUST zero_deps:
      | the go.mod diff attributable to this spec adds no new require directives outside the {serialization_carveout} ; the only direct third-party dependencies in go.mod for the
      | Go store remain spf13/cobra and google/go-cmp
    MUST stdlib_only:
      | every import in store/ is either a Go standard library package , a package under the project module path , or a package permitted by the {serialization_carveout} when the
      | port being implemented exercises that carve-out
    MUST serde_carveout:
      | a port that exercises the {serialization_carveout} adds at most the serde and serde_derive crates as direct dependencies and uses them solely for derive-driven Serialize
      | and Deserialize trait implementations on data-plane record types ; the carve-out does NOT authorize adding runtime IO crates such as tokio or async-std , parser crates such
      | as serde_json or serde_yaml or toml or regex or clap , networking crates such as reqwest or hyper , or any other third-party crate not in the named pair
    MUST no_codegen:
      | no code generation step is required ; the store/ package is hand-written Go and any port exercising the {serialization_carveout} relies only on the proc-macro derive
      | expansion that ships with serde_derive
    MUST no_build_tags: no build tags or CGO flags are required to compile store/
    MUST no_cgo: the store/ package compiles without CGO_ENABLED=1 trivially because it has no C dependencies
    MUST binary_delta:
      | the compiled binary size increase attributable to store/ is bounded by the hand-written Go in store/ itself ; no embedded database engine or ORM framework contributes to
      | binary size ; ports that exercise the {serialization_carveout} accept only the small fixed binary cost of the named derive macro crates

Rule R14 [active $store]
  Given a caller holds a {corpus} constructed in v1
  Then the {corpus} exposes no write , update , or delete API and every mutation to a spec continues to flow through the existing AST round-trip path
    MUST no_mutation:
      | no {facet_method} writes , updates , or deletes any record ; absence is statically verifiable by inspecting the store/ package for the absence of any method that modifies
      | internal maps or slices after construction
    MUST no_commit: the {corpus} handle exposes no Commit , Flush , or Close method
    MUST graduation_path: graduation and rename continue through lang/format canonical emission over the AST and do not touch the {corpus}

Rule R16 [retired]
  Given the design of this data plane
  Then the design rationale is documented explicitly
    MUST rationale_zero_deps:
      | the project's core library code has zero third-party runtime dependencies ; adding an ORM and SQL engine for a corpus of 10 to 100 specs would introduce 15 MB of binary
      | size , a codegen step , and elaborate type-concealment invariants for no query capability that named Go methods cannot deliver ; SQL becomes justified at corpus scales
      | beyond 1000 specs when persistence and ad-hoc queries become necessary
    MUST rationale_named_methods:
      | the query catalog for 10 to 100 specs is finite ; every current consumer is satisfied by a specific named method and no caller has requested ad-hoc predicate composition ;
      | the {facet_method} API surface is designed so a predicate builder can be layered underneath without breaking callers when the catalog proves insufficient
    MUST rationale_no_generics:
      | Go generics add type infrastructure complexity that is not justified at this scale ; the seven entity types are known at compile time and concrete method signatures provide
      | equivalent safety with less machinery
    MUST rationale_text_search:
      | exact and prefix lookups require the caller to already know what they are looking for ; {text_search} via substring matching is the discovery primitive that lets a newcomer
      | explore the corpus by keyword without knowing spec IDs , define names , or file paths in advance
    MUST rationale_browse_methods:
      | the list-all and per-spec browse methods exist because lookup-only interfaces assume a priori knowledge of identifiers ; an explorer or PM arriving at the corpus for the
      | first time needs to see what exists before they can ask specific questions
    MUST rationale_stats:
      | the {corpus_stats} summary gives the PM persona an instant dashboard without requiring multiple CLI invocations piped to wc ; it is a fixed rollup not a generic aggregation
      | engine
    MUST rationale_scaling:
      | at corpus scales beyond 1000 specs the in-memory model requires persistence for load-time amortization , pagination for large result sets , and SQL for multi-dimension
      | queries ; a migration to a SQL-backed store is the recommended escalation path via a new ADR ; the {facet_method} API is stable across that migration
    MUST rationale_ast_escape:
      | the {spec_record} retains a LinkedSpec pointer so that Graduate and future consumers can reach the full AST without maintaining a parallel lookup structure ; this is a
      | read-only escape hatch not a primary query surface

Rule R17 [active $store]
  Given a caller wants to explore the neighborhood of a spec within a bounded number of hops
  Then {corpus} provides depth-bounded variants of the graph traversal methods
    MUST importers_depth:
      | ImportersWithin accepts a spec ID and a maximum depth int and returns the sorted slice of spec IDs reachable via the {dependent_index} importee-to-importer direction within
      | that many hops ; depth 1 is equivalent to DirectImporters ; depth 0 or negative returns an empty non-nil slice
    MUST importees_depth:
      | ImporteesWithin accepts a spec ID and a maximum depth int and returns the sorted slice of spec IDs reachable via the {dependent_index} importer-to-importee direction within
      | that many hops ; depth 1 is equivalent to DirectImportees ; depth 0 or negative returns an empty non-nil slice
    MUST descendants_depth:
      | DescendantsWithin accepts a spec ID and a maximum depth int and returns the sorted slice of spec IDs reachable via the {extends_index} parent-to-children direction within
      | that many hops ; depth 0 or negative returns an empty non-nil slice
    MUST ancestors_depth:
      | AncestorsWithin accepts a spec ID and a maximum depth int and returns the ordered slice of ancestor spec IDs reachable via the {extends_index} child-to-parent direction
      | from the immediate parent upward within that many hops ; depth 0 or negative returns an empty non-nil slice
    MUST shared_bfs:
      | all bounded methods reuse the same iterative BFS with a visited set as unbounded {reach_walk} but stop enqueuing new nodes once the current depth reaches the limit per
      | {radius_walk}
    MUST depth_unbounded_default: depth 0 or negative returns an empty result ; the unbounded traversal methods Importers , Importees , and Descendants are unchanged

Rule R19 [active $store]
  Cites custom-headers.R9
  Given a project declares extension header fields via its project-level extension schema and callers want to filter specs by extension-field values
  Then {corpus} provides SpecsByCustomField as a {facet_method} that returns spec records whose CustomFields map contains a matching key-value pair
    MUST signature:
      | SpecsByCustomField accepts a key string and a value string and returns a sorted slice of SpecRecord values whose CustomFields map contains the key with a matching element
    MUST split_and_trim:
      | the comparison always splits the CustomFields value on comma and trims whitespace from each element , and matches when any element equals the query value exactly ; the
      | behavior is cardinality-agnostic because store/ does not read the project extension schema
    MUST empty_on_miss: the method returns an empty non-nil slice when no record matches
    MUST fresh_slice: the returned slice is freshly allocated per invariant.fresh_slices
    MUST zero_dep_query:
      | the method inspects only the CustomFields map on each {spec_record} and does not import the extension-schema parser per custom-headers R9 invariant.zero_dep

Rule R20 [active $store]
  Cites cites.R3
  Given a caller wants to query which rules a given rule cites or which rules cite a given target rule
  Then {corpus} provides CitesByRule and CitedByRule as {facet_method} calls that project directly from the AST without touching the lockfile
    MUST cites_by_rule:
      | CitesByRule accepts a spec ID and a rule numeric ID and returns a sorted slice of plain cite-entry records containing spec_id , rule_id , and source-line position for every
      | CiteEntry declared on that rule ; an unknown spec ID or rule ID returns an empty non-nil slice per invariant.unknown_id_safe
    MUST cited_by_rule:
      | CitedByRule accepts a spec ID and a rule numeric ID as the target and returns a sorted slice of spec-rule pair strings in `<spec>.R<n>` format identifying every rule in the
      | corpus whose Cites field contains a CiteEntry pointing at that target ; an unknown target returns an empty non-nil slice
    MUST ast_only: both methods project only from the AST cites field on rule nodes ; neither method reads the lockfile , computes hashes , or touches the filesystem
    MUST fresh_slices: both methods return freshly allocated slices per invariant.fresh_slices so callers cannot mutate internal corpus state
    MUST zero_deps: both methods satisfy invariant.zero_deps ; no blake3 or toml import is required because the lockfile is out of scope for {store}

Rule R21 [pending]
  Given
    | the workspace introduces the {catalog_entry} trait in mast-catalog-core per build-topology v5 R9 and adopts it as the single read-side primitive shared by the in-process CLI
    | dispatcher and the HTTP-served GraphQL schema
  Then mast-store and mast-inspect each declare a `pub mod catalog` submodule per {catalog_module} and every `pub struct` inside implements {catalog_entry}
    MUST store_catalog_module:
      | the mast-store crate declares `pub mod catalog` at the crate root ; the module is FLAT (no nested `pub mod` submodules) and contains one `pub struct` per typed read
      | previously surfaced as a named {facet_method} on `Corpus` ; each struct carries a `CatalogEntry` impl whose `read` body delegates to the existing facet method per
      | {invariant.facet_methods_back_catalog_entries}
    MUST inspect_catalog_module:
      | the mast-inspect crate declares `pub mod catalog` at the crate root ; the module is FLAT and contains one `pub struct` per typed read previously surfaced as a named
      | projection function ; each struct carries a `CatalogEntry` impl whose `read` body delegates to the existing projection function which in turn delegates to one or more
      | {facet_method} calls on the `&Corpus` argument
    MUST args_single_owned:
      | every catalog entry in both modules satisfies {catalog_args_single_owned} ; the `Args` associated type is one owned struct shared between the CLI and GraphQL
      | deserialization paths
    MUST facet_delegation:
      | every catalog entry's `read` body satisfies {invariant.facet_methods_back_catalog_entries} ; the body MUST NOT touch adjacency tables , prebuilt indexes , or raw
      | collections inside `Corpus` directly
    MUST module_totality:
      | every `pub struct` declared in either module implements {catalog_entry} per {invariant.catalog_module_shape} ; declaring a public struct in either module without a
      | `CatalogEntry` impl is FORBIDDEN
    MUST registry_membership:
      | every `pub struct` in either module appears in the `register_catalog_entries!` invocation at the mast-schema crate root per projection-schema v4 ; the totality is enforced
      | by the registry-totality archtest at internal/archtest/tests/dep_graph.rs (or a sibling test module) which fails the build if any item is missing

Rule R22 [pending]
  Given
    | v2 surfaces a Pending projection through two distinct paths -- `Corpus::pending_rules` returning store-side `RuleRecord` values and `mast_inspect::pending` returning the
    | inspect-side view struct -- and the catalog layer requires a single typed read for each projection per {catalog_entry}
  Then the canonical Pending {catalog_entry} lives in `mast-inspect::catalog` and the store-side helper is demoted to a private dependency per {catalog_pending_reconciliation}
    MUST canonical_lives_in_inspect:
      | the catalog entry exposing the Pending projection is declared as a `pub struct Pending` in `mast-inspect::catalog` ; its `Output` is the inspect-side view struct (the same
      | shape the v2 `mast_inspect::pending` function returned) ; its `Parent` is `()` because the projection is root-bound (it is a top-level corpus question , not a per-spec
      | field)
    MUST store_helper_private:
      | the function backing the v2 `Corpus::pending_rules` method is demoted to a `pub(crate)` helper inside mast-store and is invoked by the
      | `mast-inspect::catalog::Pending::read` body via a typed cross-crate call ; the helper continues to project from {lifecycle_index} with the `new` status key per the v2
      | implementation
    MUST public_method_removed:
      | `Corpus::pending_rules` is REMOVED from the public surface of mast-store at v3 ; retaining two read paths for the same projection violates the single-source-of-truth
      | posture of the catalog layer
    MUST cli_consumes_catalog_entry:
      | the CLI subcommand `mast list pending` invokes `mast_inspect::catalog::Pending` through `<Pending as CatalogEntry>::read` , NOT through any direct call into mast-store or
      | the v2 inspect helper ; the in-process dispatch path is symmetric with the GraphQL resolver path
    MUST graphql_consumes_catalog_entry:
      | the GraphQL `pending` field on QueryRoot is emitted by the `register_catalog_entries!` macro at the mast-schema crate root from the same `mast_inspect::catalog::Pending`
      | impl ; the parity-enforced single-source posture of projection-schema v4 means a future change to the Pending projection updates one struct in one crate
    MUST no_caller_visible_break:
      | existing callers of `mast list pending` and the GraphQL `pending` field continue to receive byte-identical results pre- and post-migration ; the reconciliation is an
      | internal refactor of the cross-crate plumbing , not a behavior change
