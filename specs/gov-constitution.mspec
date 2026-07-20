spec: gov-constitution
title: Constitution spec kind: Tiers block, tier total order, and kind-indexed grammar extension
status: active
version: 2

uses { component:Ast, component:Parser, component:Format } from lang
uses { component:PerFileLint, component:Schema } from lint
uses { component:Grammar } from grammar

Targets
  $grammar @file=grammar/spec.ebnf
  $ast @file=lang/ast/src/lib.rs
  $parser @file=lang/parser/src/lib.rs
  $formatter @file=lang/format/src/lib.rs
  $linter @file=lint/src/lib.rs
  $schema @file=lint/schema/src/lib.rs

Depends on
  grammar-contract >= 2
  custom-headers >= 2
  lang-parser >= 2
  lang-ast >= 2
  lang-format >= 1
  lang-sci >= 2
  lint-kind-dispatch >= 1

Define
  tiers_block:
    | a top-level preamble block named Tiers that declares one or more named tiers in a constitution spec , each mapping a tier name to a rule set ; the block sits between Boundary
    | and Invariants in the preamble phase ordering
  tier_entry: a single line inside the {tiers_block} of the form `identifier ":" tier_value` that names a tier and specifies its rule set value as a structured TierValue enum
  tier_value:
    | the text portion of a {tier_entry} after the colon , conforming to one of three forms: the wildcard `R*` meaning all rules in the spec , a comma-separated rule list such as
    | `R1, R2, R3` , or a tier reference followed by `+` and a rule list such as `standard + R9, R10, R11`
  tier_ref:
    | an identifier within a {tier_value} `+` expression that names another tier declared earlier in the same {tiers_block} ; forward references and self-references are illegal
  rule_list: a comma-separated sequence of rule IDs of the form `R` followed by a positive integer , appearing in a {tier_value} either standalone or after the `+` operator
  total_order:
    | the positional ordering of tiers within the {tiers_block} where the first entry is the least restrictive tier and the last entry is the most restrictive ; this ordering
    | defines a linear chain used by `max()` to resolve cross-domain precedence
  monotonic_chain:
    | the invariant that each consecutive tier in the {total_order} has a resolved rule set that is a strict superset of the preceding tier , ensuring no tier loses rules as
    | restrictiveness increases
  resolved_rule_set:
    | the concrete set of rule IDs that a tier expands to after substituting tier references and the `R*` wildcard ; the per-file linter computes and stores a `resolved_rules:
    | Vec<RuleId>` on each {tier_entry_node} during lint validation so that downstream consumers (including the linker verify phase in gov-linker-verify) can read pre-computed rule
    | sets without re-parsing tier values
  constitution_spec: a spec file with extension header `kind: constitution` that declares governance rules partitioned into tiers via a {tiers_block}
  spec_kind:
    | the domain-level subset of the SpecKind enum defined in lint-kind-dispatch , comprising the four recognized kind values `constitution` , `component` , `feature` , `workflow`
    | ; the full SpecKind enum in lint-kind-dispatch includes two additional variants (Unset and Unknown) for absent or unrecognized values
  kind_header: the `kind` extension header field declared in the extension schema with enum type and optional cardinality , classifying a spec into one of the {spec_kind} values
  tiers_block_node: the AST node representing a parsed {tiers_block} , containing a Vec of {tier_entry_node} values
  tier_entry_node:
    | the AST node representing a single {tier_entry} with fields for the tier name string , a structured TierValue enum (Wildcard , RuleList , or Additive) , and a Pos for error
    | reporting
  tier_value_mini_grammar:
    | the parser-validated grammar for {tier_value} that accepts three forms: `R*` as TierValue::Wildcard , `tier_ref + rule_list` as TierValue::Additive , or `rule_list` as
    | TierValue::RuleList ; the parser produces a structured TierValue enum at parse time and rejects unrecognized forms as parse errors

Boundary
  in:
    | grammar additions for the {tiers_block} and {tier_entry} productions in $grammar ; AST nodes {tiers_block_node} and {tier_entry_node} in $ast ; parser support for
    | `parse_tiers_block` in $parser ; formatter emission of the {tiers_block} in $formatter ; per-file linter validation of {tier_value} syntax and {monotonic_chain} in $linter ;
    | {kind_header} schema entry in $schema
  out:
    | domain-level enforcement via `enforces:` headers in `.march` files which is owned by a separate domain-governance spec ; compliance certification states (certify , pending ,
    | waive) in `.march` files ; cross-spec linker checks for constitution compliance ; CLI discoverability commands (`mast list constitutions` , `mast describe governance` , `mast
    | describe constitution`) ; store facet methods for tier and enforcement data ; the substantive content of the four initial constitutions (build-topology , ci-gates ,
    | release-conventions , core) which are authored independently

Compliance mast-governance
  certified: yes

Invariant I1.grammar_budget [active]
  | both grammar files MUST stay under the 200-line hard cap enforced by grammar/tests/line_cap.rs , and grammar/spec-v3.ebnf MUST additionally keep at least 10 lines of headroom
  | (at most 190 lines) per the `grammar_v3_line_count_under_200` test ; any further preamble or tier grammar additions MUST land within those test-enforced budgets

Invariant I2.soft_keyword [active]
  the `Tiers` keyword MUST remain a soft keyword parsed as IDENT and resolved by string comparison ; no new token types are added to the lexer

Invariant I3.parser_structural_only [active]
  | the parser validates {tier_value} syntax (three-form grammar) and produces a structured TierValue enum ; semantic validation including tier reference resolution , `R*`
  | placement , and monotonicity are deferred to the linter

Invariant I4.tiers_partition_rules_only [active]
  the {tiers_block} partitions rules only ; a constitution's Invariants block applies to every enforcing domain regardless of tier

Rule R1 [active $grammar]
  Given the grammar at $grammar defines the preamble block ordering
  Then $grammar MUST declare a {tiers_block} production and a {tier_entry} production placed after Boundary in the preamble
    MUST preamble_update:
      | in $grammar the `preamble` production reads `[references_block], [targets_block], [depends_block], [exports_block], [define_block], [boundary_block], [tiers_block],
      | [invariants_block]` -- the legacy mast/2 {invariants_block} is retained after {tiers_block} for compatibility ; in grammar/spec-v3.ebnf the preamble is a repetition set
      | that includes `tiers_block` and `compliance_block` , with the Invariants preamble block retired and replaced by rules-section `Invariant I<n>` entries per lang-sci
    MUST tiers_production:
      | $grammar defines the tiers_block production as: tiers_block = "Tiers" , newline , indent , tier_entry , newline , { indent , tier_entry , newline } ;
    MUST tier_entry_production:
      | $grammar defines the tier_entry production as: tier_entry = identifier , ":" , tier_value ; tier_value = wildcard | rule_list | additive_list ; wildcard = "R*" ; rule_list
      | = rule_id , { "," , rule_id } ; additive_list = identifier , "+" , rule_list ; rule_id = "R" , integer ;
    MUST line_budget:
      | the tiers productions consume a bounded handful of grammar lines and $grammar MUST stay within the 200-line hard cap enforced by grammar/tests/line_cap.rs ; the
      | preamble_update modifies the existing preamble production in place without adding a line
    success.budget_preserved:
      | the line-cap tests in grammar/tests/line_cap.rs pass with the tiers productions present -- `grammar/spec.ebnf` at or under 200 lines and `grammar/spec-v3.ebnf` at or under
      | 190

Rule R2 [active $parser]
  Given the {tier_entry} production uses `identifier ":" tier_value`
  Then the parser MUST parse the tier value into a structured TierValue enum at parse time
    MUST structured_value:
      | the text after the colon is parsed via TierValue::parse into one of Wildcard , RuleList(Vec<u32>) , or Additive { base_tier , extra_rules } ; rule IDs are sorted ascending
      | and de-duplicated
    MUST parse_time_validation: values that do not conform to the {tier_value_mini_grammar} produce a parse error and the entry is skipped per R9 partial_ast recovery

Rule R3 [active $parser]
  Given the mast/2 lexer uses a soft-keyword strategy where all words are IDENT tokens
  Then the `Tiers` block keyword MUST be parsed as an IDENT token and resolved by string comparison in the parser
    MUST no_keyword_token: no `TIERS` or `Tier` token type is added to the lexer
    MUST string_match: the parser recognizes the Tiers block by comparing the IDENT literal to the string `Tiers`
    MUST case_sensitive: the match is exact and case-sensitive ; `tiers` or `TIERS` do not trigger block recognition

Rule R4 [active $ast]
  Given the AST in $ast represents parsed spec files as SpecFile structs
  Then $ast MUST define a {tiers_block_node} that holds a Vec of {tier_entry_node} values
    MUST struct: a `TiersBlock` struct or equivalent is defined containing a `Vec<TierEntry>` and a `Pos` for the block header position
    MUST absent_representation:
      | a `None` value for the tiers block field on SpecFile means the block is absent ; a present value with an empty vec means the block keyword appeared but contained no entries
    MUST spec_file_field: the SpecFile root node gains a tiers field typed as `Option<TiersBlock>` or equivalent

Rule R5 [active $ast]
  Given each {tier_entry} has a name and a value
  Then $ast MUST define a {tier_entry_node} with name , value , and position tracking
    MUST fields: a `TierEntry` struct is defined with `name: String` , `value: TierValue` , and `pos: Pos`
    MUST name_extraction: the name is the literal of the IDENT token before the colon
    MUST value_extraction: the value is parsed into a TierValue enum at parse time ; the canonical source string is recoverable via TierValue::to_source_string
    MUST document_order: tier entries are stored in document order in the {tiers_block_node} Vec

Rule R6 [active $schema]
  Given custom-headers defines an extension schema mechanism for project-specific header fields
  Then $schema MUST declare a `kind` field in the extension schema with {spec_kind} enum values as the domain-level subset of the SpecKind enum defined in lint-kind-dispatch R1
    MUST schema_entry:
      | the extension schema declares: field kind type: enum required: false cardinality: single values: constitution, component, feature, workflow
    MUST optional: the `kind` field is not required ; specs without a `kind` header are valid and default to unclassified per lint-kind-dispatch R2
    MUST enum_validation: a spec with `kind: unknown-value` is reported as an enum validation error by the per-file linter per lint-kind-dispatch R4

Rule R7 [active $parser]
  Given the parser recognizes preamble blocks by phase ordering over the closed BlockKind vocabulary
  Then Tiers MUST occupy the terminal slot of the PARSE_ORDER phase map , directly after Boundary
    MUST phase_amendment:
      | the `PARSE_ORDER` constant in lang/ast is a `[BlockKind; 7]` array whose final entry is `BlockKind::Tiers` , preceded by Boundary ; the mast/2 Invariants preamble block is
      | not a BlockKind phase -- rules-section `Invariant I<n>` entries replaced it per lang-sci , and the `Compliance` block is parsed outside the strict phase map
    MUST parse_tiers_block: the parser implements a `parse_tiers_block` function that consumes the `Tiers` IDENT , a newline , and one or more indented {tier_entry} lines
    MUST entry_parsing: each {tier_entry} line is parsed as `indent IDENT COLON text_to_eol newline` ; the IDENT becomes the tier name and the text_to_eol becomes the raw value
    MUST block_order_error: a Tiers block appearing before Boundary produces a block-order parse error per the lang-parser single-pass phase counter

Rule R8 [active $parser]
  Given the parser accepts structurally valid input and defers semantic validation to the linter
  Then $parser MUST accept Tiers blocks in all file kinds and MUST NOT restrict them to constitution specs
    MUST shared_preamble: the Tiers block is parsed in the shared preamble path used by all three file kinds (mspec , march , mtypes)
    MUST deferred_restriction: the per-file linter validates that Tiers blocks appear only in specs with `kind: constitution` ; the parser accepts them unconditionally
    MUST NOT semantic_check: the parser MUST NOT inspect the `kind` header value to decide whether to parse a Tiers block

Rule R9 [active $parser]
  Given the parser implements error recovery for malformed input
  Then $parser MUST recover from malformed {tier_entry} lines and continue parsing subsequent entries
    MUST missing_colon: a Tiers entry line without a colon produces a parse error at the IDENT position and the parser skips to the next newline
    MUST empty_value: a Tiers entry line with a colon but no value text produces a parse error and the parser skips to the next newline
    MUST partial_ast: even when errors occur the parser produces a partial {tiers_block_node} containing all successfully parsed entries

Rule R10 [active $formatter]
  Given the formatter produces canonical text output from a SpecFile AST
  Then $formatter MUST emit the {tiers_block} preserving document order of tier entries with no value canonicalization
    MUST keyword: the block keyword is emitted as `Tiers` followed by a newline
    MUST entry_format: each {tier_entry} is emitted as two-space indent followed by `name: value` followed by a newline
    MUST document_order: tier entries are emitted in the order they appear in the {tiers_block_node} Vec
    MUST canonical_value:
      | the {tier_value} is emitted via TierValue::to_source_string which produces the canonical form: `R*` for Wildcard , sorted comma-separated rule IDs for RuleList , and `base
      | + sorted_extras` for Additive
    success.idempotent: formatting a spec with a Tiers block via `mast lint fmt .` and reformatting again produces identical output

Rule R11 [active $formatter]
  Given the formatter emits preamble blocks in phase order
  Then $formatter MUST emit the {tiers_block} after Boundary as the terminal FORMAT_ORDER preamble block
    MUST position:
      | the Tiers block is emitted directly after the Boundary block as the final entry of the `FORMAT_ORDER` array ; in files that still carry a legacy mast/2 Invariants preamble
      | block the Tiers block precedes it , matching the $grammar preamble production order
    MUST blank_lines:
      | a blank line separates the Tiers block from the preceding block and from the following block , matching the existing blank-line convention between preamble blocks
    MUST omit_absent: when the {tiers_block_node} is None or nil the formatter emits nothing for the Tiers block position

Rule R12 [active $linter]
  Given the parser produces a structured TierValue enum and the linter validates semantic correctness
  Then $linter MUST validate that Additive base_tier references are valid and that rule IDs exist
    MUST three_forms:
      | the parser accepts exactly three forms at parse time: `R*` as TierValue::Wildcard , `tier_ref + rule_list` as TierValue::Additive , and `rule_list` as TierValue::RuleList ;
      | invalid syntax produces a parse error
    MUST rule_id_syntax: each rule ID is parsed by the parser as `R` followed by a positive integer ; invalid rule ID syntax is a parse error
    MUST rule_id_existence:
      | the linter validates that each rule ID in a RuleList or Additive.extra_rules corresponds to a Rule declared in the same spec ; referencing an undeclared rule is a lint
      | error
    MUST tier_ref_existence: the linter validates that an Additive base_tier names a tier declared earlier in the same {tiers_block} ; an unresolved tier reference is a lint error
    MUST no_forward_ref: the linter validates that an Additive base_tier does not name a tier that appears later in the {tiers_block} ; forward references are reported as errors
    MUST no_rstar_composition:
      | `R*` cannot appear in a `+` expression because TierValue::parse treats `R*` as a standalone Wildcard only ; `R* + R1` fails TierValue::parse , which returns None and
      | triggers a parse error with the entry skipped per R9 partial_ast recovery -- the rejection happens at parse time , so no lint finding code is involved

Rule R13 [active $linter]
  Given tiers in the {tiers_block} form a {total_order} defined by document position
  Then $linter MUST validate that the positional ordering defines a valid linear chain
    MUST first_least: the first tier entry is the least restrictive tier
    MUST last_most: the last tier entry is the most restrictive tier
    MUST single_tier_trivial: a single-tier constitution (one entry) is trivially ordered and always valid
    MUST positional_semantics: the ordinal position of a tier in the {tiers_block} is its rank ; no explicit numeric ordering is required

Rule R14 [active $linter]
  Given the {monotonic_chain} invariant requires each tier to be a strict superset of the previous
  Then $linter MUST validate that for each consecutive pair of tiers the later tier's {resolved_rule_set} is a strict superset of the earlier tier's set
    MUST strict_superset: for tiers at positions N and N+1 the {resolved_rule_set} of tier N+1 MUST contain every rule in tier N plus at least one additional rule
    MUST diagnostic:
      | when the monotonicity check fails the linter emits: error[constitution/tiers-monotonic]: tier `<name_N+1>` is not a strict superset of tier `<name_N>` -->
      | specs/example.mspec:12 | tier `<name_N>` resolves to: {R1, R2, R9} | tier `<name_N+1>` resolves to: {R1, R2, R4, R5} | missing from `<name_N+1>`: R9 | help: each tier must
      | include every rule from the tier above it, | plus at least one additional rule
    MUST plus_shortcut:
      | when a tier uses the `+` operator referencing the immediately preceding tier , monotonicity is satisfied by construction and the check passes without set comparison
    success.three_tier_valid:
      | a constitution with tiers `base: R1, R2` then `standard: base + R3, R4` then `strict: standard + R5` passes because each tier strictly includes its predecessor via `+`

Rule R15 [active $linter]
  Given `R*` expands to all rules in the spec and no strict superset of all rules can exist
  Then $linter MUST reject `R*` on any tier that is not the last entry in the {tiers_block}
    MUST terminal_only: `R*` is valid only as the value of the final {tier_entry} in the {tiers_block}
    MUST error_on_nonterminal: `R*` appearing on a non-final tier produces an error because no subsequent tier can be a strict superset
    MUST single_tier_rstar: a single-tier constitution with `R*` is valid because the single tier is trivially the last

Rule R16 [active $linter]
  Given a {tier_ref} in a `+` expression references another tier
  Then $linter MUST reject forward references where the referenced tier appears later in the {tiers_block}
    MUST backward_only: a {tier_ref} MUST reference a tier declared earlier (lower index) in the {tiers_block}
    MUST self_ref_error: a {tier_ref} that names the tier being defined is an error
    MUST cycle_free: since only backward references are allowed , cycles are structurally impossible

Rule R17 [active $linter]
  Given each tier adds governance value beyond its predecessor
  Then $linter MUST reject a {tier_entry} whose {resolved_rule_set} adds zero rules beyond the previous tier
    MUST no_empty_delta: for tiers at positions N and N+1 the set difference of tier N+1 minus tier N MUST be non-empty
    MUST meaningful_error: the error message names the tier and suggests adding at least one rule or removing the redundant tier

Rule R18 [active $schema]
  Given custom-headers R6 defines the extension schema format
  Then
    | the `kind` extension header field MUST be declared with enum type and the domain-level values `constitution` , `component` , `feature` , `workflow` per the {spec_kind} subset
    | of lint-kind-dispatch R1
    MUST enum_type: the `kind` field has type `enum` in the extension schema
    MUST values:
      | the allowed values are exactly `constitution` , `component` , `feature` , `workflow` ; the Unset and Unknown variants from the full SpecKind enum are not schema values but
      | AST representations of absent or unrecognized kind headers
    MUST optional: the field has `required: false` ; specs without a `kind` header are valid
    MUST single_cardinality: the field has cardinality `single` ; a spec cannot have multiple `kind` values

Rule R19 [active $linter]
  Given a spec with `kind: constitution` declares governance rules
  When the spec is validated by the per-file linter
  Then $linter MUST require the presence of a {tiers_block}
    MUST constitution_tiers_required: a spec with `kind: constitution` that lacks a {tiers_block} is reported as an error with finding code `constitution/tiers-required`
    MUST at_least_one_entry: a {tiers_block} with zero entries in a `kind: constitution` spec is reported as an error

Rule R20 [active $linter]
  Given the {tiers_block} is syntactically valid in any spec but semantically restricted to constitutions
  When the per-file linter encounters a {tiers_block} in a spec without `kind: constitution`
  Then $linter MUST report an error
    MUST non_constitution_error:
      | a spec with `kind: feature` or `kind: component` or `kind: workflow` or no `kind` header that contains a {tiers_block} is reported as an error with finding code
      | `constitution/tiers-unexpected`
    MUST clear_message: the error message states that Tiers blocks are valid only in specs with `kind: constitution`
