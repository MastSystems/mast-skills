spec: custom-headers
title: Unified header fields with core and extension schemas
status: active
version: 2

uses { component:Ast, component:Parser, component:Format } from lang
uses { component:PerFileLint, component:Linker } from lint
uses { component:Corpus } from store
uses { component:MastTomlLoader } from config
uses { component:Schema } from lint

References
  $grammar @file=grammar/spec.ebnf
  $lang_agents @file=lang/AGENTS.md
  $lint_agents @file=lint/AGENTS.md
  $store_agents @file=store/AGENTS.md

Targets
  $ast @file=lang/ast/src/lib.rs
  $parser @file=lang/parser/src/lib.rs
  $template @file=lang/format/src/lib.rs
  $linter @file=lint/src/lib.rs
  $linker @file=lint/src/lib.rs
  $schema @file=lint/schema/src/lib.rs
  $store_def @file=store/src/lib.rs
  $loader @file=store/src/lib.rs

Depends on
  grammar-contract >= 1
  lang-parser >= 1
  lang-format >= 1
  lint-per-file >= 1
  lint-linker-phases >= 1
  lint-linker-verify >= 1
  data-plane >= 1
  mast-config >= 1

Define
  header_field:
    | a key-value metadata line of the form `identifier ":" text_to_eol newline` that constitutes the sole syntactic form for all spec metadata in the header region before the
    | first named block
  core_schema:
    | the built-in immutable schema hardcoded in the linter that defines six fields: `lang` , `spec` , `title` , `status` , `version` , and optionally `extends` ; these fields
    | cannot be overridden or removed by a user-defined schema
  extension_schema:
    | a file (conventionally named `mspec.schema`) whose path is declared by the `schema_file` key of the {config_file} defined in mast-config ; declares additional
    | project-specific fields beyond the {core_schema}
  core_field: a {header_field} whose key matches one of the six {core_schema} names: `lang` , `spec` , `title` , `status` , `version` , or `extends`
  extension_field: a {header_field} whose key is not in the {core_schema} and is validated against the {extension_schema} when present
  field_type: the type assigned to a field in either schema determining how the linter validates its value ; one of `text` , `integer` , `enum` , `spec-ref` , or `spec-constraint`
  text_type: a {field_type} that accepts any non-empty text value with no further validation beyond presence
  integer_type: a {field_type} that requires the value to parse as a non-negative integer
  enum_type: a {field_type} that restricts the value to one of a closed set of string constants
  spec_ref_type: a {field_type} that requires the value to be a spec ID that the linker can resolve to an existing spec in the corpus
  spec_constraint_type:
    | a {field_type} that requires the value to match the pattern `identifier [ ">=" integer ]` , namely a spec ID optionally followed by a minimum version constraint ; used by the
    | core `extends` field and available to {extension_schema} entries
  field_cardinality:
    | whether a field accepts a single value or multiple comma-separated values ; one of `single` or `multiple` ; `single` is the default when not specified in a {schema_entry}
  schema_entry:
    | a block in the {extension_schema} that declares one {extension_field} name , its {field_type} , its {field_cardinality} , whether it is required or optional , and
    | type-specific parameters such as enum values
  schema_grammar:
    | the {extension_schema} line grammar: each `field <name>` line begins a new {schema_entry} at column 0 ; attribute lines (`type` , `required` , `cardinality` , `values`)
    | follow indented by exactly 2 spaces ; a blank line or a new `field` line at column 0 terminates the current entry ; lines whose first non-whitespace character is `#` are
    | comments and are ignored
  field_list:
    | an ordered slice of `HeaderField` structs on the AST `SpecFile` that stores all parsed {header_field} key-value pairs in document order without interpreting their types
  core_field_order:
    | the canonical ordering of {core_field} entries enforced by the formatter: `lang` , `spec` , `title` , `status` , `version` , `extends` ; extension fields follow in document
    | order

Boundary
  in:
    | the unified {header_field} grammar production in $grammar replacing the current per-field header productions ; the {core_schema} validation hardcoded in the linter ; the
    | {extension_schema} file format , discovery , parsing , and error reporting ; AST representation in $ast via {field_list} with typed convenience fields for {core_field}
    | entries ; parser recognition in $parser ; formatter emission in $template with {core_field_order} ; linter validation of both {core_field} and {extension_field} entries ;
    | linker resolution of {spec_ref_type} and {spec_constraint_type} fields in $linker ; store exposure of all {header_field} values on `SpecRecord` in $store_def and $loader
  out:
    | CLI query syntax for filtering or pivoting on {extension_field} values which will be specified separately ; store index structures and facet method signatures which are
    | data-plane implementation details ; visual presentation of fields in inspector output ; the contents of any specific {extension_schema} which are user-defined per project ;
    | inheritance of fields through `extends` chains ; the substantive content of amendments to impacted specs which are enumerated in R10 but owned by those specs

Compliance mast-governance
  certified: yes

Invariant I1.grammar_budget [active]
  the grammar line count in $grammar MUST NOT exceed 100 after replacing the per-field header productions with the unified {header_field} production

Invariant I2.no_lexer_change [active]
  the lexer MUST NOT be modified ; field keys tokenize as IDENT via the existing soft-keyword strategy described in $lang_agents

Invariant I3.parser_no_semantics [active]
  the parser MUST NOT validate {header_field} values semantically ; type checking and constraint validation are deferred to the linter per $lint_agents

Invariant I4.core_immutable [active]
  the {core_schema} is immutable and built into the linter ; it cannot be overridden , extended , or shadowed by the {extension_schema}

Invariant I5.schema_optional [active]
  the {extension_schema} is optional ; when absent the linter accepts any {extension_field} without type validation and emits a single informational warning

Invariant I6.extension_lowercase [active]
  {extension_field} keys MUST be lowercase identifiers that do not collide with any {core_field} name

Invariant I7.core_required [active]
  every spec file MUST declare all required {core_field} entries: `lang` , `spec` , `title` , `status` , and `version`

Invariant I8.comma_semantics [active]
  commas are structurally significant only for `multiple` cardinality fields ; `single` cardinality fields treat commas as ordinary value characters

Rule R1 [active $grammar]
  Given the grammar at $grammar currently defines separate productions for each header line
  Then $grammar MUST replace the per-field header productions with a single unified {header_field} production
    MUST production:
      | $grammar defines the sole header line production as: header_field = identifier , ":" , text_to_eol , newline ;
    MUST header_rule:
      | the `header` production becomes: header = header_field , { header_field } ; requiring at least one field
    MUST preamble_cleanup: the `preamble` production no longer includes `extends_line` since `extends` is now a {header_field}
    MUST removed_productions:
      | the individual productions `lang_line` , `lang_token` , `spec_line` , `status_line` , `status_value` , `version_line` , and `extends_line` are removed from $grammar
    MUST budget: the net line count of $grammar after the replacement MUST NOT exceed 100 ; the replacement removes 8 productions and adds 2 for a net reduction of 6 lines
    success.grammar_shrinks: $grammar net line count stays under the 100-line `budget` cap enforced by `grammar/tests/line_cap.rs` after the 8-for-2 production replacement
    invariant.no_lexer_change: the production uses only existing terminal types ; no new token types are introduced

Rule R2 [active $linter $schema]
  Given the linter validates header metadata in spec files
  Then the linter MUST enforce the {core_schema} which defines six built-in fields with fixed types and constraints
    MUST lang_field:
      | the `lang` field is required with {enum_type} values `mast/2 , march/1 , march-types/1` ; the value set is expanded beyond the original `mast/2` to admit the L6 (`.march`)
      | and L5 (`.mtypes`) file kinds introduced by lang-march
    MUST spec_field: the `spec` field is required with {text_type} and its value MUST match the `identifier` grammar production
    MUST title_field: the `title` field is required with {text_type}
    MUST status_field: the `status` field is required with {enum_type} values `draft` , `pending` , `active` , `amended` , `retired`
    MUST version_field: the `version` field is required with {integer_type} and its value MUST be a non-negative integer
    MUST extends_field: the `extends` field is optional with {spec_constraint_type} ; when present the value is validated as a spec ID optionally followed by `>= integer`
    MUST NOT user_override: the {extension_schema} MUST NOT define entries whose keys match any {core_field} name ; such entries are reported as schema errors
    MUST core_cardinality: all six {core_field} entries have {field_cardinality} `single` ; none accept multiple values
    success.core_parity: the {core_schema} validates the same constraints as the current per-production header parsing plus linter checks
    invariant.hardcoded:
      | the {core_schema} is a compile-time constant defined inside {Schema} ; it is never loaded from disk and shares that package with the {extension_schema} parser so both
      | surfaces evolve together

Rule R3 [active $ast]
  Given the AST represents parsed spec files as `SpecFile` structs in $ast
  Then $ast MUST store all {header_field} entries in {field_list} and MUST retain typed convenience fields for {core_field} entries
    MUST struct_type: a `HeaderField` struct is defined with `Key string` , `Value string` , and `Pos Pos` fields
    MUST ordered_storage: `SpecFile` stores all header fields in a `[]HeaderField` slice preserving document order
    MUST convenience_fields:
      | `SpecFile` retains the existing typed fields `Lang string` , `SpecID string` , `SpecTitle string` , `Status string` , `Version int` , and extends-related fields populated
      | from the corresponding {core_field} entries in {field_list}
    MUST position_tracking: each entry records line and column position for error reporting
    success.round_trip:
      | a parsed spec file with both core and extension fields can be formatted back to identical text when values contain only alphanumeric characters , hyphens , underscores ,
      | and standard punctuation
    invariant.raw_values:
      | {field_list} stores raw string values ; type coercion into convenience fields is performed by the parser for core fields and by the linter for extension fields

Rule R4 [active $parser]
  Given the parser reads spec files and produces `SpecFile` AST nodes
  Then $parser MUST recognize all {header_field} lines generically and route {core_field} values to typed convenience fields
    MUST recognition: the parser recognizes lines matching `IDENT COLON text_to_eol NEWLINE` starting at column 1 before any named block
    MUST termination: parsing of header fields stops when the next non-blank line begins with a capitalized block keyword or `Rule`
    MUST core_routing:
      | when a {header_field} key matches a {core_field} name the parser populates the corresponding typed convenience field on `SpecFile` in addition to appending to {field_list}
    MUST key_extraction: the key is the literal of the IDENT token
    MUST value_extraction:
      | the value is the text between the first colon and the newline with leading and trailing whitespace trimmed ; any additional colons within the value are preserved verbatim
      | as part of the value rather than treated as separators
    MUST error_missing_colon:
      | when the parser encounters an IDENT not followed by a COLON and the IDENT is not a block keyword the parser reports a parse error at the IDENT position , skips to the next
      | newline , and re-enters header field detection
    MUST error_leading_colon: a line whose first non-whitespace token is COLON is reported as a parse error at the COLON position and skipped to the next newline
    MUST error_empty_value:
      | a line matching `IDENT COLON NEWLINE` or `IDENT COLON` followed only by whitespace is reported as a parse error (empty header value) at the COLON position and skipped to
      | the next newline
    MUST error_indented_header:
      | a header-shaped line that begins with whitespace before the first named block is reported as a parse error (headers MUST NOT be indented) at the first non-whitespace column
      | and skipped to the next newline
    MUST NOT semantic_check: the parser MUST NOT validate field values against either schema ; all semantic validation is deferred to the linter
    success.unknown_keys_accepted: a spec with `layer: lang` parses without error even when no {extension_schema} exists
    invariant.soft_keyword: all field keys are IDENT tokens matched by string comparison following the soft-keyword strategy in $lang_agents

Rule R5 [active $template]
  Given the formatter produces canonical text output from a `SpecFile` AST
  Then $template MUST emit {header_field} entries with {core_field} entries first in {core_field_order} followed by {extension_field} entries in document order
    MUST core_order: {core_field} entries are emitted in the fixed order: `lang` , `spec` , `title` , `status` , `version` , `extends`
    MUST extension_order: {extension_field} entries are emitted after all core fields in the order they appear in {field_list}
    MUST format:
      | each field is emitted as `key: value` with exactly one space after the colon , followed by a newline , with no leading indentation ; for `multiple` cardinality fields the
      | values are emitted as a comma-separated list with one space after each comma matching the mspec convention `val1 , val2 , val3`
    MUST single_value_commas_preserved:
      | for `single` cardinality fields any commas in the value are emitted verbatim without splitting or reformatting , since commas are only structurally significant for
      | `multiple` cardinality fields
    MUST blank_line: a blank line separates the last header field from the first preamble block following the existing blank-line convention
    MUST omit_absent: optional {core_field} entries that are absent such as `extends` are not emitted
    success.idempotent: `mast lint fmt --check` exits 0 on already-formatted specs ; running `mast lint fmt --write` twice yields byte-identical output
    invariant.top_level: all header fields are top-level metadata and MUST NOT be indented

Rule R6 [active $schema]
  Given a project defines an {extension_schema} to constrain project-specific header metadata
  Then the {extension_schema} MUST use a line-based format where each {schema_entry} declares a field name , {field_type} , and constraints
    MUST file_name: the schema file is conventionally named `mspec.schema` ; the authoritative path is whatever value the {config_file} declares for the `schema_file` key
    MUST discovery: the file is located via the absolute path that {config_package} computes from the `schema_file` key in `mast.toml` per mast-config
    MUST grammar_conformance: the schema file MUST conform to {schema_grammar}
    MUST entry_keyword: each {schema_entry} begins at column 0 with the literal `field` followed by exactly one space and the field name
    MUST type_attr: each entry has a `type` attribute line indented by exactly 2 spaces with a value drawn from the {field_type} enumeration
    MUST required_attr: each entry has a `required` attribute line indented by exactly 2 spaces with a value of `true` or `false`
    MAY cardinality_attr:
      | an entry may include a `cardinality` attribute line indented by exactly 2 spaces with a value of `single` or `multiple` ; when absent the default is `single`
    MUST enum_values:
      | entries with {enum_type} MUST include a `values` attribute line indented by exactly 2 spaces listing allowed constants as a comma-separated list ; an {enum_type} entry
      | without `values` is a schema error
    MUST comment_support:
      | lines whose first non-whitespace character is `#` are treated as comments and ignored ; comments MAY appear anywhere in the file including between attribute lines of the
      | same entry
    MUST error_reporting:
      | a malformed {extension_schema} is reported as one or more errors at Error severity before any spec validation proceeds ; errors include missing `type` or `required`
      | attributes , unknown type values , duplicate field entries , field names colliding with {core_field} names , missing `values` for {enum_type} entries , and lines that do
      | not conform to {schema_grammar}
    MUST package_location:
      | the {extension_schema} parser lives in {Schema} under `lint/` alongside the compile-time {core_schema} and is imported by both the per-file linter and the linker
    success.self_documenting: the {extension_schema} serves as both machine-readable validation config and human-readable metadata documentation
    invariant.no_external_deps: the {extension_schema} parser requires no external dependencies ; the format is parseable with Go stdlib

Rule R7 [active $linter $schema]
  Given the linter validates individual spec files against $lint_agents conventions
  Then $linter MUST validate all {header_field} entries against the {core_schema} and when present the {extension_schema}
    MUST core_required: the linter reports an error for any required {core_field} that is absent from a spec file
    MUST core_types: the linter validates each {core_field} value against its type as defined in R2
    MUST duplicate_key:
      | a spec file with two or more {header_field} entries sharing the same key is reported as an error at the position of the second (and any subsequent) occurrence , not at the
      | first
    MUST lowercase_extension: an {extension_field} key containing any uppercase letter is reported as an error
    MUST unknown_extension: an {extension_field} whose key does not appear in the {extension_schema} is reported as a warning when a schema is present
    MUST missing_required_extension: an {extension_field} declared `required: true` in the {extension_schema} that is absent from a spec file is reported as an error
    MUST validate_text: a {text_type} extension field passes if its trimmed value is non-empty
    MUST validate_integer: an {integer_type} extension field passes if its value parses as a non-negative integer
    MUST validate_enum: an {enum_type} extension field passes if its value matches one of the values declared in the {schema_entry}
    MUST validate_spec_ref_syntax:
      | a {spec_ref_type} extension field passes the per-file linter if its value matches the identifier production ; cross-corpus resolution is deferred to the linker
    MUST validate_spec_constraint:
      | a {spec_constraint_type} field passes the per-file linter if its value matches `identifier` optionally followed by whitespace , `>=` , whitespace , and a non-negative
      | integer ; cross-corpus resolution of the spec ID is deferred to the linker
    MUST validate_multiple:
      | for a field with {field_cardinality} `multiple` the value is split on commas , each element is trimmed , and each element is validated individually against the {field_type}
      | ; an empty element after splitting is an error
    SHOULD no_schema_fallback:
      | when no {extension_schema} is found the linter emits a single informational message and accepts all extension fields without type validation but still enforces
      | {duplicate_key} and {lowercase_extension} checks
    success.enum_typo: a spec with `layer: langs` is flagged when the schema declares `lang` as a valid enum value
    invariant.per_file: extension field validation uses only the {extension_schema} and the spec under check ; cross-spec validation is the linker's responsibility

Rule R8 [active $linker]
  Given the linker resolves cross-spec references across the corpus
  When an {extension_schema} is present and declares one or more {spec_ref_type} fields , or a spec declares an `extends` field
  Then $linker MUST resolve {spec_ref_type} and {spec_constraint_type} field values to existing spec IDs
    MUST resolution:
      | for each {extension_field} typed as {spec_ref_type} in the {extension_schema} the linker verifies each referenced spec ID exists in the corpus ; for `multiple` cardinality
      | fields each comma-separated value is resolved independently
    MUST spec_constraint_resolution:
      | the spec ID portion of any {spec_constraint_type} field (including the core `extends` field) is resolved by the linker with the same missing-target error semantics as
      | {spec_ref_type} ; the version constraint portion is checked against the resolved spec's `version` core field
    MUST error_on_missing:
      | a {spec_ref_type} or {spec_constraint_type} value referencing a nonexistent spec ID is reported as a linker error with the source position from {field_list}
    MUST no_schema_skip:
      | when no {extension_schema} is present the linker still resolves the core `extends` field but skips all {extension_field} resolution because extension field types are
      | unknown
    SHOULD cycle_detection:
      | if {spec_ref_type} references form a directed graph the linker detects and reports cycles separately from the existing `extends` and `Depends on` cycle detection
    success.archetype_resolves: a spec with `archetype: ci-gate-template` passes the linker when `ci-gate-template` exists in the corpus
    invariant.link_phase: {spec_ref_type} and {spec_constraint_type} resolution runs during the linker verify phase after all specs have been parsed and per-file linted

Rule R9 [active $store_def $loader]
  Given the store exposes a read-only data plane over the spec corpus per $store_agents
  Then $store_def MUST include {extension_field} values on `SpecRecord` and $loader MUST populate them from the AST
    MUST record_field: `SpecRecord` includes a `CustomFields map[string]string` field exposing all {extension_field} key-value pairs for a spec as raw strings
    MUST population: $loader copies {extension_field} entries from the parsed `SpecFile` into `SpecRecord.CustomFields` during corpus loading
    MUST fresh_copy: the returned `CustomFields` map is a fresh copy so callers cannot mutate corpus state
    SHOULD facet_method:
      | `Corpus` exposes a `SpecsByCustomField(key , value string) []SpecRecord` method to filter specs by an extension field value returning a fresh slice ; for `multiple`
      | cardinality fields a spec matches if any of its comma-separated values equals the query value
    success.queryable:
      | a caller retrieves all specs where extension field `layer` equals `lang` via a single facet method call including specs where `layer` is `lang , lint` because `lang`
      | appears in the value list
    invariant.zero_dep:
      | the store MUST NOT import the {extension_schema} parser or {Schema} ; it stores raw string values and comparison is string-based per $store_agents zero-dependency invariant

Rule R10 [retired]
  Given the unified {header_field} syntax is a breaking change that replaces per-field header productions
  Then the following specs MUST be amended before or alongside implementation of this spec
    MUST amend_sig: sig MUST update the `signature` define and R1 to reflect the `lang:` colon prefix (mast/1 was retired)
    MUST amend_grammar_contract: grammar-contract MUST acknowledge the removed productions and the unified `header_field` replacement
    MUST amend_parser:
      | lang-parser MUST rewrite the `header` define from four fixed-order lines to key-based detection , remove the `extends_line` define , and update Rules R3 and R4
    MUST amend_formatter: lang-format MUST rewrite the `extends_line_emission` define and update Rule R8 for the new core_field_order emission
    MUST amend_ast: lang-ast MUST add {field_list} to the `spec_file_node` define and update Rule R2 to reflect five required core fields including `title`
    MUST amend_lint: lint-per-file MUST update the `required_field` define from four to five fields and update Rules R2 and R3
    MUST amend_extends: lint-per-file-extends MUST update the `extends_line` define to reflect colon-delimited syntax
    MUST amend_linker_verify:
      | lint-linker-verify MUST extend its verify-phase sub-check catalog to cover {spec_ref_type} resolution , {spec_constraint_type} resolution (replacing the current standalone
      | extends-resolution sub-check) , and the optional extension-field cycle detection introduced in R8 ; the verify-ordering invariant MUST be updated to place these checks
      | alongside existing Depends-on and extends sub-checks
    MUST amend_testutil: lang-testutil MUST update `valid_minimal_fixture` to five fields and update all golden fixtures to colon syntax
    SHOULD amend_lexer: lang-lexer updates `colon_token` context to note its new role in header fields
    SHOULD amend_token: lang-token updates `colon_token` and `string_token` descriptions
    SHOULD amend_core: core notes the grammar restructuring in its production invariant
    SHOULD amend_testing: lint-testing updates `spec_builder` and `default_valid_spec` to reflect the five-field header
    SHOULD amend_data_plane: data-plane adds `CustomFields` to its `spec_record` define
    MUST migrate_all_specs:
      | all 34 spec files in the corpus MUST be migrated from space-separated header syntax to colon-delimited syntax with a separate `title` field before the parser change lands
    success.no_orphan_specs: `mast lint check .` reports 0 header-related errors across every spec file after migration
    invariant.atomic_migration:
      | the parser change and spec file migration MUST land in the same commit or PR to avoid a window where specs are unparseable ; since the corpus has no external users this
      | single-commit cutover is preferable to a staged dual-syntax parser

Rule R11 [active $linter]
  Given the schema declares header field capabilities
  Then the schema MUST distinguish pipe-capable keys from single-line-only keys
    MUST design_plan_pipe: the `design:` and `plan:` extension fields MUST accept a pipe block value in addition to a single-line value
    MUST title_no_pipe: the `title:` core field MUST NOT accept a pipe block; it is a single-line-only field by schema definition
    MUST over_width_header: a single-line header field value wider than {line_width} produces a prose-line-too-wide finding at error severity
