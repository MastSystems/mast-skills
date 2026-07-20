spec: core
title: Core architectural invariants
status: draft
version: 1

uses { component:Token, component:Lexer, component:Parser, component:Ast, component:Format, component:LayerDispatch } from lang
uses { component:Check, component:PerFileLint, component:Linker, component:LinkerVerify } from lint
uses { component:Corpus } from store
uses { component:Scope } from inspect
uses { component:Dispatch, component:Cmd } from cli
uses { component:Discover } from index
uses { component:Grammar } from grammar

Exports
  leaf_package
  header_field
  data_plane

Define
  package_layer:
    | a Rust workspace crate participating in the directed dependency chain cmd to cli to inspect to lint to lang and to store, where each crate may import crates to its right but
    | never to its left
  leaf_package: a workspace crate at the bottom of the layer chain that imports only Rust core and std and never another workspace crate
  soft_keyword: a word recognized by the parser via literal match on an IDENT token rather than by a dedicated keyword token type
  validation_deferral: the principle that the parser accepts syntactically valid but semantically invalid input and defers correctness checks to the linter
  formatter_idempotency: the property that format of parse of format of parse of x equals format of parse of x for all inputs
  flat_storage: the layout rule that all mspec files live in a single specs directory with no subdirectories and filename equals spec ID
  discovery_path: the single filesystem traversal mechanism for locating mspec files, implemented by index discover
  ast_round_trip: the editing model where every mspec artifact is modified by parsing into AST, mutating the AST, and serializing back
  grammar_budget: the hard upper bound on EBNF grammar file length enforced at compile time by grammar/tests/line_cap.rs, currently 200 lines per the test's assertion
  data_plane:
    | the mast_store Corpus read-only handle that serves as the single query surface for all cross-spec analytics, projections, and aggregate computations over the spec graph
  header_field:
    | the colon-delimited key:value syntactic form that replaces the per-field header productions in the grammar; every spec metadata line (spec, title, status, version, extends,
    | and any extension field declared in the project schema) is emitted as one header_field per custom-headers; mast/3 carries no lang header -- file kind is inferred from the
    | extension

Boundary
  in: structural and dependency invariants that apply to every crate, spec file, and grammar change in mast-spec
  out: per-feature behavior, CLI UX, release automation, CI workflow configuration

Invariant I1.dep_direction [active]
  dependencies flow cmd to cli to inspect to lint to lang and to store and never in the reverse direction

Invariant I2.store_imports [active]
  | store imports only the lang crates, the lint export and schema surfaces (mast-lint-export, mast-lint-schema -- never mast-lint itself), mast-config, the internal infrastructure
  | crates, and the workspace-shared serde, per the allowlist build-topology encodes and the bazel visibility archtest diffs; it never imports inspect, cli, cmd, or index

Invariant I3.inspect_imports [active]
  | inspect imports only store, the lang crates, the lint export surface, the internal infrastructure crates, and Rust std, and never cli or cmd; mast-lint proper appears only as a
  | dev-dependency for tests

Invariant I4.soft_keywords [active]
  the lexer emits all words as IDENT tokens and no keyword-specific token types exist, preserving the {soft_keyword} strategy

Invariant I5.partial_ast [active]
  the parser always returns a non-nil AST, even on invalid input, enabling {validation_deferral}

Invariant I6.lint_owns_validation [active]
  semantic validation belongs exclusively in the linter, never in the parser

Invariant I7.format_idempotent [active]
  {formatter_idempotency} holds for every input accepted by the parser

Invariant I8.flat_storage [active]
  all mspec files obey {flat_storage} with no subdirectories under specs

Invariant I9.sole_discovery [active]
  {discovery_path} is the sole mechanism for locating mspec files and no crate reimplements the walk

Invariant I10.ast_round_trip [active]
  every mspec artifact is edited via {ast_round_trip} and agents never write mspec text directly

Invariant I11.grammar_budget [active]
  the {grammar_budget} is enforced by the grammar/tests/line_cap.rs compile-time test and every new production must earn its place within it

Invariant I12.production_lint_rule [active]
  every grammar production has a corresponding lint rule; a production without validation is out of budget

Invariant I13.unified_header_fields [active]
  | header metadata is expressed as unified colon-delimited {header_field} lines (key: value) per custom-headers; the grammar MUST NOT reintroduce per-field header productions
  | (lang_line, spec_line, status_line, version_line, extends_line) that the unified production replaced

Invariant I14.weasel_words_error [active]
  weasel words in spec text are errors, not warnings

Invariant I15.severity_immutable [active]
  no downstream layer rewrites the severity assigned by the emitting validator

Invariant I16.data_plane_sole_query [active]
  | all cross-spec analytics, projections, and aggregate queries read from the {data_plane} via its facet methods and never traverse AST nodes, SpecGraph, or lint results directly;
  | the {data_plane} is the sole query surface for consumers above the lint layer
