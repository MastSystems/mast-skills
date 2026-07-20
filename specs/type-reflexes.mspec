spec: type-reflexes
title: Type-system reflexes: ADT, typed-id, purity, and single-home invariants as governance
status: pending
version: 1
kind: constitution

Define
  sum_type: a Rust enum whose variants enumerate a closed set of mutually exclusive states ; the compiler checks match exhaustiveness so an unhandled variant is a compile error
  typed_id:
    | a newtype wrapper over a primitive identifier (for example SpecId over a string , RuleId over an integer , or a rule-id-set newtype over a collection of RuleId) whose inner
    | field is private so construction passes through a single enforcement door
  decision_function: a registered verifier , validator , or severity-deciding function whose return value influences a production code path
  analytics_rollup: a cross-spec or governance aggregate (counts , closures , compliance tallies , graph walks) computed over the corpus
  surface_form: a grammar-level textual shape (a token stream , a spec block , a CLI argument) that the toolchain reads
  output_shape: a text or JSON projection emitted to a consumer (CLI stdout , daemon response , schema resolver result)
  closed_choice: a value drawn from a fixed finite set such as an OutputFormat , an endpoint selector , or a status/kind discriminant

Boundary
  in:
    | data-model and signature reflexes enforceable by reading Rust source in the workspace crates ; the tier partition over R1 through R10 ; the normative MUST/SHOULD phrasing of
    | each reflex
  out:
    | domain opt-in via enforces: headers and Compliance type-reflexes blocks in .march files (declared per-domain later) ; the linker verify phase that scores compliance ; CLI
    | discoverability of this constitution ; the prose pedagogy in docs/TYPE_SYSTEMS_REFLEXES.md which this spec encodes but does not replace

Tiers
  baseline: R1, R2, R3, R4
  standard: baseline + R5, R6, R7
  strict: standard + R8, R9, R10

Invariant I1.subtraction [active]
  | every rule in this constitution MUST be a subtraction: it removes representable-but-illegal states , unlawful implementations , re-derived analytics , duplicate parsers ,
  | duplicate renderers , stringly-typed round-trips , or stale documentation ; a rule that adds capability rather than removing a failure mode does not belong here

Rule R1 [pending]
  Given a record or struct field set encodes states that are mutually exclusive
  Then those states MUST be modeled as a single {sum_type} rather than co-present Option or bool fields
    MUST exhaustive_match: every match over the {sum_type} MUST be compiler-checked for exhaustiveness ; a catch-all arm that hides an unhandled variant is a defect
    MUST no_flag_product: the data model MUST NOT use a product of optional fields plus a boolean flag where only a subset of the cartesian product is legal
    success.illegal_state_unrepresentable:
      | a state such as `{ loading: true, data: Ok(user), error: Ok(err) }` is unrepresentable because the type is an enum with one variant per legal state
    open: no domain .march file declares a `Compliance type-reflexes` block yet ; the first-adopter domains and the tier rollout order are undecided

Rule R2 [pending]
  Given a record struct carries a spec identifier or a rule identifier
  Then it MUST type the spec id as a {typed_id} SpecId and rule ids as RuleId or a rule-id-set newtype
    MUST no_bare_primitive: the field MUST NOT be a bare String , u32 , or HashSet<u32> standing in for an identifier
    success.spec_id_typed: a struct field holding a spec id has type `SpecId` , not `String`
    success.rule_set_typed: a field holding a set of rule ids has a newtype such as `RuleIdSet` , not `HashSet<u32>`

Rule R3 [pending]
  Given a {decision_function} is registered in a verifier or validator catalog
  Then it MUST be wired into a production code path and MUST have a positive-emission test
    MUST positive_emission_test:
      | a test MUST construct input that drives the function to emit its decision (a finding , a severity , a branch) ; a function with only negative tests is unproven
    MUST no_dead_decision_cluster:
      | a {decision_function} the docs claim is used MUST be reachable from production code or deleted ; an `#[allow(dead_code)]` cluster MUST NOT stand in for a deferred future PR
    success.no_orphan_validator:
      | every validator registered in `CORE_VALIDATORS` and every verifier in `LINK_VERIFIERS` (lint/src/lib.rs) resolves to at least one production call site and one
      | positive-emission test , audited via `grep -rn <name> lint/`
    open: no fitness function executes these audit criteria today ; until a reflexes archtest lands they are manual review procedures carried out at PR time

Rule R4 [pending]
  Given the parser collapses contradictory surface input onto a chosen {sum_type} variant
  Then it MUST record a diagnostic or preserve the conflicting input for the linter rather than silently discarding it
    MUST no_silent_drop: the parser MUST NOT discard the losing fields with no trace ; either a diagnostic is emitted or the raw input is retained for downstream validation
    success.conflict_surfaced:
      | feeding two mutually exclusive surface forms yields a diagnostic or a preserved-input artifact , never a silent single-variant result -- e.g. a repeated `Boundary` block is
      | rejected by the parser's duplicate detection per lang-parser , and a malformed tier value fails `TierValue::parse` with a recorded parse error

Rule R5 [pending]
  Given an {analytics_rollup} is needed by more than one consumer
  Then it MUST be computed by exactly one Corpus facet method or inspect projection
    MUST single_home: CLI bodies and schema resolvers MUST consume the shared facet or projection and MUST NOT re-derive the rollup independently
    success.one_rollup_site:
      | each cross-spec aggregate has exactly one computation site -- a `mast_store::Corpus` facet method or an inspect projection -- and consumers call it rather than re-walking
      | the corpus

Rule R6 [pending]
  Given a {surface_form} has a defined grammar
  Then it MUST be read by a single tokenizer or parser implementation
    MUST one_scanner: strict-versus-lossy parsing MUST be a caller-selected mode over the one scanner , not a second parallel parser for the same {surface_form}
    success.single_parser:
      | a given grammar surface form maps to exactly one tokenizer/parser entry point in the workspace -- `mast_lang_parser::parse` is the sole entry for all three file kinds

Rule R7 [pending]
  Given an {output_shape} is emitted to consumers
  Then it MUST have a single rendering implementation
    MUST one_renderer:
      | alternate emission paths (for example a daemon) MUST deserialize into the shared record types and render through the same implementation rather than re-formatting raw JSON
    success.single_render_site:
      | each text or JSON output shape has one rendering function ; no path hand-assembles the same shape independently -- the daemon path in `cli/src/daemon.rs` deserializes into
      | the shared record types and renders through the same implementation as the in-process path

Rule R8 [pending]
  Given a {closed_choice} is passed between functions
  Then it MUST travel as its sum type , never round-tripped through a string and re-compared by string equality
    MUST no_stringly_typed:
      | a closed choice such as OutputFormat , an endpoint selector , or a status/kind MUST NOT be converted to a `&str` and matched with string comparison at the receiving site
    success.enum_on_the_wire: a function receiving a {closed_choice} takes the enum type in its signature , not `&str`

Rule R9 [pending]
  Given a newtype exists to prevent identifier swapping or invalid construction
  Then its inner field MUST be private so construction has a single enforcement door
    MUST private_field: the wrapped value MUST NOT be a public field ; construction MUST go through a constructor or parser that enforces the invariant
    success.single_construction_door:
      | the only way to build the newtype is a function that validates input ; `RuleId(u32)` and `RuleIdSet(Vec<RuleId>)` in lang/ast keep their fields private so struct-literal
      | construction outside the crate is a compile error

Rule R10 [pending]
  Given a record or enum carries a doc-comment
  Then the doc-comment MUST name the current data source and MUST NOT reference retired fields , removed headers , or phantom variants
    SHOULD source_named: the doc-comment names where the type's data comes from in the current code
    MUST no_stale_reference: a doc-comment referencing a retired field , a removed header , or a variant that no longer exists is a staleness defect that MUST be corrected
    success.doc_tracks_source:
      | every type-level doc-comment names only fields , headers , and variants that exist in the current source ; `grep -rn` for each name retired in the current release over
      | doc-comments returns zero hits
