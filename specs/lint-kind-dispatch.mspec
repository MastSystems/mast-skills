spec: lint-kind-dispatch
title: Kind-indexed per-file lint dispatch: SpecKind enum, exhaustive validator routing, schema conditional fields
status: active
version: 1

uses { component:PerFileLint } from lint
uses { component:Ast } from lang

Targets
  $spec_kind @file=lang/ast/src/lib.rs#SpecKind
  $from_spec @file=lang/ast/src/lib.rs#SpecKind::from_spec
  $effective @file=lang/ast/src/lib.rs#SpecKind::effective
  $validators_for_kind @file=lint/src/lib.rs#validators_for_kind
  $kind_slices @file=lint/src/lib.rs#FEATURE_VALIDATORS
  $lint_with_schema @file=lint/src/lib.rs#lint_with_schema
  $lint_entry @file=lint/src/lib.rs#lint
  $schema_conditional @file=lint/schema/src/lib.rs#when

Depends on
  lint-per-file >= 2
  lang-ast >= 2
  custom-headers >= 2

Define
  spec_kind:
    | the closed enum in the AST crate whose variants represent the value of the kind header field on a spec file , determining which set of validators runs at per-file lint time
  spec_kind_feature: the {spec_kind} variant for specs whose kind header is feature
  spec_kind_constitution: the {spec_kind} variant for specs whose kind header is constitution
  spec_kind_workflow: the {spec_kind} variant for specs whose kind header is workflow
  spec_kind_component: the {spec_kind} variant for specs whose kind header is component
  spec_kind_unset: the {spec_kind} variant for specs that omit the kind header entirely , treated as {spec_kind_feature} for validation purposes to preserve backward compatibility
  spec_kind_unknown: the {spec_kind} variant that preserves the literal string from an unrecognized kind value so the per-file linter can emit a finding naming the bad value
  from_spec_method:
    | the constructor on {spec_kind} that reads the kind key from the header fields of a parsed SpecFile and returns the matching variant , defaulting to {spec_kind_unset} when the
    | key is absent and to {spec_kind_unknown} when the value is not in the recognized set
  effective_method:
    | the method on {spec_kind} that maps {spec_kind_unset} to {spec_kind_feature} and returns all other variants unchanged , used by the lint dispatcher to normalize the
    | absent-kind case before routing
  kind_dispatch_fn:
    | the function in the lint crate that accepts a {spec_kind} value and returns a static slice of kind-specific validators via an exhaustive match , so that adding a new variant
    | without a corresponding match arm is a compile error
  kind_validator_slice:
    | a per-kind static slice of Validator trait objects registered alongside but separate from CORE_VALIDATORS , containing validators that apply only to specs of that kind
  universal_validator: a validator registered in the CORE_VALIDATORS slice that runs on every spec regardless of kind
  kind_specific_validator: a validator registered in a {kind_validator_slice} that runs only when the spec matches the corresponding {spec_kind} variant
  two_phase_composition:
    | the execution model in which the lint dispatcher first runs all {universal_validator} entries from CORE_VALIDATORS and then appends the results from the
    | {kind_validator_slice} returned by {kind_dispatch_fn}
  negative_validator:
    | a {kind_specific_validator} that asserts a block or construct MUST NOT be present for a given kind , returning an error finding when the forbidden construct is detected
  schema_conditional:
    | a when clause in the extension schema file that activates field-level requirements when a specified field has a specified value , expressed as the line when field equals
    | value followed by indented field entries
  conditional_field_requirement:
    | a field entry nested under a {schema_conditional} that declares a field name , type , required status , and cardinality that apply only when the condition is met
  code_structural_check:
    | a validator implemented in Rust code that enforces block presence , cross-field integrity , or structural invariants that cannot be expressed as field existence or type or
    | cardinality conditions
  schema_code_dividing_line:
    | the principle that field existence and type and cardinality constraints conditioned on another field value belong in the schema file while block presence and cross-block and
    | cross-field structural invariants belong in code validators

Boundary
  in:
    | the SpecKind enum and its constructors in the AST crate , the exhaustive kind-indexed dispatch function and per-kind validator slices in the lint crate , the two-phase
    | composition of universal and kind-specific validators , schema conditional field requirements , and the dividing line between schema-expressible and code-expressible checks
  out:
    | the specific validator implementations for each kind which are owned by their respective specs , the universal validator catalog which is owned by lint-per-file , the
    | extension schema grammar and discovery which are owned by custom-headers , the linker-level governance verification which is a separate concern , the manager layer and
    | mutation envelope

Compliance mast-governance
  certified: yes

Invariant I1.exhaustive_match [active]
  the {kind_dispatch_fn} match expression MUST cover every variant of {spec_kind} without a wildcard arm so that a new variant without a match arm produces compiler error E0004

Invariant I2.backward_compatible [active]
  | the absence of a kind header MUST NOT change the set of validators that ran before this feature was introduced ; {spec_kind_unset} mapped through {effective_method} yields
  | {spec_kind_feature} and the feature validator slice starts empty

Invariant I3.march_excluded [active]
  | files with lang march/1 or march-types/1 never enter {kind_dispatch_fn} because they are parsed into different AST types by the layer dispatch and do not carry the kind header
  | field

Rule R1 [active $spec_kind]
  Given the AST crate defines a {spec_kind} enum
  Then
    | the enum MUST have exactly six variants: {spec_kind_feature} , {spec_kind_constitution} , {spec_kind_workflow} , {spec_kind_component} , {spec_kind_unset} , and
    | {spec_kind_unknown}
    MUST closed_set: the six variants are Feature , Constitution , Workflow , Component , Unset , and Unknown with a String payload
    MUST derive_traits: the enum derives Debug , Clone , PartialEq , and Eq
    MUST unknown_payload: the Unknown variant carries the unrecognized literal as a String so the linter can name the bad value in its finding message

Rule R2 [active $from_spec]
  Given a parsed SpecFile is passed to {from_spec_method}
  Then the method MUST read the kind key from the header fields and return the matching {spec_kind} variant
    MUST lookup: the method searches the HeaderFields slice for a field whose key equals kind
    MUST absent_key: when no kind field exists the method returns {spec_kind_unset}
    MUST empty_value: when the kind field exists but its trimmed value is empty the method returns {spec_kind_unset}
    MUST known_values: the values feature , constitution , workflow , and component map to their respective variants
    MUST unknown_fallback: any value not in the recognized set returns {spec_kind_unknown} with the original literal preserved

Rule R3 [active $effective]
  Given a {spec_kind} value is passed to {effective_method}
  Then the method MUST return {spec_kind_feature} when the input is {spec_kind_unset} and return the input unchanged for every other variant
    MUST unset_maps_to_feature: Unset returns an owned Feature value
    MUST identity_otherwise: Feature , Constitution , Workflow , Component , and Unknown each return themselves unchanged
    MUST backward_compatible: specs without a kind header produce the same validation behavior as before the kind dispatch feature existed

Rule R4 [active $spec_kind $validators_for_kind]
  Given the linter encounters a spec whose kind value is not in the recognized set
  Then {spec_kind_unknown} preserves the bad literal and the per-file linter uses it to emit a finding that names the unrecognized value
    MUST permissive_constructor: the AST constructor does not reject the bad value ; it stores it for the linter to report
    MUST lint_finding: the linter emits an error finding whose message includes the unrecognized literal
    MUST no_kind_validators: {kind_dispatch_fn} returns an empty slice for Unknown so no kind-specific validators run on a spec with an unrecognized kind

Rule R5 [active $validators_for_kind]
  Given the lint crate provides {kind_dispatch_fn}
  Then the function MUST accept a {spec_kind} reference and return a static slice of Validator trait objects via an exhaustive match
    MUST signature: the function takes a reference to {spec_kind} and returns a static slice reference of Validator trait object references
    MUST exhaustive: the match expression covers all six variants without a wildcard catch-all arm
    MUST compile_error: adding a seventh variant to {spec_kind} without adding a match arm in {kind_dispatch_fn} produces Rust compiler error E0004

Rule R6 [active $validators_for_kind]
  Given a new {spec_kind} variant is added to the enum
  When the developer compiles the workspace
  Then the compiler emits error E0004 at {kind_dispatch_fn} because the match is non-exhaustive
    MUST no_wildcard: the match MUST NOT use a wildcard or default arm so the compile error fires on every new variant
    MUST single_touch_point: the developer adds one match arm pointing to a new static validator slice and the rest of the codebase compiles without further changes
    MUST zero_cost_empty: a new kind whose validator slice is empty still requires a match arm returning an empty slice

Rule R7 [active $kind_slices]
  Given each {spec_kind} variant maps to a {kind_validator_slice}
  Then every kind-specific validator MUST implement the same Validator trait used by universal validators
    MUST same_trait: kind-specific validators implement the Validator trait with the same run signature as universal validators
    MUST static_registration: each kind slice is a module-level static reference to a slice of Validator trait object references
    MUST separate_from_core: kind-specific validators MUST NOT appear in CORE_VALIDATORS ; they are registered only in their per-kind slice

Rule R8 [active $kind_slices]
  Given the lint crate maintains per-kind static slices
  Then each recognized {spec_kind} variant has its own named constant slice and {spec_kind_unknown} maps to an empty slice
    MUST feature_slice: FEATURE_VALIDATORS is the slice for Feature and Unset via {effective_method}
    MUST constitution_slice: CONSTITUTION_VALIDATORS is the slice for Constitution
    MUST workflow_slice: WORKFLOW_VALIDATORS is the slice for Workflow
    MUST component_slice: COMPONENT_VALIDATORS is the slice for Component
    MUST unknown_empty: Unknown maps to an empty static slice

Rule R9 [active $lint_with_schema]
  Given the lint dispatcher composes universal and kind-specific validators in {two_phase_composition}
  Then lint_with_schema MUST first run all CORE_VALIDATORS and then extend the results with validators from {kind_dispatch_fn}
    MUST phase_one: the first phase collects findings from every {universal_validator} in CORE_VALIDATORS in registration order
    MUST phase_two:
      | the second phase calls {from_spec_method} to determine the kind , passes the result through {effective_method} , calls {kind_dispatch_fn} , and appends findings from each
      | returned validator
    MUST single_pass: both phases run in a single invocation of lint_with_schema with no intermediate I/O

Rule R10 [active $lint_entry]
  Given the public lint function is the entry point for per-file validation
  Then the lint function signature MUST remain unchanged and callers MUST NOT need to pass a {spec_kind} argument
    MUST backward_compatible: the lint function continues to accept a SpecFile reference and return a Vec of Result values with no new parameters
    MUST internal_dispatch: kind resolution and dispatch happen inside the lint function body and are invisible to callers

Rule R11 [active $lint_with_schema]
  Given files with lang header march/1 or march-types/1 are parsed by the layer dispatch into different AST types
  Then march and mtypes files MUST NOT pass through {kind_dispatch_fn}
    MUST different_ast: march and mtypes files produce ArchFile and TypesFile AST nodes that are not SpecFile and therefore never reach the per-file lint path
    MUST no_kind_header: march and mtypes files do not carry a kind header field

Rule R12 [active $schema_conditional]
  Given the extension schema file supports {schema_conditional} clauses per custom-headers >= 2
  Then a when clause MUST activate field-level requirements only when the specified field has the specified value
    MUST syntax:
      | the when clause is a line of the form when followed by a field name followed by equals followed by a value at column zero ; this extends the extension schema format defined
      | in custom-headers
    MUST nested_fields:
      | field entries indented under the when line declare {conditional_field_requirement} entries with the same attribute syntax as top-level schema entries per custom-headers R7
    MUST activation: the conditional fields are enforced by the linter only when the spec under check has the specified field with the specified value
    MUST no_activation_no_error: when the condition field is absent or has a different value the conditional fields produce no findings even if they are marked required

Rule R13 [active $schema_conditional]
  Given {conditional_field_requirement} entries support type , required , and cardinality attributes
  Then the linter MUST validate conditional fields using the same type validators as top-level schema fields
    MUST type_reuse:
      | conditional fields use the same field_type validation (text , integer , enum , spec-ref , spec-constraint) as non-conditional fields per custom-headers R7 ; the
      | schema_conditional clause is an extension of the custom-headers extension schema format
    MUST required_enforcement: a conditional field marked required true produces an error finding when the condition is met and the field is absent
    MUST cardinality_enforcement: a conditional field with cardinality multiple splits on commas and validates each element individually

Rule R14 [active $schema_conditional]
  Given the {schema_code_dividing_line} separates schema-expressible checks from code checks
  Then
    | field existence and type and cardinality checks conditioned on a field value MUST be expressed in the schema while block presence and cross-field structural invariants MUST
    | be expressed as {code_structural_check} validators
    MUST schema_side: if a check can be expressed as field name plus type plus required plus cardinality conditioned on another field value it belongs in the schema
    MUST code_side: if a check requires inspecting block contents or correlating multiple fields or enforcing ordering constraints it belongs in a Rust validator
    MUST no_duplication: a constraint MUST NOT be enforced by both a schema conditional and a code validator

Rule R15 [active $kind_slices]
  Given a {negative_validator} asserts that a block or construct MUST NOT be present for a given kind
  Then the negative validator MUST return an error finding when the forbidden construct is detected in a spec of the restricted kind
    MUST error_on_presence: the validator checks for the presence of the forbidden block or construct and returns an error finding if found
    MUST kind_scoped: the validator runs only for the kind it restricts because it is registered in that kind's {kind_validator_slice}
    MUST message_names_kind: the finding message names both the kind and the forbidden construct so the author understands the restriction

Rule R16 [active $kind_slices]
  Given the Tiers block is restricted to constitution specs
  Then a {negative_validator} in non-constitution kind slices MUST emit an error finding when a Tiers block is present
    MUST tiers_forbidden: a spec with kind feature , workflow , or component that declares a Tiers block receives an error finding
    MUST constitution_allowed: a spec with kind constitution does not receive this finding because the validator is absent from CONSTITUTION_VALIDATORS
    MUST specific_instance: this is a concrete instance of the {negative_validator} pattern described in R15

Rule R17 [active $kind_slices]
  Given the per-file validator catalog is a closed set governed by lint-per-file R13
  Then adding a {kind_specific_validator} MUST follow the same declarative registration pattern as adding a {universal_validator}
    MUST spec_first: a new kind-specific validator MUST be specified in an amendment to its owning spec before implementation
    MUST static_registration: the validator is added to the appropriate {kind_validator_slice} constant , not dispatched dynamically
    MUST same_trait: the validator implements the Validator trait with the same run signature used by CORE_VALIDATORS entries

Rule R18 [active $kind_slices]
  Given the {kind_dispatch_fn} returns an empty slice for {spec_kind_feature} and {spec_kind_unknown}
  Then adding the first validator for a kind that currently has an empty slice requires only appending to the slice constant and implementing the Validator trait
    MUST no_dispatch_change: {kind_dispatch_fn} already has a match arm for every variant ; no change to the match is needed
    MUST incremental: each new validator is one struct plus one Validator impl plus one entry in the static slice
    MUST test_coverage: each new kind-specific validator MUST have at least one test that constructs a SpecFile with the matching kind header and verifies the finding
