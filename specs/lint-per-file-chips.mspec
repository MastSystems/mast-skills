spec: lint-per-file-chips
title: Per-file rule status chip validation
status: active
version: 1

uses { component:PerFileLint } from lint

Targets
  $chip_check @file=lint/src/lib.rs#check_rule_status
  $chip_valid_set @file=lint/src/lib.rs#valid_rule_statuses

Depends on
  lint-per-file >= 1
  lang-ast >= 1

Define
  rule_status_chip:
    | the bracket-delimited annotation on a rule header , of the form bracket new close-bracket , bracket active dollar-anchor close-bracket , bracket amended dollar-anchor
    | close-bracket , or bracket retired close-bracket
  chip_value: the bare word inside the bracket pair , one of pending , active , amended , or retired
  chip_position: the AST position of the opening bracket of a chip , zero when the rule has no chip
  anchor_list: the zero or more dollar-sign names inside an active or amended chip , each pointing at a symbol declared in References or Targets
  symbol_table: the map built from the union of References symbols and Targets symbols , used to validate chip anchors
  spec_status: the top-level status header value of the spec that contains the rule
  named_rule: a rule whose Rule keyword line is greater than zero
  chip_missing_finding: the error finding emitted when a rule under evaluation has no chip
  chip_invalid_value_finding: the error finding emitted when a chip 's {chip_value} is not one of the four valid words
  new_chip_anchor_finding: the error finding emitted when a chip with value new has one or more anchors
  active_chip_no_anchor_finding: the error finding emitted when a chip with value active or amended has zero anchors
  undeclared_anchor_finding: the error finding emitted when an anchor name does not appear in the {symbol_table}
  new_spec_active_rule_finding: the error finding emitted when the {spec_status} is new and a rule carries an active chip
  chip_check: the validator that inspects every {rule_status_chip} for presence , value , anchor count , anchor resolution , and compatibility with the {spec_status}

Boundary
  in:
    | validation of the {rule_status_chip} on every rule of a spec , validation that anchors reference symbols declared in References or Targets , and validation that a new spec
    | does not contain an active rule
  out:
    | rule id positivity and uniqueness which are specified by lint-per-file-rule-ids , the general per-file validator catalog and severity table which are specified by
    | lint-per-file , the extends , exports , and define-file-ref validators which are specified by lint-per-file-extends , the reserved prefix validators for success and invariant
    | keys which are specified by lint-reserved-prefixes , cross-spec validation performed by the linker

Compliance mast-governance
  certified: yes

Invariant I1.chip_value_set [active]
  the set of valid {chip_value} words is exactly pending , active , amended , retired

Rule R1 [active $chip_check $chip_valid_set]
  Cites lang-ast.R5
  Given a spec AST in which a rule has no {rule_status_chip}
  Then the {chip_check} validator emits a {chip_missing_finding} attributed to the rule id line when the rule is a {named_rule} and to the Given line otherwise
    MUST message:
      | the finding message instructs the author to add one of bracket new close-bracket , bracket active term close-bracket , bracket amended term close-bracket , or bracket
      | retired close-bracket
    MUST severity: the finding is an error , not a warning
    MUST line: the finding line is the rule id line when the rule is named , else the Given line

Rule R2 [active $chip_check $chip_valid_set]
  Given a spec AST in which a rule has a chip whose {chip_value} is not one of pending , active , amended , or retired
  Then the {chip_check} validator emits a {chip_invalid_value_finding} naming the actual value
    MUST allowed_set: the valid set is pending , active , amended , retired
    MUST line: the finding line is the {chip_position} line
    MUST short_circuit: after an invalid value finding the validator skips further chip-specific checks for this rule so that only one finding is attributed to the chip

Rule R3 [active $chip_check]
  Given a spec AST in which a chip with value new carries one or more anchors
  Then the {chip_check} validator emits a {new_chip_anchor_finding}
    MUST rule: the new chip forbids anchors because a rule declared new is not yet bound to code
    MUST line: the finding line is the {chip_position} line
    MUST count: one finding per rule , not one per anchor

Rule R4 [active $chip_check]
  Given a spec AST in which a chip with value active or amended carries zero anchors , or carries an anchor whose name does not appear in the {symbol_table}
  Then the {chip_check} validator emits an {active_chip_no_anchor_finding} per rule with zero anchors , and one {undeclared_anchor_finding} per undeclared anchor
    MUST symbol_table_sources: the {symbol_table} is the union of every Symbol field on References entries and every Symbol field on Targets entries
    MUST empty_anchor_message: the no-anchor message names the actual chip value , either active or amended
    MUST undeclared_message: the undeclared anchor message includes the dollar-sign anchor name and the block names References and Targets
    MUST line: every finding uses the {chip_position} line

Rule R5 [active $chip_check]
  Given a spec AST whose {spec_status} is new and a rule carries a chip with value active
  Then the {chip_check} validator emits a {new_spec_active_rule_finding} with a message that cites both the spec status and the rule chip
    MUST motivation: a new spec describes work not yet in production , so a rule cannot claim active status
    MUST amended_not_covered: this rule does not apply to amended , which is a separate condition not covered here
    MUST line: the finding line is the {chip_position} line

Rule R6 [retired]
  Given the historical rule id non-positive validator definition
  Then the active definition now lives in lint-per-file-rule-ids R1 ; this rule is retained as a retired pointer so prior cross-spec citations resolve
    MUST retired_pointer: see lint-per-file-rule-ids for the authoritative behavior of the rule id positivity check

Rule R7 [retired]
  Given the historical rule id duplicate validator definition
  Then the active definition now lives in lint-per-file-rule-ids R2 ; this rule is retained as a retired pointer so prior cross-spec citations resolve
    MUST retired_pointer: see lint-per-file-rule-ids for the authoritative behavior of the rule id uniqueness check

Rule R8 [retired]
  Given the historical unnamed-rule exemption definition
  Then the active definition now lives in lint-per-file-rule-ids R3 ; this rule is retained as a retired pointer so prior cross-spec citations resolve
    MUST retired_pointer: see lint-per-file-rule-ids for the authoritative behavior of the unnamed-rule exemption
