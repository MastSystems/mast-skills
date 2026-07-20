spec: projection-schema
title: Canonical typed projection layer: GraphQL schema as the single source of truth for all corpus-shaped data on the wire
status: active
version: 6
archetype: feature

uses { component:ProjectionSchema } from serve-web

References
  $store_lib @file=store/src/lib.rs
  $inspect_lib @file=inspect/src/lib.rs
  $archtest_dep_graph @file=BUILD.bazel

Targets
  $schema_crate @file=schema/src/lib.rs
  $schema_no_generic_args_test @file=schema/tests/it/no_generic_args.rs
  $schema_resolver_completeness_test @file=schema/tests/it/r_resolver_completeness.rs
  $schema_cost_limits_test @file=schema/tests/it/r_cost_and_depth_limits.rs

Depends on
  data-plane >= 3
  corpus-graph-unification >= 1
  cli-api-contract >= 2
  lang-march >= 1
  build-topology >= 5

Exports
  schema_crate
  schema_field_per_facet
  schema_field_per_catalog_entry
  register_catalog_entries_macro
  parity_compile_enforced
  no_pagination_args
  filter_inputs_permitted
  traversal_args
  cost_and_depth_limits
  resolver_completeness
  cross_layer_fields
  schema_lint_test
  ts_codegen_target
  additive_schema_evolution

Define
  schema_crate:
    | a new workspace-private crate at schema/ named mast-schema that owns the GraphQL schema definition for the corpus projection layer ; depends on mast-store , mast-inspect ,
    | mast-internal-graph-core (re-exporting Node , Edge , NodeKind , EdgeKind , Layer , CrossLayerLink) , mast-catalog-core (the CatalogEntry trait per data-plane v3 /
    | build-topology v5 R9) , and mast-catalog-macros (the SchemaField derive and register_catalog_entries macro per build-topology v5 R10) plus the workspace-shared serde and the
    | third-party async-graphql crate ; the crate root carries forbid-unsafe-code per the workspace-wide invariant ; at v4 the crate is a DERIVED SHELL per
    | {invariant.schema_is_derived_shell} -- the source is the registry list plus type-wrapper newtypes and carries no hand-written the Object attribute impl blocks ; the schema is
    | the single source of truth for the shape of every byte of corpus-projected JSON served by mast serve to the web frontend and any future HTTP consumer
  schema_field_per_facet:
    | the v3 constraint that every field on every GraphQL object type in {schema_crate} corresponds 1:1 to either a public named method on mast-store Corpus or a public projection
    | function in mast-inspect ; RETAINED as a deprecated alias for backward compatibility with v3 citations and exports ; v4 supersedes this with {schema_field_per_catalog_entry}
    | which pivots the 1:1 rule from facet-method-to-field to catalog-entry-to-field ; the v4 rule subsumes the v3 rule because every {data-plane.catalog_entry} per data-plane v3
    | invariant.facet_methods_back_catalog_entries delegates to one or more named facet methods on Corpus , so a catalog-backed field is transitively facet-backed
  schema_field_per_catalog_entry:
    | the v4 constraint that every field on every GraphQL object type in {schema_crate} is generated from a {data-plane.catalog_entry} implementation via
    | {register_catalog_entries_macro} ; no field synthesizes data not exposed by a `CatalogEntry` impl in `mast-store::catalog` or `mast-inspect::catalog` per data-plane v3 R21 ;
    | the pivot from {schema_field_per_facet} moves the single-source-of-truth axis from "facet method on Corpus" to "CatalogEntry impl" ; resolver bodies are EMITTED by the
    | registry macro -- no hand-written resolver body exists in the v4 crate per {invariant.schema_is_derived_shell}
  register_catalog_entries_macro:
    | the single macro invocation at the `mast-schema` crate root , provided by the proc-macro crate `mast-catalog-macros` per build-topology v5 R10 ; the invocation lists every
    | catalog impl by fully-qualified path , grouped by `Parent` associated type ; the macro emits one `#[async_graphql::Object] impl QueryRoot` block (covering every entry whose
    | `Parent` is the root `()`) and one `#[async_graphql::Object] impl <Parent>` block per non-root parent type (covering every entry whose `Parent` matches that type , for
    | example `SpecData` and `ComponentData`) ; each emitted resolver body delegates exactly to `<E as CatalogEntry>::read(corpus , parent , &args).into()` ; the macro requires
    | each listed entry implement `SchemaField` (which itself is bounded on `CatalogEntry` per build-topology v5 R10) , so a missing-trait or missing-derive condition fails at
    | compile time per {parity_compile_enforced}
  parity_compile_enforced:
    | the compile-time enforcement chain that guarantees parity between the catalog layer and the schema layer ; the SchemaField derive from mast-catalog-macros carries a
    | `CatalogEntry` trait bound on its target type -- a struct in mast-store::catalog or mast-inspect::catalog that lacks `impl CatalogEntry for X` fails the derive expansion with
    | a missing-trait error ; the {register_catalog_entries_macro} requires each listed entry implement `SchemaField` -- a struct missing the the SchemaField derive fails the macro
    | expansion with a missing-trait error ; both errors surface at `cargo build` time , not at CI test time , so a contributor cannot ship a catalog entry without schema
    | membership (or a schema field without a catalog backing) ; the chain is NOT a CI gate ; rationale -- shifting parity enforcement from a runtime totality test to compile-time
    | trait bounds removes a class of "test was skipped" failure modes and makes the contract part of `cargo check`
  no_pagination_args:
    | the constraint that no field argument anywhere in the schema implements cursor-style or offset-style pagination ; the closed set of forbidden argument names is first , last ,
    | limit , offset , after , before , page , pageSize , orderBy , sortBy , and any synonym ; the constraint is named for what it bans (pagination) rather than for what it permits
    | (filters , traversal args , typed identifiers) ; rationale -- pagination implies global slice ordering and stable cursors that the in-memory corpus does not provide and that
    | no in-scope CLI subcommand needs ; in-scope CLI subcommands return whole bounded slices because the corpus is small enough to fit in memory and the data-plane facet methods
    | return fresh Vec values per call
  filter_inputs_permitted:
    | the constraint that fields MAY accept typed filter input arguments whose shape mirrors the {mast_store::FacetSel} variants -- concretely a closed input type FacetFilter with
    | the optional fields status (a Lifecycle enum) , file (an exact file-path string) , filePrefix (a file-path prefix string) , name (an exact define-name string) , namePrefix (a
    | define-name prefix string) , and kind (a closed-set enum of node-kind names) ; the input type is closed-set and server-side -- it does NOT carry predicates , closures ,
    | JSON-encoded callbacks , or arbitrary edge-kind lists ; rationale -- mast-store builds per-status , per-file , per-prefix , and per-name indexes at corpus construction time ;
    | pushing these filters through to the resolver lets the resolver hit the prebuilt index , whereas pushing filters back to the client throws away the index and forces a
    | full-slice fetch on every keystroke ; this is a deliberate carve-out from {no_pagination_args} for SCOPED filter arguments whose value-set is closed and known at schema
    | definition time ; at v4 the input type is the `Args` associated type of a corresponding {data-plane.catalog_entry} per data-plane v3 {data-plane.catalog_args_single_owned}
  traversal_args:
    | the constraint that depth-bounded graph walks expose a single TraversalArgs input type carrying edge (an EdgeKind enum -- DependsOn , Extends , Cites , Connects) , depth (an
    | Int with no default ; absent means unbounded) , and direction (a Direction enum -- In , Out ; default Out) ; the input is taken at the field level on traversal-shaped fields
    | such as Query.traverse(spec: SpecId!, args: TraversalArgs!) and Component.connected(args: TraversalArgs!) ; rationale -- nested GraphQL selection-set recursion is not
    | expressible (no recursive fragments , no fragment cycles) , depth is a runtime value chosen by the caller , and collapsing the walk into one resolver call preserves the index
    | efficiency of importees_within , descendants_within , cites_outbound and cites_inbound , and connected_components ; this is a deliberate carve-out from {no_pagination_args}
    | for fields whose semantics ARE graph traversal -- argument-free recursion would force the schema to expose the corpus internals as nested object types and the client to issue
    | per-hop queries , which is the worst of both worlds ; at v4 the input type is the `Args` associated type of the corresponding Traverse {data-plane.catalog_entry} per
    | data-plane v3 {data-plane.catalog_args_single_owned}
  cost_and_depth_limits:
    | the requirement that every constructed Schema instance configure async-graphql's MaxDepth and MaxComplexity (or equivalent extensions::Limits) with concrete defaults ; v3
    | default is max_depth = 16 and max_complexity = 10_000 ; rationale -- 16 leaves headroom for the deepest realistic selection set
    | (Spec.rules.cites.targetRule.spec.attachedComponents.attachedFromSpecs.rules) , and 10_000 prevents accidental quadratic blowups from cross-product queries against a corpus
    | growing past the bench-harness floor ; the limits apply to the HTTP-served execution path per serve-daemon ; tuning happens via the schema constructor , not via per-query
    | overrides ; verified by {schema_cost_limits_test}
  resolver_completeness:
    | the invariant that every field declared in the schema is populated by a non-trivial resolver ; returning the empty string , None , Vec::new() , Default::default() , or any
    | zero-value sentinel for a populated-looking field is FORBIDDEN ; fields that are genuinely optional MUST be declared Option<T> on the resolver and the corresponding SDL field
    | MUST NOT carry a non-null marker , and the resolver MUST carry a documentation comment explaining when the absence is meaningful (for example , the source position of a
    | synthesized invariant key , where None means the entry was generated by the loader and has no on-disk pos) ; rationale -- {invariant.additive_only} declares the schema's
    | evolution policy as additive , but a resolver that returns an empty default today and a real value tomorrow is a SILENT breaking change masquerading as additive evolution ,
    | because clients have already cached the empty shape ; fixing today's resolver lies AFTER declaring R8 locked turns into breaking-change debt ; verified by
    | {schema_resolver_completeness_test} ; at v4 the resolver body is emitted by {register_catalog_entries_macro} so the completeness check applies to the body of the underlying
    | `<E as CatalogEntry>::read` impl in mast-store::catalog or mast-inspect::catalog , NOT to a hand-written wrapper in mast-schema
  cross_layer_fields:
    | the requirement that cross-layer references stored in mast-store cross_layer_links per corpus-graph-unification cross_layer_links field are exposed as first-class typed
    | fields on the relevant GraphQL object types ; concretely the Spec type has an attachedComponents field returning a list of Component , and the Component type has an
    | attachedFromSpecs field returning a list of Spec ; the relationship is symmetric and discoverable via schema introspection ; additive L5 and L8 cross-layer fields land via
    | the same pattern under {additive_schema_evolution} ; at v4 each cross-layer field is backed by a {data-plane.catalog_entry} whose `Parent` is the source object type
    | (`SpecData` for attachedComponents , `ComponentData` for attachedFromSpecs)
  schema_lint_test:
    | a unit test at {schema_no_generic_args_test} that asserts every field on every object type in the schema satisfies {no_pagination_args} and that any filter-input or
    | traversal-input argument is drawn from the closed set permitted by {filter_inputs_permitted} or {traversal_args} respectively ; this is a build-time enforcement of the
    | schema-level facet-only invariant ; the {parity_compile_enforced} chain at v4 enforces catalog-to-field parity at compile time and is COMPLEMENTARY to (not a replacement for)
    | this lint test , which polices argument-shape constraints not parity
  ts_codegen_target:
    | the requirement that the GraphQL schema produced by {schema_crate} is serializable to a Schema Definition Language string consumable by graphql-codegen ; the web-frontend
    | spec consumes this string at build time via a schema-dump CLI subcommand to produce TypeScript types ; the SDL string is the canonical interlanguage interchange shape and is
    | the only published artifact between the Rust backend and any non-Rust consumer
  additive_schema_evolution:
    | the discipline that new node kinds and edge kinds added under corpus-graph-unification's non_exhaustive_carveout for L5 infrastructure and L8 intent layers land as additive
    | GraphQL types and fields without amending this spec ; the L5 spec contributes its own NodeKind variant , its own GraphQL object type , and its own cross-layer field on
    | adjacent layer types ; the schema is forward-compatible by construction because GraphQL object types and field additions are non-breaking changes for clients per graphql.org
    | type-system-semantics ; at v4 a new layer also contributes one or more {data-plane.catalog_entry} impls in `mast-inspect::catalog` (or in the layer's own catalog module if it
    | ships its own crate) , a `register_catalog_entries!` registry-list line per impl , and the schema-side type wrapper -- the parity-enforcement chain {parity_compile_enforced}
    | fails the build if any of the three is missing
  committed_schema_drift_gate:
    | the CI gate (ci-gates) that checks the build-time GraphQL schema SDL against the committed schema.graphql snapshot in the repository and fails the build on any divergence ;
    | it is the single drift-gate that governs the PUBLISHED shape of every GraphQL type on the wire , read or write
  write_side_mask_types:
    | the ADR-015 / ADR-016 write-side GraphQL types -- the merge-mask PatchInput (selector plus tri-state FieldUpdate fields and keyed opaque-leaf collections , spec-access R8) ,
    | the FieldUpdate input objects , and the MutationResult output envelope with its typed Finding { code , severity , line , col , message , entry } ; these are NOT corpus
    | projections , so they are GENERATED from the maskable_field! registry (build-topology write_args_single_owned) , not from a {data-plane.catalog_entry} , and are a deliberate
    | carve-out from the read-side catalog-parity invariants I9 , I10 , and I11 ; they JOIN the {committed_schema_drift_gate} so their published shape is governed exactly like the
    | read types ; their coding and the I6 no-mutations flip (P7-T2) that admits the Mutation root landed in Phase 7 ; {committed_schema_drift_gate} now governs both surfaces

Boundary
  in:
    | a new workspace-private crate {schema_crate} at schema/ owning the async-graphql schema definition ; the v4 pivot from {schema_field_per_facet} to
    | {schema_field_per_catalog_entry} that re-roots the schema's source of truth in the {data-plane.catalog_entry} layer introduced by data-plane v3 ; the
    | {register_catalog_entries_macro} single-invocation pattern at the mast-schema crate root that emits every the Object attribute impl block from the catalog registry list ; the
    | {parity_compile_enforced} chain that catches missing catalog entries , missing SchemaField derives , and missing registry membership at compile time ; the
    | {invariant.schema_is_derived_shell} commitment that mast-schema carries no hand-written the Object attribute impl blocks in steady state ; the
    | {invariant.catalog_registry_totality} archtest enforcing that every `pub struct` in mast-store::catalog and mast-inspect::catalog appears in the `register_catalog_entries!`
    | invocation ; the constraint {no_pagination_args} banning cursor-style and offset-style pagination from every field argument , together with the scoped carve-outs
    | {filter_inputs_permitted} for typed FacetSel-shaped filter inputs and {traversal_args} for depth-bounded graph walk inputs , all three enforced by {schema_lint_test} ; the
    | {resolver_completeness} invariant that forbids empty-default returns from populated-looking fields , verified by {schema_resolver_completeness_test} ; the
    | {cost_and_depth_limits} requirement that every constructed Schema configures concrete max_depth and max_complexity defaults , verified by {schema_cost_limits_test} ; the
    | cross-layer field surface {cross_layer_fields} exposing L7 Spec to L6 Component and back ; the requirement that the GraphQL schema dump at {ts_codegen_target} is the only
    | published shape contract between the Rust backend and any non-Rust consumer ; the forward-compat policy {additive_schema_evolution} for future L5 and L8 layers
  out:
    | the GraphQL HTTP transport surface (deferred to serve-daemon) ; the TypeScript codegen pipeline and the React consumption thereof (deferred to web-frontend) ; the wire-shape
    | contracts of the mast loop subsystem and the mast lint family ; subscriptions (the push-stream surface for mast loop watch is a candidate but deferred to a follow-up spec) ;
    | authentication , authorization , rate limiting , and any cross-origin policy (deferred to serve-daemon if relevant , else out of project scope) ; the choice of TypeScript
    | codegen tool on the consumer side (graphql-codegen is a recommendation , not a contract) ; per-query cost-limit overrides (the {cost_and_depth_limits} defaults are tuned at
    | the schema constructor , not at the call site) ; the {data-plane.catalog_entry} trait shape itself and the `pub mod catalog` discipline on mast-store and mast-inspect (owned
    | by data-plane v3) ; the workspace-private crates `mast-catalog-core` and `mast-catalog-macros` and their allowed import-edge enforcement (owned by build-topology v5 R9 and
    | R10)

Invariant I1.facet_only_at_schema [active]
  | every field on every object type in {schema_crate} satisfies {schema_field_per_facet} via the v4 pivot {schema_field_per_catalog_entry} ; because every
  | {data-plane.catalog_entry} body delegates to one or more named {data-plane.facet_method} calls per data-plane v3 data-plane invariant.facet_methods_back_catalog_entries ,
  | catalog-backed parity transitively guarantees facet-backed parity ; verified by invariant.parity_compile_enforced at compile time (catalog backing) and by {schema_lint_test} at
  | test time (argument shape)

Invariant I2.no_pagination [active]
  | every field argument across the schema satisfies {no_pagination_args} ; pagination-shaped arguments (first , last , limit , offset , after , before , page , pageSize , orderBy
  | , sortBy) are rejected by {schema_lint_test} ; the carve-outs {filter_inputs_permitted} and {traversal_args} are the ONLY exceptions , and both are bounded closed-set input
  | types

Invariant I3.resolver_completeness [active]
  | every field declared in the schema is populated by a non-trivial resolver per {resolver_completeness} ; returning empty defaults (the empty string , None , Vec::new() ,
  | Default::default()) for a populated-looking field is forbidden ; genuinely optional fields are declared Option<T> in code and T (without !) in SDL with documentation explaining
  | when the absence is meaningful ; enforced by the test at schema/tests/it/r_resolver_completeness.rs which fails the CI if any field on any object type returns an empty default
  | under the corpus fixture ; at v4 the test targets the `read` body of the underlying {data-plane.catalog_entry} impl , not a hand-written wrapper

Invariant I4.cost_limits_configured [active]
  | every constructed Schema configures concrete max_depth and max_complexity defaults per {cost_and_depth_limits} ; the limits apply to the HTTP-served execution path per
  | serve-daemon ; verified by the test at schema/tests/it/r_cost_and_depth_limits.rs

Invariant I5.cross_layer_visible [active]
  | per {cross_layer_fields} the Spec type exposes attachedComponents and the Component type exposes attachedFromSpecs as first-class fields ; the relationship is queryable from
  | both directions without requiring a separate query

Invariant I6.no_mutations [active]
  | the GraphQL schema MAY carry a Mutation root composed solely of the merge-mask write surface ({write_side_mask_types}) ; as of v6 the schema declares a MutationRoot with
  | patchSpec , patchBatch , patchMarch , and patchMtypes per presentation-layer R4 mutation_handler ; read-side query resolvers remain side-effect-free and data-plane
  | invariant.catalog_scope_reads_only is unaffected -- Mutation resolvers route through the Manager write pipeline , not the catalog read path ; the {write_side_mask_types} are a
  | deliberate carve-out from the read-side catalog-parity invariants I9 , I10 , and I11 per R15 parity_carve_out

Invariant I7.schema_is_published_contract [active]
  | the SDL string produced by the schema dump at {ts_codegen_target} is the only published shape contract for corpus-projected JSON ; consumers in any language that read corpus
  | data through the schema-governed surfaces depend on this SDL exclusively and on no per-subcommand JSON shape

Invariant I8.additive_only [active]
  | schema evolution is additive in the GraphQL sense per {additive_schema_evolution} ; adding object types , interfaces , unions , enums , and fields is permitted without bumping
  | this spec's version ; removing or renaming fields , narrowing field return types , or adding required arguments to existing fields are breaking changes and trigger a version
  | bump on this spec

Invariant I9.parity_compile_enforced [active]
  | every field on every object type in {schema_crate} comes from a {data-plane.catalog_entry} impl via {register_catalog_entries_macro} ; a new schema field without a
  | corresponding `CatalogEntry` impl in mast-store::catalog or mast-inspect::catalog (or in a future layer's catalog module) fails the build at compile time via the missing-trait
  | error from the SchemaField derive , and a new catalog entry that is omitted from the `register_catalog_entries!` registry list fails the build at compile time via the
  | missing-trait error in the macro expansion ; the enforcement is at `cargo build` time , NOT at CI test time , and the chain is documented in {parity_compile_enforced}

Invariant I10.schema_is_derived_shell [active]
  | the mast-schema crate carries no hand-written `async_graphql Object` impl blocks in steady state ; every resolver block is emitted by {register_catalog_entries_macro} from the
  | registry list of {data-plane.catalog_entry} impls ; the crate's source consists of the registry-list invocation , the QueryRoot and parent-type marker types , async-graphql
  | newtype wrappers for any type that needs a different name on the GraphQL side than the Rust side , and the cost-and-depth limit configuration on the Schema constructor --
  | nothing else ; a hand-written Object-attribute impl block in mast-schema is a violation that is caught by a per-file lint test under `schema/tests/` (a fixture test that greps
  | for the Object attribute and rejects matches) ; the carve-out for a one-line newtype wrapper that derives the async-graphql SimpleObject derive is permitted because that derive
  | is the GraphQL-side projection of a catalog entry's `GqlOutput` and is not a resolver ; a SECOND carve-out is permitted for THIN PASS-THROUGH resolver blocks whose body
  | delegates exactly to `<E as CatalogEntry>::read(corpus , parent , &args)` and applies only the projection helpers the macro itself would emit
  | (`.into_iter().map(Into::into).collect()` for Vec outputs , `.map(Into::into)` for Option outputs , identity for scalar outputs) -- this carve-out covers the seed-plus-args
  | field_shape variant under R9 (Query.traverse carries two arguments , one more than the macro's with_args form emits at v5) and any future field shape the macro cannot yet
  | mechanize ; each pass-through resolver MUST be documented inline with a one-paragraph note naming the specific macro limitation it bridges so the carve-out remains visible and
  | auditable ; the carve-out is bounded -- adding non-trivial logic (filtering , post-processing , additional facet calls) inside the pass-through resolver re-introduces the
  | violation

Invariant I11.catalog_registry_totality [active]
  | every `pub struct` in mast-store::catalog and mast-inspect::catalog appears in the `register_catalog_entries!` invocation at the mast-schema crate root ; enforced by an
  | internal/archtest test that walks the two module paths via the project's existing dep-graph scanner and the registry's generated `__CATALOG_ENTRIES` const slice and fails the
  | build if any item is missing from the registry list ; rationale -- invariant.parity_compile_enforced catches the wrong-DIRECTION omission (a registry entry without a catalog
  | impl) at compile time , and this archtest catches the OTHER direction (a catalog impl without a registry entry) at build-time test execution ; together the two cover both
  | directions of the parity bijection

Rule R1 [active $schema_crate]
  Given the mast-spec workspace before this spec lands
  Then a new workspace-private crate {schema_crate} is created at schema/ owning the GraphQL schema definition for the corpus projection layer
    MUST crate_path: the crate root is schema/Cargo.toml with the package name mast-schema and the library entry at schema/src/lib.rs
    MUST forbid_unsafe: the crate root carries forbid-unsafe-code and the prohibition is verified by internal/archtest/tests/forbid_unsafe.rs
    MUST allowed_deps:
      | the crate Cargo.toml declares only mast-store , mast-inspect , mast-internal-graph-core , mast-catalog-core , mast-catalog-macros , the workspace-shared serde , and the
      | third-party async-graphql crate ; no other third-party crate is permitted in v4
    MUST consumers:
      | the only intra-workspace consumers of mast-schema are mast-cli and the future mast-serve crate ; no crate under lang/ , under store/ , under lint/ , under inspect/ , under
      | index/ , or under internal/ MAY depend on mast-schema
    MUST archtest: BUILD.bazel gains a test schema_imports_required_edges that asserts the allowed and forbidden import edges per this rule

Rule R2 [active $schema_crate]
  Cites data-plane.R2
  Given the {schema_crate} is created
  Then the schema defines L7 GraphQL object types covering today's corpus-graph-unification L7 surface
    MUST spec_type:
      | the schema declares a Spec object type whose fields are id , title , status , archetype , version , filePath , rules , refs , targets , deps , defines , invariants ,
      | extends , importers , importees , citedBy , inbound , attachedComponents , and blockedBy per {cross_layer_fields}
    MUST blocked_by_semantics:
      | the blockedBy field on the Spec object type returns the transitive closure of `Depends on` and `extends` edges out of the spec , filtered to specs whose status is not
      | Active ; an empty list means every transitive dep and parent is Active and the spec is ready to be implemented ; the field is backed by a {data-plane.catalog_entry} impl
      | per {schema_field_per_catalog_entry} whose `Parent` is `SpecData` and whose `read` body delegates to a single named facet method on `&Corpus` that walks the unified
      | deps+extends adjacency once ; filtering by status happens at the facet boundary , not in the resolver or in the CLI client
    MUST rule_type: the schema declares a Rule object type whose fields are specId , ruleId , status , normativePrefix , chips , cites , and citedBy
    MUST define_type: the schema declares a Define object type whose fields are specId , key , value , and pos
    MUST invariant_type: the schema declares an Invariant object type whose fields are specId , key , value , and pos
    MUST every_field_catalog_backed:
      | every field on every L7 object type is backed by a {data-plane.catalog_entry} impl per {schema_field_per_catalog_entry} whose `Parent` associated type is `SpecData` for
      | fields on Spec , `RuleData` for fields on Rule , and analogous for Define and Invariant ; the field is emitted by {register_catalog_entries_macro} and the resolver body
      | delegates to `<E as CatalogEntry>::read(corpus , parent , &args)` with no additional logic
    MUST transitively_facet_backed:
      | every L7 field's underlying `CatalogEntry::read` body delegates to one or more named {data-plane.facet_method} calls on `&Corpus` per data-plane v3 data-plane
      | invariant.facet_methods_back_catalog_entries ; this is how the v4 catalog-backed parity satisfies the v3 facet-backed contract retained in {schema_field_per_facet}
    MUST every_field_arg_constrained:
      | every field argument satisfies {no_pagination_args} ; filter and traversal inputs are constrained by {filter_inputs_permitted} and {traversal_args} respectively ; verified
      | by {schema_lint_test}

Rule R3 [active $schema_crate]
  Given the {schema_crate} is created
  Then the schema defines L6 GraphQL object types covering the lang-march L6 surface from day one
    MUST component_type:
      | the schema declares a Component object type whose fields are domain , name , ports , filePath , outboundConnections , inboundConnections , edgeTypes , and attachedFromSpecs
      | per {cross_layer_fields}
    MUST connection_type: the schema declares a Connection object type whose fields are id , fromComponent , toComponent , edgeType , and filePath
    MUST domain_type: the schema declares a Domain object type whose fields are id and components per the lang-march surface
    MUST cross_layer_symmetric:
      | the {cross_layer_fields} pair Spec.attachedComponents and Component.attachedFromSpecs is queryable from both directions ; verified by a fixture-based unit test in
      | schema/tests/
    MUST every_field_catalog_backed:
      | every field on every L6 object type is backed by a {data-plane.catalog_entry} impl per {schema_field_per_catalog_entry} whose `Parent` associated type is `ComponentData`
      | for fields on Component , `ConnectionData` for fields on Connection , and `DomainData` for fields on Domain ; the field is emitted by {register_catalog_entries_macro} and
      | the resolver body delegates exactly to `<E as CatalogEntry>::read`
    MUST transitively_facet_backed:
      | every L6 field resolver's underlying `CatalogEntry::read` body delegates to a mast-store typed wrapper that projects from cross_layer_links and the L6 NodeKind and EdgeKind
      | variants per corpus-graph-unification R2 and R3

Rule R4 [active $schema_no_generic_args_test]
  Given the {schema_crate} schema is assembled at compile time
  When the schema-lint test {schema_lint_test} runs
  Then
    | it asserts no field anywhere in the schema accepts a cursor-style or offset-style pagination argument , while permitting scoped filter-input and traversal-input arguments per
    | {filter_inputs_permitted} and {traversal_args}
    MUST banned_argument_names:
      | the closed set of forbidden argument names is first , last , limit , offset , after , before , page , pageSize , orderBy , sortBy , and any name whose lowercase form
      | contains the substring cursor ; the test rejects any field whose argument list contains a name in this set
    MUST permitted_typed_identifiers:
      | the test enumerates the closed set of permitted typed-identifier argument types ; concretely SpecId , RuleRef , ComponentId , DomainId , and future layer identifier types ;
      | these are accepted on root-query fields and on entity-lookup fields
    MUST permitted_filter_input:
      | the test accepts a single FacetFilter input type per {filter_inputs_permitted} whose fields are exactly status , file , filePrefix , name , namePrefix , and kind ; the
      | input shape mirrors mast_store::FacetSel variants ; the test rejects any filter-input type with fields outside this closed set
    MUST permitted_traversal_input:
      | the test accepts a single TraversalArgs input type per {traversal_args} whose fields are exactly edge (an EdgeKind enum) , depth (an Int) , and direction (a Direction enum)
      | ; the test rejects any traversal-input type with fields outside this closed set
    MUST fails_on_where:
      | the test fails the CI if any field declares an argument named where or take or where_in or any keyword associated with predicate-shaped filtering not drawn from
      | {filter_inputs_permitted}
    MUST fails_on_predicate_callback:
      | the test fails the CI if any field accepts a JSON-encoded predicate or a serialized closure or any opaque-bytes argument that could carry a predicate
    MUST fails_on_edge_kind_set:
      | the test fails the CI if any non-traversal field accepts an EdgeKind list or NodeKind list as an argument ; EdgeKind appears ONLY inside TraversalArgs per {traversal_args}
      | ; per-edge-kind fields on entity types remain separate named fields , not a polymorphic argument

Rule R7 [active $schema_crate]
  Given the GraphQL schema is constructed at build time in {schema_crate}
  When the project releases a binary
  Then the schema is dumpable to a Schema Definition Language string consumed by downstream codegen
    MUST dump_subcommand:
      | a CLI subcommand mast internal schema-dump emits the schema SDL to stdout ; the subcommand lives under the hidden internal namespace per cli-api-contract because it is a
      | build-tool surface not a user-facing surface
    MUST stable_ordering:
      | the SDL output is deterministically ordered ; types are emitted in lexicographic order , fields within a type are emitted in declaration order , and the same schema
      | produces a byte-identical SDL across processes and Rust versions
    MUST documented_consumer:
      | the web-frontend spec is the documented downstream consumer of this SDL ; the codegen pipeline runs at web-frontend build time and produces TypeScript types ; this rule
      | does NOT mandate the codegen tool , only the SDL artifact
    MUST sdl_in_ci:
      | the CI gate lint-specs verifies that the SDL output is non-empty and parses as valid GraphQL SDL ; the gate is a smoke test that the schema-dump subcommand is wired

Rule R8 [active $schema_crate]
  Given the corpus-graph-unification non_exhaustive_carveout permits additive variant pairs for L5 infrastructure and L8 intent layers
  When a downstream layer spec adds a new NodeKind or EdgeKind variant pair under that carve-out
  Then the {schema_crate} schema extends additively per {additive_schema_evolution} without amending this spec
    MUST additive_catalog_entries:
      | a new layer's NodeKind variant lands together with one or more {data-plane.catalog_entry} impls in `mast-inspect::catalog` (or in the layer's own catalog module) covering
      | every field on the new GraphQL object type per {schema_field_per_catalog_entry}
    MUST additive_registry_lines:
      | the new catalog impls are added to the `register_catalog_entries!` invocation at the mast-schema crate root per {register_catalog_entries_macro} ; the macro expansion
      | produces the new GraphQL object type's the Object attribute impl block
    MUST additive_cross_layer_field:
      | a new layer's cross-layer reference to an adjacent layer lands as an additive field on both endpoints per the {cross_layer_fields} symmetric pattern , backed by a
      | {data-plane.catalog_entry} on each side
    MUST parity_chain_enforces:
      | the {parity_compile_enforced} chain fails the build if the new layer ships a `CatalogEntry` impl without registry membership or a registry entry without a `CatalogEntry`
      | impl ; the {invariant.catalog_registry_totality} archtest catches the impl-without-registry direction at test time and the missing-derive condition fails at compile time
    MUST no_version_bump:
      | adding object types , interfaces , unions , enums , and fields under this rule does NOT bump this spec's version per invariant.additive_only ; the change is recorded in the
      | downstream layer spec
    MUST breaking_change_triggers_bump:
      | removing a field , renaming a field , narrowing a field return type , or adding a required argument to an existing field is a breaking change in the GraphQL sense and
      | triggers a major-version amendment on this spec

Rule R9 [active $schema_crate]
  Given the schema needs to expose depth-bounded graph walks over the dependency , extends , citation , and connection edge sets
  When a resolver implements a traversal-shaped field
  Then
    | the field accepts a single TraversalArgs input per {traversal_args} carrying edge , depth , and direction , and the underlying {data-plane.catalog_entry} delegates the walk
    | to the corresponding mast-store traversal facet method
    MUST traversal_args_input:
      | the schema declares one TraversalArgs input type with exactly three fields -- edge (an EdgeKind enum with variants DependsOn , Extends , Cites , Connects) , depth (an Int
      | with no default -- absent means unbounded) , and direction (a Direction enum with variants In , Out , default Out) ; the input type is the `Args` associated type of the
      | Traverse {data-plane.catalog_entry} per data-plane v3 {data-plane.catalog_args_single_owned}
    MUST field_shape:
      | traversal-shaped fields take the shape <root>.traverse(<id>: <IdType>!, args: TraversalArgs!) -- concretely Query.traverse(spec: SpecId!, args: TraversalArgs!) for L7
      | deps/extends/cites walks and Component.connected(args: TraversalArgs!) for L6 connection walks ; the SINGLE-argument variant (for example Component.connected(args:
      | TraversalArgs!)) is emitted by {register_catalog_entries_macro} from a catalog entry whose `Parent` is the parent object type (for example `ComponentData`) ; the
      | SEED-PLUS-ARGS variant (Query.traverse(spec: SpecId!, args: TraversalArgs!)) carries two arguments -- a typed-identifier seed plus the TraversalArgs payload -- which the
      | register_catalog_entries_macro's with_args form does NOT emit at v5 ; the seed-plus-args variant is therefore implemented as a thin pass-through resolver under the
      | {invariant.schema_is_derived_shell} carve-out , delegating to `<Traverse as CatalogEntry>::read(corpus , &seed , &args)` with no additional logic where `Traverse` is the
      | catalog entry whose `Parent` is the seed type (`SpecId` for Query.traverse) ; a future macro phase that grows seed-plus-args emission MAY fold the hand-written pass-through
      | into the macro output without amending this rule
    MUST facet_delegation:
      | the {data-plane.catalog_entry} `read` body delegates to the corresponding mast-store facet -- importees_within / descendants_within for DependsOn/Extends , cites_outbound
      | and cites_inbound for Cites , connected_components for Connects ; the body does NOT walk adjacency lists in user space per data-plane v3 data-plane
      | invariant.facet_methods_back_catalog_entries
    MUST single_resolver_call:
      | a depth-N walk produces ONE catalog-entry read that returns the full Vec of reachable IDs , not N nested object selections ; this preserves the index efficiency of the
      | prebuilt adjacency maps in mast-store
    MUST carve_out_documented:
      | this rule is a deliberate carve-out from R4 for traversal-shaped fields per {traversal_args} ; the carve-out is closed -- non-traversal fields MUST NOT accept TraversalArgs
      | ; additionally , the seed-plus-args field_shape variant (Query.traverse) is a carve-out from {invariant.schema_is_derived_shell} ' s no-hand-written-resolver commitment
      | until {register_catalog_entries_macro} grows seed-plus-args emission -- the hand-written resolver MUST be a thin pass-through to `<Traverse as CatalogEntry>::read(corpus ,
      | &seed , &args)` with no additional logic ; the catalog entry remains the single source of truth for the walk per {schema_field_per_catalog_entry}

Rule R10 [active $schema_cost_limits_test]
  Given the schema is constructed at startup
  When the constructor assembles the async-graphql Schema instance
  Then it MUST install concrete cost-and-depth limit extensions per {cost_and_depth_limits} that apply to HTTP-served execution
    MUST max_depth_default:
      | the constructor installs async-graphql's MaxDepth extension with max_depth = 16 ; rationale -- 16 leaves headroom for the deepest realistic selection set
      | (Spec.rules.cites.targetRule.spec.attachedComponents.attachedFromSpecs.rules is depth 8) while rejecting accidental recursion
    MUST max_complexity_default:
      | the constructor installs async-graphql's MaxComplexity extension with max_complexity = 10_000 ; rationale -- 10_000 prevents accidental quadratic blowups from cross-product
      | queries against a corpus that grows past the bench-harness floor while permitting realistic UI queries that fan out across the rule / cite / target subgraph
    MUST applies_to_http: the serve-daemon HTTP execution path consumes the Schema instance per serve-daemon ; HTTP requests are subject to the configured limits
    MUST exceeds_limit_error:
      | a query that exceeds max_depth or max_complexity is rejected with a GraphQL error before resolver execution begins ; the error message names the limit and the offending
      | depth or complexity score
    MUST limits_tunable_at_constructor:
      | the limits are tunable via the Schema constructor (a Config struct or builder method) , NOT via per-query overrides or runtime flags ; tuning is a project-level decision ,
      | not a per-call decision
    MUST verified:
      | a test at schema/tests/it/r_cost_and_depth_limits.rs constructs the Schema , executes a query within the configured limits and asserts it passes , and executes a query
      | exceeding max_depth or max_complexity and asserts it is rejected with a GraphQL error before resolver execution begins

Rule R11 [active $archtest_dep_graph]
  Given the v4 pivot from {schema_field_per_facet} to {schema_field_per_catalog_entry} requires a mechanical guarantee that every catalog impl appears in the schema registry
  When `cargo test` runs
  Then
    | an internal/archtest test enforces invariant.catalog_registry_totality -- every `pub struct` in mast-store::catalog and mast-inspect::catalog is a member of the
    | `register_catalog_entries!` invocation
    MUST test_path:
      | the totality test lives at BUILD.bazel as a function named `catalog_registry_totality` (or a sibling file under internal/archtest/tests/) ; it is part of the existing
      | dep-graph archtest harness so it runs whenever the dep-graph tests run
    MUST module_walk:
      | the test enumerates `pub struct` declarations under the two module paths via the same syn-based source-file walker the dep-graph tests already use ; the walk is FLAT per
      | data-plane v3 catalog_module discipline -- no nested `pub mod` traversal is needed
    MUST registry_introspection:
      | the test reads the `__CATALOG_ENTRIES` const slice emitted by {register_catalog_entries_macro} at the mast-schema crate root ; the slice lists each entry's fully-qualified
      | Rust path as a string ; the test asserts the set of fully-qualified paths under the catalog modules is a SUBSET of the registry slice
    MUST failure_mode:
      | a `pub struct` in either module that lacks registry membership fails the test with a message naming the missing struct path and the suggested `register_catalog_entries!`
      | line to add
    MUST companion_compile_enforcement:
      | this archtest catches the impl-without-registry direction ; the registry-without-impl direction is caught at COMPILE time by the {parity_compile_enforced} chain , not by
      | this test ; together the two cover both directions per {invariant.parity_compile_enforced} and {invariant.catalog_registry_totality}

Rule R12 [active $schema_crate]
  Given the v4 pivot promotes {register_catalog_entries_macro} and the SchemaField derive as the parity-enforcing build-time constructs
  Then the chain {parity_compile_enforced} guarantees that every schema field is catalog-backed and every catalog impl appears in the schema registry , both at `cargo build` time
    MUST derive_trait_bound:
      | the SchemaField derive from mast-catalog-macros expands to a trait impl bounded on `CatalogEntry` ; a struct in mast-store::catalog or mast-inspect::catalog that lacks an
      | `impl CatalogEntry for X` block fails the derive expansion with a compile error naming the missing trait
    MUST registry_trait_bound:
      | the {register_catalog_entries_macro} expansion contains a `T: SchemaField` bound (or a where-clause equivalent) for each listed entry ; an entry that is missing the the
      | SchemaField derive fails the macro expansion with a compile error naming the missing trait
    MUST build_time_not_ci:
      | both errors surface at `cargo build` time on every contributor's machine and on every PR CI build ; the enforcement is NOT a runtime test , NOT a `cargo test` gate , and
      | NOT a `mast lint` gate ; the chain is part of `cargo check`
    MUST single_args_type:
      | the {register_catalog_entries_macro} expansion references one `Args` associated type per entry per data-plane v3 {data-plane.catalog_args_single_owned} ; a future split
      | into RustArgs / GqlArgs would break the macro expansion because the SchemaField derive references the single `Args` associated type
    MUST documented_failure_modes:
      | the four failure modes are (1) catalog impl without the SchemaField derive , which fails at the derive site , (2) schema field without a catalog impl , which fails at the
      | registry-list line , (3) catalog impl without registry membership , which fails at the {invariant.catalog_registry_totality} archtest , and (4) registry entry whose path
      | does not resolve , which fails at the macro expansion site ; the macro emits diagnostic spans pointing to the relevant lines for each mode

Rule R13 [active $store_lib $inspect_lib]
  Given the v4 pivot requires every today-and-future-expected schema field to land as a {data-plane.catalog_entry}
  Then the catalog modules `mast-store::catalog` and `mast-inspect::catalog` ship the entries enumerated by this rule before the parity gate can be honored
    MUST traverse_entry:
      | a `pub struct Traverse` in `mast-store::catalog` whose `Parent` is `SpecId` (the seed spec ID , per R9's seed+args carve-out) , `Args` is `TraversalArgs` per R9 , `Output`
      | is `Vec<String>` carrying polymorphic content (spec IDs for DependsOn/Extends , rule references like `<spec>.R<n>` for Cites) , and `GqlOutput` is the same `Vec<String>`
      | shape per `Query.traverse`'s honest projection ; this entry backs the v3 R9 `Query.traverse` field
    MUST facet_filter_entry:
      | a family of `pub struct` entries in `mast-store::catalog` (for example `ListSpecs` , `ListRules` , `ListDefines`) whose `Args` is `FacetFilter` per R4
      | {permitted_filter_input} ; each entry's `read` body delegates to the corresponding facet method's filter-aware variant on `Corpus`
    MUST inbound_entry:
      | a `pub struct Inbound` in `mast-inspect::catalog` whose `Parent` is `SpecData` and whose `Output` is the inbound projection (Depended on by / Extended by / Shares targets /
      | Referenced by / Cited by) ; this entry backs the Spec.inbound field added to R2 spec_type
    MUST edge_types_entry:
      | a `pub struct EdgeTypes` in `mast-store::catalog` whose `Parent` is `ComponentData` and whose `Output` is the edge-type list governing a component's outbound and inbound
      | connections ; this entry backs the Component.edgeTypes field added to R3 component_type
    MUST attached_components_entry:
      | a `pub struct AttachedComponents` in `mast-store::catalog` whose `Parent` is `SpecData` and whose `Output` is `Vec<ComponentData>` projected from cross_layer_links per
      | corpus-graph-unification ; this entry backs the Spec.attachedComponents field per {cross_layer_fields}
    MUST attached_from_specs_entry:
      | a `pub struct AttachedFromSpecs` in `mast-store::catalog` whose `Parent` is `ComponentData` and whose `Output` is `Vec<SpecData>` projected from cross_layer_links ; this
      | entry backs the Component.attachedFromSpecs field per {cross_layer_fields}
    MUST every_entry_in_registry:
      | every entry above appears in the `register_catalog_entries!` invocation at the mast-schema crate root ; failure to register any entry trips
      | {invariant.catalog_registry_totality} at the archtest from R11 ; failure to derive `SchemaField` on any entry trips {parity_compile_enforced} at compile time

Rule R14 [pending]
  Given the cli-schema-client spec lands and the CLI consumes the schema for every list/describe read path
  Then
    | projection-schema surfaces the additional GraphQL fields, input filters, and root resolvers the CLI bridge needs to render byte-identical output, all under the existing
    | invariant.additive_only commitment
    MUST scalar_counts_on_l7:
      | the L7 object types gain scalar count fields read from the existing SpecData / RuleData payload -- Spec.ruleCount (Int!) / Spec.refCount (Int!) / Spec.targetCount (Int!)
      | and Rule.constraintCount (Int!) -- so CLI list rendering does not pay a second round-trip per row ; each field's resolver projects the matching usize on the wrapped *Data
      | record per resolver_completeness ; values are catalog-backed because the *Data records are populated by the catalog ingestion path
    MUST l6_field_widening:
      | the L6 object types gain the fields the existing ComponentData / DomainData payload carries -- Component.componentType (String) / Component.extends (String) /
      | Component.exposes ([String!]!) and Domain.componentCount (Int!) / Domain.edgeCount (Int!) -- closing the gap between the .march source and the GraphQL projection
    MUST facet_filter_widening:
      | the shared FacetFilter input gains spec (String) and search (String) optional fields ; spec restricts entity kinds indexed by spec_id (rules / refs / targets / deps /
      | invariants / extends / cites) and is silently ignored by listSpecs ; search routes to the corresponding Corpus::search_* facet method (specs / rules / refs / targets /
      | defines / invariants) and is silently ignored where no search index exists (deps / extends / cites) ; each unsupported variant remains silently-ignored per the
      | unknown_id_safe convention rather than raising a schema error
    MUST list_resolver_family:
      | QueryRootFacetFiltered grows the six remaining listX resolvers needed for parity with the CLI list surface -- listRefs / listTargets / listDeps / listInvariants /
      | listExtends / listCites -- each accepting a FacetFilter input and delegating to the matching ListX catalog entry in mast-store::catalog ; the hand-written carve-out from
      | invariant.schema_is_derived_shell documented for listSpecs / listRules / listDefines extends to the new resolvers under the same with_args_shared deferral
    MUST root_edge_types:
      | a Query.edgeTypes ([EdgeType!]!) root field is added on QueryRootListCatalog and is backed by the new mast_store::catalog::EdgeTypesRoot catalog entry ; this surfaces the
      | project-wide L6 edge-type vocabulary (mirroring the per-component edgeTypes field) so the CLI's mast list edge-types subcommand can route through the schema
    MUST pending_lightweight_retired:
      | the lightweight mast_inspect::catalog::Pending entry (Output = Vec<PendingRule>) is retired because the CLI's mast list pending consumer now routes through pendingRules /
      | PendingHydrated via the bridge ; PendingHydrated::read inlines the former Pending body ; if a future consumer needs the lightweight (spec_id, rule_id) projection it lands
      | together with a matching Query.pending GraphQL field per invariant.catalog_registry_totality
    success.cli_text_byte_parity:
      | mast list specs / rules / refs / targets / deps / extends / defines / invariants / components / connections / domains / edge-types and mast describe stats / cited-by /
      | inbound and mast graph (Extends / Deps / Cites) and mast list pending all emit text output byte-identical to the pre-bridge call paths against the project's own specs/
      | corpus

Rule R15.write_types_join_drift_gate [pending]
  Given the ADR-015 merge-mask write surface and the ADR-016 unified in-process GraphQL surface land per docs/unified-write-dispatch-plan.md
  Then the {write_side_mask_types} JOIN the {committed_schema_drift_gate} and are carved out from the read-side catalog-parity invariants
    MUST join_drift_gate:
      | the merge-mask PatchInput , the FieldUpdate input objects , and the MutationResult / Finding output types are published GraphQL types whose shape is governed by the
      | {committed_schema_drift_gate} exactly like the read types ; the committed schema.graphql snapshot grows to include them and the CI gate fails on any drift
    MUST parity_carve_out:
      | the {write_side_mask_types} are a deliberate carve-out from invariants I9 , I10 , and I11 -- they are NOT corpus projections and have no catalog-entry backing . they are
      | generated from the maskable_field! registry (build-topology write_args_single_owned) , so the read-side compile-time catalog-parity chain does NOT govern them
    MUST mutation_root_admitted:
      | the I6 no_mutations invariant has been flipped (P7-T2) to admit the MutationRoot composed solely of the merge-mask write surface ; the Boundary out-clause that previously
      | excluded mutations from the schema has been updated accordingly ; the MutationRoot with patchSpec , patchBatch , patchMarch , and patchMtypes is the as-built SDL state
    MUST schema_regen_deferred:
      | regenerating the committed schema.graphql to add the write types is deferred to the Phase 2 / Phase 7 implementation window when the Mutation resolvers exist ; this rule
      | records the contract WITHOUT regenerating the snapshot , so the drift-gate stays green until the types are coded
