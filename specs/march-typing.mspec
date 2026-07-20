spec: march-typing
title: Component type system for .march: polymorphic keywords, composes attribute, and ComponentTypes vocabulary
status: pending
version: 2
plan: docs/march-typing-implementation-plan.md

uses { component:Grammar } from grammar
uses { component:Parser, component:Ast, component:Format, component:Lexer, component:LayerDispatch } from lang
uses { component:Linker } from lint
uses { component:Corpus } from store
uses { component:GraphCore } from internal
uses { component:List, component:Describe, component:Graph } from cli

References
  $grammar @file=grammar/spec.ebnf
  $parser @file=lang/parser/src/lib.rs
  $ast @file=lang/ast/src/lib.rs

Targets
  $grammar_ext @file=grammar/spec.ebnf
  $ast_ext @file=lang/ast/src/lib.rs
  $parser_ext @file=lang/parser/src/lib.rs
  $format_ext @file=lang/format/src/lib.rs
  $lint_ext @file=lint/src/lib.rs
  $store_ext @file=store/src/lib.rs
  $graph_core_ext @file=internal/graph-core/src/lib.rs
  $cli_list @file=cli/src/query.rs
  $cli_describe @file=cli/src/inspect.rs

Depends on
  lang-march >= 1
  lang-format >= 1
  data-plane >= 3
  corpus-graph-unification >= 1
  lang-parser >= 2
  lang-ast >= 2
  lang-lexer >= 2
  grammar-contract >= 2
  cli-api-contract >= 2
  build-topology >= 3

Define
  polymorphic_kind:
    | the component-kind keyword that introduces a component declaration in a .march file ; instead of a fixed `component` keyword the parser accepts any identifier in
    | component-kind position and the linter validates it against the declared {component_types_vocabulary} ; `component` is always valid as the generic untyped fallback ; the
    | keyword IS the type -- `repository Corpus` means Corpus is a repository , not `component Corpus : Repository`
  component_types_vocabulary:
    | the flat set of component-type entries declared in the project's .mtypes file via a {component_types_block} ; each entry carries a name and an indented attribute body with
    | key-value pairs such as `description:` and optional `expected-ports:` ; the vocabulary is grammar-open and lint-validated -- the parser accepts any identifier as a
    | component-kind and the linter checks it against declared entries ; `component` is implicitly valid and never requires declaration
  component_types_block:
    | a new top-level block in .mtypes files declared by the `ComponentTypes` keyword followed by one or more {component_type_decl} entries ; structurally parallel to the existing
    | `EdgeTypes` block per lang-march R9 ; both blocks may coexist in the same .mtypes file
  component_type_decl:
    | a single entry in a {component_types_block} of the form `component-type <name>` followed by an indented attribute body ; attributes are open key-value pairs ; recommended
    | attributes include `description:` (human and LLM readable explanation of the architectural role) and `expected-ports:` (comma-separated port names the linter may optionally
    | validate against)
  composes_attribute:
    | a first-class component attribute of the form `composes: <name> , <name> , ...` listing components this component structurally depends on ; semantics are foreign-key
    | reference -- multiple parents may compose the same child component and the relationship is non-exclusive ; cross-domain composition uses the existing `uses` import mechanism
    | per lang-march R10 ; the attribute surfaces a Composes edge in the corpus per {composes_edge_kind}
  composes_edge_kind:
    | the `Composes` variant added to `EdgeKind` in the corpus ADT ; each {composes_attribute} entry lowers to one directed edge from the composing component to the composed
    | component ; the edge is intra-layer (both endpoints are L6) per corpus-graph-unification invariant.intra_layer_edges_only
  component_kind_field:
    | the `component_kind: String` field on the {lang.Ast} Component struct replacing the previous `component_type: Option<String>` ; always populated -- defaults to `"component"`
    | when the declaration uses the generic keyword ; the field carries the exact keyword text from the source file
  component_type_data:
    | the `ComponentTypeData` struct in {internal.GraphCore} carrying `name: String` , `attrs: Vec<(String , String)>` , and `file_path: String` ; structurally parallel to
    | `EdgeTypeData` ; stored as `L6NodePayload::ComponentType(ComponentTypeData)` with `NodeKind::L6(L6NodeKind::ComponentType)`
  seed_vocabulary:
    | the starter set of common component-types scaffolded by `mast spec init` into the project's .mtypes file ; includes repository , dispatcher , facade , factory , adapter ,
    | gateway , registry , validator , coordinator , middleware , scanner , store ; projects may freely add , remove , or rename entries
  parser_dispatch_heuristic:
    | the parse-time heuristic for recognizing a polymorphic component declaration in the march body of {lang.Parser} ; at body-level an identifier at column 1 followed by another
    | identifier (the component name) uniquely identifies a component declaration ; `Edges` is followed by a newline not an identifier ; `uses` is handled before body dispatch ;
    | the header terminator list is updated to use the same two-identifier lookahead
  kind_does_not_inherit:
    | the rule that component-kind does NOT propagate through `extends` ; if `component Parser extends BaseParser` and BaseParser is a `factory` then Parser is NOT automatically a
    | factory -- each component declares its own kind explicitly ; the {lint.Linker} MAY emit an advisory when a child drops a parent's kind but MUST NOT auto-inherit
  uses_name_table: the per-file map from uses-statement names to resolved source spec IDs per lang-march R11

Boundary
  in: the {polymorphic_kind} mechanism replacing the fixed `component` keyword with any identifier validated against {component_types_vocabulary}
  in: the {composes_attribute} on component declarations with foreign-key semantics and cross-domain composition via existing `uses` imports
  in: the {component_types_block} and {component_type_decl} productions in .mtypes files parallel to EdgeTypes
  in: the grammar productions at {grammar.Grammar} for {polymorphic_kind} , {composes_attribute} , and {component_types_block}
  in: the AST changes at {lang.Ast} -- {component_kind_field} replacing `component_type: Option<String>` and `composes: Vec<String>` added to Component
  in: the {parser_dispatch_heuristic} at {lang.Parser} for recognizing polymorphic component declarations
  in: the formatter changes at {lang.Format} to emit the component-kind keyword and round-trip `composes:` attribute lines
  in: the lint validation at {lint.Linker} of component-kind against {component_types_vocabulary} with `component-type-undeclared` warning
  in: the {composes_edge_kind} variant in {internal.GraphCore} and the {store.Corpus} ingestion that lowers {composes_attribute} entries to Composes edges
  in: the {component_type_data} struct in {internal.GraphCore} and the `component_types()` facet method on {store.Corpus}
  in: the CLI extensions at {cli.List} -- `mast list component-types` subcommand and `--type <kind>` filter on `mast list components`
  in: the {seed_vocabulary} scaffolded by `mast spec init`
  out:
    | subtype hierarchy for component-types ; v1 is flat -- all types are peers with no parent-child relationship ; v2 may introduce `component-type repository extends store` in
    | .mtypes
  out:
    | nesting of component declarations ; composition is a relationship expressed by {composes_attribute} not a containment tree expressed by indentation ; nesting would break the
    | flat component addressing scheme and conflate declaration with composition
  out:
    | `also:` secondary archetypes as first-class syntax ; secondary roles are a tagging concern that varies by project and does not justify dedicated grammar ; projects that need
    | multi-role annotation can use edge-types or project-specific tooling
  out: component-type inheritance through `extends` ; {kind_does_not_inherit} is an explicit design choice -- each component declares its own kind
  out:
    | auto-materialization of Composes edges into Connects edges ; v1 keeps the two edge kinds separate -- Composes is structural containment and Connects is runtime or build-time
    | wiring
  out:
    | behavioral validation of component-types ; checking that a repository component actually has CRUD-like ports is deferred to v2 as an optional lint rule gated by the
    | `expected-ports:` attribute
  out: LLM-generated labels via the mine skill ; the mine skill MAY propose component-kind keywords with confidence thresholds but that is a skill concern not a language concern

Compliance mast-governance
  certified: yes

Invariant I1.backward_compat [active]
  every existing .march file in the corpus MUST parse unchanged after this spec is implemented ; `component Foo` remains a valid declaration with `component_kind = "component"`

Invariant I2.type_suffix_removed [active]
  | the `: TypeName` suffix on component declarations from lang-march R6 is REMOVED ; the type is now carried by the keyword position ; existing files using the suffix require
  | migration ; NO domain files under `specs/` use the suffix (verified by grep across 16 .march files) ; the test fixture at `lang/testutil/testdata/valid/full.march` uses the
  | suffix and MUST be migrated to the keyword-position syntax as part of this spec's implementation

Invariant I3.grammar_open_lint_validated [active]
  | the {component_types_vocabulary} is grammar-open and lint-validated ; {lang.Parser} accepts any identifier as a component-kind keyword and {lint.Linker} checks it against the
  | .mtypes vocabulary ; `component` is always valid without declaration

Invariant I4.composes_foreign_key [active]
  | the {composes_attribute} uses foreign-key semantics ; the same component MAY appear in multiple parents' composes lists ; {lint.Linker} resolves each name against the local
  | domain's components or the {uses_name_table} for cross-domain references per lang-march R11

Invariant I5.store_zero_deps [active]
  | {store.Corpus} MUST remain zero-third-party-dependency per data-plane ; the {component_type_data} struct lives in {internal.GraphCore} and is consumed by {store.Corpus} via the
  | existing re-export pattern per lang-march R13

Rule R1 [pending]
  Cites lang-march.R1
  Given the unified grammar at {grammar.Grammar} governs all three file kinds
  Then the grammar MUST be extended with productions for {polymorphic_kind} , {composes_attribute} , and {component_types_block}
    MUST component_kind_production:
      | the `component_decl` production is amended to replace the fixed `"component"` keyword with `component_kind` where `component_kind = identifier` ; the `[ ":" , identifier ]`
      | type-tag suffix is REMOVED
    MUST composes_production:
      | a new `composes_attr` production is added as `"composes" , ":" , identifier , { "," , identifier } , newline` ; it is added to the `component_attr` alternation alongside
      | `port_attr` and `expose_attr`
    MUST component_types_block_production:
      | a new `component_types_block` production is added to `mtypes_body` as a peer of `edge_types_block` ; the block is `"ComponentTypes" , newline , component_type_decl , {
      | component_type_decl }` ; `component_type_decl` is `indent , "component-type" , identifier , newline , { indent , indent , component_type_attr }` ; `component_type_attr` is
      | `identifier , ":" , text_to_eol , newline`
    MUST mtypes_body_extended: the `mtypes_body` production is amended to `{ edge_types_block | component_types_block }`
    MUST budget_under_cap:
      | the net grammar delta is +6 lines (remove `: TypeName` slot , add component_kind , composes_attr , component_types_block , component_type_decl , component_type_attr ,
      | mtypes_body amendment) ; the total MUST remain under the 200-line cap per grammar-contract R2
    success.grammar_fits:
      | the grammar file `grammar/spec.ebnf` is under 200 lines after all additions
    invariant.iso_ebnf: all new productions use ISO 14977 EBNF per grammar-contract R3

Rule R2 [pending]
  Cites lang-march.R5
  Given the Component AST struct in {lang.Ast} needs to carry the polymorphic kind and composition references
  Then {lang.Ast} MUST be amended with the {component_kind_field} and a `composes` field
    MUST kind_field_replaces_type:
      | the `component_type: Option<String>` field on `Component` is replaced by `component_kind: String` per {component_kind_field} ; the field is always populated and defaults to
      | `"component"`
    MUST composes_field: `Component` gains a `composes: Vec<String>` field listing the names of composed components ; empty by default
    MUST component_type_decl_ast:
      | {lang.Ast} gains a `ComponentTypeDecl` struct with `name: String` , `attrs: Vec<(String , String)>` , and `pos: Pos` ; structurally parallel to `EdgeTypeDecl`
    MUST mtypes_file_extended: the `MtypesFile` AST struct gains a `component_types: Vec<ComponentTypeDecl>` field alongside the existing `edge_types: Vec<EdgeTypeDecl>`
    MUST position_tracking: every new AST node type carries a `Pos` field per lang-ast R1
    invariant.single_ast_crate: all changes land in {lang.Ast} per lang-march R5 single_ast_surface

Rule R3 [pending]
  Cites lang-march.R4, lang-march.R6
  Given {lang.Parser} must recognize polymorphic component-kind keywords and the composes attribute
  Then {lang.Parser} MUST be amended to use the {parser_dispatch_heuristic} and parse the new syntax
    MUST dispatch_heuristic:
      | the `parse_march_body` function replaces its `at_keyword(KW_COMPONENT)` check with the {parser_dispatch_heuristic} -- an identifier at column 1 followed by another
      | identifier uniquely identifies a component declaration ; `Edges` is not ambiguous because it is followed by a newline
    MUST kind_from_first_token:
      | the parser reads the component-kind from the first token of the declaration and stores it in {component_kind_field} ; the second token is the component name
    MUST colon_type_removed:
      | the parser MUST NOT accept the `: TypeName` suffix on component declarations ; encountering a colon after the component name is a parse error directing the user to use the
      | keyword-position syntax instead
    MUST composes_parsed: the parser recognizes `composes:` as a component attribute line and stores the comma-separated identifiers in the Component's `composes` field
    MUST component_types_parsed: the `parse_mtypes_body` function recognizes the `ComponentTypes` block and its `component-type <name>` entries with indented attribute bodies
    MUST header_terminator_updated: the header terminator heuristic is updated to use the two-identifier lookahead so polymorphic kind keywords do not consume header lines
    MUST deferred_validation: per lang-parser R11 , the parser accepts any identifier as a component-kind and defers validation to the linter
    success.generic_fallback:
      | `component Foo` parses with `component_kind = "component"` and `name = "Foo"`
    success.typed_parse:
      | `repository Corpus` parses with `component_kind = "repository"` and `name = "Corpus"`
    success.composes_parse:
      | `composes: RateLimiter , AuthMiddleware` parses into `composes = ["RateLimiter" , "AuthMiddleware"]`

Rule R4 [pending]
  Cites lang-format.R10
  Given {lang.Format} must produce canonical output for polymorphic component-kind keywords and composes attributes
  Then
    | {lang.Format} MUST emit the component-kind keyword from {component_kind_field} and format `composes:` lines canonically ; the output MUST be a fixed point under further
    | parse-then-format cycles per lang-format R10
    MUST kind_keyword_emitted:
      | the formatter emits `c.component_kind` instead of the fixed string `"component"` ; for generic components this emits `component` ; for typed components it emits the kind
      | keyword
    MUST composes_formatted:
      | the formatter emits a single `composes:` line with values sorted alphabetically and comma-separated ; multiple `composes:` lines in the source are collapsed to one ; this
      | canonicalization happens on the first format pass and the result is stable under subsequent passes
    MUST composes_position: the `composes:` line is emitted AFTER `expose:` lines and BEFORE any future attribute lines
    MUST component_types_formatted: the formatter emits the `ComponentTypes` block in .mtypes files with the same indentation conventions as `EdgeTypes`
    MUST idempotent:
      | the output of one format pass over any valid .march or .mtypes input is a fixed point -- formatting the output again produces byte-identical text per lang-format R10
    success.round_trip_typed:
      | a .march file with `repository Corpus` reaches fixed point after one format pass
    success.round_trip_composes:
      | a .march file with `composes: B , A` is canonicalized to `composes: A , B` on first pass and is stable thereafter

Rule R5 [pending]
  Given {lint.Linker} must validate component-kind keywords against the declared vocabulary and resolve composes references
  Then {lint.Linker} MUST be extended with validation rules for {polymorphic_kind} and {composes_attribute}
    MUST component_type_undeclared:
      | a component declaration whose kind keyword is not `component` and is not declared by any {component_type_decl} in the project's .mtypes file emits
      | `component-type-undeclared` at warning severity ; mirrors the `edge-type-undeclared` pattern from lang-march R16
    MUST composes_unresolved:
      | a `composes:` entry naming a component that does not exist in the local domain and is not imported via a `uses` statement emits `composes/unresolved` at error severity
    MUST composes_self: a component that lists itself in `composes:` emits `composes/self-reference` at error severity
    MUST composes_cycle: a cycle in the composes graph (A composes B , B composes A) emits `composes/cycle` at error severity ; detection is bounded to the per-domain scope in v1
    MUST kind_does_not_inherit_advisory:
      | when a component extends a parent and the parent's kind is known , the linter MAY emit an advisory note if the child uses a different kind or the generic `component`
      | keyword ; this is informational only and MUST NOT block the build
    open: promotion of `component-type-undeclared` from warning to error via a mast.toml config flag ; deferred to v2 per the same open-registry pattern as edge-types in lang-march

Rule R6 [pending]
  Cites lang-march.R13, lang-march.R22
  Given the corpus ADT and store must represent component-types and composes edges
  Then {internal.GraphCore} and {store.Corpus} MUST be extended with {component_type_data} , {composes_edge_kind} , and corresponding facet methods
    MUST component_type_node_kind:
      | `L6NodeKind` gains a `ComponentType` variant and `L6NodePayload` gains a matching `ComponentType(ComponentTypeData)` variant per the additive-pairs carve-out from
      | corpus-graph-unification
    MUST composes_edge_kind_variant: `L6EdgeKind` gains a `Composes` variant and `L6EdgePayload` gains a matching `Composes(ComposesData)` variant
    MUST component_type_facet: {store.Corpus} gains a `component_types()` facet method returning `Vec<ComponentTypeAggregate>` ; structurally parallel to `edge_types()`
    MUST composes_ingestion:
      | `Corpus::from_specs` emits one Composes edge for each resolved {composes_attribute} entry from the composing Component to the composed Component ; both endpoints are L6
      | nodes
    MUST component_kind_on_component: `ComponentData` in {internal.GraphCore} carries the `component_kind: String` field so downstream projections can filter and group by kind
    MUST fresh_vec_returns: every new facet returns a fresh Vec per data-plane's fresh-vec invariant
    MUST zero_dep_preserved: no new third-party dependency is added to {store.Corpus} per data-plane
    success.component_types_populated:
      | after corpus construction from a project with a .mtypes file declaring ComponentTypes , `corpus.component_types()` returns the declared entries
    success.composes_traversable:
      | `mast graph <component> --edge composes` walks the composition subgraph

Rule R7 [pending]
  Cites cli-api-contract.R1, lang-march.R14
  Given the closed top-level CLI verb set MUST NOT grow
  Then every new CLI surface lands as a subcommand under an existing verb via {cli.List} and {cli.Describe}
    MUST list_component_types:
      | `mast list component-types` returns every declared component-type from the project's .mtypes file ; supports `--count` and `--format text|json` per cli-api-contract R9
    MUST list_components_type_filter: `mast list components` gains a `--type <kind>` filter that returns only components whose component_kind matches the given value
    MUST graph_composes:
      | the `--edge` value-set for `mast graph` via {cli.Graph} gains `composes` alongside `deps` , `extends` , `cites` , `connects` ; the traversal walks Composes edges and
      | returns component IDs
    MUST describe_component_kind: `mast describe component <id>` via {cli.Describe} includes the component's kind in its output alongside ports , exposes , and connections
    MUST NOT new_top_level: no new top-level verb is introduced
    success.list_component_types_works:
      | `mast list component-types` on a project with a ComponentTypes block returns the declared entries
    success.filter_by_type:
      | `mast list components --type repository` returns only components with `component_kind = "repository"`

Rule R8.scaffold-default-mtypes [pending]
  Given `mast spec init` scaffolds a new project with a .mtypes file
  Then the scaffolded .mtypes file MUST seed a {seed_vocabulary} of common component-types and be written in canonical form
    MUST seed_entries:
      | the scaffolded ComponentTypes block includes at minimum: repository , dispatcher , facade , factory , adapter , gateway , registry , validator , coordinator , middleware ,
      | scanner , store ; each entry carries a `description:` attribute
    MUST descriptions_present: every seeded component-type has a non-empty `description:` attribute explaining the architectural role in terms an LLM or new team member can act on
    MUST user_owned: the seeded vocabulary is a starting point not a contract ; projects may freely add , remove , or rename entries without affecting the toolchain
    MUST empty_edge_vocabulary:
      | the EdgeTypes vocabulary starts empty -- a fresh project has discovered no edge-types yet -- so the canonical scaffold carries no EdgeTypes block ; entries are added as the
      | architecture grows
    MUST canonical_scaffold:
      | the scaffold is written canonically (idempotent under the formatter , routed through the same parse-then-format pipeline `mast lint ci`'s fmt-check uses) so a
      | freshly-initialized repo passes the format-check phase of `mast lint ci` instead of failing its own gate
    success.init_seeds:
      | `mast spec init` in an empty directory produces a canonical .mtypes file whose ComponentTypes block is seeded ; `mast lint fmt --check` over that file exits 0
