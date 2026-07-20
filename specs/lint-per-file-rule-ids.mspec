spec: lint-per-file-rule-ids
title: Per-file lint validator: rule ID well-formedness
status: active
version: 1

uses { component:PerFileLint } from lint

Targets
  $id_check @file=lint/src/lib.rs#check_rule_ids

Depends on
  lint-per-file >= 1
  lang-ast >= 1

Define
  rule_id: the positive integer parsed from a rule header of the form Rule capital-R followed by digits
  rule_id_position: the AST position of the Rule keyword , zero when the rule is unnamed in early mast/2 draft style
  named_rule: a rule whose {rule_id_position} line is greater than zero
  unnamed_rule: a rule whose {rule_id_position} line is zero , accepted without an id and skipped by id validation
  rule_id_non_positive_finding: the error finding emitted when a {named_rule} has a rule id less than or equal to zero
  rule_id_duplicate_finding: the error finding emitted when two named rules share the same numeric id
  id_check: the validator that inspects every {named_rule} for a positive {rule_id} that is unique within the spec

Boundary
  in:
    | validation of numeric {rule_id} positivity , validation of {rule_id} uniqueness across {named_rule} entries in a single spec , and the unnamed-rule exemption that keeps early
    | mast/2 draft fixtures valid
  out:
    | rule status chip semantics which are specified by lint-per-file-chips , the general per-file validator catalog and severity table which are specified by lint-per-file , the
    | extends , exports , and define-file-ref validators which are specified by lint-per-file-extends , the reserved prefix validators for success and invariant keys which are
    | specified by lint-reserved-prefixes , cross-spec validation performed by the linker

Compliance mast-governance
  certified: yes

Invariant I1.unnamed_rule_skip [active]
  a rule whose {rule_id_position} has line zero is skipped entirely by the rule id validator so that early mast/2 draft fixtures remain valid inputs

Rule R1 [active $id_check]
  Cites lang-ast.R5
  Given a spec AST in which a {named_rule} has a rule id value less than or equal to zero
  Then the {id_check} validator emits a {rule_id_non_positive_finding} that names the id
    MUST positivity: rule ids are positive integers starting at one
    MUST line: the finding line is the {rule_id_position} line

Rule R2 [active $id_check]
  Given a spec AST in which two {named_rule} rules share the same numeric id
  Then the {id_check} validator emits a {rule_id_duplicate_finding} on the second and later rules that cites the line of the first occurrence
    MUST first_pass: the first rule with a given id is not a finding
    MUST message: the message names the capital-R prefixed id and the line number of the first occurrence
    MUST line: the finding line is the {rule_id_position} line of the later rule

Rule R3 [active $id_check]
  Cites lang-ast.R5
  Given a spec AST that contains one or more {unnamed_rule} entries from a early mast/2 draft file
  Then the {id_check} validator skips each unnamed rule entirely and emits no finding for it
    MUST detection: a rule is unnamed when its {rule_id_position} line equals zero
    MUST interaction: unnamed rules do not contribute to the id uniqueness map so a later named rule with id one is not flagged as a duplicate
    MUST stability: this exemption keeps existing early mast/2 draft fixtures valid inputs without rewrites
