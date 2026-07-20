spec: presentation-layer
title: Presentation layer collapse: unified GraphQL surface for reads and manager pipeline for writes
status: active
version: 5

uses { component:Dispatch, component:List, component:Describe, component:Graph, component:Spec, component:SpecPatch } from cli
uses { component:ServeDaemon, component:GraphQLResolver, component:ProjectionSchema } from serve-web
uses { component:Corpus } from store
uses { component:ManagerCore, component:ManagerApply } from manager
uses { component:CorpusHandle } from persist

References
  $manager_apply @file=manager/src/apply.rs#apply
  $manager_repo @file=manager/src/lib.rs#Repository
  $transact_method @file=persist/src/transact.rs#CorpusRepo
  $corpus_handle @file=persist/src/live.rs#CorpusHandle
  $schema_root @file=schema/read/src/query.rs#QueryRoot
  $schema_lib @file=schema/src/lib.rs#CorpusSchema
  $gov_types @file=schema/read/src/gov.rs#DomainGovernance
  $write_pipeline @file=manager/core/src/pipeline.rs#pipeline_tail
  $query_dispatch @file=cli/src/query.rs
  $inspect_dispatch @file=cli/src/inspect.rs

Targets
  $cli_dispatch @file=cli/src/lib.rs#dispatch
  $serve_handler @file=serve/src/handler.rs#graphql_post
  $serve_entry @file=serve/src/lib.rs#run

Depends on
  projection-schema >= 5
  serve-daemon >= 2
  cli-api-contract >= 2
  spec-access >= 1
  manager-layer >= 1
  manager-transact >= 1
  persist-layer >= 1
  data-plane >= 3
  build-topology >= 9
  op-core >= 1
  lang-format >= 1

Define
  presentation_surface:
    | the architectural commitment that CLI and GraphQL are both presentation layers over the same read and write pipelines ; neither surface contains domain logic ; reads route
    | through the projection-schema GraphQL surface and writes route through the manager apply envelope
  canonical_round_trip:
    | the parity guarantee that establishes the on-disk spec text as the sole source of truth ; the .mspec , .march , and .mtypes files on disk are canonical and every other
    | representation is derived from them ; the SpecFile AST is the only round-trippable structured form of that text because the lang parser and the lang formatter are mutual
    | inverses at the canonical level (lang-format invariant.idempotent) , so parsing a canonical file and re-formatting it reproduces the same bytes ; this parity is why every
    | {entry_adapter} edits an AST and the {write_pipeline_tail} re-emits canonical text rather than mutating a projection , and why the {patch_adapter} may source its starting
    | text from the in-memory corpus formatted text and trust it as a known-good AST ; the in-memory Corpus records and indices and the persist snapshot are read-only projections
    | rebuilt from canonical text after every write (the manager mutation_codec rebuild per manager-layer R25) and are never a write target nor a source of persisted bytes
  read_dispatch:
    | the mechanism by which every CLI read subcommand (list , describe , graph , spec read) executes against the projection-schema GraphQL query layer in-process via execute_sync
    | ; per ADR-009-A1 the pure in-process mast binary executes every read in-process through the shared catalog layer -- there is no --endpoint flag and no daemon-dispatch arm ,
    | so reads never leave the client process ; networked GraphQL reads are served by the separate mast-server binary over its HTTP /graphql route , not by the mast client
  write_pipeline_tail:
    | the shared function that accepts a parsed SpecFile AST , validates it via per-file lint , formats it canonically , and persists it via transact ; this tail is invariant
    | across all mutation types and is owned by the manager crate
  entry_adapter:
    | one of three typed entry points that produce a SpecFile AST for the {write_pipeline_tail} ; the adapters are {text_adapter} for full replacement content , {patch_adapter} for
    | typed AST deltas , and {scaffold_adapter} for new spec creation
  text_adapter:
    | the entry adapter that accepts raw text , parses it via the lang parser to produce a SpecFile , and passes the AST to {write_pipeline_tail} ; used by spec write and context
    | import
  patch_adapter:
    | the entry adapter that sources the existing spec from the in-memory corpus formatted text (not from disk) , parses it to recover the SpecFile AST , applies a typed Patch
    | delta to produce a modified SpecFile , and passes it to {write_pipeline_tail} ; sourcing from the corpus avoids disk I/O and guarantees a known-good starting AST because the
    | formatted text was produced by a prior successful parse-and-format cycle ; the Patch is a closed sum over addressable AST constructs per spec-access R8
  scaffold_adapter: the entry adapter that synthesizes a SpecFile from header arguments (id , title , status , kind) and passes it to {write_pipeline_tail} ; used by spec create
  mutation_surface:
    | the GraphQL mutation endpoint on the serve daemon that accepts create , write , patch , and delete operations ; the HTTP handler establishes the ambient Context via op-core
    | scope before calling OpDispatcher submit ; the dispatcher captures the context automatically
  governance_query_fix:
    | the redesign of the GraphQL governance surface to fix the misnamed domainGovernance field and add per-domain governance queries that match the CLI describe governance output
  external_change:
    | a file modification that occurs outside any mast pipeline (git pull , editor save , manual file change) ; external changes do not flow through the write pipeline ; the corpus
    | is reconciled via the serve daemon hot-reload poll

Boundary
  in:
    | the {presentation_surface} commitment that CLI and GraphQL are thin callers of shared pipelines ; the {canonical_round_trip} parity guarantee that fixes the on-disk text as
    | the source of truth and the SpecFile AST as the only round-trippable write model ; the {read_dispatch} mechanism executing every read in-process (ADR-009-A1 removed the
    | daemon-dispatch / --endpoint read path from the mast client) ; the {write_pipeline_tail} and three {entry_adapter} shapes for writes ; the {mutation_surface} on the serve
    | daemon ; the {governance_query_fix} for the GraphQL governance surface ; the dependency graph amendments (serve gains manager) and boundary invariants (schema never imports
    | manager or lint)
  out:
    | the projection-schema GraphQL type definitions which are owned by projection-schema ; the manager validation envelope (org policies , evolution constraints , business rules)
    | which is owned by manager-layer ; the transactional atomicity (Mutex , rollback , version counter) which is owned by manager-transact ; the persistence layer internals (redb
    | , SharedCache , hot-reload poll) which are owned by persist-layer ; the lint validators which are owned by lint-per-file and lint-linker-verify ; the parser and formatter
    | which are owned by lang-parser and lang-format ; the spec CRUD CLI surface (flags , exit codes) which is owned by cli-api-contract and spec-access

Compliance mast-governance
  certified: yes

Invariant I1.one_pipeline [active]
  | every spec-mutating operation flows through exactly one {write_pipeline_tail} regardless of whether it originates from the CLI or a GraphQL mutation ; there is no second write
  | path

Invariant I2.schema_read_only [active]
  the mast-schema crate carries no mutation resolvers and no dependency on the manager or lint crates ; mutation resolution happens in the serve crate which depends on manager

Invariant I3.no_lint_in_presentation [active]
  | neither cli nor serve calls lint or parse directly for write operations ; all write validation is composed inside the manager crate and reaches the transaction via callbacks
  | per manager-transact

Invariant I4.daemon_parity [retired]
  | retired at v3 by ADR-009-A1 ; the daemon-parity obligation is moot because the mast client no longer has a daemon-dispatch read path -- every read executes in-process , so
  | there is no second transport to keep byte-identical

Invariant I5.source_of_truth [active]
  | the on-disk .mspec , .march , and .mtypes text is the canonical source of truth and the SpecFile AST is its only round-trippable representation per {canonical_round_trip} ;
  | every spec-mutating operation , whether it originates from a CLI subcommand or a GraphQL mutation , persists ONLY by producing a SpecFile AST through one of the three
  | {entry_adapter} shapes and running the {write_pipeline_tail} ; a surface MAY preview a mutation by editing the AST in place and running the full pipeline with the manager
  | DryRun seam (manager-layer R26) to accept or reject before any bytes land ; no surface persists by mutating the Corpus or the persist snapshot and no surface emits canonical
  | bytes by serializing the cross-spec projection ; derived projections are rebuilt from the canonical text after the write per data-plane invariant.no_writeback and
  | invariant.one_pipeline

Rule R1.daemon-dispatch-completion [retired $query_dispatch $inspect_dispatch]
  Given the mast client formerly required a GraphQL daemon-dispatch arm for every read subcommand
  Then the daemon-dispatch-completion obligation is retired by ADR-009-A1
    MUST retired_in_process_only:
      | every CLI read subcommand executes in-process against the projection-schema GraphQL query layer via execute_sync ; the --endpoint flag and the per-subcommand
      | daemon-dispatch arms are removed from the mast client , so there is no daemon read path whose coverage must be completed -- networked reads are served by the separate
      | mast-server binary

Rule R2 [active $schema_root $gov_types]
  Given the GraphQL governance surface has a misnamed domainGovernance field that accepts a constitution ID via a specId argument
  Then the governance GraphQL types and resolvers MUST be redesigned to match the CLI describe governance output
    MUST per_domain_query:
      | a new GraphQL field accepts a domain ID and returns the domain governance configuration including march file , roots , enforced constitutions with per-tier compliance
      | breakdown , unenforced active constitutions , and governed spec count
    MUST constitution_enrichment: the Constitution GraphQL type gains title (String!) and version (Int!) fields sourced from the underlying SpecData
    MUST governance_for_query:
      | a new GraphQL field accepts a file path and returns the governing domain with its enforced constitutions and rule ranges , matching the CLI describe governance-for output
    MUST rename_or_replace:
      | the existing domainGovernance(specId) field is either renamed to reflect its actual semantics (compliance summary for a constitution) or replaced by the per-domain query

Rule R3 [active $write_pipeline]
  Given the manager crate owns the apply envelope and the CLI currently implements the write pipeline in cli/src/spec.rs
  Then the {write_pipeline_tail} MUST be owned by the manager crate and the CLI MUST become a thin adapter
    MUST pipeline_in_manager: the manager crate exposes functions for write , create , patch , and delete that compose the {entry_adapter} and {write_pipeline_tail} internally
    MUST cli_thin_adapter:
      | cli/src/spec.rs run_spec_write , run_spec_create , run_spec_patch , and run_spec_delete become thin adapters that parse CLI arguments and call the corresponding manager
      | function
    MUST no_lint_in_cli_writes:
      | cli/src/spec.rs MUST NOT call lint , parse , or format directly for write operations ; all validation and formatting is composed inside the manager pipeline per
      | invariant.no_lint_in_presentation
    MUST writepipeline_retired: the WritePipeline typestate in cli/src/spec.rs is retired ; its logic moves into the manager crate pipeline functions
    success.cli_delegates: `mast spec write my-spec` calls manager write_spec internally and produces the same file output as the current WritePipeline path

Rule R4 [amended $serve_handler $serve_entry $manager_apply]
  Given the serve daemon is read-only per serve-daemon invariant.read_only
  Then the daemon MUST gain a {mutation_surface} that routes writes through manager apply while preserving all validation guarantees
    MUST serve_depends_on_manager: serve gains a dependency on the manager crate per build-topology ; this edge is anticipated by manager-layer R21
    MUST mutation_handler:
      | the daemon accepts GraphQL mutation operations (createSpec , writeSpec , patchSpec , deleteSpec) alongside existing query operations ; per ADR-015 the patchSpec handler
      | takes the merge-mask PatchInput (the selector specId + baseFingerprint and the tri-state FieldUpdate mask , spec-access R8 merge_mask_wire_shape) , NOT a oneof of discrete
      | ops , plus a dryRun argument
    MUST mutation_result_shape:
      | every mutation handler returns the structured MutationResult { findings , formattedPreview , baseFingerprint } (ADR-014 D4) ; findings are typed { code , severity , line ,
      | col , message , entry } not flattened strings , so an agent localizes a fault to its entry ; baseFingerprint is returned on a COMMITTED write (not only on dryRun) , so the
      | loop chains read -> write -> write ; a dryRun call returns formattedPreview (the exact bytes the merge would land , including any status auto-flip) and the would-be
      | baseFingerprint , without committing
    MUST mutations_through_manager:
      | every mutation handler calls the corresponding manager function ; the serve crate never calls lint , parse , or format directly per invariant.no_lint_in_presentation
    MUST corpus_swap_immediate:
      | after a successful mutation , the in-memory corpus is swapped immediately via CorpusHandle so subsequent GraphQL queries reflect the change without waiting for hot-reload
      | poll
    MUST serve_daemon_amendment:
      | serve-daemon v2 replaces invariant.read_only with invariant.writes_through_manager ; the daemon writes to disk only through manager apply which preserves the transactional
      | atomicity guarantees of manager-transact
    MUST graphql_mutation_root:
      | mutations are GraphQL Mutation operations on the /graphql endpoint , not a separate REST surface ; the MutationRoot type lives in the serve crate so it can depend on
      | manager for resolution while the schema crate stays manager-free per invariant.schema_read_only

Rule R5 [amended $write_pipeline]
  Given the write pipeline has one shared tail and three entry adapters
  Then the pipeline MUST accept a SpecFile AST as its core input and the three {entry_adapter} shapes MUST be the only entry points
    MUST ast_core:
      | the {write_pipeline_tail} accepts a SpecFile , validates via per-file lint , formats canonically , and persists via transact ; the function signature is independent of how
      | the AST was produced
    MUST text_entry: the {text_adapter} parses raw text to SpecFile and passes it to the tail ; used by spec write and context import
    MUST patch_entry:
      | the {patch_adapter} sources the existing spec from the in-memory corpus formatted text , parses it to recover the AST , applies a typed Patch , and passes the result to the
      | tail ; sourcing from the corpus rather than re-reading from disk avoids external-change races within the critical section and guarantees a clean starting AST
    MUST scaffold_entry: the {scaffold_adapter} synthesizes a SpecFile from header arguments and passes it to the tail ; used by spec create
    MUST no_fourth_adapter: no operation produces a SpecFile by any path other than these three ; adding a new mutation shape extends one of the existing adapters or the Patch enum
    MUST intra_entity_is_one_mask:
      | per ADR-015 D7 , multiple coherent edits to ONE entity are not a batch -- they are a single merge-mask applied through the patch adapter in one transact , so intra-entity
      | batching dissolves into one mask and needs no fourth adapter
    MUST cross_entity_batch_only:
      | the only residual batch surface is CROSS-entity -- e.g. create a component in domain A and the feature spec that uses it -- which needs a batch envelope evaluated against
      | the end-state ; if such a patchBatch is added it composes the existing adapters within one transact and is NOT a fourth adapter

Rule R6 [active $corpus_handle]
  Given external changes (git pull , editor save) modify spec files outside any mast pipeline
  Then {external_change} reconciliation MUST NOT flow through the write pipeline
    MUST no_pipeline_for_external: external file changes are detected and reloaded , not validated through the write pipeline ; the write pipeline is for intentional mutations only
    MUST sync_reconciles:
      | the serve daemon's re-derive/reconcile path re-parses the corpus from disk and snapshots to the redb store without running per-file lint as a gate ; lint issues surface as
      | warnings but do not block the reconcile
    MUST hot_reload_detects: the serve daemon hot-reload poll detects database snapshot changes from sync and swaps the corpus without restarting
    MUST lint_check_validates:
      | mast lint check is the validation step for external changes ; it is a separate operation from the write pipeline and is invoked explicitly by the user or CI

Rule R7 [active $schema_lib]
  Given the serve daemon gains a manager dependency for mutations
  Then the dependency graph MUST preserve all existing layer boundaries
    MUST schema_no_manager: the mast-schema crate MUST NOT depend on the manager crate ; mutation types are defined in schema as GraphQL types but resolution happens in serve
    MUST schema_no_lint: the mast-schema crate MUST NOT depend on any lint crate ; the schema is a read-only projection layer
    MUST persist_no_lint: the persist crate MUST NOT depend on any lint crate per persist-layer and manager-transact invariants ; validation reaches the transaction via callbacks
    MUST serve_manager_edge: the serve crate gains mast-manager as an allowed dependency ; build-topology is amended to include this edge
    MUST no_cycles: the new edges do not introduce cycles in the workspace import graph per build-topology invariant.acyclic_graph

Rule R8.bare-repo-no-daemon [retired $cli_dispatch]
  Given a query command (`mast list` , `mast describe` , `mast graph` , `mast spec read`) runs on a repo with no reachable mast.toml
  Then the bare-repo-no-daemon guard is retired by ADR-009-A1
    MUST retired_no_daemon_path:
      | the mast client no longer auto-starts or dispatches to a daemon for reads , so there is no auto-start to suppress on a bare repo ; every read runs in-process and surfaces
      | the in-process config error directly -- the prior `--endpoint auto` short-circuit guard is obsolete because the `--endpoint` flag itself is removed
