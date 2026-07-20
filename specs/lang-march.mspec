spec: lang-march
title: L6 architecture layer: .march file format, unified parser entry with FileKind dispatch, AST extension, lint contract, and cross-layer cross-domain uses-statements
status: active
version: 1

uses { component:Grammar, component:LineCapTest } from grammar
uses { component:Lexer, component:Parser, component:Ast, component:LayerDispatch } from lang
uses { component:GraphCore } from internal
uses { component:Linker } from lint
uses { component:Corpus } from store
uses { component:List, component:Describe, component:Spec, component:Graph } from cli

References
  $lexer @file=lang/lexer/src/lib.rs
  $parser @file=lang/parser/src/lib.rs
  $cli @file=cli/src/lib.rs

Targets
  $unified_grammar @file=grammar/spec.ebnf
  $unified_grammar_test @file=grammar/tests/line_cap.rs
  $lexer_ext @file=lang/lexer/src/lib.rs
  $parser_ext @file=lang/parser/src/lib.rs
  $march_ast @file=lang/ast/src/lib.rs
  $layer_dispatch @file=lang/layer-dispatch/src/lib.rs
  $graph_core @file=internal/graph-core/src/lib.rs
  $resolver @file=lint/src/lib.rs
  $store @file=store/src/lib.rs
  $cli_list @file=cli/src/query.rs
  $cli_describe @file=cli/src/inspect.rs
  $cli_spec @file=cli/src/spec.rs
  $cli_graph @file=cli/src/query.rs

Depends on
  build-topology >= 3
  cites >= 1
  cli-api-contract >= 2
  corpus-graph-unification >= 1
  custom-headers >= 2
  data-plane >= 3
  grammar-contract >= 2
  index-discovery >= 2
  lang-ast >= 2
  lang-lexer >= 2
  lang-parser >= 2
  lint-linker-phases >= 2
  lint-reserved-prefixes >= 1

Define
  layer_l7: the existing `.mspec` layer for features and rules ; vertices in L7 are Specs and Rules and are disjoint from L6 and L5 vertices
  layer_l6:
    | the new `.march` architecture layer introduced by THIS spec ; vertices in L6 are Domains , Components , EdgeTypes , and Connections ; ports are attributes on Component
    | payload , not first-class nodes ; mixins are not part of v1
  layer_l5: the future `.minfra` infrastructure layer that is out of scope for this spec ; its vertex set is disjoint from L6 and L7
  file_kind:
    | the typed enum `FileKind` with variants `Mspec` , `March` , and `MarchTypes` representing the three recognized file extensions ; chosen by {layer_dispatch_crate} from the
    | file extension and passed as a parameter to {unified_parser_entry} ; NEITHER the lexer NOR the parser is constructed in a layer-specific way -- the parser receives `kind:
    | FileKind` as a function argument and forks internally on it ; the lexer is unparameterized and emits a permissive superset of tokens covering all three layers' needs
  layer_dispatch_crate:
    | the ONLY new workspace member crate introduced by this spec , at `lang/layer-dispatch/` ; a small shim (target size 30 lines of Rust , no more than 50 lines) whose one public
    | function `parse_file(path: &Path) -> Result<Ast , ParseError>` reads the file , derives a {file_kind} value from the path extension , lexes via the unified `lang/lexer` , and
    | calls the unified {unified_parser_entry} `parse(tokens , kind)` ; the crate depends only on `lang/lexer` , `lang/parser` , and `lang/ast` ; it owns NO layer-specific parsing
    | logic beyond the extension-to-{file_kind} mapping
  unified_parser_entry:
    | the single public parser entry point in {parser_extension} with signature `parse(tokens: &mut TokenStream , kind: FileKind) -> (Ast , Vec<ParseError>)` returning a partial
    | AST plus accumulated parse errors per lang-parser R1 ; a companion convenience function `parse_file(path: &Path) -> (Option<Ast> , Vec<ParseError>)` reads bytes via
    | index-discovery , runs the lexer , and calls `parse(tokens , kind)` -- the `Option<Ast>` carries `None` only on IO-failure paths per lang-parser R2 nil_ast_on_io_failure ;
    | the recursive descent shares all front-end productions (header , References , Targets , Depends on , Define , Exports , Boundary , Invariants) verbatim across all three file
    | kinds and forks ONLY on `kind` when entering the layer-specific body production ; line-level {uses_statement} entries are accepted in the same scopes as a `Define` entry and
    | consume no preamble phase slot ; internal helpers like `parse_mspec_body` , `parse_march_body` , and `parse_mtypes_body` are private organization details , NOT separate
    | crates
  parser_extension:
    | this spec extends the existing `lang/parser/` crate additively to (1) accept a {file_kind} parameter on the public entry per {unified_parser_entry} , (2) recognize the
    | line-level {uses_statement} per R10 , and (3) implement the layer-specific body productions for L6 and L5 ; NO new parser crate is introduced ; the previous draft's
    | `lang/march-parser` and `lang/march-types-parser` sibling crates are ELIMINATED in favor of one shared parser
  lexer_extension:
    | this spec extends the existing `lang/lexer/` crate additively with the operator tokens required by L6 ; specifically a new `ARROW` token for the two-character `->` operator
    | used by {arrow_syntax} ; `LBRACKET` and `RBRACKET` already exist (status chips in L7 use them) and are reused without change ; the token enum extension is purely additive --
    | no variant is renamed or removed ; the lexer is NOT parameterized by {file_kind} and emits a permissive superset of tokens covering all three layers ; mspec source text does
    | not contain `->` so existing `.mspec` files lex byte-identically to before
  lexer_precedence:
    | the lexer matches operator tokens BEFORE identifier extension on a longest-match basis ; `foo->bar` lexes as `IDENT(foo) , ARROW , IDENT(bar)` ; without this precedence the
    | dash would be consumed greedily as part of an identifier extension
  march_file: a file with extension `.march` that declares exactly ONE {domain} via the value of its `spec` header field ; reuses the {header_field_model} verbatim
  mtypes_file:
    | a project-global file conventionally named `arch.mtypes` that declares the project's edge-type vocabulary and optional {default_edge_type} via a `lang: march-types/1` header
    | ; one per project , located at project root or under `specs/` per mast.toml
  header_field_model:
    | the unified `identifier ":" text_to_eol newline` shape defined by custom-headers as the sole header line production in the spec grammar ; the {march_file} and {mtypes_file}
    | reuse this exact production for their headers
  required_march_core_fields:
    | the five required header fields of a {march_file} -- `lang: march/1` , `spec: <domain-id>` , `title:` , `status:` , `version:` ; the `spec` value IS the {domain} ID for that
    | file
  domain:
    | the first-class abstraction unit of {layer_l6} ; one {march_file} declares exactly one domain ; the domain ID is the value of the `spec` header field ; cross-domain
    | references use a {uses_statement} and a {cross_domain_ref}
  component:
    | an L6 vertex declared inside a {march_file} ; carries a name , an optional {component_type_tag} , an optional `extends` parent component , and an indented attribute body
    | listing `port:` and `expose:` lines ; emitted into the unified corpus as a `Node` of kind Component per {corpus_node_mapping} ; ports are stored as a Vec of String on the
    | Component payload , not as first-class nodes (Port is not a NodeKind variant in v1) ; the `composes:` attribute is dropped from v1 as under-defined and deferred to a future
    | revision
  component_type_tag:
    | the optional `: TypeName` suffix on a {component} declaration line that names a component-type bundling port sets and optional base-extension ; component-types do NOT
    | pre-register edge defaults
  edge_declaration:
    | a line inside the `Edges` block of the form `edge <id>: A -[<type>]-> B` ; the bracket contains exactly ONE edge-type name OR is empty (in which case the edge inherits the
    | {default_edge_type} declared in the project's {mtypes_file} per {default_edge_type} and the resolver-level rule) ; bidirectional edges are NOT v1 (directed edges only) ; the
    | `<id>` is mandatory in v1
  edge_id_uniqueness:
    | the invariant that every {edge_declaration} carries a non-empty identifier unique within its enclosing {march_file} ; anonymous edges are not permitted in v1 ; cross-domain
    | references qualify the edge id by importing it through a {uses_statement} entry of kind `edge`
  arrow_syntax:
    | the directed form `-[<type>]->` where `<type>` is exactly one declared {edge_type} name (no mixins , no chains , no head-and-tail composition) ; if a project needs
    | finer-grained variants (for example `gRPC-streaming` vs `gRPC-connect`) it declares them as distinct named edge types in its {mtypes_file} ; the `->` portion is the new
    | {lexer_extension} ARROW token
  edge_type:
    | a named entry in the `EdgeTypes` block of an {mtypes_file} declared by `edge-type <name>` and an indented attribute body ; bare-name referenced from {march_file} edge
    | declarations ; emitted into the unified corpus as a `Node` of kind EdgeType per {corpus_node_mapping}
  default_edge_type:
    | an OPTIONAL header field `default-edge-type:` declared on the {mtypes_file} ; its value is the name of a declared {edge_type} ; when present , any {edge_declaration} written
    | with empty brackets `-[]->` inherits this default ; this minimizes ceremony in projects where transports are uniform (for example all-Rust workspaces where `Connects` is the
    | only edge type) ; when the bracket is non-empty the explicit name wins ; VALIDATION lives in the resolver (the linker's resolve phase per {resolver_phase}) , NOT in the
    | parser -- a single-file parse has no project-wide state and cannot reach `arch.mtypes` ; the parser accepts the empty-bracket form structurally and defers the
    | existence-of-default check to the resolver per {empty_bracket_requires_default}
  uses_statement:
    | the line-level cross-layer cross-domain mechanism introduced by THIS spec ; one production at `grammar/spec.ebnf` of the form `uses` `{` uses_entries `}` `from` identifier
    | newline ; each uses_entry is a `<kind>:<name>` pair where `<kind>` is drawn from the closed set {component , edge , edge-type , rule , define , spec} and `<name>` is the
    | imported identifier ; the trailing `<id>` after `from` is the source spec ID (an `.mspec` , `.march` , or `.mtypes` file's `spec:` header value) ; layer-agnostic and
    | available verbatim to all three file kinds ; optional -- a file without uses-statements parses successfully and exposes no cross-layer names ; NOT a preamble block (consumes
    | no phase slot) ; participates in the dependency graph by contributing one edge per statement from the importing spec to the source spec ID per lint-linker-graph R2
    | uses_statement_edge
  uses_kind_set:
    | the closed set of legal `<kind>` values on a {uses_statement} entry ; exactly {component , edge , edge-type , rule , define , spec} ; the parser accepts every IDENT in the
    | kind slot per the deferred-validation policy of lang-parser R11 and the lint validator rejects any other literal as `uses/unknown-kind` warning per
    | {resolver_severity_catalog}
  uses_name_table:
    | the per-file map from the right-hand `<name>` of each {uses_statement} entry to the resolved source spec ID and Kind ; populated by the linker's collect_phase from the parsed
    | AST per lint-linker-phases R3 uses_capture ; consulted FIRST during placeholder resolution per {resolution_precedence}
  reserved_prefix_collision:
    | the rule that a {uses_statement} entry whose `<name>` text collides with any reserved-prefix value declared by lint-reserved-prefixes (currently `success` and `invariant`) is
    | rejected by the linter as `uses/reserved-prefix-collision` at error severity ; the placeholder resolver ALWAYS treats `success.<name>` and `invariant.<name>` as
    | reserved-constraint-key references and NEVER as cross-layer names , regardless of any (illegal) uses-statement declaration ; the parser hard-codes the prefix set `{success ,
    | invariant}` inline as a private constant in `lang/parser/` ; `lint-reserved-prefixes` remains the documentation source of truth for the closed set , but the parser does NOT
    | import or call into `lint/` -- the lang_tree cannot depend on `mast-lint` per build-topology R7 acyclic invariant ; bumping lint-reserved-prefixes >= 1 records the
    | documentation dependency , not a code-level edge
  cross_layer_ref:
    | a curly-brace reference of the form name.Entity or name.Entity.Sub appearing in an L7 spec's rule text or invariants ; resolves the leading `name` to an L6 {march_file}
    | target via a matching {uses_statement} entry in the importing spec
  cross_domain_ref:
    | a curly-brace reference of the form name.Entity or name.Entity.Sub appearing inside one {march_file} that resolves to an entity in another domain ; uses the identical
    | {uses_statement} machinery as {cross_layer_ref}
  placeholder_extension:
    | the extension of the existing single-dot `placeholder` production in the spec grammar to N dotted segments ; first segment is matched against the importing file's
    | {uses_name_table} when present , otherwise against the local Define table ; reserved-prefix segments per {reserved_prefix_collision} never participate in uses-name resolution
  resolution_precedence:
    | the closed three-step lookup order for any curly-brace placeholder -- step zero , if the first segment is a reserved prefix (`success` , `invariant`) the placeholder is a
    | reserved-constraint-key reference (NOT a cross-layer ref) per {reserved_prefix_collision} ; step one , otherwise first segment matches a name in the importing spec's
    | {uses_name_table} for cross-layer or cross-domain reference ; step two , otherwise falls through to local Define table ; uses-names win on collision with Define names
  resolver_phase:
    | the existing linker resolve phase per lint-linker-phases R7 extended to walk every {uses_statement} entry , load the source spec via direct call to `lang/parser::parse(tokens
    | , kind)` (the file read is done via index-discovery which is extended to recognize `.march` and `.mtypes` per index-discovery >= 2) , and resolve every {cross_layer_ref} or
    | {cross_domain_ref} to a typed corpus entity ; runs in the same dependency-first order as `Depends on` ; `mast-lint` does NOT import `mast-lang-layer-dispatch` or
    | `mast-internal-graph-core` -- the call is to `lang/parser` directly , and the corpus mapping is performed by mast-store on the Corpus construction path ; the
    | `mast-lang-layer-dispatch` crate remains the path-to-FileKind dispatcher for the CLI's spec-write and spec-read pipeline only , not a runtime dependency of the lint linker
  resolver_severity_catalog:
    | the closed mapping of {uses_statement} resolution diagnostics to severities ; `uses/unknown-kind` is warning (the entry kind is not one of the closed {uses_kind_set} values)
    | , `uses/reserved-prefix-collision` is error (the entry name collides with a reserved-constraint prefix per {reserved_prefix_collision}) , `uses/name-collision` is error (two
    | uses-statement entries in the same file declare the same name) , and `edge-type-undeclared` is warning (open registry , v2 may promote)
  corpus_node_mapping:
    | this spec adds L6 NodeKind and EdgeKind variants AND their payloads as additive pairs within the #[non_exhaustive] carve-out declared by corpus-graph-unification ; the L6
    | closure introduced by this spec is {Domain , Component , Connection , EdgeType} for NodeKind and {Connects , Exposes} for EdgeKind ; their matched payload variants land in
    | the same code-landing PR per the type-safety tightening rule ; the prerequisite spec never named these variants and is not amended ; Port is NOT a NodeKind variant in v1
    | (ports live as a Vec of String attribute on Component payload) ; Mixin is NOT a NodeKind variant (mixins are dropped from v1 entirely) ; ImplementedBy is NOT an EdgeKind
    | variant (no spec populates it in v1) ; Composes is NOT an EdgeKind variant in v1 (no spec populates it -- the previous draft's `composes:` component attribute was dropped per
    | the Boundary out clause , so no surface construct lowers to a Composes edge)
  march_ast_placement:
    | the placement of L6 AST node types ; this spec extends `lang/ast` additively with the new node types (`MarchFile` , `Domain` , `Component` , `EdgeDecl` , `EdgeTypeDecl` ,
    | `Connection` , `UsesStatement`) ; NO new `lang/march-ast` crate is created ; a separate crate would force a circular import between L7 and L6 AST crates and would split the
    | AST surface that the unified parser writes to ; note the AST struct that represents an edge declaration is named `EdgeDecl` to avoid collision with the `Edge` type owned by
    | `internal/graph-core` per corpus-graph-unification
  feature_attachment_v1:
    | the policy that L7-to-L6 attachment is PURELY COMPUTED -- the resolved attachment set is derived from the unique L6 components a feature reaches via its {uses_statement}
    | imports together with the {cross_layer_ref} placeholders in its rule chips and rule text ; attachment is DERIVED , never declared ; there is NO explicit attachment header ;
    | the resolved set is surfaced by the `mast describe attached <spec-id>` subcommand
  attached_to_describe:
    | the `mast describe attached <spec-id>` subcommand that returns the resolved set of L6 components an L7 spec attaches to ; the set is COMPUTED from the spec's {uses_statement}
    | imports plus the {cross_layer_ref} placeholders in rule chips and rule text ; attachment is derived , never declared
  cli_additions:
    | the additive-only CLI surface extensions introduced by this spec ; no new top-level verb per cli-api-contract R1's closed set ; new list subcommands `mast list
    | components|connections|domains|edge-types` ; new `--edge connects` value on `mast graph` ; new `mast describe component <id>` , `mast describe domain <id>` , and `mast
    | describe attached <spec-id>` ; new `--kind march` flag on `mast spec create`
  graph_core_target:
    | the workspace-internal crate at `internal/graph-core/` introduced by corpus-graph-unification ; THIS spec adds L6 variant bodies to its NodeKind and EdgeKind enums
  resolver_target:
    | the linker resolve phase implementation at `lint/src/lib.rs` extended by THIS spec to walk {uses_statement} entries , populate {uses_name_table} , and resolve cross-layer /
    | cross-domain refs against the matched source spec's Exports
  store_target:
    | the existing `store/` crate extended by THIS spec with L6 facet methods (`domains` , `components` , `connections` , `edge_types`) ; zero-third-party-dependency preserved ;
    | the `Pos` type is consumed via {pos_reexport_via_graph_core} carve-out from corpus-graph-unification
  pos_reexport_via_graph_core:
    | the architectural carve-out that mast-store does NOT import `lang/ast` directly ; instead `internal/graph-core` (from corpus-graph-unification) re-exports the ast `Pos` type
    | via `pub use mast_lang_ast::Pos` and mast-store consumes `Pos` through `internal/graph-core` ; lang-ast appears in mast-store's transitive closure only through this re-export
    | ; this preserves the data-plane zero-third-party-dependency intent AND avoids a direct store-to-lang-ast edge in build-topology
  exports_default_l6:
    | the rule that an L6 `.march` file with NO explicit `Exports` block has a default exported set equal to every `Component` , every named `EdgeDecl` ID , and the file's single
    | `Domain` declared in the file ; `EdgeTypeDecl` is NOT in the `.march` default exports because edge-type declarations belong to the `.mtypes` file kind , not `.march` ; the
    | `.mtypes` default exported set is every `EdgeTypeDecl` , and the `.mspec` default exported set remains Define names (unchanged per lint-linker-phases R3) ; this generalizes
    | lint-linker-phases R3's L7 default (Define-only) to L6/L5 ; the upstream amendment landed in lint-linker-phases as part of this PR
  linker_phases_follow_up:
    | the requirement that a separate follow-up patch to lint-linker-phases lands a v2 revision that records the {exports_default_l6} rule generalizing R3's default-exported-set ;
    | this spec depends on lint-linker-phases >= 2 to record that the amendment is the prerequisite
  unified_grammar_extension:
    | the additive extension of `grammar/spec.ebnf` from its current L7-only scope to cover ALL THREE file kinds (`.mspec` , `.march` , `.mtypes`) ; the file declares one start
    | symbol `file = mspec_file | march_file | mtypes_file` where the alternatives differ ONLY in their body productions ; header , preamble blocks , and shared block productions
    | (References , Targets , Depends on , Define , Exports , Boundary , Invariants) appear EXACTLY ONCE in the file and are referenced from each of the three file alternatives ;
    | the {uses_statement} production is layer-agnostic and lives once in the grammar , accepted wherever a top-level statement is admitted ; `grammar/march.ebnf` and
    | `grammar/mtypes.ebnf` are NOT created -- the previous draft's two separate grammar files are eliminated
  grammar_line_budget:
    | the line-count accounting for the unified grammar ; the spec grammar `grammar/spec.ebnf` currently uses 82 lines ; adding the {uses_statement} production costs 6 lines (one
    | rule per production fragment) , adding the L6 productions (component_decl , edges_block , edge_line , arrow , attribute_line , march_file alternative) costs 60 to 80 lines ,
    | and adding the L5 productions (edge_types_block , edge_type_decl , default_edge_type field , mtypes_file alternative) costs 20 to 30 lines ; the total projected line count is
    | in the range 170 to 200 lines ; the upstream amendment to grammar-contract raises the cap from 100 to 200 per {grammar_contract_follow_up}
  grammar_contract_follow_up:
    | the requirement that a separate follow-up patch to grammar-contract lands a v2 revision that amends R2's `hundred_line_cap` and `line_budget` definitions to declare a
    | `two_hundred_line_cap` value of 200 instead of 100 , so that {unified_grammar_extension} fits under the cap ; this spec depends on grammar-contract >= 2 to record the
    | prerequisite ; the actual grammar-contract text patch is a separate landing
  build_topology_amendment_shape:
    | the shape of the build-topology v3 amendment THIS spec requires ; build-topology declares ONE new workspace crate -- {layer_dispatch_crate} -- under the lang_tree , and notes
    | that `lang/lexer` , `lang/parser` , and `lang/ast` are extended additively (no new crates for those) ; the previous draft's `lang-march-parser` , `lang-march-types-parser` ,
    | `lang-march-lexer` , and `lang-march-ast` crates are ELIMINATED ; net delta is ONE new crate , THREE extended crates

Boundary
  in:
    | the `.march` and `.mtypes` file formats including their unified grammar productions , the shared parser entry , the AST shape extension , and reuse of the
    | {header_field_model}
  in:
    | the {layer_dispatch_crate} that owns file-extension-to-{file_kind} dispatch at the top of the parser pipeline ; lang-lexer's public constructor signature is UNCHANGED by this
    | spec ; lang-parser's public entry gains a {file_kind} parameter per {unified_parser_entry}
  in:
    | the {lexer_extension} adding the ARROW operator token to lang-lexer with {lexer_precedence} matching it before identifier extension on a longest-match basis ; LBRACKET and
    | RBRACKET are pre-existing and reused unchanged
  in: the `Edges` , `EdgeTypes` , and component-attribute declaration syntaxes
  in: the {arrow_syntax} with required edge IDs , directed-only edges , and exactly one edge-type name inside the brackets (no mixin chains , no bidirectional form in v1)
  in:
    | the {uses_statement} line-level production , its layer-agnostic semantics , the {uses_kind_set} closed kind set , the {uses_name_table} per-file map , and the curly-brace
    | {placeholder_extension} resolution model with {reserved_prefix_collision} carve-out
  in: the {resolver_phase} placement inside the linker resolve phase and the {resolver_severity_catalog} with its closed `uses/*` code set
  in: the {corpus_node_mapping} from L6 surface constructs to NodeKind and EdgeKind variant bodies on the unified ADT from corpus-graph-unification
  in: the {feature_attachment_v1} policy computing L7-to-L6 attachment from {uses_statement} imports and {cross_layer_ref} mentions
  in: the `mast describe attached <spec-id>` subcommand surfacing the computed attachment set per {attached_to_describe}
  in: the {default_edge_type} field on {mtypes_file} headers admitting empty-bracket `-[]->` defaulting for projects with uniform transport (for example all-Rust workspaces)
  in: the {exports_default_l6} rule giving `.march` files an L6-appropriate default exported set when no `Exports` block is present
  in: the additive CLI extensions enumerated by {cli_additions}
  in:
    | the {unified_grammar_extension} bringing all three file kinds under one grammar file at `grammar/spec.ebnf` ; the upstream {grammar_contract_follow_up} raises the line cap
    | from 100 to 200 ; no `grammar/march.ebnf` or `grammar/mtypes.ebnf` file is created
  in: the {build_topology_amendment_shape} naming ONLY {layer_dispatch_crate} as a new crate and recording that lang-lexer , lang-parser , and lang-ast are extended additively
  in: the AST struct rename from `Edge` to `EdgeDecl` to avoid collision with `internal/graph-core::Edge`
  out: the L5 `.minfra` infrastructure layer and any of its grammars , parsers , or AST nodes
  out: per-domain edge-type declarations ; v1 places all edge types in one project-global {mtypes_file} ; v2 may permit per-domain overrides with `Exports`-style visibility
  out:
    | content-pinning of cross-layer or cross-domain references via a lockfile ; deferred to v2 as a parallel of cites.mspec content-pinning ; v1 cross-layer references are
    | resolved by ID equality only
  out: the substantive contents of any specific {mtypes_file} declared by a downstream project ; this spec defines the format , not the vocabulary
  out: promotion of `edge-type-undeclared` from warning to error ; v2 config flag for open registry versus closed registry
  out: filesystem layout conventions for storing {march_file} content beyond the existing `mast.toml` specs root resolution
  out:
    | edge mixins , mixin chains , space-separated multi-tag bracket syntax , a `NodeKind::Mixin` variant , the `EdgeMixins` block in the {mtypes_file} header , and any `--filter`
    | query on `mast graph` that selects mixin subsets ; mixins are dropped from v1 entirely because flat distinct edge-type names cover the use case ; deferred until a real use
    | case appears
  out:
    | bidirectional edges with the `<-[<type>]->` arrow form ; their ADT lowering (whether to store as one bidirectional Edge , two directed Edges , or a new EdgeKind variant) is
    | unspecified in v1 ; v1 admits directed edges only
  out:
    | the `composes:` attribute on `component` declarations ; under-defined in the original draft (what kind of edge does it produce in the corpus , what cardinality does it have ,
    | what visibility implications does it carry) ; deferred until a real use case appears
  out:
    | behavioral `Invariants` blocks inside `.march` files ; deferred to a v2 of this spec ; in v1 the behavioral-invariant slot remains a property of `.mspec` files only (the
    | `parse(format(X)) == X` law for example continues to live in `lang-format`)
  out: a `NodeKind::Port` or `NodeKind::Mixin` variant ; per {corpus_node_mapping} , ports are a Vec of String attribute on Component payload and mixins do not exist in v1
  out:
    | the `EdgeKind::ImplementedBy` variant from corpus-graph-unification's reservation list ; no L6 spec populates it in v1 ; if needed in v2 it will be added by an explicit
    | amendment
  out:
    | auto-materialization of L7 `Depends on` edges into L6 `Connects` edges ; v1 keeps the two views separate by design (Depends on is for spec lifecycle , Connects is for
    | architectural facts) ; the recommended pattern is to declare L7 Depends on for spec lifecycle and L6 Connects for runtime/build-time connections , accepting the overlap ;
    | merging the two views is deferred to v2
  out: mast.lock-style content-pinned identity for cross-layer references ; parallels cites.mspec content-pinning ; deferred to v2

Compliance mast-governance
  certified: yes

Invariant I1.mspec_backward_compat [active]
  | every existing `.mspec` file in the corpus MUST parse unchanged after this spec is implemented ; {layer_dispatch_crate} MUST select FileKind::Mspec from the `.mspec` extension
  | and dispatch to {unified_parser_entry} with `kind = FileKind::Mspec` ; the mspec body production in the parser is unchanged from today

Invariant I2.extension_driven_dispatch [active]
  | the parser-fork decision MUST be driven by file extension via {layer_dispatch_crate} , NOT by a `lang:` header sniff ; the `lang:` header field continues to drive VERSION
  | dispatch WITHIN a layer

Invariant I3.lexer_signature_unchanged [active]
  | the lexer constructor signature MUST be unchanged from lang-lexer ; the {file_kind} concern lives in {layer_dispatch_crate} above the lexer and is passed to
  | {unified_parser_entry} as a function argument , NOT baked into either the lexer or its constructor

Invariant I4.single_crate_architecture [active]
  | there MUST be exactly ONE lexer , ONE parser entry point , ONE unified grammar file , and ONE layer-dispatch shim ; the previous draft's sibling-crate architecture
  | (lang-march-parser , lang-march-types-parser , lang-march-lexer , lang-march-ast) is forbidden

Invariant I5.no_new_cli_verbs [active]
  the closed top-level CLI verb set declared by cli-api-contract R1 MUST NOT grow ; every L6 CLI surface lands as a subcommand under an existing verb per {cli_additions}

Invariant I6.single_resolution_machinery [active]
  the {uses_statement} mechanism MUST be the single resolution machinery for both {cross_layer_ref} and {cross_domain_ref} ; introducing a second per-case mechanism is forbidden

Invariant I7.sole_grammar_file [active]
  | the unified grammar file at `grammar/spec.ebnf` MUST be the SOLE grammar file for `.mspec` , `.march` , and `.mtypes` ; creating `grammar/march.ebnf` or `grammar/mtypes.ebnf`
  | is forbidden

Invariant I8.store_zero_deps [active]
  | the store crate MUST remain zero-third-party-dependency per data-plane ; the {corpus_node_mapping} reuses the ADT skeleton from corpus-graph-unification without introducing any
  | new external dependency ; `Pos` is consumed via {pos_reexport_via_graph_core}

Invariant I9.explicit_edge_ids [active]
  | every {edge_declaration} in a {march_file} MUST carry an explicit edge ID , and the brackets MUST contain exactly one edge-type name OR be empty (in which case
  | {default_edge_type} must be declared in the project's {mtypes_file}) ; anonymous edges and chained multi-name brackets are not parseable in v1

Invariant I10.disjoint_layer_vertices [active]
  the vertex sets of {layer_l5} , {layer_l6} , and {layer_l7} MUST remain disjoint ; a single corpus entity belongs to exactly one layer

Invariant I11.intra_layer_edges_only [active]
  | every Edge in the corpus MUST be intra-layer per corpus-graph-unification invariant.intra_layer_edges_only ; cross-layer references resolved from {uses_statement} entries are
  | emitted as CrossLayerLink entries in the corpus , NOT as primary edges

Rule R1 [active $unified_grammar $graph_core]
  Given the `.march` file format and the unified corpus ADT introduced by corpus-graph-unification
  Then
    | {unified_grammar_extension} MUST extend `grammar/spec.ebnf` additively to cover `.march` and `.mtypes` , and {graph_core_target} MUST be extended with the
    | {corpus_node_mapping} variant bodies for L6 NodeKinds and EdgeKinds
    MUST unified_grammar_only:
      | the grammar additions land in `grammar/spec.ebnf` ; NO new file at `grammar/march.ebnf` or `grammar/mtypes.ebnf` is created ; the previous draft's separate grammar files
      | are eliminated
    MUST one_start_symbol:
      | the unified grammar declares one start symbol `file = mspec_file | march_file | mtypes_file` where the three alternatives differ ONLY in their body productions ; header ,
      | preamble blocks , and shared block productions appear EXACTLY ONCE
    MUST node_kind_variants:
      | the `NodeKind` enum in {graph_core_target} gains the variants `Domain` , `Component` , `EdgeType` , and `Connection` AND their matched `NodePayload` variants `Domain` ,
      | `Component` , `EdgeType` , and `Connection` are added as additive pairs within the #[non_exhaustive] carve-out declared by corpus-graph-unification per
      | {corpus_node_mapping} ; the prerequisite spec never named these variants and is not amended ; Port and Mixin are NOT added per {corpus_node_mapping}
    MUST edge_kind_variants:
      | the `EdgeKind` enum in {graph_core_target} gains the variants `Connects` and `Exposes` AND their matched `EdgePayload` variants `Connects` and `Exposes` are added as
      | additive pairs within the #[non_exhaustive] carve-out declared by corpus-graph-unification per {corpus_node_mapping} ; ImplementedBy is NOT added per {corpus_node_mapping}
      | ; Composes is NOT added per {corpus_node_mapping} (no surface construct lowers to it in v1)
    success.disjoint_vertex_sets: a corpus walk that filters by layer returns disjoint sets of `NodeId` values for L6 and L7
    invariant.additive_only: the L6 variant bodies are additive ; no existing L7 variant in `NodeKind` or `EdgeKind` is renamed or removed

Rule R2 [active $unified_grammar]
  Cites grammar-contract.R2
  Given `grammar/spec.ebnf` is the canonical surface contract for all three file kinds per {unified_grammar_extension}
  Then
    | the line cap on `grammar/spec.ebnf` MUST be raised from 100 to 200 by the {grammar_contract_follow_up} so the unified grammar fits ; THIS spec depends on grammar-contract >=
    | 2 to record the prerequisite
    MUST line_cap_raised:
      | the {grammar_contract_follow_up} amends grammar-contract R2 to declare a `two_hundred_line_cap` value of 200 instead of `hundred_line_cap` value of 100 ; the budget test at
      | `grammar/tests/line_cap.rs` is owned by grammar-contract R2 and compares against 200
    MUST follow_up_landed_first: the {grammar_contract_follow_up} patch lands BEFORE the unified grammar grows past 100 lines so the budget test does not fail in CI
    MUST iso_ebnf_preserved: `grammar/spec.ebnf` continues to use ISO 14977 EBNF verbatim per grammar-contract R3 ; mixing dialects is forbidden
    MUST reuse_terminals:
      | the L6 and L5 productions reference terminals (`identifier` , `integer` , `newline` , `indent` , and the new `arrow`) by the same names the L7 productions use ; the lexer
      | is shared
    MUST single_file: there is exactly one grammar file and one budget test ; introducing `grammar/march.ebnf` , `grammar/mtypes.ebnf` , or a second budget test is forbidden
    invariant.unified_budget: enforcing one budget on one file lets L7 , L6 , and L5 grammar evolve under one accounting

Rule R3 [active $layer_dispatch]
  Given the parser pipeline recognizes three file kinds and shares all front-end and lexer machinery across them
  Then
    | {layer_dispatch_crate} MUST be a thin shim that reads the file extension , derives a {file_kind} value , lexes via the shared `lang/lexer` , and calls the unified entry
    | {unified_parser_entry} (named `parse_tokens` in the Rust crate ; the spec text writes it generically as `parse(tokens , kind)`) ; NO sentinel token is added to the token
    | stream and the lexer is NOT parameterized by {file_kind}
    MUST crate_path:
      | the new crate lives at `lang/layer-dispatch/` ; package name `mast-lang-layer-dispatch` ; size target is 30 lines of Rust and no more than 50 lines (current count is 43)
    MUST one_public_function:
      | the public API is exactly one function `parse_file(path: &Path) -> Result<(Ast , Vec<ParseError>) , ParseError>` ; the outer `Err` covers the IO-failure and
      | unknown-extension cases that lang-parser R2 calls out as nil_ast_on_io_failure ; the inner `Ok((Ast , Vec<ParseError>))` propagates the unified `parse_tokens` return shape
      | ; no other layer-specific logic lives in this crate
    MUST extension_to_filekind:
      | the shim inspects the file extension (`.mspec` , `.march` , or `.mtypes`) and maps it to a {file_kind} enum value ; unrecognized extensions return a
      | `ParseError::UnknownExtension`
    MUST calls_unified_entry:
      | the shim calls the unified {unified_parser_entry} `parse_tokens(tokens: &mut TokenStream , kind: FileKind) -> (Ast , Vec<ParseError>)` and wraps it in `Ok((ast , errors))`
      | ; it does NOT branch between sibling parser crates because no such crates exist
    MUST NO_sentinel_token:
      | the lexer does NOT receive {file_kind} on its constructor and does NOT emit a `Begin(FileKind)` sentinel token ; the {file_kind} flows through the parser's function
      | argument , not the token stream
    MUST NOT lexer_constructor_change:
      | lang-lexer's public constructor signature MUST NOT change ; this preserves backward compatibility for any code that constructs a lexer directly
    MUST NOT lang_header_sniff:
      | dispatch MUST NOT inspect the `lang:` header field to choose between layer grammars ; a residual `lang:` header is optional in mast/3 and , when present , is validated
      | against the extension by the linter (`LangExtensionMismatch`) , never consulted for dispatch
    MUST single_lexer_single_parser:
      | there is exactly one lexer crate AND exactly one parser crate ; the shared front-end (header , References , Targets , Depends on , Define , Exports , Boundary , Invariants)
      | is implemented once and the body production forks on {file_kind} via private helpers like `parse_mspec_body` , `parse_march_body` , and `parse_mtypes_body` -- those are
      | private organization details , not separate crates
    success.unambiguous_fork:
      | a malformed `.march` file with `lang: mast/2` at the top still routes to the march body production via `kind = FileKind::March` , and the linter (not the parser) flags the
      | lang mismatch
    invariant.empty_input_carveout: an empty file is dispatched by extension exactly as a non-empty file ; an empty token stream is a parse error in the receiving parser body

Rule R4 [active $parser_ext]
  Cites lang-parser.R11
  Given a `.march` or `.mtypes` file is lexed and the resulting token stream is passed to {unified_parser_entry}
  Then
    | the parser MUST share its entire front-end across all three file kinds and fork ONLY on the body production via the `kind: FileKind` parameter ; NO new parser crate is
    | created
    MUST shared_front_end:
      | the recursive-descent parser implements header , References , Targets , Depends on , Define , Exports , Boundary , and Invariants exactly once ; these productions are
      | file-kind-agnostic
    MUST body_dispatch:
      | after the shared front-end is parsed , the parser dispatches on {file_kind} to a private body helper (`parse_mspec_body` , `parse_march_body` , or `parse_mtypes_body`) ;
      | these helpers are private functions in `lang/parser/` , not separate crates
    MUST extended_in_place: `lang/parser/` is extended additively ; the previous draft's `lang/march-parser/` and `lang/march-types-parser/` sibling crates are NOT created
    MUST parses_header: the shared front-end accepts the unified {header_field_model} for every file kind
    MUST parses_components:
      | the `parse_march_body` helper recognizes the component-kind keyword-position declaration syntax per march-typing R3 and the `extends BaseComponent` form , followed by
      | indented `port:` , `expose:` , and `composes:` attribute lines ; the mast/2-era `: TypeName` suffix is removed from the grammar per march-typing
    MUST parses_edges_block:
      | the `parse_march_body` helper recognizes the `Edges` block , each {edge_declaration} line , and the {arrow_syntax} with directed-only arrows and exactly one edge-type name
      | (or empty brackets when {default_edge_type} is declared in the project's {mtypes_file})
    MUST parses_uses_statement:
      | the shared front-end recognizes the line-level {uses_statement} production per R10 ; the statement is layer-agnostic and may appear in any file kind wherever a top-level
      | statement is admitted
    MUST reserved_prefix_uses_rejection:
      | the parser accepts every `<name>` literal on the right-hand side of a {uses_statement} entry per the deferred-validation policy of lang-parser R11 ; the lint validator
      | rejects names colliding with reserved prefixes (currently `success` , `invariant`) as `uses/reserved-prefix-collision` at error severity per {reserved_prefix_collision}
    MUST deferred_validation: per the parser policy in lang-parser R11 , the parser MUST accept semantically suspect input and defer rejection to the linter and resolver
    MUST non_nil_partial_ast: per lang-parser R1 , the entry point returns a non-nil partial AST even when the error slice is non-empty , for IDE integration
    invariant.one_parser_entry:
      | there is exactly one public parser entry function {unified_parser_entry} ; importers of `lang/parser` see one signature `parse(tokens , kind)` , not three

Rule R5 [active $march_ast]
  Given the new L6 AST node types are needed for {march_file} representation
  Then `lang/ast/` MUST be extended additively with the new node types per {march_ast_placement} ; NO `lang/march-ast` crate is created
    MUST new_node_types:
      | `lang/ast/src/lib.rs` gains `MarchFile` , `Domain` , `Component` , `EdgeDecl` , `EdgeTypeDecl` , `Connection` , and `UsesStatement` struct types ; the edge-declaration
      | struct is named `EdgeDecl` NOT `Edge` to avoid collision with the `Edge` type owned by `internal/graph-core` per corpus-graph-unification
    MUST extended_in_place: `lang/ast/` is extended additively ; the previous draft's `lang/march-ast/` sibling crate is NOT created
    MUST header_field_reuse:
      | the `MarchFile` struct reuses the existing `HeaderField` slice from custom-headers verbatim ; the `spec` , `title` , `status` , `version` core fields (plus the optional
      | `lang`) are typed convenience projections per lang-ast R2
    MUST position_tracking: every new node type carries a `Pos` field with 1-based line and column per lang-ast R1
    MUST component_struct_shape:
      | `Component` carries `component_kind: ComponentKind` (the keyword-position kind per march-typing R2 , defaulting to the generic `component`) , `name: String` , `extends:
      | Option of String` , `ports: Vec of String` (port names attached to this component , NOT a separate Port AST type) , `exposes: Vec of String` , `composes: Vec of
      | ComponentRef` (refs parsed from `composes:` attribute lines per march-typing) , and `pos: Pos`
    MUST edge_decl_struct_shape:
      | `EdgeDecl` carries `id: String` , `from: String` , `to: String` , `edge_type: Option of String` where None indicates the empty-bracket case requiring {default_edge_type}
      | resolution , and `pos: Pos` ; there is no `bidirectional` field (directed-only in v1) and no `chain` field (no mixin chains in v1)
    MUST single_ast_surface:
      | cross-layer refs inside `.mspec` rule text MUST traverse the same AST crate as L7 nodes ; placing L6 types in a separate crate would force a circular import between L7 and
      | L6 AST crates and split the surface the unified parser writes to
    invariant.single_ast_crate: there is exactly one `lang/ast` crate that owns AST node types for all parseable file kinds ; the unified parser depends on it

Rule R6 [active $parser_ext]
  Given a {component} declaration appears in a {march_file}
  Then the parser MUST recognize the header-field-style attribute body and produce a `Component` AST node per R5's component_struct_shape
    MUST header_line_shape:
      | the component header line is `<kind> <Name>` where `<kind>` is the component-kind keyword in first position (the generic `component` or a declared component-type per
      | march-typing R3) , optionally followed by `extends <BaseName>` ; the mast/2-era `: TypeName` suffix is removed and encountering a colon after the component name is a parse
      | error directing the author to the keyword-position syntax
    MUST attribute_indent:
      | attribute lines (`port:` , `expose:` , `composes:`) are indented at exactly one indent (two spaces) below the component header , matching the {header_field_model} indent
      | convention for spec-grammar block entries
    MUST port_attribute:
      | `port: <name>` adds a port name (String) to the component's `ports` slice ; multiple `port:` lines in one body are concatenated in document order ; ports are payload
      | attributes , NOT first-class corpus nodes
    MUST expose_attribute: `expose: <component>.<port>` adds dotted refs to the `exposes` slice ; the parser stores raw strings , validation deferred to the linker
    MUST component_kind_default: a declaration using the generic `component` keyword yields `component_kind = "component"` ; the kind keyword text is stored verbatim otherwise
    MUST extends_optional: the `extends BaseName` suffix is optional ; the parser stores the raw name , resolution deferred to the linker
    MUST composes_attribute:
      | `composes: <name> , <name>` lines are recognized and their comma-separated component refs stored on the Component's `composes` field per march-typing R3 ; resolution and
      | cycle detection are deferred to the linker per march-typing R5

Rule R7 [active $parser_ext]
  Cites lang-parser.R11
  Given the `Edges` block in a {march_file}
  Then
    | every {edge_declaration} MUST carry an explicit edge ID and the {arrow_syntax} per R8 ; the bracket contains exactly one edge-type name OR is empty (defaulting to
    | {default_edge_type})
    MUST required_edge_id: every line in the `Edges` block matches `edge <id>: <from> <arrow> <to>` ; an edge declaration without `edge <id>:` is a parse error
    MUST edge_id_uniqueness_local: per-file the {edge_id_uniqueness} invariant is enforced by the linker (NOT the parser) so the parser still emits a partial AST on duplicate IDs
    MUST arrow_required: the parser rejects lines with no arrow operator ; the arrow MUST be `-[<type>]->` (directed only , exactly one edge-type name OR empty brackets)
    MUST NOT bidirectional:
      | the parser MUST NOT accept the `<-[<type>]->` bidirectional arrow form in v1 ; encountering it is a parse error ; bidirectional edges are deferred per the Boundary out
      | clause
    MUST single_name_or_empty:
      | the bracket contains exactly one identifier OR is empty ; multi-name space-separated chains are NOT accepted (mixins are dropped per the Boundary out clause)
    MUST empty_bracket_requires_default:
      | an edge declaration with empty brackets `-[]->` is accepted by the parser only when the project's {mtypes_file} declares a {default_edge_type} ; the linker (not the parser)
      | verifies this and emits `edge-type-undeclared` when the default is missing

Rule R8 [active $unified_grammar]
  Given the {arrow_syntax} surface syntax and the {lexer_extension} that adds the ARROW token
  Then
    | the unified grammar at `grammar/spec.ebnf` MUST define the EBNF productions for the directed arrow form with single-name-or-empty brackets , reusing the new `arrow` terminal
    | contributed by {lexer_extension} ; AND `lang/lexer/` MUST be extended additively per {lexer_extension} with the new ARROW token for the `->` operator , honoring
    | {lexer_precedence} -- the token-level contract is anchored by lang-lexer R14 and lang-token R1
    MUST directed_arrow: the grammar declares the directed edge production with the `-[type]->` arrow form ; `type` is a single identifier OR empty
    MUST NOT bidirectional_arrow: the grammar MUST NOT contain a production for the bidirectional arrow form ; it is deferred per the Boundary out clause
    MUST single_type_token: the grammar declares the type slot as one identifier OR an empty sequence ; no chain , no space-separated multi-name production
    MUST edge_line: the grammar declares an `edge_line` production at one indent of the form `edge <id> : <from> <arrow> <to>` followed by newline
    MUST edges_block: the grammar declares an `edges_block` production with the `Edges` keyword and one or more edge_line entries
    MUST arrow_terminal: the grammar references a new terminal `arrow` corresponding to the ARROW token contributed by {lexer_extension}
    MUST lexer_arrow_token:
      | `lang/lexer/` gains a new ARROW variant on its `Type` enum emitted when the source contains the two-character sequence `->` ; this is additive -- no existing variant is
      | renamed or removed ; the per-token contract is owned by lang-lexer R14
    MUST lexer_precedence_rule:
      | per {lexer_precedence} , the lexer matches ARROW BEFORE identifier extension on a longest-match basis so `foo->bar` lexes as `IDENT(foo) , ARROW , IDENT(bar)` ; without
      | this precedence the dash would be consumed greedily by identifier
    MUST non_breaking_for_mspec: mspec source text does not contain `->` so every existing `.mspec` file tokenizes byte-identically to before this lexer extension
    invariant.no_anonymous: there is no production for an anonymous edge in the unified grammar ; v1 is closed on this point
    invariant.no_mixins: there is no production for a mixin chain in the unified grammar ; mixins are dropped from v1 entirely

Rule R9 [active $parser_ext]
  Given the project-global {mtypes_file} declares the edge-type vocabulary and the optional {default_edge_type}
  Then the unified parser's `parse_mtypes_body` helper MUST recognize the `.mtypes` file kind dispatched by extension ; NO new parser crate is created
    MUST mtypes_body_helper:
      | `parse_mtypes_body` is a private function inside `lang/parser/` that handles the body of an `.mtypes` file ; it shares the front-end (header , References , Targets ,
      | Depends on , Define , Exports , Boundary , Invariants) with all other file kinds
    MUST header_shape:
      | an {mtypes_file} carries the same core header fields as a {march_file} (`spec:` , `title:` , `status:` , `version:`) with the `spec:` value naming the project edge-type
      | vocabulary ; the optional `lang:` header , when present , must be `march-types/1` per the linter's extension match
    MUST default_edge_type_field:
      | the {mtypes_file} header accepts an OPTIONAL `default-edge-type:` field whose value is the name of a declared {edge_type} ; when present , empty-bracket edge declarations
      | in `.march` files inherit this default
    MUST edge_types_block:
      | the parser recognizes the `EdgeTypes` block whose entries are `edge-type <name>` header lines with indented attribute bodies of `<attr-key>: <value>` lines , and the
      | `ComponentTypes` block per march-typing R1
    MUST NOT edge_mixins_block: the parser MUST NOT accept an `EdgeMixins` block in v1 ; encountering one is a parse error ; mixins are dropped per the Boundary out clause
    MUST one_per_project:
      | the v1 convention is exactly one {mtypes_file} per project ; the index discovery walker locates it at project root or under `specs/` per mast.toml ; a second {mtypes_file}
      | is reported as a linker error per {resolver_severity_catalog}
    invariant.shared_lexer_and_parser:
      | `parse_mtypes_body` consumes the same lexer and the same shared front-end as `parse_mspec_body` and `parse_march_body` ; dispatch is via {layer_dispatch_crate} passing
      | `kind = FileKind::MarchTypes` to {unified_parser_entry}

Rule R10 [active $unified_grammar]
  Given the {uses_statement} is the line-level cross-layer cross-domain mechanism , layer-agnostic , available to all three file kinds
  Then
    | the unified grammar at `grammar/spec.ebnf` MUST declare the {uses_statement} production EXACTLY ONCE and accept it anywhere a top-level statement is admitted across the three
    | file alternatives
    MUST production_location:
      | the production lives in `grammar/spec.ebnf` of the form `uses_statement = "uses" , "{" , uses_entries , "}" , "from" , identifier , newline ;` with `uses_entries =
      | uses_entry , { "," , uses_entry } ;` and `uses_entry = uses_kind , ":" , identifier ;`
    MUST closed_kind_set:
      | the production declares `uses_kind` as the closed alternation of the literal kind keywords drawn from {uses_kind_set} -- exactly `component | edge | edge-type | rule |
      | define | spec` ; any other literal in the kind slot is accepted by the parser per the deferred-validation policy and rejected by the lint validator as `uses/unknown-kind`
      | warning per {resolver_severity_catalog}
    MUST shared_once:
      | the {uses_statement} production appears EXACTLY ONCE in `grammar/spec.ebnf` and is referenced from `mspec_file` , `march_file` , and `mtypes_file` alternatives via the
      | shared top-level production
    MUST layer_agnostic: the production is layer-agnostic ; the same shape applies verbatim to every file kind
    MUST optional: the {uses_statement} is optional ; a file without any uses-statement parses successfully and exposes no cross-layer names
    MUST no_phase_slot:
      | the {uses_statement} is NOT a preamble block and consumes NO phase number in lang-parser R5's phase_map ; this distinguishes it from `References` , `Targets` , `Depends on`
      | , `Exports` , `Define` , `Boundary` , and `Invariants` which are phase-ordered blocks
    MUST contributes_dep_edge:
      | each uses_statement contributes one edge to the linker's dependency graph from the importing spec to the source spec ID per lint-linker-graph R2 uses_statement_edge

Rule R11 [active $resolver]
  Cites lint-linker-phases.R7
  Given a curly-brace placeholder appears in rule text , invariants , or a {cross_layer_ref} or {cross_domain_ref} position
  Then {resolver_target} MUST extend the existing single-dot `placeholder` production to N dotted segments and apply the {resolution_precedence} at lookup time
    MUST grammar_extension:
      | the `placeholder` production in the unified grammar is amended to accept one identifier followed by zero or more dot-identifier segments , replacing the previous
      | single-optional-dot form ; the amendment lives in `grammar/spec.ebnf` and applies to all three file kinds
    MUST reserved_prefix_first:
      | at resolve time , if the first segment is `success` or any other prefix reserved by lint-reserved-prefixes , the placeholder is ALWAYS a reserved-constraint-key reference
      | per {reserved_prefix_collision} ; uses-name matching is skipped ; this holds REGARDLESS of any (illegal) uses-statement declaration of the same name
    MUST resolution_precedence_uses:
      | when the first segment is NOT a reserved prefix , it is matched FIRST against the importing spec or domain's {uses_name_table} for cross-layer or cross-domain reference ;
      | if matched , the reference is {cross_layer_ref} when source is L7 or {cross_domain_ref} when source is L6
    MUST resolution_precedence_fallback:
      | if the first segment does NOT match any uses-name (and is not a reserved prefix) , the placeholder falls through to local Define table per lint-linker-phases R7's order
      | chain
    MUST name_collision_error:
      | when two uses-statement entries in the same file declare the same name , the resolver emits `uses/name-collision` at error severity per {resolver_severity_catalog} ; the
      | error is reported at the position of the second entry per lang-parser R3's duplicate-handling pattern
    success.cross_layer_works:
      | a `.mspec` rule containing arch.UserService curly-brace placeholder with a `uses` statement importing `component:UserService from arch` resolves to the `UserService`
      | Component node in `arch/user-domain.march`
    success.cross_domain_works:
      | a `.march` file's `expose:` value containing billing.payments curly-brace placeholder with a `uses` statement importing `component:payments from billing` resolves to the
      | `payments` exposed-port string on a component in `arch/billing.march`
    success.reserved_prefix_protected:
      | a `.mspec` rule containing success.foo curly-brace placeholder is ALWAYS resolved as the reserved success-constraint reference per lint-reserved-prefixes ; even an
      | (illegal) uses-statement declaration importing a name `success` does NOT shadow it -- the entry is rejected at lint time per {reserved_prefix_collision}

Rule R12 [active $resolver]
  Cites lint-linker-phases.R7
  Given the {uses_statement} entries are resolved by the linker
  Then {resolver_target} MUST place the resolution logic in the existing {resolver_phase} with the {resolver_severity_catalog}
    MUST phase_placement:
      | resolution of {uses_statement} entries runs in the same dependency-first resolve phase order as `Depends on` ; each entry contributes one edge to the linker's dependency
      | graph per R10 contributes_dep_edge
    MUST severities_closed: the catalog of {uses_statement} resolution diagnostics is exactly {resolver_severity_catalog} ; new severities require an amendment to this spec
    MUST unknown_kind_warning:
      | a {uses_statement} entry whose kind slot is not one of {uses_kind_set} emits `uses/unknown-kind` at warning severity ; the v1 placement is open and may be promoted to error
    MUST reserved_prefix_collision_error:
      | a {uses_statement} entry whose name collides with any reserved prefix declared by lint-reserved-prefixes emits `uses/reserved-prefix-collision` at error severity per
      | {reserved_prefix_collision}
    MUST name_collision_error:
      | two {uses_statement} entries in the same file declaring the same name emit `uses/name-collision` at error severity ; the error is reported at the position of the second
      | entry per lang-parser R3's duplicate-handling pattern
    MUST edge_type_undeclared_warning:
      | an {edge_declaration} naming an edge-type name not declared by any {mtypes_file} in the project , OR using empty brackets when no {default_edge_type} is declared , emits
      | `edge-type-undeclared` at warning severity ; v1 keeps the registry open ; v2 mast.toml may promote to error
    invariant.no_severity_rewrite: per AGENTS.md , no downstream layer rewrites the resolver's severity ; check copies severities from the resolver verbatim

Rule R13 [active $store]
  Given the {corpus_node_mapping} introduces L6 NodeKinds and EdgeKinds atop the unified ADT from corpus-graph-unification
  Then
    | {store_target} MUST expose L6 entities through new named facet methods following data-plane's facet conventions , the underlying graph traversal MUST reuse the single generic
    | walk engine from corpus-graph-unification , AND `Corpus::from_specs` MUST project both L6 nodes/edges AND the linker's resolved cross-layer / cross-domain references from
    | `SpecGraph` into the corpus nodes , edges , and `cross_layer_links` Vecs so the facets and traversal surface return real data
    MUST domain_facet: {store_target} gains a `domains` facet method returning a fresh sorted slice of every L6 domain in the corpus
    MUST component_facet: {store_target} gains `components` and `components_by_domain` facet methods returning fresh sorted slices
    MUST connection_facet: {store_target} gains a `connections` facet method returning every {edge_declaration} in the corpus
    MUST edge_type_facet: {store_target} gains an `edge_types` facet method returning every {edge_type} declared by any {mtypes_file}
    MUST fresh_vec_returns: every new facet returns a fresh `Vec` so callers cannot mutate corpus state , per data-plane's fresh-vec invariant
    MUST zero_dep_preserved:
      | {store_target} MUST NOT gain any new third-party dependency to implement L6 facets ; `Pos` is consumed via {pos_reexport_via_graph_core} ; the underlying Node and Edge ADT
      | lives in the workspace-internal `internal/graph-core` crate
    MUST single_walk_engine:
      | graph traversal over L6 edges (for `mast graph X --edge connects`) reuses the generic walk engine introduced by corpus-graph-unification ; no per-edge-kind walker is added
    MUST l6_ingestion_source:
      | `Corpus::from_specs` consumes the linker's `SpecGraph` as the SOLE source of L6 entities and resolved cross-layer references ; the store does NOT walk the filesystem ,
      | parse `.march` / `.mtypes` files , or call `mast-lang-parser` directly ; this preserves the existing data-plane invariant that all parsing is delegated to `mast-lint::load`
    MUST domain_node_emission:
      | for every `Arch<Linked>` in `SpecGraph.archs` , `Corpus::from_specs` emits exactly one Node with id `NodeId::Domain(spec_id)` , kind `NodeKind::L6(L6NodeKind::Domain)` ,
      | payload `NodePayload::L6(L6NodePayload::Domain(DomainData{...}))` , and `Layer::L6Arch` ; the `spec_id` IS the `.march` file's `spec:` header value per R20
      | `spec_value_is_domain_id`
    MUST component_and_connection_emission:
      | for every `Component` in the Arch's `mf` , Corpus emits one Node with id `NodeId::Component(domain_id , name)` , kind `NodeKind::L6(L6NodeKind::Component)` , and payload
      | carrying the component's `ports` and `exposes` raw strings ; for every `EdgeDecl` in `mf.edges` , Corpus emits one Node with id `NodeId::Connection(domain_id , edge_id)`
      | AND one Edge with kind `EdgeKind::L6(L6EdgeKind::Connects)` from the `EdgeDecl.from` Component to the `EdgeDecl.to` Component ; every emitted Node and Edge carries
      | `Layer::L6Arch`
    MUST edge_type_emission:
      | for every `Vocab<Linked>` in `SpecGraph.vocabs` , for every `EdgeTypeDecl` in the Vocab's `mf.edge_types` , Corpus emits one Node with id `NodeId::EdgeType(name)` , kind
      | `NodeKind::L6(L6NodeKind::EdgeType)` , and payload `NodePayload::L6(L6NodePayload::EdgeType(EdgeTypeData{attrs , ...}))` ; the edge-type name is globally unique per R9
      | `one_per_project`
    MUST exposes_emission:
      | for every `Component` in any `Arch<Linked>` , for every successfully-resolved `expose:` reference produced by Wave B2's resolver (the local same-domain case where the
      | target Component exists in the same Arch's `mf.components` ; AND the cross-domain case where Wave B2 materialized a `CrossLayerLink` whose `importing_spec_id` is an Arch id
      | and `target_kind` is `CrossLayerTargetKind::Component(other_domain_id , name)`) , Corpus emits one Edge with kind `EdgeKind::L6(L6EdgeKind::Exposes)` from the source
      | Component NodeId to the target Component NodeId AND payload `L6EdgePayload::Exposes(ExposeData{...})` ; both endpoints carry `Layer::L6Arch` per corpus-graph-unification
      | `invariant.intra_layer_edges_only` -- cross-domain refs are intra-LAYER (both L6) even though they cross a DOMAIN boundary , so they are primary Edges , NOT
      | `CrossLayerLink` corpus entries ; unresolved `expose:` entries do NOT produce an Edge
    MUST cross_layer_link_projection:
      | for every entry in `SpecGraph.cross_layer_links` whose `importing_spec_id` is a `Spec<Linked>` (L7 .mspec) id , `Corpus::from_specs` emits one
      | `mast_internal_graph_core::CrossLayerLink` entry in the corpus's `cross_layer_links` Vec per corpus-graph-unification R7 ; the projection maps
      | `CrossLayerTargetKind::Component(domain_id , name)` to `NodeId::Component(domain_id , name)` , `CrossLayerTargetKind::Connection(domain_id , edge_id)` to
      | `NodeId::Connection(domain_id , edge_id)` , `CrossLayerTargetKind::Domain(domain_id)` to `NodeId::Domain(domain_id)` , and `CrossLayerTargetKind::EdgeType(_vocab_id ,
      | name)` to `NodeId::EdgeType(name)` ; entries whose `importing_spec_id` is an Arch id are NOT projected here -- they are already covered by `exposes_emission` as primary
      | Edges
    invariant.disjoint_facets: an L7 entity is never returned from an L6 facet and vice versa ; the layer-disjoint invariant holds at the facet boundary
    invariant.l6_facets_populated:
      | after `Corpus::from_specs` completes , every Domain , Component , Connection , and EdgeType declared in any `.march` or `.mtypes` file in the project is reachable via the
      | corresponding facet method AND every Exposes / Connects edge resolved by Wave B2 is reachable via the walk engine over `EdgeKind::L6(L6EdgeKind::Exposes)` and
      | `EdgeKind::L6(L6EdgeKind::Connects)` ; the L6 facet stubs that returned empty `Vec` during Phase 1 and Phase 2 are completely replaced by real projections that delegate to
      | the existing `by_kind` index and walk engine

Rule R14 [active $cli_list $cli_describe $cli_spec $cli_graph]
  Cites cli-api-contract.R1
  Given the closed top-level CLI verb set declared by cli-api-contract R1 MUST NOT grow
  Then every L6 CLI surface lands as a subcommand under an existing verb per {cli_additions}
    MUST list_subcommands:
      | the list namespace gains `components` , `connections` , `domains` , and `edge-types` ; each inherits `--count` per cli-api-contract R9 and output invariance per R10
    MUST graph_edge_value:
      | the closed value-set for `mast graph --edge` declared by cli-api-contract R3 gains `connects` as a fifth value alongside `deps` , `extends` , `cites` ; the graph traversal
      | returns L6 component IDs reachable along L6 connection edges
    MUST describe_component:
      | a new `mast describe component <id>` subcommand returns a structured projection of one component including its ports (as strings) , exposed ports , and inbound and outbound
      | connections
    MUST describe_domain:
      | a new `mast describe domain <id>` subcommand returns a structured projection of one domain including its components , its uses-statement entries , and the domains that
      | depend on it
    MUST describe_attached:
      | a new `mast describe attached <spec-id>` subcommand returns the resolved set of L6 components an L7 spec attaches to , computed from the spec's {uses_statement} imports
      | plus the {cross_layer_ref} placeholders in rule chips and rule text per {attached_to_describe}
    MUST spec_create_kind_flag:
      | `mast spec create` gains a `--kind march|mspec` flag ; default is `mspec` for backward compatibility ; `--kind march` creates an `.march` file with the required march
      | header fields
    MUST NOT new_top_level: no new top-level verb is introduced ; the verb set remains exactly the list declared by cli-api-contract R1
    success.help_stays_closed: a contributor running `mast --help` after this spec lands sees the same top-level verb list ; only subcommand help pages change

Rule R15 [active $cli_describe $cli_spec]
  Given the {feature_attachment_v1} policy
  Then
    | L7-to-L6 attachment is PURELY COMPUTED -- the resolved set is derived from a feature's {uses_statement} imports plus the {cross_layer_ref} placeholders in its rule
    | chips and rule text ; attachment is DERIVED , never declared , and there is NO explicit attachment header
    MUST no_explicit_header:
      | there is NO `attached_to:` extension header in mast/3 ; the field is fully retired and carries no special handling -- a residual `attached_to:` header is treated as an
      | ordinary unknown extension field (`unknown-extension-field`) , not an attachment source , and its value never enters the resolved set
    MUST uses_derived:
      | the resolved attachment set is the unique L6 components imported via {uses_statement} (`uses { component:X } from <domain>`) together with the components named by
      | {cross_layer_ref} placeholders in rule chips , rule text , and invariants
    MUST describe_subcommand: the `mast describe attached <spec-id>` subcommand surfaces the resolved (computed) attachment set per {attached_to_describe}
    MUST domain_is_node:
      | the {domain} (one per {march_file}) is a first-class corpus node ; files are NOT corpus nodes ; queries that need file paths consult {store_target}'s `march_files` facet (a
      | thin helper) but layer-spanning analytics traverse the {domain} node
    success.computed_attachment_query:
      | a developer runs `mast describe attached feature-x` on an L7 spec that imports `uses { component:UserService } from arch` and sees `arch.UserService` in the returned set
    success.no_explicit_source:
      | a developer adds `attached_to: arch.Other` to a spec header , runs `mast lint check .` , sees an `unknown-extension-field` warning , and `mast describe attached feature-x`
      | does NOT include `arch.Other`

Rule R16 [active $resolver]
  Given the open edge-type registry policy from {resolver_severity_catalog}
  Then
    | v1 treats edge-type names not declared by any {mtypes_file} (and empty brackets when no {default_edge_type} is declared) as warnings , and v2 reserves the right to promote
    | them to errors via a mast.toml config flag
    MUST open_registry_v1:
      | a `.march` file referencing edge-type `MyCustomProto` without any `arch.mtypes` declaration emits `edge-type-undeclared` at warning severity ; the build does not fail
    MUST closed_registry_v2_open:
      | v2 may introduce a `[march] edge_type_registry = strict` config flag in mast.toml that promotes the warning to error ; this spec defers the flag's surface to its v2
      | amendment
    MUST default_edge_type_missing:
      | an edge declaration with empty brackets `-[]->` in a project whose {mtypes_file} does NOT declare a {default_edge_type} emits `edge-type-undeclared` at warning severity ;
      | the resolver does not silently invent a default

Rule R17 [retired]
  Given the block-level `Imports` mechanism formerly governed by this rule has been retired
  Then readers consult R10 and R12 for the line-level {uses_statement} surface , its closed kind set , and its resolver severity catalog
    migrated:
      | the parser-and-resolver rules for `Imports` alias entries (anonymous_rejected , collision_error , reserved_prefix_error , relative_path_resolution , alias_required_v1 ,
      | reserved_prefix_protected) are subsumed by R4 reserved_prefix_uses_rejection , R10 closed_kind_set , R11 name_collision_error and reserved_prefix_first , and R12
      | name_collision_error and reserved_prefix_collision_error
    rule_retained_for_numbering: this Rule slot is retained as `retired` rather than removed so external content-pinned citations to R18 -- R22 in `mast.lock` continue to resolve

Rule R18 [active $unified_grammar]
  Given build-topology declares the workspace import graph
  Then
    | this spec amends build-topology by adding EXACTLY ONE new workspace crate -- {layer_dispatch_crate} -- to the lang_tree declared by build-topology R2 ; `lang/lexer` ,
    | `lang/parser` , and `lang/ast` are EXTENDED ADDITIVELY and remain single crates
    MUST single_new_crate:
      | the build-topology v3 amendment adds exactly one new crate to lang_tree -- `mast-lang-layer-dispatch` ; NO crates named `mast-lang-march-parser` ,
      | `mast-lang-march-types-parser` , `mast-lang-march-lexer` , or `mast-lang-march-ast` are created
    MUST three_extended_crates:
      | build-topology v3 records that `lang/lexer` , `lang/parser` , and `lang/ast` are extended additively under this spec ; their crate names , package names , and public API
      | top-level signatures are preserved (one new lexer token variant , one new parser entry parameter , additive AST node types)
    MUST lang_tree_amendment:
      | build-topology R2's `imports.allowed` list for the lang_tree is amended to admit `mast-lang-layer-dispatch` ; it imports `mast-lang-lexer` , `mast-lang-parser` , and
      | `mast-lang-ast` and nothing else from the lang_tree
    MUST graph_core_internal:
      | the unified Node and Edge ADT lives in the workspace-internal crate `internal/graph-core/` per corpus-graph-unification ; this crate is imported by {store_target} and by
      | the resolver but NOT by the parser ; the parser produces AST nodes which the resolver lowers into corpus Node and Edge values
    MUST archtest_amendment:
      | `internal/archtest/tests/dep_graph.rs` is updated to enforce the amended import-edge constraints ; an unauthorized import from `lang/layer-dispatch` to `mast-lint` fails
      | archtest
    MUST no_circular_imports:
      | `lang/ast` does NOT import `lang/parser` ; AST node types are owned by `lang/ast` and the parser depends on the AST , not vice versa ; this preserves the acyclic invariant
      | declared by build-topology R7
    MUST layer_dispatch_position:
      | `lang/layer-dispatch` sits at the TOP of the parser pipeline ; it imports `lang/lexer` , `lang/parser` , and `lang/ast` ; `lang/parser` does NOT import
      | `lang/layer-dispatch` (acyclic)
    invariant.zero_dep_store:
      | {store_target} MUST NOT import `lang/parser` , `lang/layer-dispatch` , or `lang/ast` directly ; the `Pos` type is consumed via {pos_reexport_via_graph_core} which
      | re-exports lang-ast's `Pos` through `internal/graph-core` ; lang-ast appears in mast-store's transitive closure only through this re-export and the direct edge from store
      | to lang-ast is forbidden by build-topology v3
    invariant.one_new_crate:
      | the net delta of THIS spec on the workspace crate count is +1 (the {layer_dispatch_crate}) ; any future amendment that adds more new crates requires an amendment to THIS
      | rule

Rule R19 [active $resolver $layer_dispatch]
  Cites lint-linker-phases.R6
  Given a `.mspec` file declares a {uses_statement} entry naming a source spec ID that resolves to a `.march` file
  Then
    | the resolve phase MUST load the target via {layer_dispatch_crate} , extract the target file's exported entity set per {exports_default_l6} , and resolve every
    | {cross_layer_ref} curly-brace placeholder against that set
    MUST file_load:
      | {resolver_target} invokes index discovery (or equivalent) to load the target `.march` file ; the file's parse output is cached in the linker's spec graph alongside `.mspec`
      | parse outputs
    MUST exported_set_default_l6:
      | an L6 {march_file} does NOT have an explicit `Exports` block in v1 ; the default exported set is every {component} , every named {edge_declaration} ID , and the file's
      | single {domain} per {exports_default_l6} ; entries of kind `edge-type` live in `.mtypes` files (whose default exports are exactly every {edge_type}) , not `.march` ; this
      | generalizes lint-linker-phases R3's L7 default to L6 and depends on lint-linker-phases >= 2 to record the upstream amendment
    MUST exports_block_v2_open: a future v2 amendment may permit an `Exports` block in `.march` files to restrict the exported set ; v1 is closed on this point
    MUST dotted_path_lookup:
      | a curly-brace reference like arch.UserService.list_users looks up `UserService` in the target file's component map , then looks up `list_users` in that component's ports
      | Vec (a String match) ; failure at any segment is reported per lint-linker-verify's unresolved-reference catalog
    MUST cross_layer_link_emission:
      | a resolved {cross_layer_ref} is materialized as a CrossLayerLink entry in the corpus per corpus-graph-unification R7 ; it is NOT stored as an Edge in the primary edges Vec
      | because Edges are intra-layer per corpus-graph-unification invariant.intra_layer_edges_only
    success.cross_layer_round_trip:
      | a `.mspec` whose rule body contains an arch.UserService.list_users curly-brace placeholder with a `uses` statement importing `component:UserService from arch` resolves to a
      | CrossLayerLink whose resolved_node_id addresses the `UserService` Component node and whose dotted_path retains the `list_users` port string

Rule R20 [active $parser_ext]
  Given the `.march` file shape per {required_march_core_fields}
  Then
    | every `.march` file MUST declare the five core header fields and the `spec:` value MUST equal the {domain} ID for that file ; this maps the `.march` file 1-to-1 to a corpus
    | Domain node
    MUST core_fields_required: a `.march` file missing any of `lang: march/1` , `spec:` , `title:` , `status:` , or `version:` is a linter error per custom-headers R7 adapted to L6
    MUST lang_value_march:
      | the `lang:` value MUST be `march/1` ; a `.march` file with `lang: mast/2` is reported as a linter error ; {layer_dispatch_crate} routes by extension , not by `lang` , so
      | the file still parses through the march body production
    MUST custom_headers_amendment:
      | this spec depends on custom-headers >= 2 to record the prerequisite amendment to custom-headers R2 that expands the `lang_field` enum from `{mast/2}` to `{mast/2 , march/1
      | , march-types/1}` ; the actual text patch to custom-headers is a separate follow-up
    MUST spec_value_is_domain_id: the `spec:` value IS the {domain} ID surfaced as a Domain node in the corpus
    MUST one_domain_per_file:
      | a `.march` file declares exactly one {domain} ; the {domain} ID IS the value of the `spec:` header field and is therefore unique by header-semantics (custom-headers R7
      | duplicate_key rejects multiple `spec:` lines as a parser error) ; this clause is retained as a normative cross-reference -- there is no separate `domain <name>` body
      | declaration in v1
    invariant.domain_is_first_class: the {domain} node is first-class in the corpus ; `.march` files are NOT corpus nodes per the boundary-out clause that files are not nodes

Rule R21 [active $cli_list $cli_describe $cli_spec $cli_graph]
  Cites cli-api-contract.R9, cli-api-contract.R10
  Given the additive CLI surface declared by {cli_additions}
  Then each new subcommand MUST inherit the global flags and output-shape invariance declared by cli-api-contract
    MUST list_count_uniform:
      | `mast list components|connections|domains|edge-types` each accept `--count` per cli-api-contract R9 ; raises the list-namespace subcommand count from twelve to sixteen
    MUST graph_connects_walks_edges:
      | `mast graph <component-id> --edge connects` walks the L6 connection edges rooted at the given component ; the output is a list of component IDs mirroring the `deps` and
      | `extends` shape per cli-api-contract R10
    MUST graph_connects_honors_direction:
      | `--direction out` walks outbound connections (this component's outgoing edges) ; `--direction in` walks inbound connections (other components pointing here) ; per
      | cli-api-contract R11
    success.attribute_navigable:
      | every new flag is declared as a clap attribute on a derived field per cli-api-contract R15 ; no runtime string-matching for `--kind` , `--edge connects` , or describe
      | target names

Rule R22 [active $graph_core]
  Cites corpus-graph-unification.R16
  Given this spec's code lands and the L6 NodeKind , EdgeKind , NodePayload , and EdgePayload additive variant pairs are added per {corpus_node_mapping}
  Then
    | the existing flat enums in {graph_core_target} MUST be restructured into nested closed-per-layer sums in the same code-landing PR so the kind-to-payload bijection becomes
    | structural rather than asserted
    MUST nested_node_payload:
      | `NodePayload` is restructured to a #[non_exhaustive] enum NodePayload with variants L7 wrapping L7Payload and L6 wrapping L6Payload , where L7Payload is a closed enum over
      | {Spec , Rule , Define , Invariant} and L6Payload is a closed enum over {Domain , Component , Connection , EdgeType}
    MUST nested_edge_payload:
      | `EdgePayload` is restructured analogously to a #[non_exhaustive] enum EdgePayload with variants L7 wrapping L7EdgePayload and L6 wrapping L6EdgePayload , both closed inner
      | sub-enums per layer
    MUST nested_node_kind:
      | `NodeKind` and `EdgeKind` are restructured into matching nested form so the kind-to-payload bijection is enforced layer-by-layer at the type level rather than asserted as
      | an invariant
    MUST archtest_obsolete:
      | the conditional CI archtest reserved by corpus-graph-unification R16 archtest_conditional MUST NOT land -- the structural nested form makes it unnecessary per
      | corpus-graph-unification R16 archtest_may_be_obsoleted
    MUST layer_field_optional:
      | the `layer: Layer` field on `Node` MAY be dropped because layer membership is now derivable from the payload variant pattern ; if retained , it is for ergonomics
      | (constant-time projection) and not for correctness
    MUST within_layer_exhaustive:
      | code that operates on a single layer pattern-matches the closed inner sub-enum (for example L7Payload) directly and the compiler enforces exhaustivity ; cross-layer code
      | matches the outer #[non_exhaustive] enum
    MUST same_pr:
      | this restructuring lands in the SAME PR as the L6 variant additions ; the prerequisite spec's text is not amended ; per corpus-graph-unification R16 policy_note this does
      | not bump the prereq's spec version
    success.bijection_structural:
      | after this PR lands , the edge_kind_payload_bijection and the analogous node_kind_payload_bijection invariants from corpus-graph-unification are STRUCTURAL (enforced by
      | closed sub-enum exhaustivity) , not asserted
    invariant.no_prereq_amendment:
      | this restructuring does not require any text change to corpus-graph-unification ; that spec's #[non_exhaustive] declarations are the carve-out this rule exercises
