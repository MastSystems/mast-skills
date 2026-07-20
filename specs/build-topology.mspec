spec: build-topology
title: Package dependency topology: who may import whom in the mast toolchain
status: active
version: 14

uses { component:Token, component:Lexer, component:Ast, component:Parser, component:Format, component:Debug, component:Testutil, component:LayerDispatch } from lang
uses { component:Check, component:PerFileLint, component:Linker, component:LinkerVerify, component:DepGraph, component:Schema } from lint
uses { component:Corpus, component:Catalog } from store
uses { component:Scope, component:Catalog } from inspect
uses { component:Dispatch, component:Cmd, component:Lint } from cli
uses { component:Discover } from index
uses { component:MastTomlLoader } from config
uses { component:Archtest, component:Utils, component:GraphCore, component:CatalogCore, component:CatalogMacros, component:EntityCore } from internal
uses { component:ManagerApply, component:ManagerCore } from manager

References
  $cargo_toml @file=Cargo.toml
  $lang_token @file=lang/token/src/lib.rs
  $lang_lexer @file=lang/lexer/src/lib.rs
  $lang_ast @file=lang/ast/src/lib.rs
  $lang_parser @file=lang/parser/src/lib.rs
  $lang_format @file=lang/format/src/lib.rs
  $lang_debug @file=lang/debug/src/lib.rs
  $lang_testutil @file=lang/testutil/src/lib.rs
  $index_pkg @file=index/src/lib.rs
  $lint_lint @file=lint/src/lib.rs
  $lint_linker @file=lint/src/lib.rs
  $lint_graph @file=lint/src/lib.rs
  $lint_check @file=lint/src/lib.rs
  $cli_lint @file=cli/src/lint.rs
  $cmd_main @file=cmd/mast/src/main.rs
  $cmd_server_main @file=cmd/mast-server/src/main.rs
  $lsp_pkg @file=lsp/src/lib.rs
  $lint_types @file=lint/export/src/lib.rs
  $manager_pkg @file=manager/src/lib.rs
  $catalog_core_pkg @file=internal/catalog-core/src/lib.rs
  $catalog_macros_pkg @file=internal/catalog-macros/src/lib.rs

Targets
  $dep_topology_checker @file=cli/tests/it/dep_topology.rs

Depends on
  lang-token >= 1
  lang-lexer >= 1
  lang-ast >= 1
  lang-parser >= 1
  lang-format >= 1
  lang-testutil >= 1
  debug >= 1
  index-discovery >= 1
  sig >= 2
  lint-per-file >= 1
  lint-linker-phases >= 1
  lint-linker-graph >= 1
  lint-check >= 1
  cli-command-tree >= 1
  cli-ci >= 1
  cli-fmt >= 1
  cli-debug >= 1
  cmd-mast-entrypoint >= 1
  lang-sci >= 1
  ci-gates >= 1

Define
  stdlib:
    | any item from the Rust standard distribution rooted at core, alloc, or std, for example std::path, std::fs, std::io, std::collections, std::process, and core::fmt -- these
    | are always-available and not listed as Cargo dependencies
  clap_lib:
    | the external crate clap, workspace-shared via workspace.dependencies in the root Cargo.toml with the derive feature, used to build the CLI command tree on the cmd/mast and
    | cli crates
  lang_tree:
    | the set of workspace crates rooted at lang/, namely mast-lang-token, mast-lang-lexer, mast-lang-ast, mast-lang-parser, mast-lang-format, mast-lang-debug, mast-lang-testutil,
    | and mast-lang-layer-dispatch ; the layer-dispatch crate is the L6/L5/L7 file-kind dispatch shim introduced by lang-march that maps a path extension to {file_kind} and
    | delegates to the unified parser entry point
  index_tree: the single workspace crate mast-index at index/
  lint_tree: the workspace crates rooted at lint/, namely mast-lint, mast-lint-export, and mast-lint-schema
  internal_tree:
    | the set of workspace-private crates rooted at internal/ , namely mast-internal-archtest , mast-internal-utils , mast-internal-graph-core , mast-internal-entity-core ,
    | mast-internal-onboarding-core , mast-catalog-core , and mast-catalog-macros ; these are domain-neutral infrastructure crates providing shared traits and vocabulary that
    | multiple domains implement against ; they are NOT export crates per the {export_crate_convention} -- they sit below all domains rather than projecting a single domain's
    | shared types ; the graph-core crate is introduced by corpus-graph-unification and owns the typed-graph Node/Edge ADT consumed exclusively by mast-store ; the catalog-core and
    | catalog-macros crates are introduced by this spec at v5 and own the CatalogEntry trait and its companion derive plus registry macro per data-plane v3 and projection-schema v4
    | ; lang/ , cli/ , and cmd/mast crates MUST NOT depend on mast-internal-graph-core , mast-catalog-core , or mast-catalog-macros
  export_crate_convention:
    | the workspace convention for decoupling shared data shapes from domain behavior ; when a domain crate at foo/ owns types that foreign-domain crates need without pulling in
    | the domain's behavior, those types are extracted into a nested export sub-crate at foo/export/ named mast-foo-export ; the export crate MUST contain only data shapes
    | (structs, enums, type aliases, phase markers, and the inherent methods needed to construct and query them such as Display, FromStr, Serialize, and phase-transition
    | constructors) and MUST NOT contain validation, analysis, filesystem, or IO logic ; the export crate's dependencies MUST be minimal (leaf AST types, serde, and domain-private
    | schema crates only) and MUST NOT include the owning crate or any crate that depends on the owning crate ; the owning crate re-exports the export crate's public surface
    | wholesale via pub use so downstream consumers that already depend on the owning crate need no new dependency ; foreign-domain consumers that must not depend on the owning
    | crate take a direct dependency on the export crate instead ; each export crate has a closed importer set enforced by internal/archtest/tests/it/dep_graph.rs ; the
    | {internal_tree} crates are a separate convention for domain-neutral infrastructure and are NOT export crates ; mast-lint-export at lint/export/ is the reference
    | implementation introduced at v8
  cli_tree: the single workspace crate mast-cli at cli/
  cmd_tree: the single workspace crate named mast at cmd/mast/ which declares the published binary entry
  executor_tree:
    | the single workspace crate mast-executor at executor/ which hosts the in-process GraphQL executor (run_in_process and the corpus-free run_in_process_stateless entry points)
    | and quarantines the engine -- mast-schema , mast-manager-core , mast-lang-format , mast-lint , mast-store -- behind the dyn Fn execution seam ; it is scoped-visible to the
    | cmd/mast binary ONLY , so the heavy engine crates reach the mast binary through this crate and NOT through {cli_tree}
  leaf_package: a crate whose non-test source files import only items from {stdlib} and have no other internal workspace crate or external crates.io dependency
  allowed_cli_imports:
    | the internal crates mast-cli may depend on: mast-lint, mast-inspect, mast-store, mast-lang-parser, mast-lang-debug, mast-lang-ast, mast-lang-layer-dispatch, mast-index,
    | mast-config, mast-internal-utils, mast-internal-onboarding-core, and mast-bench, plus {stdlib} and {clap_lib} ; per ADR-009-A1 the cli library links neither mast-manager-core
    | nor mast-lang-format -- writes route through the in-process GraphQL mask (mast-schema-write) and AST formatting through the formatSpecAst/formatRuleAst resolvers (via
    | mast-inspect) , so the engine crates live in {executor_tree} , reached by the binary not the cli library ; the mast-cli crate is a pure in-process library and MUST NOT depend
    | on the third-party graphql_client crate -- the daemon-dispatch HTTP transport and the --endpoint flag are removed per ADR-009-A1 (presentation-layer v3 read_dispatch executes
    | every read in-process)
  allowed_lint_imports:
    | the set of crates the mast-lint crate may depend on, namely the internal crates mast-lang-ast, mast-lang-parser, mast-index, mast-lint-schema, mast-config, mast-lint-export,
    | and mast-internal-utils, plus {stdlib} and the third-party crates serde, thiserror, aho-corasick, blake3, and toml
  allowed_lint_types_imports:
    | the set of crates the mast-lint-export crate may depend on , namely mast-lang-ast , mast-lint-schema , and the workspace-shared serde crate , plus {stdlib} ; it MUST NOT
    | depend on mast-lint , mast-store , mast-inspect , mast-index , mast-config , mast-lang-parser , or mast-lang-format
  allowed_lint_types_importers:
    | the set of intra-workspace crates that MAY import mast-lint-export ; v1 : mast-lint , mast-store , and mast-inspect ; v14 additive amendment : mast-manager and
    | mast-manager-core (per manager-layer allowed_manager_imports) and mast-store-export (the store export crate) also MAY import it ; no crate under lang/ , cli/ , cmd/mast/ ,
    | serve/ , schema/ , persist/ , index/ , config/ , or any other internal/ crate beyond the named consumers MAY depend on mast-lint-export
  allowed_graph_core_imports:
    | the set of crates the mast-internal-graph-core crate may depend on , namely mast-lang-ast (used only to re-export the ast Pos type via pub use mast_lang_ast::Pos per the
    | {pos_reexport_carveout}) and {stdlib} , plus the workspace-shared serde for derive-driven Serialize impls on payload structs ; no other internal crate and no other
    | third-party crate are permitted
  allowed_layer_dispatch_imports:
    | the set of crates the mast-lang-layer-dispatch crate may depend on , namely sibling lang crates mast-lang-lexer , mast-lang-parser , and mast-lang-ast , plus {stdlib} ; no
    | third-party crate is permitted and no non-lang internal crate is permitted
  allowed_graph_core_importers:
    | the set of intra-workspace crates that MAY import mast-internal-graph-core ; v1 : mast-store only ; v13 additive amendment : mast-schema-export and mast-schema-read (post
    | P2-T1/T2 crate split) and mast-store-export also MAY import it ; mast-lint , mast-inspect , mast-cli , the cmd/mast crate , and every crate under lang/ MUST NOT depend on
    | mast-internal-graph-core
  allowed_layer_dispatch_importers:
    | the set of intra-workspace crates that MAY import mast-lang-layer-dispatch , namely mast-cli ONLY in v1 ; future allowed importers are added by explicit amendment to this
    | spec ; mast-lint , mast-inspect , the cmd/mast crate , and every sibling lang crate MUST NOT depend on mast-lang-layer-dispatch ; the dependency-topology fitness function in
    | cli/tests/it/dep_topology.rs enforces this closed importer allowlist
  catalog_core_crate:
    | a new workspace-private crate at internal/catalog-core/ named mast-catalog-core that owns the CatalogEntry trait introduced by data-plane v3 and its companion helper for
    | running a root-parent entry against a Corpus and an Args value ; mirrors the zero-third-party-deps posture of mast-store -- the crate root carries forbid-unsafe-code per the
    | workspace-wide invariant verified by internal/archtest/tests/forbid_unsafe.rs ; the crate is the single source of truth for the read-side trait shape that mast-store and
    | mast-inspect implement and that mast-schema-read consumes through the registry macro (the read-side catalog registry, repointed from mast-schema at v13 per {schema_tree})
  catalog_macros_crate:
    | a new workspace-private proc-macro crate at internal/catalog-macros/ named mast-catalog-macros that provides the derive SchemaField marker derive (bounded on CatalogEntry so
    | missing the trait impl is a compile error) and the register_catalog_entries macro consumed at the mast-schema-read crate root (repointed from mast-schema at v13 per
    | {schema_tree}) to emit async_graphql Object impl blocks for QueryRoot and each parent type ; depends on the standard proc-macro toolkit syn , quote , and proc-macro2
    | workspace-shared via workspace.dependencies ; no other third-party crate is permitted and no intra-workspace crate is permitted as a dependency (the crate emits tokens only
    | -- it does not call into mast-catalog-core , mast-store , or mast-inspect)
  allowed_catalog_core_imports:
    | the set of crates the mast-catalog-core crate may depend on , namely {stdlib} only ; no intra-workspace crate and no third-party crate are permitted ; this mirrors the
    | zero-third-party-deps posture of mast-store per data-plane invariant.zero_deps and is enforced by internal/archtest/tests/dep_graph.rs at the
    | catalog_core_imports_required_edges test added by this spec
  allowed_catalog_macros_imports:
    | the set of crates the mast-catalog-macros crate may depend on , namely the workspace-shared proc-macro toolkit syn , quote , and proc-macro2 plus {stdlib} ; no
    | intra-workspace crate is permitted and no other third-party crate is permitted ; enforced by internal/archtest/tests/dep_graph.rs at the catalog_macros_imports_required_edges
    | test added by this spec
  allowed_catalog_core_importers:
    | the set of intra-workspace crates that MAY import mast-catalog-core , namely mast-store , mast-inspect , and mast-schema-read (repointed at v13 from mast-schema ; the
    | read-side catalog registry moves into the read sub-crate per {schema_tree} , and the facade reaches CatalogEntry transitively through read , not by a direct edge) ; no crate
    | under cli/ , under lang/ , under lint/ , under index/ , under internal/ (other than the three named consumers) , under cmd/mast , and under config/ MAY depend on
    | mast-catalog-core ; enforced by internal/archtest/tests/dep_graph.rs at the catalog_core_imports_required_edges test
  allowed_catalog_macros_importers:
    | the set of intra-workspace crates that MAY import mast-catalog-macros , namely mast-store , mast-inspect , and mast-schema-read (repointed at v13 from mast-schema in lockstep
    | with {allowed_catalog_core_importers} -- the register_catalog_entries macro is consumed at the read crate root) ; the same forbidden set as {allowed_catalog_core_importers}
    | applies ; enforced by internal/archtest/tests/dep_graph.rs at the catalog_macros_imports_required_edges test
  schema_tree:
    | the four crates the v12 single mast-schema crate at schema/ splits into at v13 per ADR-015 and ADR-016 : mast-schema-export (the shared GraphQL vocabulary -- scalars such as
    | Lifecycle , Direction , EdgeKind , SourcePos , FacetFilter plus the MutationResult envelope and the typed Finding ; no heavy backing) , mast-schema-read (QueryRoot plus the
    | read resolvers and the register_catalog_entries registry over the Corpus ; the read half of ADR-013 CQRS) , mast-schema-write (MutationRoot plus the merge-mask PatchInput ,
    | FieldUpdate , MaskField , and maskable_field! surface ; the write half) , and the mast-schema facade (which re-exports the three sub-crates wholesale and assembles the
    | async_graphql Schema so existing consumers -- mast-cli , mast-serve , the cmd/mast binary -- keep importing mast-schema unchanged with no new edge) ; the split makes the
    | read/write asymmetry structural , not a module convention -- a read crate cannot reach the manager and a write crate cannot reach the Corpus projection
  allowed_schema_read_imports:
    | the set of crates the mast-schema-read crate may depend on , namely mast-schema-export , mast-store , mast-inspect , mast-catalog-core , mast-catalog-macros ,
    | mast-internal-convert , and mast-internal-graph-core , plus {stdlib} and the workspace-shared third-party crates async-graphql , serde , and serde_json ; the read crate MUST
    | NOT depend on mast-manager-core , mast-manager , or mast-serve -- it carries no manager edge , which is what makes the ADR-013 CQRS read/write separation structural
  allowed_schema_write_imports:
    | the set of crates the mast-schema-write crate may depend on , namely mast-schema-export and mast-manager-core , plus {stdlib} and the workspace-shared third-party crates
    | async-graphql , serde , and serde_json ; the write-to-manager-core edge is the ONLY manager edge in the {schema_tree} (the write resolvers reach parse_single_rule ,
    | Patch::HeaderSet::apply , and maybe_flip_spec_status through it) ; the write crate MUST NOT depend on mast-schema-read , so it cannot reach the Corpus projection ; the edge
    | adds no heavy crate to the mast binary because mast-manager-core is in cmd/mast's closure via {executor_tree} (the mast-executor crate) , NOT via mast-cli (which no longer
    | carries a manager edge after ADR-009-A1)
  schema_no_manager:
    | the v13 restatement of the schema-no-manager rule under the {schema_tree} split : the read crate MUST NOT depend on the manager (no mast-manager-core edge) ; the write crate
    | MAY depend on mast-manager-core (the sole manager edge in the tree , supplying parse and apply primitives to the mask resolvers) ; and the facade composes the two halves ,
    | re-exporting read , write , and export so consumers see a single crate ; this supersedes the v12-era convention (carried in presentation-layer) that the undivided mast-schema
    | crate depended on no manager and all resolution happened in serve -- the write resolvers now live in the write crate , not serve
  pos_reexport_carveout:
    | the architectural carve-out that lets mast-internal-graph-core re-export the ast Pos type via pub use mast_lang_ast::Pos so that mast-store consumes Pos through
    | mast-internal-graph-core and does NOT take a direct dependency edge on mast-lang-ast ; introduced by corpus-graph-unification and recorded here because the build-topology
    | import-edge enforcer must permit the graph-core to lang-ast edge while continuing to forbid a direct mast-store to mast-lang-ast edge ; mast-store's transitive closure
    | includes mast-lang-ast solely through this re-export
  forbidden_lint_to_format: the constraint that no source file in the {lint_tree} imports mast-lang-format
  forbidden_lib_to_cli: the constraint that no source file in the {lang_tree}, {index_tree}, or {lint_tree} imports the mast-cli or cmd/mast crates
  store_lang_ast_ingestion_edge:
    | the constraint that mast-store's direct dependency edge to mast-lang-ast is narrowly scoped to ingestion-time inputs and identity types ; the permitted symbols are SpecFile
    | and RuleSegment (the parse-tree inputs to from_specs) , the helper functions file_ref_path and is_core_header_key used during ingestion , and the identity newtypes SpecId ,
    | RuleId , and Lifecycle that flow through payload data structs ; the ast Pos type continues to reach mast-store through {pos_reexport_carveout} on mast-internal-graph-core ,
    | not through this direct edge ; the v3 ban on a store-to-ast edge is replaced by this v4 carve-out that names the narrow ingestion-only scope per corpus-graph-unification v2
    | R12 pos_reexport_admitted
  acyclic: the property that the import graph among internal workspace crates contains no directed cycle
  workspace_package_name:
    | the package name mast declared by the package name field in cmd/mast/Cargo.toml that becomes the published binary, with library crates following the mast-area or
    | mast-area-sub convention recorded in package name across each member Cargo.toml
  lsp_tree: the single workspace crate mast-lsp at lsp/ introduced at v7 by lsp-adapter to host the synchronous LSP server entry point per lsp-adapter R7 stdio_transport
  allowed_lsp_imports:
    | the set of crates the mast-lsp crate may depend on, namely the internal crate mast-lint and {stdlib}, plus the third-party crates lsp-server (rust-analyzer's synchronous
    | JSON-RPC transport per lsp-adapter R7 stdio_transport), lsp-types, serde, serde_json, and thiserror ; tokio MUST NOT appear in this set per lsp-adapter
    | invariant.synchronous_transport
  allowed_lsp_importers:
    | the set of intra-workspace crates that MAY import mast-lsp, namely the {cmd_server_tree} mast-server crate which wires the mast-lsp run entry into the mast-server lsp
    | subcommand per serve-daemon R2 and build-topology R14 (re-homed off cmd/mast by ADR-009-A1) ; no crate under lang/, lint/, cli/, store/, inspect/, schema/, serve/, internal/,
    | index/, config/, or the cmd/mast binary MAY depend on mast-lsp -- the heavy lsp-server + lsp-types transport stack stays linked only at the mast-server binary level
  cmd_server_tree:
    | the single workspace crate named mast-server at cmd/mast-server/ introduced by ADR-009-A1 as the second published binary ; it hosts the serve and lsp subcommands and links
    | the daemon (mast-serve : async-graphql + axum + tokio) and LSP (mast-lsp : lsp-server + lsp-types) transport stacks ; it imports only {stdlib} , {clap_lib} , mast-serve , and
    | mast-lsp and MUST NOT depend on mast-cli or any core library crate (mast-lint , mast-store , mast-inspect , mast-index , mast-config , or any lang crate) , keeping it a pure
    | networked / LSP daemon with no in-process corpus verbs
  server_consumers:
    | the bazel package-group declared in the root BUILD.bazel that names the crates permitted to depend on the mast-server transport stacks (mast-serve and mast-lsp) , namely
    | //cmd/mast-server only ; the group explicitly EXCLUDES //cli so the pure in-process mast binary can never re-acquire the daemon or LSP stacks ; a forbidden dep edge into
    | mast-serve or mast-lsp from outside server_consumers fails at bazel build analysis time , mirroring the cli_consumers / lint_consumers / store_consumers groups
  manager_tree:
    | the single workspace crate mast-manager at manager/ introduced by manager-layer ; it sits at the same architectural level as {cli_tree} and mast-serve as a direct consumer of
    | lint and persist , and provides the Repository access-control struct , the Manager trait , the apply free function , and evolution constraints ; the crate is NOT a library
    | imported by lang/ , store/ , lint/ , inspect/ , index/ , internal/ , or persist/
  allowed_manager_imports:
    | the set of internal and third-party crates the mast-manager crate may depend on , namely mast-lang-ast , mast-lang-parser , mast-lint , mast-lint-export , mast-persist ,
    | mast-store , plus {stdlib} and the workspace-shared third-party crates thiserror and tokio ; no other intra-workspace crate is permitted
  allowed_manager_importers:
    | the set of intra-workspace crates that MAY import mast-manager , namely mast-cli and the cmd/mast crate ; no crate under lang/ , lint/ , store/ , inspect/ , index/ ,
    | internal/ , or persist/ MAY depend on mast-manager ; archtest enforces this closed allowlist via internal/archtest/tests/it/dep_graph.rs at the manager_imports_required_edges
    | , manager_no_upward_edges , and manager_not_imported_by_lang_or_data_plane_tree tests added by manager-layer

Boundary
  in:
    | the allowed import relationships among internal workspace crates, the import constraints for lang crates and for index, the cli and cmd/mast layering, the prohibition on lint
    | importing lang/format, the {pos_reexport_carveout} that permits mast-internal-graph-core to depend on mast-lang-ast solely for the Pos re-export, the matching
    | {store_lang_ast_ingestion_edge} carve-out that admits mast-store's narrow direct edge to mast-lang-ast for ingestion-time inputs and identity types, the introduction of
    | mast-internal-graph-core as a workspace-private crate with allowed importers restricted to mast-store, the introduction of mast-lang-layer-dispatch under the lang_tree with
    | allowed importers restricted to mast-cli, the {export_crate_convention} formalized at v9 with mast-lint-export at lint/export as the reference implementation and allowed
    | importers restricted to mast-lint mast-store and mast-inspect so mast-store does not depend on mast-lint validation logic, the v5 introduction of the workspace-private crates
    | {catalog_core_crate} and {catalog_macros_crate} under internal/ with allowed importers restricted to {allowed_catalog_core_importers} and {allowed_catalog_macros_importers}
    | respectively , the v6 acknowledgement of the narrow mast-lang-lexer to mast-lang-ast dependency edge introduced by the AsciiBuffer refined-newtype per corpus-encoding R1 (the
    | edge was always structurally permitted by R2's sibling-crate rule and is now made explicit by a positive archtest assertion), the v10 introduction of the {manager_tree} crate
    | at manager/ sitting at the same architectural level as cli and serve with allowed importers restricted to {allowed_manager_importers} and allowed imports restricted to
    | {allowed_manager_imports}, and the overall acyclic constraint
  out:
    | the exact ordering of use statements within a single file, stylistic grouping of std and third-party use blocks, the presence or absence of specific internal function calls,
    | and file-level contents owned by per-crate specs ; the contents of the typed-graph Node/Edge ADT itself which are owned by corpus-graph-unification ; the contents of the
    | layer-dispatch shim itself and the file-kind dispatch semantics which are owned by lang-march ; the shape of the {catalog_entry} trait itself and the catalog-module
    | discipline on consumers , which are owned by data-plane v3 ; the registry-macro semantics and the parity enforcement chain , which are owned by projection-schema v4

Invariant I1.no_cli_imports [active]
  no internal workspace crate imports mast-cli or the cmd/mast crate

Invariant I2.acyclic_graph [active]
  the import graph among internal workspace crates is {acyclic}

Invariant I3.graph_core_importers [active]
  | mast-internal-graph-core is imported only by crates listed in {allowed_graph_core_importers} ; mast-store reaches the ast Pos type through {pos_reexport_carveout} on
  | mast-internal-graph-core , and reaches the ingestion-time AST types and identity newtypes through its own narrow direct edge admitted by {store_lang_ast_ingestion_edge}

Invariant I4.layer_dispatch_importers [active]
  mast-lang-layer-dispatch is imported only by crates listed in {allowed_layer_dispatch_importers}

Invariant I5.lint_export_importers [active]
  mast-lint-export is imported only by crates listed in {allowed_lint_types_importers} ; mast-store MUST NOT depend on mast-lint

Invariant I6.catalog_core_zero_third_party_deps [active]
  | the mast-catalog-core crate declares no third-party dependencies in its Cargo.toml ; the {allowed_catalog_core_imports} set is exactly {stdlib} and no intra-workspace crate ;
  | this mirrors data-plane invariant.zero_deps for mast-store and is verified by internal/archtest/tests/dep_graph.rs at the catalog_core_imports_required_edges test

Invariant I7.catalog_crate_importers_closed [active]
  | mast-catalog-core is imported only by crates listed in {allowed_catalog_core_importers} and mast-catalog-macros is imported only by crates listed in
  | {allowed_catalog_macros_importers} ; the closed allow-lists are enforced by internal/archtest/tests/dep_graph.rs at the two named tests catalog_core_imports_required_edges and
  | catalog_macros_imports_required_edges

Invariant I8.export_crate_shapes_only [active]
  | every export sub-crate introduced under the {export_crate_convention} contains only data shapes and their inherent methods ; it MUST NOT contain validation functions, linker
  | passes, filesystem walkers, IO entry points, or any behavior that belongs to the owning domain crate ; the owning crate re-exports the export crate wholesale so consumers of
  | the owning crate see no change ; the export crate's dependency closure MUST NOT include the owning crate

Invariant I9.manager_importers_closed [active]
  | mast-manager is imported only by crates listed in {allowed_manager_importers} ; no crate under lang/ , lint/ , store/ , inspect/ , index/ , internal/ , or persist/ MAY depend
  | on mast-manager ; enforced by internal/archtest/tests/it/dep_graph.rs at the manager_not_imported_by_lang_or_data_plane_tree test added by manager-layer

Rule R1 [active $cargo_toml]
  Given the workspace manifest Cargo.toml at the repository root
  Then the workspace table lists every member crate and the cmd/mast member declares its package name as the {workspace_package_name} with a matching binary entry of the same name
    imports.allowed: the workspace manifest declares only workspace members, workspace.package metadata, and workspace.dependencies entries
    stable_path: downstream cargo install and binary distribution depend on the cmd/mast crate continuing to publish the binary named mast

Rule R2 [amended $lang_token $lang_lexer $lang_ast $lang_parser $lang_format $lang_debug $lang_testutil $dep_topology_checker]
  Given any source file in a crate inside the {lang_tree}
  Then
    | the crate imports only {stdlib}, sibling crates inside {lang_tree}, and the workspace-shared serde (used by mast-lang-ast) and thiserror (used by mast-lang-ast and
    | mast-lang-parser)
    imports.allowed:
      | {stdlib}, sibling crates inside {lang_tree}, and the workspace-shared serde and thiserror ; mast-lang-layer-dispatch in particular imports only the crates listed in
      | {allowed_layer_dispatch_imports}
    imports.forbidden:
      | mast-lint, mast-lint-schema, mast-cli, the cmd/mast crate, mast-index, mast-internal-graph-core, mast-catalog-core, mast-catalog-macros, and any third-party crate other
      | than serde and thiserror
    testutil_embed: mast-lang-testutil may use std::include_str and std::include_bytes from {stdlib} to ship fixtures
    layer_dispatch_membership:
      | mast-lang-layer-dispatch is a member of the {lang_tree} ; its allowed imports are {allowed_layer_dispatch_imports} and its allowed importers are
      | {allowed_layer_dispatch_importers} ; the crate is a small file-kind dispatch shim owned by lang-march and MUST NOT take a dependency on any internal crate outside the lang/
      | root
    lexer_ast_ascii_buffer_edge:
      | per corpus-encoding R1 the lexer entrypoint takes AsciiBuffer (the refined-newtype declared in mast-lang-ast) rather than str ; this introduces a narrow dependency edge
      | from mast-lang-lexer to mast-lang-ast that did not exist before the ASCII-only corpus contract landed ; the edge is permitted because both crates live inside {lang_tree}
      | and the rule already admits sibling-crate edges ; the import-edge enforcer in internal/archtest/tests/it/dep_graph.rs records the edge in a positive lang_lexer_imports_ast
      | assertion so future regressions (a removal of the edge , or a widening to non-AsciiBuffer items) surface at build time
    thiserror_users_track_ast:
      | the parenthetical naming which crates use thiserror is updated at v6 in lockstep with mast-lang-ast adding a NonAsciiByte typed error (corpus-encoding R1
      | non_ascii_byte_error) ; mast-lang-ast and mast-lang-parser are the two thiserror users inside {lang_tree} ; mast-lang-lexer does NOT use thiserror because it takes an
      | already-constructed AsciiBuffer and never surfaces a parse error of its own

Rule R3 [active $index_pkg]
  Given the {index_tree} source files
  Then the crate imports only {stdlib} and the workspace-shared thiserror
    imports.allowed: {stdlib} and the workspace-shared thiserror
    imports.forbidden: mast-lint, mast-lint-schema, mast-cli, the cmd/mast crate, mast-internal-graph-core, mast-catalog-core, mast-catalog-macros, and any lang crate

Rule R4 [active $lint_lint $lint_linker $lint_graph $lint_check]
  Given any source file in the {lint_tree}
  Then the file imports only entries from {allowed_lint_imports}
    imports.allowed: {allowed_lint_imports}
    imports.forbidden:
      | mast-lang-format, mast-lang-lexer, mast-lang-token, mast-lang-layer-dispatch, mast-internal-graph-core, mast-catalog-core, mast-catalog-macros, mast-cli, and the cmd/mast
      | crate
    layering: {forbidden_lint_to_format} holds; all lexing flows through mast-lang-parser

Rule R5 [amended $cli_lint $dep_topology_checker]
  Given any source file in the {cli_tree}
  Then the mast-cli crate imports only entries from {allowed_cli_imports}
    imports.allowed: {allowed_cli_imports}
    imports.forbidden:
      | the cmd/mast crate, mast-internal-graph-core, mast-catalog-core, mast-catalog-macros, the third-party graphql_client crate (removed at v12 per ADR-009-A1 -- mast-cli no
      | longer carries the daemon-dispatch HTTP transport), and any third-party crate other than {clap_lib} and the small set of workspace-shared utilities declared in
      | cli/Cargo.toml
    delegation:
      | mast-cli delegates parsing to mast-lang-parser, formatting to mast-lang-format, debug output to mast-lang-debug, cross-spec validation to mast-lint, corpus projections to
      | mast-inspect and mast-store, discovery to mast-index, and path-to-AST dispatch over the unified parser entry point to mast-lang-layer-dispatch when consuming .mspec ,
      | .march , or .mtypes files by path

Rule R6 [amended $cmd_main]
  Given the {cmd_tree} main.rs source file
  Then the cmd/mast crate imports EXACTLY {stdlib}, {clap_lib}, mast-cli (the command tree), and mast-executor (the in-process GraphQL engine) -- the ADR-009-A1 Phase-2 two-edge
    imports.allowed: {stdlib}, {clap_lib}, mast-cli, and mast-executor ({executor_tree})
    imports.forbidden:
      | any mast-lang crate, mast-lint, mast-lint-schema, mast-index, mast-store, mast-inspect, mast-internal-graph-core, mast-catalog-core, mast-catalog-macros, mast-config,
      | mast-schema, and -- per ADR-009-A1 -- mast-serve and mast-lsp, which move to the separate {cmd_server_tree} binary so the heavy async-graphql + axum + tokio and lsp-server
      | + lsp-types transport stacks never link into the pure in-process mast binary ; cmd/mast names neither mast-schema nor async-graphql nor the engine crates directly -- they
      | reach the binary ONLY transitively through {executor_tree} 's dyn Fn execution seam , not by a direct cmd/mast edge
    binary_handlers:
      | cmd/mast wires EXACTLY two crates into the mast binary -- mast-cli for the command tree and the in-process CLI core , and mast-executor for the in-process GraphQL engine
      | body that satisfies mast-cli's dyn Fn execution seam ; the mast serve and mast lsp subcommands are removed from this binary and re-homed on the {cmd_server_tree}
      | mast-server binary (serve-daemon R2 , build-topology R14) , so the daemon and LSP transport stacks stay entirely off the mast binary's dependency closure
    two_edge_restored:
      | the two-binary purification (ADR-009-A1) gives cmd/mast a clean two-edge dependency posture -- it depends on EXACTLY {mast-cli, mast-executor} (the Phase-2 two-edge) ;
      | mast-cli is the engine-free command tree and mast-executor quarantines the engine ( mast-schema , mast-manager-core , mast-lang-format , mast-lint , mast-store ) behind the
      | dyn Fn seam ; the prior v7 carve-out admitting mast-serve and mast-lsp as co-linked handlers is superseded because those crates now link into the separate mast-server
      | binary , not the mast binary

Rule R7 [active $lint_lint $lang_format $dep_topology_checker]
  Given the import graphs of the {lint_tree} and {cli_tree} crates
  Then {forbidden_lint_to_format} and {forbidden_lib_to_cli} both hold, and the full graph satisfies {acyclic}
    layering:
      | lang crates are sinks except for sibling lang edges (including mast-lang-layer-dispatch which sits at the top of the lang_tree and depends on mast-lang-lexer ,
      | mast-lang-parser , and mast-lang-ast) , index is a sink, lint imports mast-lang-ast, mast-lang-parser, mast-index, mast-lint-schema, mast-config, mast-lint-export, and
      | mast-internal-utils, cli imports lint, inspect, store, selected lang crates including mast-lang-layer-dispatch, index, and config, cmd/mast imports cli and mast-executor
      | only (the ADR-009-A1 two-edge per R6)

Rule R8 [active $cargo_toml $dep_topology_checker]
  Given the workspace-private crate mast-internal-graph-core at internal/graph-core/ introduced by corpus-graph-unification
  Then its allowed imports are exactly {allowed_graph_core_imports} and its allowed importers are exactly {allowed_graph_core_importers}
    MUST imports_allowed:
      | the only intra-workspace crate mast-internal-graph-core depends on is mast-lang-ast , and that dependency exists solely to enable the {pos_reexport_carveout} (the crate
      | root declares pub use mast_lang_ast::Pos so downstream consumers see Pos through graph-core) ; the only third-party crate permitted is the workspace-shared serde used for
      | derive-driven Serialize and Deserialize on payload structs ; no other internal crate and no other third-party crate are permitted
    MUST importers_allowed:
      | in v1 the only intra-workspace crate that depends on mast-internal-graph-core is mast-store ; mast-lint , mast-inspect , mast-cli , the cmd/mast crate , and every crate
      | under lang/ MUST NOT depend on mast-internal-graph-core ; future allowed importers (anticipated for the L6 architecture-layer store crate) are added explicitly to
      | {allowed_graph_core_importers} when introduced
    MUST pos_reexport_only:
      | mast-internal-graph-core uses mast-lang-ast ONLY to re-export the Pos type and any directly referenced sub-types ; the crate MUST NOT depend on or call into any other
      | lang-ast item ; the import-edge enforcer in internal/archtest verifies this property
    MUST store_lang_ast_edge_narrow:
      | mast-store imports mast-lang-ast directly under the narrow carve-out admitted by {store_lang_ast_ingestion_edge} for ingestion-time inputs and identity types ; mast-store
      | reaches the ast Pos type through mast-internal-graph-core's {pos_reexport_carveout} , not through the direct edge ; the import-edge enforcer in internal/archtest verifies
      | both edges are present and that no other lang-ast item leaks into mast-internal-graph-core's public surface
    MUST forbid_unsafe: the mast-internal-graph-core crate root carries forbid-unsafe-code and the prohibition is verified by internal/archtest/tests/forbid_unsafe.rs
    MUST acyclic_preserved:
      | adding mast-internal-graph-core as an intermediate node between mast-store and mast-lang-ast does NOT introduce a cycle into the workspace import graph ; the {acyclic}
      | invariant continues to hold

Rule R9 [active $catalog_core_pkg]
  Given the workspace-private crate mast-catalog-core at internal/catalog-core/ introduced by this spec at v5 to own the CatalogEntry trait per data-plane v3
  Then
    | its allowed imports are exactly {allowed_catalog_core_imports} , its allowed importers are exactly {allowed_catalog_core_importers} , and the import-edge enforcer verifies
    | both
    MUST imports_allowed:
      | the mast-catalog-core Cargo.toml declares zero intra-workspace dependencies and zero third-party dependencies ; the only imports inside the crate source are {stdlib} items
      | ; this mirrors data-plane invariant.zero_deps for mast-store and is the v5 statement of invariant.catalog_core_zero_third_party_deps
    MUST importers_allowed:
      | mast-catalog-core is depended on by exactly mast-store , mast-inspect , and mast-schema per {allowed_catalog_core_importers} ; mast-cli , the cmd/mast crate , every crate
      | under lang/ , every crate under lint/ , mast-index , mast-config , and every other internal crate MUST NOT depend on mast-catalog-core
    MUST forbid_unsafe: the mast-catalog-core crate root carries forbid-unsafe-code and the prohibition is verified by internal/archtest/tests/forbid_unsafe.rs
    MUST archtest_dep_graph:
      | internal/archtest/tests/dep_graph.rs gains a test named catalog_core_imports_required_edges that enumerates mast-catalog-core's incoming and outgoing import edges against
      | {allowed_catalog_core_imports} and {allowed_catalog_core_importers} and fails the build if any forbidden edge is present or any required edge is missing
    MUST acyclic_preserved:
      | introducing mast-catalog-core under internal/ does NOT introduce a cycle into the workspace import graph ; mast-catalog-core is a sink with respect to intra-workspace edges
      | and the {acyclic} invariant continues to hold

Rule R10 [active $catalog_macros_pkg]
  Given
    | the workspace-private proc-macro crate mast-catalog-macros at internal/catalog-macros/ introduced by this spec at v5 to provide the SchemaField marker derive and the
    | register_catalog_entries macro per projection-schema v4
  Then
    | its allowed imports are exactly {allowed_catalog_macros_imports} , its allowed importers are exactly {allowed_catalog_macros_importers} , and the import-edge enforcer
    | verifies both
    MUST proc_macro_crate:
      | the mast-catalog-macros Cargo.toml declares lib proc-macro = true ; the crate emits tokens only and MUST NOT call into mast-catalog-core , mast-store , mast-inspect , or
      | any other intra-workspace crate at compile time or at runtime
    MUST imports_allowed:
      | the mast-catalog-macros Cargo.toml declares only the workspace-shared proc-macro toolkit dependencies syn , quote , and proc-macro2 plus {stdlib} ; no other third-party
      | crate and no intra-workspace crate are permitted
    MUST importers_allowed:
      | mast-catalog-macros is depended on by exactly mast-store , mast-inspect , and mast-schema per {allowed_catalog_macros_importers} ; the same forbidden set as
      | {allowed_catalog_core_importers} applies -- mast-cli , the cmd/mast crate , every crate under lang/ , every crate under lint/ , mast-index , mast-config , and every other
      | internal crate MUST NOT depend on mast-catalog-macros
    MUST forbid_unsafe: the mast-catalog-macros crate root carries forbid-unsafe-code and the prohibition is verified by internal/archtest/tests/forbid_unsafe.rs
    MUST archtest_dep_graph:
      | internal/archtest/tests/dep_graph.rs gains a test named catalog_macros_imports_required_edges that enumerates mast-catalog-macros's incoming and outgoing import edges
      | against {allowed_catalog_macros_imports} and {allowed_catalog_macros_importers} and fails the build if any forbidden edge is present or any required edge is missing
    MUST acyclic_preserved:
      | introducing mast-catalog-macros under internal/ does NOT introduce a cycle into the workspace import graph ; mast-catalog-macros depends only on third-party proc-macro
      | toolkit crates and the {acyclic} invariant continues to hold

Rule R11 [amended $lsp_pkg]
  Given the {lsp_tree} source files introduced at v7 by lsp-adapter R7
  Then the mast-lsp crate imports only entries from {allowed_lsp_imports} , and its allowed importers are exactly {allowed_lsp_importers}
    MUST imports_allowed:
      | the mast-lsp Cargo.toml declares the internal dep mast-lint and the workspace-shared third-party deps lsp-server , lsp-types , serde , serde_json , and thiserror ; no other
      | internal crate and no other third-party crate are permitted
    MUST imports_forbidden:
      | mast-lsp MUST NOT depend on mast-cli , mast-serve , mast-schema , mast-store , mast-inspect , mast-lang-debug , mast-lang-format , mast-lang-layer-dispatch ,
      | mast-internal-graph-core , mast-catalog-core , mast-catalog-macros , mast-index , mast-config , the cmd/mast crate , the {cmd_server_tree} crate , or tokio ; the no-tokio
      | prohibition is the workspace-level enforcement of lsp-adapter invariant.synchronous_transport
    MUST importers_allowed:
      | per ADR-009-A1 the only intra-workspace crate that depends on mast-lsp is the {cmd_server_tree} mast-server binary which wires the mast-server lsp subcommand per
      | serve-daemon R2 and build-topology R14 ; the cmd/mast binary , mast-cli , mast-serve , mast-schema , and every other crate MUST NOT depend on mast-lsp -- the heavy
      | lsp-server + lsp-types transport stack stays linked only at the mast-server binary level
    MUST forbid_unsafe: the mast-lsp crate root carries forbid-unsafe-code and the prohibition is verified by internal/archtest/tests/forbid_unsafe.rs
    MUST archtest_dep_graph:
      | internal/archtest/tests/it/dep_graph.rs gains a test named lsp_imports_required_edges that enumerates mast-lsp's outgoing import edges against {allowed_lsp_imports} , plus
      | tests named lsp_no_forbidden_edges and lsp_not_imported_by_forbidden_crates that enforce the closed sets ; the mast-server binary imports test is amended in lockstep to
      | assert the cmd/mast-server to mast-lsp edge and the absence of any cmd/mast to mast-lsp edge
    MUST acyclic_preserved:
      | introducing mast-lsp under lsp/ does NOT introduce a cycle into the workspace import graph ; mast-lsp depends only on mast-lint (which lives further down in the graph) and
      | third-party crates , and the {acyclic} invariant continues to hold

Rule R12 [amended $lint_types $dep_topology_checker]
  Given the consumer-facing nested crate mast-lint-export at lint/export/ as the reference implementation of the {export_crate_convention}
  Then its allowed imports are exactly {allowed_lint_types_imports} and its allowed importers are exactly {allowed_lint_types_importers}
    MUST shared_shapes_only:
      | per {export_crate_convention} the crate owns shared data shapes for linker output, including SpecGraph, Spec, Arch, Vocab, Parsed, Linked, Result, LinkError, and
      | cross-layer link target types ; it MUST NOT own parser, linker, verifier, discovery, or filesystem loading behavior
    MUST importers_allowed: mast-lint produces these shared types, while mast-store and mast-inspect may consume them ; mast-store MUST NOT depend on mast-lint
    MUST reexport_wholesale:
      | mast-lint re-exports the full mast-lint-export public surface via pub use so consumers that depend on mast-lint see all types without a separate dependency
    MUST archtest_dep_graph:
      | internal/archtest/tests/it/dep_graph.rs asserts the mast-lint-export required imports, the closed importer set, and the mast-store to mast-lint forbidden edge
    MUST acyclic_preserved: introducing mast-lint-export under lint/ does NOT introduce a cycle into the workspace import graph

Rule R13 [active $manager_pkg]
  Given the workspace crate mast-manager at manager/ introduced by manager-layer at the same architectural level as mast-cli and mast-serve
  Then its allowed imports are exactly {allowed_manager_imports} and its allowed importers are exactly {allowed_manager_importers}
    MUST imports_allowed:
      | the mast-manager Cargo.toml declares only the intra-workspace crates mast-lang-ast , mast-lang-parser , mast-lint , mast-lint-export , mast-persist , and mast-store , plus
      | the workspace-shared third-party crates thiserror and tokio ; no other intra-workspace crate and no other third-party crate are permitted ; in particular mast-manager MUST
      | NOT depend on mast-cli , mast-serve , mast-schema , mast-inspect , or any crate under internal/ , index/ , or config/ beyond what is transitively available through
      | {allowed_manager_imports}
    MUST importers_allowed:
      | mast-manager is depended on by exactly mast-cli and the cmd/mast crate per {allowed_manager_importers} ; no crate under lang/ , lint/ , store/ , inspect/ , index/ ,
      | internal/ , or persist/ MAY depend on mast-manager ; mast-manager sits above these layers and they must not form upward edges to it
    MUST peer_of_cli:
      | mast-manager sits at the same architectural level as mast-cli and mast-serve ; the three crates are peers and MUST NOT depend on each other ; cli and serve call through
      | manager for mutations rather than depending on it at the library level
    MUST forbid_unsafe: the mast-manager crate root carries forbid-unsafe-code and the prohibition is verified by internal/archtest/tests/forbid_unsafe.rs
    MUST archtest_dep_graph:
      | internal/archtest/tests/it/dep_graph.rs gains three tests -- manager_imports_required_edges asserts the complete outgoing edge set against {allowed_manager_imports} ,
      | manager_no_upward_edges asserts that mast-manager does NOT import mast-cli , mast-serve , mast-schema , or mast-inspect , and
      | manager_not_imported_by_lang_or_data_plane_tree asserts that no crate under lang/ , lint/ , store/ , inspect/ , index/ , internal/ , or persist/ depends on mast-manager
    MUST acyclic_preserved:
      | introducing mast-manager does NOT create a cycle in the workspace import graph ; mast-manager depends only on crates lower in the layer diagram (lint , persist ,
      | lang-parser , lang-ast , lint-export , store) and the {acyclic} invariant continues to hold

Rule R14.cmd_server_topology [active $cmd_server_main $dep_topology_checker]
  Given the {cmd_server_tree} mast-server crate at cmd/mast-server/ introduced by ADR-009-A1 as the second published binary
  Then the crate imports only {stdlib} , {clap_lib} , mast-serve , and mast-lsp , and a {server_consumers} bazel package-group gates who may depend on its transport stacks
    MUST imports_allowed:
      | the cmd/mast-server Cargo.toml declares only the intra-workspace crates mast-serve and mast-lsp plus {stdlib} and {clap_lib} ; no other intra-workspace crate and no other
      | third-party crate are permitted -- the daemon (async-graphql + axum + tokio) and LSP (lsp-server + lsp-types) transport stacks reach the binary through mast-serve and
      | mast-lsp
    MUST imports_forbidden:
      | mast-server MUST NOT depend on mast-cli , nor on any core library crate -- mast-lint , mast-store , mast-inspect , mast-index , mast-config , mast-manager-core , any crate
      | under lang/ , mast-internal-graph-core , mast-catalog-core , or mast-catalog-macros ; the in-process corpus verbs live exclusively on the mast binary (cmd/mast) , so a
      | dependency edge from mast-server onto mast-cli or a core library would re-introduce the impurity ADR-009-A1 removes
    MUST server_consumers_group:
      | the root BUILD.bazel declares a {server_consumers} package-group that names //cmd/mast-server only and EXCLUDES //cli ; mast-serve and mast-lsp set their visibility to
      | server_consumers so no crate outside the group -- in particular the pure in-process mast binary -- can link the daemon or LSP transport stacks ; a forbidden edge fails at
      | bazel build analysis time
    MUST archtest_dep_graph:
      | internal/archtest/tests/it/dep_graph.rs gains a cmd_server_imports_required_edges test enumerating cmd/mast-server's outgoing edges against the allowed set {mast-serve ,
      | mast-lsp} , plus a cmd_server_no_cli_or_core_edges test asserting the absence of any cmd/mast-server to mast-cli or core-library edge
    MUST acyclic_preserved:
      | introducing cmd/mast-server does NOT create a cycle in the workspace import graph ; it sits at the binary level depending only on mast-serve and mast-lsp (both lower in the
      | graph) and the {acyclic} invariant continues to hold

Rule R15.schema_split_topology [active $dep_topology_checker]
  Given the v13 split of the single mast-schema crate into the {schema_tree} four pieces per ADR-015 and ADR-016
  When the import-edge enforcer inspects the schema sub-crates' Cargo.toml manifests and source edges
  Then
    | the read , write , export , and facade crates exist with the edge constraints of {allowed_schema_read_imports} , {allowed_schema_write_imports} , and {schema_tree} , the
    | {acyclic} invariant continues to hold , and internal/archtest/tests/it/dep_graph.rs enforces the four edge constraints
    MUST read_no_manager_edge:
      | mast-schema-read's outgoing edges are exactly {allowed_schema_read_imports} and it MUST NOT depend on mast-manager-core , mast-manager , or mast-serve ; the archtest
      | schema_read_no_manager_edge asserts the absence of any read-to-manager edge so the read half of {schema_no_manager} is structural , not conventional
    MUST write_manager_edge:
      | mast-schema-write's outgoing edges are exactly {allowed_schema_write_imports} ; the write-to-manager-core edge is present and is the ONLY manager edge in the tree , and the
      | write crate MUST NOT depend on mast-schema-read ; the archtest schema_write_manager_edge asserts both the required manager edge and the forbidden write-to-read edge
    MUST facade_composes:
      | the mast-schema facade depends on read , write , and export and re-exports their public surfaces wholesale so mast-cli , mast-serve , and the cmd/mast binary keep importing
      | mast-schema unchanged ; the archtest schema_facade_composes asserts the three facade edges and that no consumer outside the facade takes a direct edge on a schema sub-crate
    MUST catalog_importers_repointed:
      | the read-side catalog registry edges move with the split -- the read crate is the schema-tree importer of mast-catalog-core and mast-catalog-macros per the v13 repointing
      | of {allowed_catalog_core_importers} and {allowed_catalog_macros_importers} ; the write crate and facade MUST NOT take a direct edge on either catalog crate
    MUST no_new_binary_weight:
      | the cmd/mast binary gains no new heavy crate -- the write-to-manager-core edge is already in cmd/mast's dependency closure transitively through {executor_tree} (the
      | mast-executor crate , which links mast-schema and thus mast-schema-write) , NOT through mast-cli , so the split is a pure refactor at the binary level
    MUST acyclic_preserved:
      | the four-way split does NOT introduce a cycle ; the export crate is a sink within the {schema_tree} , read and write both depend only on it (and on lower layers) , and the
      | facade sits above all three , so the {acyclic} invariant continues to hold
