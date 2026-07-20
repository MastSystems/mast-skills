spec: lang-ast
title: AST data model and position tracking
status: active
version: 2

uses { component:Ast } from lang

Targets
  $pos_struct @file=lang/ast/src/lib.rs#Pos
  $spec_file @file=lang/ast/src/lib.rs#SpecFile
  $boundary_entry @file=lang/ast/src/lib.rs#BoundaryEntry
  $rule @file=lang/ast/src/lib.rs#Rule
  $rule_segment @file=lang/ast/src/lib.rs#RuleSegment
  $constraint @file=lang/ast/src/lib.rs#Constraint
  $header_field @file=lang/ast/src/lib.rs#HeaderField

Define
  spec_file_node:
    | the root AST node named SpecFile with a HeaderFields slice that stores every parsed {header_field_node} entry in document order, typed convenience fields projected from core
    | HeaderFields entries (Lang, SpecID, SpecTitle, Status, Version, ExtendsID, ExtendsMinVersion, ExtendsSet, ExtendsPos), block slices, and per-block position fields, always
    | non-nil when the parser returns
  header_field_node:
    | the AST node representing one colon-delimited header line with fields Key, Value, Pos ; instances of this node populate the SpecFile HeaderFields slice in document order and
    | the parser copies the values of core-field entries (keys lang, spec, title, status, version, extends) into the typed convenience fields on {spec_file_node}
  ref_entry_node: the AST node representing one $symbol @file= entry in a References or Targets block with fields Symbol, FileRef, Method, Pos
  dependency_node: the AST node representing one entry in a Depends on block with fields SpecID, MinVersion, Pos
  export_entry_node: the AST node representing one exported name in an Exports block with fields Name and Pos
  invariant_entry_node: the AST node representing one entry in a spec-level Invariants block with fields Segments and Pos
  define_entry_node: the AST node representing one term definition in a Define block with fields Name, Value, Pos
  direction_value: the string type named Direction with the two defined constants DirectionIn equal to in and DirectionOut equal to out
  boundary_entry_node: the AST node representing one in or out entry in a Boundary block with fields Direction, Text, Pos
  rule_node:
    | the AST node representing one Given and Then pair, optionally preceded by Rule R<n> and a status chip and followed by constraints and open markers, with an optional When
    | clause between Given and Then
  rule_segment_node: the AST node carrying one piece of rule text, either plain text or a placeholder, stored with fields Kind, Text, Placeholder, Gap
  segment_kind_value: the typed string Kind on {rule_segment_node} with the two defined constants SegmentText and SegmentPlaceholder
  constraint_node: the AST node representing one indented key and value entry under a Then clause or inside the Invariants block, with fields Key, Value, Normative, Multiline, Pos
  open_marker_node: the AST node representing one indented open and value entry under a Then clause, with fields Value and Pos
  version_set_flag:
    | the boolean VersionSet field on {spec_file_node} that is true when the version header was explicitly parsed and false when absent, distinguishing the explicit value zero from
    | missing
  extends_set_flag:
    | the boolean ExtendsSet field on {spec_file_node} that is true when an extends line was explicitly parsed, regardless of whether a version constraint was included
  extends_has_version_flag: the boolean ExtendsHasVersion field on {spec_file_node} that is true when the extends line carried an explicit greater-or-equal version constraint
  exports_set_flag: the boolean ExportsSet field on {spec_file_node} that is true when an Exports block was explicitly parsed even if the block is empty
  rule_id_zero: the RuleID field on {rule_node} set to zero to indicate a rule was declared without a Rule R<n> header in legacy unnamed-rule syntax
  block_pos_zero:
    | the per-block Pos field on {spec_file_node} such as ReferencesPos, TargetsPos, DependsPos, DefinePos, BoundaryPos, ExportsPos, InvariantsPos, whose zero value means the block
    | was absent in the source file
  formatter_immutability: the requirement that the formatter reads AST fields and writes canonical output without mutating any field on any AST node
  block_kind:
    | the closed enum BlockKind on {spec_file_node} whose variants enumerate every recognized preamble block , namely References , Targets , Depends on , Exports , Define ,
    | Boundary , and Invariants ; downstream layer specs MAY add variants additively under a layer-specific carve-out
  parse_order:
    | the immutable phase-map slice that orders {block_kind} variants by the position each block must occupy in source ; in this spec the slice is exactly References , Targets ,
    | Depends on , Exports , Define , Boundary , Invariants in that order ; the parser enforces the order at parse time and emits a BlockOutOfOrder error on violation
  uses_statement_node:
    | the AST node representing one line-level `uses { kind:name } from <id>` statement consumed by the resolver per lang-march R10 ; entries carry a closed-set kind , a name , a
    | source spec ID , and a Pos ; when no uses statements are present the slice is nil

Boundary
  in:
    | the shape and purpose of every exported AST type and field, sentinel fields that distinguish absent from explicit-zero, per-block position fields, and the immutability
    | expectation for consumers
  out: parser population order, formatter emission templates, linter validation logic, and the concrete rules by which the parser or formatter decide which sentinel to set

Compliance mast-governance
  certified: yes

Invariant I1.non_nil_spec_file [active]
  a {spec_file_node} returned by the parser MUST never be a nil pointer

Invariant I2.pos_one_based [active]
  every AST Pos value MUST have Line and Col greater than or equal to 1 whenever the position is known , and both values MUST equal zero when the position is unknown

Invariant I3.empty_exports_flag [active]
  a {spec_file_node} with no Exports block MUST have an empty Exports slice and an {exports_set_flag} equal to false

Invariant I4.parse_order_fixed [active]
  | the {parse_order} slice MUST contain every {block_kind} variant in exactly the order References , Targets , Depends on , Exports , Define , Boundary , Invariants ; no consumer
  | may reorder this slice

Rule R1 [active $pos_struct]
  Given any AST node carries a {Ast.Pos} field
  Then Line and Col MUST be interpreted as 1-based coordinates pointing at the first character of the construct that populated the node
    MUST unknown: a Pos with Line equal to zero and Col equal to zero means the position is unknown
    MUST line_field: Line is the 1-based line number
    MUST col_field: Col is the 1-based column number

Rule R2 [active $spec_file $header_field]
  Given the parser populates a {spec_file_node}
  Then
    | every {header_field_node} parsed from the source MUST be appended to the HeaderFields slice in document order , and the typed convenience fields Lang , SpecID , SpecTitle ,
    | Status , and Version MUST be projected from the core header fields (spec , title , status , version , plus lang and extends when present -- lang is optional in mast/3)
    | while the Version field is accompanied by the {version_set_flag}
    MUST ordered_storage: HeaderFields preserves source order of every parsed header line including extension fields
    MUST convenience_projection:
      | the typed convenience fields on {spec_file_node} are raw-copied from the corresponding {header_field_node} values by the parser for core fields ; extension field projection
      | is not performed by the AST layer
    MUST explicit_zero: VersionSet true with Version zero means the source wrote version 0 explicitly
    MUST absent_version: VersionSet false with Version zero means the version header was not present in the source
    MUST absent_lang: a mast/3 source with no `lang:` header leaves the Lang convenience field empty ; the formatter omits the line when Lang is empty

Rule R3 [active $spec_file]
  Given the parser encounters an optional block that is absent from the source
  Then the corresponding slice on {spec_file_node} MUST be nil or empty and the matching {block_pos_zero} MUST be left at its zero value
    MUST absent_refs: a missing References block leaves References nil and ReferencesPos at zero
    MUST absent_targets: a missing Targets block leaves Targets nil and TargetsPos at zero
    MUST absent_depends: a missing Depends on block leaves Depends nil and DependsPos at zero
    MUST absent_define: a missing Define block leaves Define nil and DefinePos at zero
    MUST absent_boundary: a missing Boundary block leaves Boundary nil and BoundaryPos at zero
    MUST absent_exports: a missing Exports block leaves Exports nil, {exports_set_flag} false, and ExportsPos at zero
    MUST absent_invariants: a missing Invariants block leaves Invariants nil and InvariantsPos at zero
    MUST absent_uses: an AST whose source declared no `uses { kind:name } from <id>` statements leaves the uses slice nil per {uses_statement_node}

Rule R4 [active $spec_file]
  Given the parser encounters an extends line declaring a parent spec ID with an optional version constraint
  Then
    | the {spec_file_node} fields ExtendsID, ExtendsMinVersion, {extends_set_flag}, {extends_has_version_flag}, and ExtendsPos MUST be populated to distinguish absent,
    | present-without-version, and present-with-version
    MUST absent_extends: {extends_set_flag} false signals the extends line was absent
    MUST present_no_version: {extends_set_flag} true and {extends_has_version_flag} false signals an extends line without a greater-or-equal constraint
    MUST present_with_version: {extends_set_flag} true and {extends_has_version_flag} true signals an extends line with an explicit version constraint

Rule R5 [active $rule]
  Given a {rule_node} is populated by the parser
  Then
    | the fields Given, Then, Constraints, OpenMarkers, GivenPos, ThenPos MUST be set for a rule that reached the Then clause , and RuleID, RuleIDPos, When, WhenPos, RuleStatus,
    | Anchors, RuleStatPos MUST be set only when the corresponding surface syntax appeared
    MUST unnamed_rule: {rule_id_zero} on a rule with RuleIDPos at zero signals the rule was declared without a Rule R<n> header
    MUST optional_when: a When clause absence leaves the When slice nil and WhenPos at zero
    MUST optional_chip: a rule without a status chip has an empty RuleStatus, a nil Anchors slice, and RuleStatPos at zero

Rule R6 [active $rule_segment]
  Given rule or invariant text is split into segments
  Then
    | each {rule_segment_node} MUST carry a Kind equal to either SegmentText or SegmentPlaceholder declared on {segment_kind_value} , with Text populated for text segments and
    | Placeholder populated for placeholder segments
    MUST gap_field: the Gap field on {rule_segment_node} records the number of source spaces that preceded this segment , with zero meaning adjacent to the previous segment
    MUST mutually_exclusive: Text is empty on placeholder segments and Placeholder is empty on text segments

Rule R7 [active $constraint]
  Given a {constraint_node} is populated under a Then clause or inside an Invariants block
  Then the Key, Value, Normative, Multiline, and Pos fields MUST reflect the source surface form
    MUST normative_values: Normative is one of the empty string or one of the five RFC 2119 terms surfaced by the lexer for constraint prefixes
    MUST multiline_true: Multiline true means Value was read from a pipe-block body and interior newlines are preserved
    MUST multiline_false: Multiline false means Value is a single-line text-to-end-of-line payload possibly joined from continuation lines

Rule R8 [active $boundary_entry]
  Given a {boundary_entry_node} is populated by the parser
  Then
    | the Direction field MUST hold one of the two constants on {direction_value} (with the permissive `Unknown(String)` escape hatch for bad input per the parser's
    | deferred-validation policy) and the Text field MUST carry the payload to end of line
    MUST direction_set:
      | Direction is exactly DirectionIn or DirectionOut as surfaced by the parser ; invalid literals survive as `Direction::Unknown(String)` so the linter can flag them per
      | lang-parser R11 deferred_validation

Rule R9 [active $spec_file]
  Given a consumer such as the formatter or linter traverses a {spec_file_node}
  Then {formatter_immutability} MUST hold and no AST field MUST be mutated as a side effect of reading
    MUST no_position_round_trip: position information is not required to round-trip through format and re-parse

Rule R10 [retired]
  Given the AST citation contract has moved
  Then readers consult the cites spec for the normative AST shape carrying citation information on Rule nodes
    migrated: the Rule node `cites` and `cites_pos` fields plus the CiteEntry struct are specified by the cites spec

Rule R11 [active $spec_file]
  Given a downstream consumer needs to enumerate the recognized preamble blocks
  Then the {block_kind} enum and the {parse_order} slice are exposed by mast-lang-ast as the closed vocabulary
    MUST closed_variants:
      | {block_kind} variants in v2 are exactly References , Targets , Depends on , Exports , Define , Boundary , Invariants ; downstream layer specs (lang-march L6 in particular)
      | MAY add variants additively under a non_exhaustive carve-out without amending this spec
    MUST parse_order_v2:
      | {parse_order} is the sequence References=1 , Targets=2 , Depends on=3 , Exports=4 , Define=5 , Boundary=6 , Invariants=7 ; this ordering reflects the L7 mspec phase map
      | after the retirement of the v2 Imports phase slot per lang-march R10 (cross-layer resolution moved to the line-level `uses { kind:name } from <id>` statement which is NOT a
      | preamble block)
    MUST format_order_alias:
      | the formatter consumes {parse_order} as its emission order ; downstream specs that diverge format-vs-parse order do so by introducing a separate constant , not by mutating
      | {parse_order}

Rule R12 [active $spec_file]
  Given the AST represents a prose value for any node kind
  Then a prose value MUST be a closed sum Inline XOR PipeBlock; continuation representations MUST NOT exist
    MUST closed_sum: ProseValue is an enum with exactly two variants Inline(String) and PipeBlock(String); no third variant is admitted
    MUST no_continuation_field: no AST node carries a field or variant for continuation lines; such fields MUST be deleted in the mast/3 migration
    MUST exhaustiveness_test: the crate MUST contain a compile-fail test confirming ProseValue matches are exhaustive
