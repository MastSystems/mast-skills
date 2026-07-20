spec: lint-per-file-extends
title: Per-file mast/2 extends and exports validators
status: active
version: 1

uses { component:PerFileLint } from lint

Targets
  $extends_check @file=lint/src/lib.rs#check_extends_constraints
  $exports_check @file=lint/src/lib.rs#check_exports_valid

Depends on
  lint-per-file >= 1
  lang-ast >= 1

Define
  extends_line:
    | the mast/2 header field of the colon-delimited form `extends: parent-spec-id` , optionally followed by a minimum version constraint of shape `greater-than-or-equal followed
    | by a positive integer` inside the value ; parsed as an ordinary {header_field} per lang-parser R4 with the value projected onto the ExtendsID , ExtendsMinVersion , and
    | ExtendsSet convenience fields of the root AST node
  extends_target: the parent spec id parsed from an {extends_line}
  extends_position: the AST line position of the extends keyword , set when the header is present
  self_extends: an {extends_line} whose {extends_target} equals the own spec id of the same file
  depends_entry: an entry in the Depends on block , consisting of a spec id and an optional minimum version constraint
  redundant_extends_depends_pair: an {extends_line} whose {extends_target} also appears as the spec id of a {depends_entry} in the same file
  exports_entry: a name inside the Exports block , naming a Define entry that is visible to importers
  exports_name_not_defined: an {exports_entry} whose name does not appear as the Name field of any Define entry in the same spec
  self_extends_finding: the error finding emitted for a {self_extends} input
  redundant_extends_finding: the error finding emitted for a {redundant_extends_depends_pair} input
  undefined_export_finding: the error finding emitted for an {exports_name_not_defined} input
  extends_check: the validator that flags a {self_extends} input and every {redundant_extends_depends_pair} input
  exports_check: the validator that flags every {exports_name_not_defined} input

Boundary
  in:
    | per-file validation of the {extends_line} for self-reference and redundancy against Depends on , and per-file validation that each {exports_entry} resolves to a local Define
    | entry
  out:
    | cross-spec validation performed by the linker such as resolving the {extends_target} against the full spec graph , propagating inherited Define entries from a parent spec
    | into a child 's scope , and verifying minimum version constraints on extends or Depends on ; the general per-file validator catalog which is specified by lint-per-file ,
    | including the Define-value file-reference rejection rule ; rule status chip and rule id validation which is specified by lint-per-file-chips ; reserved prefix validation for
    | success and invariant dotted keys which is specified by lint-reserved-prefixes

Compliance mast-governance
  certified: yes

Invariant I1.extends_optional [active]
  a spec without an {extends_line} bypasses {extends_check} entirely and no finding is emitted by this layer for the absence

Invariant I2.exports_optional [active]
  a spec without an Exports block bypasses {exports_check} entirely and no finding is emitted by this layer for the absence

Rule R1 [active $extends_check]
  Cites lang-ast.R4
  Given a spec AST that contains a {self_extends} input
  Then the {extends_check} validator emits a single {self_extends_finding} that points at the {extends_position} line
    MUST detection: the validator compares the {extends_target} to the own spec id using exact string equality with no trimming or case folding
    MUST message: the message states that extends cannot reference the own spec id
    MUST line: the finding line is the {extends_position} line

Rule R2 [active $extends_check]
  Given a spec AST that contains a {redundant_extends_depends_pair} input
  Then the {extends_check} validator emits a {redundant_extends_finding} per matching {depends_entry} that names the duplicated spec id
    MUST detection: the validator iterates the Depends on entries and compares each spec id to the {extends_target} using exact string equality
    MUST message: the message names the shared spec id and states that extends and Depends on both reference it
    MUST count: one finding per matching Depends on entry
    MUST line: each finding line is the {extends_position} line
    MUST version_constraint_irrelevance:
      | the finding is emitted regardless of whether either entry carries a minimum version constraint , because the redundancy is at the spec id level

Rule R3 [active $extends_check]
  Given a spec AST whose {extends_line} is absent
  Then the {extends_check} validator returns zero findings
    MUST short_circuit: the validator checks the ExtendsSet flag on the AST before inspecting any other field
    MUST no_positive_requirement: the validator does not require a spec to extend another spec ; inheritance is optional

Rule R4 [active $exports_check]
  Cites lang-ast.R3
  Given a spec AST whose Exports block contains an {exports_name_not_defined} entry
  Then the {exports_check} validator emits one {undefined_export_finding} per unresolved entry that names the offending {exports_entry}
    MUST scope: resolution is local only ; a name that resolves in an imported spec but not in the local Define block is still an unresolved export
    MUST line: each finding line is the line of the offending export entry
    MUST empty_exports_short_circuit: when the Exports slice is empty the validator returns zero findings without consulting Define

Rule R5 [retired]
  Given a spec AST whose Define block contains a Value beginning with the at-sign-file-equals literal
  Then
    | this rule is retired and the active definition lives in lint-per-file R15 ; the validator and its Defines now belong to the per-file validator catalog because Define-value
    | well-formedness is orthogonal to extends and exports
    MUST retired_pointer:
      | prior cross-spec citations and inbound references resolve to this header ; consult lint-per-file R15 for the authoritative behavior of the Define-value file-reference
      | rejection check
