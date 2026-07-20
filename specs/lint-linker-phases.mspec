spec: lint-linker-phases
title: Three-phase linker contract: collect, resolve, verify
status: active
version: 2

uses { component:Linker, component:LinkerVerify } from lint

References
  $index_discover @file=index/src/lib.rs
  $dep_graph @file=lint/src/lib.rs

Targets
  $link_entry @file=lint/src/lib.rs#link
  $link_from_unlinked @file=lint/src/lib.rs#link_from_unlinked
  $collect_from_ast @file=lint/src/lib.rs#collect_from_ast
  $resolve_spec @file=lint/src/lib.rs#resolve_spec
  $spec_graph @file=lint/src/lib.rs#SpecGraph

Depends on
  lang-parser >= 1
  lang-ast >= 1
  index-discovery >= 1
  lint-linker-graph >= 1

Exports
  spec_graph
  link_error
  verify_phase
  dotted_placeholder
  exports_default_per_layer

Define
  spec_graph:
    | the value returned by the linker ; contains Specs mapping spec ID to resolved spec , Order as a topological list of spec IDs with dependencies first , and Errors as the
    | accumulated diagnostics ; always non-nil even when Errors is non-empty , with partial results populated where possible
  unlinked_spec:
    | a parsed spec file plus its extracted declarations before cross-spec resolution ; carries ID , Path , AST , Exports map from name to Define entry , Deps as a list of
    | dep_request from the Depends on block , UsesStatements as a list of {uses_statement_request} entries , ExtendsID , and ExtendsMinVersion
  linked_spec: an unlinked_spec augmented with a Resolved map from placeholder string to resolved_symbol ; produced by phase resolve in topological order
  resolved_symbol: a pair of Origin spec ID and pointer to the AST Define entry that satisfies a placeholder reference
  dep_request: a normalized entry from a Depends on block containing SpecID and MinVersion integers
  uses_statement_request:
    | a normalized entry from a line-level `uses` statement (lang-march R10) containing the entry Kind drawn from the closed set component , edge , edge-type , rule , define , spec
    | , the imported Name , and the source SpecID
  link_error:
    | a diagnostic carrying Severity and Message ; for findings tied to a successfully collected spec it is attributed via SpecID ; for parse and collect failures where no
    | trustworthy spec ID is available it is attributed via UnparsedFile holding the source file path ; the graph-level cycle error uses an empty SpecID and no UnparsedFile
  extends_chain:
    | the ordered sequence of parent specs reached by following ExtendsID from a child ; resolved most-derived first when looking up a name so that a child shadows its parent
  visibility_set:
    | the names a dependent spec may see from an importer ; equals every named entity declared in the importee per {exports_default_per_layer} when no Exports block is present , or
    | exactly the listed names when an Exports block is present ; the file-kind-specific catalog of named-entity-declared-in-the-file is governed by {exports_default_per_layer}
  uses_table:
    | the per-spec mapping from each imported Name (the right-hand side of a uses-statement entry) to the resolved source SpecID and Kind ; populated by the {collect_phase} from
    | {uses_statement_request} entries and consulted FIRST during placeholder lookup per {resolve_phase} so that cross-layer and cross-domain references can be addressed by bare
    | name
  resolve_scope:
    | the closed lookup order for any placeholder reaching the {resolve_phase} -- step one the {uses_table} , step two the local Exports , and step three the {extends_chain}
    | most-derived-first with a child shadowing its parent
  dotted_placeholder:
    | a placeholder of the form prefix.term inside rule or invariant text ; the linker matches the prefix against the importing spec's {uses_table} by exact Name , with no implicit
    | aliasing through Depends on
  exports_default_per_layer:
    | the file-kind-aware generalization of the Exports block default visibility set ; when the AST has no Exports block the {visibility_set} offered to importers equals every
    | named entity declared in the file , where named-entity is interpreted per file kind as resolved by the file-kind dispatch defined by lang/layer-dispatch (per lang-march) ;
    | for `.mspec` (L7) files this means every Define name (the existing v1 behavior preserved verbatim) ; for `.march` (L6) files the default set is exactly the union of every
    | Component , every named EdgeDecl , and the Domain -- specifically every `component` declaration , every named `EdgeDecl` , and the file's single `Domain` ; `EdgeTypeDecl` is
    | NOT in the `.march` default visibility set because edge-type declarations belong to the `.mtypes` file kind , not `.march` ; for `.mtypes` (L5) files the default set is every
    | `edge-type` declaration (i.e. every `EdgeTypeDecl`) ; the generalization is driven by the file-kind value supplied by the {parser} (or by the layer-dispatch shim that wraps
    | it) and the linker does NOT need to know the layer-specific entity kinds at compile time -- the AST exposes a uniform declared-names projection that the linker reads ; an
    | Exports block , when present , still filters this set down to the listed names regardless of file kind
  collect_phase:
    | phase one of the linker that walks spec files via index discovery , parses each file , extracts Exports , Depends on , extends , and uses-statement declarations , and rejects
    | duplicate Define names within a spec and duplicate spec IDs across the directory
  resolve_phase:
    | phase two of the linker that builds the dependency graph , runs topological sort to detect cycles , and resolves each spec placeholder references in dependency-first order so
    | every importee is already linked when an importer is processed
  verify_phase: phase three of the linker that walks the fully linked graph running a fixed sequence of sub-checks and accumulating diagnostics into Errors
  cycle_short_circuit:
    | the behavior where a cycle detected by topological sort aborts the resolve phase immediately , returning a spec_graph with the cycle error and no linked specs , and skipping
    | the verify phase entirely
  collect_error:
    | a phase one diagnostic raised for a duplicate Define name within a single spec or a duplicate spec ID across two files ; when any collect_error exists the linker returns
    | without running resolve or verify

Boundary
  in:
    | the contract of link and link_pure in lint/src/lib.rs ; the shape and population of spec_graph , linked_spec , unlinked_spec , resolved_symbol , dep_request ,
    | uses_statement_request , and link_error ; the ordering and responsibilities of collect , resolve , and verify phases ; the placeholder lookup order across {uses_table} ,
    | local Exports , and {extends_chain} ; extends chain term propagation into a child Exports ; cycle short-circuit behavior ; version constraint checking for both Depends on and
    | extends during resolve ; the file-kind-aware default visibility set per {exports_default_per_layer} that generalizes from "every Define name" to "every named entity declared
    | in the file" across the L7 / L6 / L5 file kinds
  out:
    | the individual sub-checks inside verify and their severities , which are governed by lint-linker-verify ; the dependency graph construction and Kahn algorithm details , which
    | are governed by lint-linker-graph ; the per-file Lint function and its validators , which are governed by lint-per-file ; the unified Check library API , which is governed by
    | lint-check ; the CLI wiring of lint output , which is governed by lint-link ; parser error recovery and AST shape , which are governed by lang-parser ; spec file discovery
    | semantics , which are governed by index-discovery ; the syntactic shapes of `component` , named `EdgeDecl` , `EdgeTypeDecl` , `Domain` , and `edge-type` declarations whose
    | ownership lies with lang-march ; the file-kind dispatch shim itself , owned by lang-march's layer-dispatch crate

Compliance mast-governance
  certified: yes

Invariant I1.non_nil_graph [active]
  Link always returns a non-nil spec_graph even when Errors is non-empty

Invariant I2.order_topological [active]
  for every pair of spec IDs a and b where a depends on b or a extends b , b appears before a in spec_graph Order

Invariant I3.no_partial_resolution [active]
  | for every spec in spec_graph Specs the Resolved map either contains every placeholder collected from rules and invariants or the missing placeholders appear in Errors as
  | unresolved references

Invariant I4.resolve_before_verify [active]
  no verify sub-check runs when the resolve phase aborts due to a cycle

Invariant I5.collect_short_circuit [active]
  when collect produces any error the linker returns immediately without running resolve or verify

Invariant I6.exports_default_uniform [active]
  | the {exports_default_per_layer} contract holds across every file kind ; the linker never special-cases a specific file extension inside its own code -- it consumes the
  | layer-uniform declared-names projection produced by the AST and parser

Rule R1 [active $link_entry]
  Given a caller invokes Link with a directory path
  Then the function returns a non-nil {spec_graph} whose Errors slice is either empty for success or populated with every diagnostic produced by the three phases
    MUST non_nil: the returned pointer is never nil even when discovery or collection fails
    MUST partial_population: when any phase errors occur the Specs map is still initialized and Order is populated for every spec that reached the resolve phase
    MUST success_condition: a caller treats the result as success when Errors is empty

Rule R2 [active $link_entry $index_discover]
  Cites index-discovery.R1
  Given the {collect_phase} runs against a directory
  Then the linker discovers every spec file via the shared index discovery function and parses each one exactly once
    MUST discovery_delegation: discovery uses mast_index::discover rather than any private walk in lint
    MUST parse_delegation: parsing uses mast_lang_parser::parse so the linker never reads spec bytes directly
    MUST per_file_errors:
      | a parse failure produces a {link_error} with UnparsedFile set to the source file path and Severity error ; SpecID is left empty because a failed parse cannot be trusted to
      | have produced a spec ID ; the linker continues to the next file during collect

Rule R3 [active $collect_from_ast]
  Cites lang-ast.R3
  Given an {unlinked_spec} is being built from a parsed AST
  Then
    | its Exports map is populated from the named-entity declarations in the file (per {exports_default_per_layer}) , its Deps list is populated from the Depends on entries in
    | order , and its UsesStatements list is populated from every line-level uses-statement (lang-march R10) in document order
    MUST exports_source:
      | each named-entity declaration in the file (Define for `.mspec` ; component , named EdgeDecl , and Domain for `.march` ; edge-type for `.mtypes`) maps to a pointer to its
      | AST node ; this generalization is captured by {exports_default_per_layer}
    MUST exports_default_per_layer:
      | when the AST has no Exports block the {visibility_set} offered to importers equals every named entity declared in the file ; for `.mspec` files (the existing v1 behavior)
      | this is every Define name ; for `.march` files the default set is exactly the union of every Component , every named EdgeDecl , and the Domain ; `EdgeTypeDecl` is NOT in
      | the `.march` default visibility set (it belongs to `.mtypes`) ; for `.mtypes` files this is every `edge-type` declaration ; the visibility-set generalization is
      | layer-specific and is driven by the file-kind dispatch from `lang/layer-dispatch` (owned by lang-march) ; the v1 behavior for `.mspec` files is preserved verbatim and
      | existing consumers see no change
    MUST exports_block_filter:
      | when the AST has an Exports block only names listed in that block are visible to importers ; unlisted declarations remain in the local Exports map but are filtered by
      | is_exported_spec for cross-spec lookup ; the filter applies uniformly across all file kinds
    MUST extends_capture: when the AST has an extends line the ExtendsID and ExtendsMinVersion fields are copied onto the {unlinked_spec}
    MUST uses_capture: every uses-statement line in the source produces a {uses_statement_request} appended to the UsesStatements list in document order

Rule R4 [active $collect_from_ast]
  Given two Define entries in a single spec share the same name
  Then the {collect_phase} raises a {collect_error} for that spec and omits it from the unlinked set
    MUST severity: the emitted {collect_error} carries Severity error
    MUST message_shape: the message is "duplicate Define entry" followed by the repeated name
    MUST short_circuit: when any {collect_error} exists the linker returns without running resolve or verify

Rule R5 [active $link_entry]
  Given two spec files declare the same spec ID within the same directory
  Then the {collect_phase} raises a duplicate spec ID error and omits the second file from the unlinked set
    MUST severity: the emitted {link_error} carries Severity error
    MUST attribution: the emitted {link_error} carries the duplicated spec ID as SpecID
    MUST short_circuit: when any duplicate spec ID error exists the linker returns without running resolve or verify

Rule R6 [active $link_from_unlinked $dep_graph]
  Cites lint-linker-graph.R5
  Given the {resolve_phase} runs on the unlinked set
  When topological sort completes over Depends on , extends , and uses-statement edges
  Then the linker processes specs in dependency-first Order and either produces resolved specs or short-circuits on cycle
    MUST no_cycle: the linker walks Order and invokes resolve_spec for each spec , populating the Specs map as it proceeds
    MUST cycle_detected: a cycle produces a single graph-level {link_error} with empty SpecID and severity error
    MUST cycle_short_circuit: when a cycle is detected the linker returns immediately with an empty Specs map and no verify phase runs , implementing {cycle_short_circuit}
    MUST edge_coverage: Depends on entries , extends parent links , AND each {uses_statement_request} source SpecID contribute edges to the dependency graph

Rule R7 [active $resolve_spec]
  Given a spec reaches the {resolve_phase}
  Then every placeholder collected from its rules and invariants is looked up in the fixed order defined by {resolve_scope}
    MUST order_uses_table:
      | first the importing spec's {uses_table} is consulted ; a bare name matching a uses-statement Name resolves to the named entity in the source SpecID's Exports subject to
      | {visibility_set}
    MUST order_local: next the spec's own Exports is consulted so a locally defined name shadows extends-chain inherited terms
    MUST order_extends:
      | finally the {extends_chain} is consulted most-derived first so a child shadows a parent on name collision ; grandparent terms are visible because the resolve phase writes
      | parent terms into the parent Exports map before any grandchild is processed
    MUST NOT no_aliasing: there is no local rename facility ; a uses-statement entry imports the entity under its declared Name verbatim
    MUST dotted_match:
      | a {dotted_placeholder} prefix.term is resolved by finding a uses-statement whose Name equals prefix and looking up term inside the source spec's Exports subject to
      | {visibility_set}

Rule R8 [active $resolve_spec]
  Given a spec extends a parent spec
  Then
    | the resolve phase merges every name from the parent effective Exports into the child scope unless the child defines the same name locally , and it propagates the inherited
    | names back into the child Exports map
    MUST propagation_purpose:
      | propagation ensures that a grandchild extending this spec sees the full inheritance chain because the parent Exports passed to the grandchild resolve already contains
      | grandparent terms
    MUST origin_attribution:
      | an inherited term resolves to a {resolved_symbol} whose Origin is the spec that originally defined it , not the intermediate parent , when the parent already resolved it to
      | a grandparent
    MUST version_check:
      | when the child declares extends parent >= N and the parent AST Version is less than N the resolve phase appends a {link_error} attributed to the child with message naming
      | parent , required version , and actual version

Rule R9 [active $resolve_spec]
  Given an entry in a spec Depends on block declares a minimum version
  Then the resolve phase compares the importee AST Version against the declared minimum and appends a {link_error} attributed to the importer when the importee version is lower
    MUST severity: the emitted {link_error} carries Severity error
    MUST missing_importee: when the importee is absent from the linked set the version check is skipped and the missing dependency is reported by the verify phase instead

Rule R10 [active $spec_graph]
  Given the resolve phase produces a {linked_spec} for every spec in Order
  Then every reference collected by the placeholder collector is either present in the Resolved map or surfaces later as an unresolved reference diagnostic during verify
    MUST collector_scope: the placeholder collector visits Given , When , Then , and Invariants segments and deduplicates by placeholder name
    MUST resolved_shape: the Resolved map keys are the raw placeholder strings including any dotted prefix and the values are {resolved_symbol} pointers
    MUST no_partial: there is no intermediate state in which a placeholder is both unresolved and silently dropped ; every collected placeholder reaches either Resolved or Errors

Rule R11 [active $link_from_unlinked]
  Given the {resolve_phase} completes without a cycle
  Then the linker runs the {verify_phase} once over the fully linked graph and accumulates every diagnostic into spec_graph Errors
    MUST single_pass: verify runs exactly one time ; the linker MUST NOT perform a fixpoint iteration or retry loop
    MUST order_preservation: diagnostics from earlier phases precede diagnostics from verify in the returned Errors slice
