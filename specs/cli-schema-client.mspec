spec: cli-schema-client
title: CLI GraphQL bridge spec -- superseded; schema_bridge.rs deleted, CLI now calls Corpus facets directly
status: retired
version: 1
archetype: feature

uses { component:Dispatch, component:Cmd, component:List, component:Describe, component:Spec } from cli
uses { component:ProjectionSchema } from serve-web
uses { component:Corpus } from store

Depends on
  projection-schema >= 5
  data-plane >= 3
  cli-api-contract >= 2
  build-topology >= 5

Exports
  cli_is_graphql_client
  schema_bridge_module
  serde_at_boundary_only
  catalog_neutrality
  schema_carries_filters
  one_schema_per_process
  in_process_no_http

Define
  cli_is_graphql_client:
    | the architectural commitment that the `mast` CLI's read subcommands (`mast list <kind>` , `mast describe <kind>` , `mast spec read` , `mast graph`) are thin GraphQL clients
    | over the in-process mast-schema ; every read query is expressed as a GraphQL query string , dispatched via mast_schema::execute_sync_with_vars against a Schema built once per
    | process by mast_schema::build_schema , and the JSON response is projected to the CLI's text output via the {schema_bridge_module} ; the CLI does NOT call `<E as
    | CatalogEntry>::read` directly for any read-shaped subcommand , because doing so bypasses the GraphQL filter/projection layer that is the published shape contract per
    | projection-schema invariant.schema_is_published_contract
  schema_bridge_module:
    | the workspace-private module that owned the in-process Schema construction , the GraphQL query dispatch , and the JSON-to-Rust deserialization ; this module has been deleted
    | -- the CLI now calls Corpus facet methods and mast_inspect projections directly
  serde_at_boundary_only:
    | the constraint that serde and async-graphql types appear in cli/ ONLY within the schema_bridge_module ; per-subcommand bodies under cli/src/query.rs , cli/src/inspect.rs ,
    | and cli/src/spec.rs MUST NOT use serde_json::Value , serde::Deserialize , async_graphql::* , or any GraphQL-shaped type ; rendering paths under cli/src/text_row.rs render
    | typed Rust values produced by the bridge ; this isolation makes the bridge module the single audit point for wire-shape changes
  catalog_neutrality:
    | the discipline that catalog entries in mast-store::catalog and mast-inspect::catalog declare Args types that mirror the GraphQL InputObject surface (status , file ,
    | filePrefix , name , namePrefix , kind , typed seeds , depth , direction) and NOT the CLI flag surface (--search-as-substring-over-multiple-fields , --spec , --json-output) ;
    | if a CLI subcommand needs a filter that the GraphQL schema does not yet expose , the answer is to extend the GraphQL filter input (and the catalog Args it backs) , NOT to
    | bypass the schema with a direct catalog call ; the catalog is the implementation , the GraphQL schema is the API
  schema_carries_filters:
    | the corollary to {catalog_neutrality} that every filter , projection , and traversal argument the CLI accepts is expressed as a GraphQL field argument (FacetFilter ,
    | SpecsArgs , TraversalArgs , or a typed-id seed) ; adding a new CLI filter is a two-step process -- first extend the GraphQL schema (and its backing catalog Args) , then
    | update the bridge to forward the new arg ; the inverse change (CLI flag without schema arg) is FORBIDDEN under this spec
  one_schema_per_process:
    | the requirement that build_schema is invoked exactly once per CLI process , and the resulting Schema is reused across every subcommand body within that process ; the
    | rationale is that async-graphql Schema construction parses every InputObject / OutputObject macro expansion and resolves cross-type references , which is non-trivial cost ;
    | amortizing the cost over multiple subcommands within a process is required for the perf-floor harness to remain green
  in_process_no_http:
    | the explicit commitment that the CLI does NOT shell out to `mast serve` , does NOT open an HTTP connection , and does NOT depend on any network IO for read subcommands ; the
    | schema is executed in-process via mast_schema::execute_sync_with_vars which polls the resolver future to completion synchronously per the schema/src/lib.rs::block_on contract
    | ; the CLI's startup cost is bounded by the in-process Schema construction , not by network latency

Boundary
  in:
    | the {cli_is_graphql_client} architectural commitment that the CLI read surface is a GraphQL client ; the {schema_bridge_module} that owned Schema construction , GraphQL
    | dispatch , and JSON deserialization ; the {serde_at_boundary_only} isolation that keeps serde and async-graphql types out of per-subcommand bodies ; the {catalog_neutrality}
    | discipline forbidding CLI-flag-shaped Args on catalog entries ; the {schema_carries_filters} corollary that every CLI filter has a corresponding GraphQL field argument ; the
    | {one_schema_per_process} amortization rule ; the {in_process_no_http} commitment that read subcommands stay in-process
  out:
    | the GraphQL HTTP transport (owned by serve-daemon) ; the GraphQL schema itself (owned by projection-schema) ; the catalog trait shape and `pub mod catalog` discipline (owned
    | by data-plane v3 R21) ; the CLI write subcommands (mast spec write , patch , create , delete , mast init , mast lint fmt --write , mast context import / onboard) which stay
    | on the existing typed-AST pipeline per spec-access R8 ; the lint check / lint ci subcommands which are computed analyses , not corpus reads ; the mast loop subsystem which is
    | event-stream-shaped ; the choice of GraphQL query syntax (string literal vs query-builder vs typed query) which is an implementation detail of the bridge module ; the
    | data-plane R22 cli_consumes_catalog_entry rule which is SUPERSEDED for new code by THIS spec's {cli_is_graphql_client} commitment -- existing catalog entries continue to
    | exist as the schema's backing implementation , but new CLI subcommands MUST route through the schema

Invariant I1.no_direct_catalog_calls_in_cli [active]
  | per {cli_is_graphql_client} no file under cli/src/ outside the schema_bridge_module contains a `<* as CatalogEntry>::read` call ; the existing direct-catalog call sites in
  | cli/src/inspect.rs (Pending) , cli/src/query.rs (Traverse , the L6 connects walk) , and cli/src/spec.rs (Inbound) are MIGRATED to schema queries as part of THIS spec's
  | implementation ; an archtest enforces the constraint by greping the cli/src tree (excluding the schema_bridge_module) for `CatalogEntry::read` and failing the build on any
  | match

Invariant I2.no_async_graphql_outside_bridge [active]
  | per {serde_at_boundary_only} no file under cli/src/ outside the schema_bridge_module imports any type from the `async_graphql` crate root or its submodules ; an archtest
  | enforces the constraint by greping for `use async_graphql` , `async_graphql::` , and bare async-graphql derive macros in cli/src/ files other than schema_bridge.rs

Invariant I3.no_serde_json_value_outside_bridge [active]
  | per {serde_at_boundary_only} the JSON-typed types `serde_json::Value` , `serde_json::Map` , and the `serde::Deserialize` derive are used in cli/src/ ONLY within the
  | schema_bridge_module ; existing `serde_json::json!` macro use in CLI dispatch paths for constructing API request bodies (not parsing responses) is permitted because no `Value`
  | is round-tripped back to the caller

Invariant I4.catalog_args_mirror_graphql [active]
  | per {catalog_neutrality} every catalog Args struct in mast-store::catalog and mast-inspect::catalog has a corresponding GraphQL InputObject in mast-schema with field-by-field
  | parity (modulo case style and the schema-side OutputType wrappers) ; an Args field that is NOT exposed as a GraphQL argument MUST be either added to the schema OR removed from
  | the Args struct ; the parity is verified by reading the mast-schema crate's `register_catalog_entries!` invocations and the hand-written FacetFilter and is enforced by the
  | existing projection-schema invariant.parity_compile_enforced chain at compile time

Invariant I5.schema_built_once_per_process [active]
  | per {one_schema_per_process} the CLI dispatcher constructs the schema at most once per process and threads it through subcommand bodies ; an archtest counts `build_schema` call
  | sites under cli/src/ and asserts that exactly one is reachable from cli/src/lib.rs::dispatch (the one inside the schema_bridge_module's constructor)

Rule R1 [retired]
  Given
    | the existing CLI read surface routes through direct calls to `<E as CatalogEntry>::read` per data-plane v3 R22 and through `Corpus` facet methods per the pre-catalog code
    | paths
  Then this spec amends the architecture so the CLI read surface routes through the GraphQL schema via mast_schema::execute_sync_with_vars per {cli_is_graphql_client}
    MUST schema_is_read_api:
      | every CLI read subcommand under cli/src/query.rs , cli/src/inspect.rs (the describe and list paths) , and cli/src/spec.rs::run_spec_read constructs a GraphQL query string ,
      | dispatches it via the schema_bridge_module , and renders the deserialized response
    MUST data_plane_r22_superseded:
      | data-plane v3 R22 cli_consumes_catalog_entry is SUPERSEDED for new code by THIS rule ; existing direct-catalog call sites are migrated to schema queries as part of THIS
      | spec's implementation
    MUST schema_completeness_gates_migration:
      | a CLI subcommand can land its schema-routed implementation only after the corresponding GraphQL field exists in projection-schema ; if a filter or query shape is missing ,
      | the implementation order is (1) extend the GraphQL schema (2) regenerate the schema SDL fixture (3) update the bridge to use the new field
    MUST migration_completion_archtest:
      | invariant.no_direct_catalog_calls_in_cli is enforced by an archtest under internal/archtest/tests/dep_graph.rs (or a sibling test file) that greps cli/src/ excluding the
      | schema_bridge_module for `as CatalogEntry>::read` and fails the build on any match ; the test lands in the SAME PR as the migration completion , not before , because
      | partial migration would fail the test prematurely

Rule R2 [retired]
  Given the CLI bridge module needs to construct a GraphQL Schema , dispatch queries , and deserialize the JSON response into Rust values
  Then a new workspace-private module owns the in-process Schema lifecycle , the GraphQL dispatch , and the deserialization
    MUST module_path:
      | the module lives at cli/src/schema_bridge.rs ; the module is `pub(crate)` and is consumed by cli/src/query.rs , cli/src/inspect.rs , and cli/src/spec.rs::run_spec_read ;
      | the module is NOT re-exported from cli/src/lib.rs (it is an internal implementation detail)
    MUST schema_construction:
      | the module exposes a `fn build() -> CliSchema` or equivalent constructor that wraps `mast_schema::build_schema` ; the constructed `CliSchema` is reused across every
      | subcommand body within a process per {one_schema_per_process}
    MUST query_dispatch:
      | the module exposes typed functions for every CLI read subcommand ; each function constructs the GraphQL query string , dispatches via execute_sync_with_vars , deserializes
      | the response into the matching Data struct via serde_json::from_value , and returns the typed Vec
    MUST error_surface:
      | the module exposes a `BridgeError` enum capturing (1) GraphQL execution errors (syntax , validation , depth/complexity violations) and (2) JSON deserialization failures ;
      | both are reported to stderr in the canonical CLI error format and exit with the cli-api-contract R7 internal-error code
    MUST no_panic_on_resolver_pending:
      | per the schema/src/lib.rs::block_on contract , `Poll::Pending` from a resolver indicates a bug ; the bridge surfaces this as a `BridgeError::ResolverPending` rather than a
      | panic , so the CLI exits with the internal-error code instead of aborting
    MUST request_body_construction:
      | GraphQL query strings are constructed by hand in this module (no external query builder) ; field selection sets are inlined as string literals to keep the queries grep-able
      | and the dependency surface small ; query variables are passed via `async_graphql::Variables` for typed values (filter inputs , depth , direction) so the bridge does not
      | stringify them

Rule R3 [retired]
  Given the catalog layer in mast-store::catalog and mast-inspect::catalog has historically grown CLI-flag-shaped Args fields (a recurrent temptation when migrating a CLI subcommand)
  Then this spec forbids CLI-shaped Args on catalog entries per {catalog_neutrality}
    MUST args_mirror_graphql:
      | every Args field on every catalog entry corresponds to a field on the matching GraphQL InputObject ; an Args field without a GraphQL counterpart MUST be either added to the
      | schema InputObject (and consumed via the schema) or removed from the catalog
    MUST no_cli_shape_in_catalog:
      | catalog Args MUST NOT carry fields whose names mirror CLI flag spelling -- specifically `_search` (substring across implementation-defined columns) , `_spec` (when the
      | entry already has a typed seed via Parent) , or `_json` (the wire shape is GraphQL JSON , not CLI JSON) ; this list is descriptive , not exhaustive -- the principle is that
      | the catalog Args type is the GraphQL InputObject's Rust mirror , not the CLI's argv mirror
    MUST extension_path:
      | when the CLI needs a filter the schema does not yet expose , the implementation order is (1) extend the catalog Args (2) extend the GraphQL InputObject (3) regenerate the
      | schema SDL fixture (4) update the bridge ; reversing this order (adding the field to the catalog but skipping the schema) is FORBIDDEN by
      | {invariant.catalog_args_mirror_graphql}

Rule R4 [retired]
  Given the CLI's existing rendering layer at cli/src/text_row.rs implements TextRow on the Rust Data types directly
  Then the bridge module deserializes JSON responses into the same Rust Data types so the existing TextRow impls are reused without rewrite
    MUST data_type_deserialization:
      | the bridge deserializes GraphQL JSON responses into the existing Vec<SpecData> , Vec<RuleData> , Vec<RefData> , Vec<TargetData> , etc. via serde_json::from_value ; if a
      | Data type lacks the `serde::Deserialize` derive , the derive is added in the SAME commit as the bridge function that needs it ; serde_byte_parity (the byte-identical wire
      | shape commitment from data-plane v3) is preserved by reusing the `#[serde(skip)]` markers on the producer side -- the bridge sees only the fields the GraphQL projection
      | chose to expose
    MUST field_selection_alignment:
      | each bridge function's GraphQL query field selection MUST be a SUPERSET of the fields the TextRow impl reads ; a query that omits a field the renderer touches surfaces a
      | `BridgeError::MissingField` at execution time
    MUST no_handwritten_json_walking:
      | the bridge MUST NOT walk `serde_json::Value` by hand to extract fields ; every extraction is via `serde_json::from_value::<TargetType>` ; this preserves a single
      | deserialization audit point per Data type
