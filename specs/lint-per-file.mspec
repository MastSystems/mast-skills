spec: lint-per-file
title: Per-file validator catalog: Lint contract, Result shape, severity table, and common validators
status: active
version: 2

uses { component:PerFileLint } from lint

Targets
  $lint_entry @file=lint/src/lib.rs#lint
  $result_type @file=lint/src/lib.rs#Result
  $severity_type @file=lint/src/lib.rs#Severity
  $header_fields @file=lint/src/lib.rs#check_header_fields
  $blocks_check @file=lint/src/lib.rs#check_non_empty_blocks
  $boundary_check @file=lint/src/lib.rs#check_boundary_directions
  $dup_defines @file=lint/src/lib.rs#check_duplicate_defines
  $define_no_file_ref_check @file=lint/src/lib.rs#check_define_no_file_refs
  $weasel_check @file=lint/src/lib.rs#check_weasel_words
  $weasel_table @file=lint/src/lib.rs#weasel_words
  $placeholders_check @file=lint/src/lib.rs#check_placeholders
  $completeness_check @file=lint/src/lib.rs#check_completeness
  $open_markers_check @file=lint/src/lib.rs#check_open_markers
  $rationale_check @file=lint/src/lib.rs#check_rationale_keys
  $new_open_check @file=lint/src/lib.rs#check_new_spec_open_markers
  $invariant_placeholders @file=lint/src/lib.rs#check_invariant_placeholders
  $symbol_table @file=lint/src/lib.rs#check_symbol_table

Depends on
  lang-ast >= 1
  lang-parser >= 1
  lang-sci >= 2

Define
  lint_entry:
    | the exported Lint function that accepts a parsed spec AST and returns a flat list of findings , without reading the filesystem and without resolving cross-spec references
  result_value: a finding emitted by a validator , carrying a severity , a message , a line number from the AST position , and one of two attribution fields populated by the caller
  severity_level: the ordering of findings as Error with numeric value zero or Warning with numeric value one
  error_finding: a result value whose severity is Error
  warning_finding: a result value whose severity is Warning
  per_file_attribution: the File field of a result , set to the full path by the unified check entry point for findings produced by the per-file layer
  linker_attribution: the SpecID field of a result , populated only by the cross-spec linker layer and left empty by the per-file layer
  required_field: one of the five header inputs lang , spec , title , status , and version that every spec must declare before any block or rule
  supported_lang_value: a lang header value that is mast/2
  valid_status_value:
    | a top-level status value drawn from the set draft , pending , queued , active , amended , retired ; queued is an agent-pickup signal that behaves identically to pending for
    | per-file lint validation but is a distinct value for filterability
  declared_block: a block whose header keyword appears in the source file , detected by a non-zero position marker on the AST
  empty_declared_block: a declared block whose entry count is zero , an input that must produce an error finding
  boundary_direction: the prefix of a boundary entry , either in or out
  weasel_word:
    | an imprecise qualifier or hedging token drawn from the fixed catalog maintained in check_weasel_words in lint/src/lib.rs ; the catalog is enumerated in Rust source rather
    | than reproduced here to avoid the linter flagging its own specification
  weasel_catalog:
    | the fixed list of banned qualifiers defined in the linter source , scanned case-insensitively at word boundaries so that a substring inside a longer word does not match
  weasel_scan_surface:
    | the concatenation of rule Given text segments , rule When text segments , rule Then text segments , constraint values , open marker values , invariant segments , and define
    | values
  file_ref_define_exemption:
    | a define value whose prefix is the literal four characters at-sign file equals , excluded from weasel scanning because dotted path segments can resemble hedging words
  placeholder_reference: a curly-brace name used in Given , When , Then , or invariant text that the parser captured as a segment with placeholder kind
  dotted_placeholder: a placeholder whose name contains a period , resolved by the linker against an imported or parent spec rather than the local define table
  local_placeholder: a placeholder without a period , required to resolve against an entry in the local Define block
  extending_spec: a spec that declares an extends line , whose local placeholder table is extended by the linker with inherited terms
  open_marker: an intentional ambiguity declared with the open prefix inside a rule , surfaced as a warning finding for human review
  rationale_key: a constraint key equal to rationale or reason , surfaced as a warning finding that points the author to a design document
  new_spec_no_open_warning: a warning finding emitted when a status new spec has at least one rule and zero open markers across all rules
  positive_integer: a whole number strictly greater than zero , the required shape of a version header and a rule numeric id
  duplicate_define_name: two define entries sharing the same name within a single spec , an input that must produce an error finding on the second occurrence
  at_file_prefix:
    | the literal four-character prefix at-sign followed by the word file followed by an equals sign , used by the lexer to introduce a file reference token in References and
    | Targets
  define_with_file_ref:
    | a Define entry whose Value begins with the {at_file_prefix} , a shape the lexer accepts but the per-file linter rejects at the Define layer because Define is reserved for
    | domain terms
  define_file_ref_finding: the error finding emitted for a {define_with_file_ref} input
  invariant_entry: an entry inside the top-level Invariants block , composed of segments that may include placeholders
  header_fields:
    | the unified validator that walks the spec 's HeaderFields list against the schema , enforcing the five required core fields lang , spec , title , status , and version ;
    | validating each core field value against its declared type ; flagging duplicate keys at the second occurrence ; enforcing lowercase extension keys ; validating extension keys
    | against an optional extension schema ; and reporting required extension fields that are absent
  blocks_check: the validator that ensures every {declared_block} has at least one entry
  boundary_check: the validator that ensures every Boundary entry carries a {boundary_direction} of in or out
  dup_defines: the validator that flags a {duplicate_define_name} within the Define block
  weasel_check: the validator that scans the {weasel_scan_surface} for matches from the {weasel_catalog}
  placeholders_check: the validator that resolves every {local_placeholder} in rule clauses against the Define block
  completeness_check: the validator that requires at least one rule in every spec whose status is active or amended
  open_markers_check: the validator that surfaces each {open_marker} as a warning finding
  rationale_check: the validator that surfaces each {rationale_key} as a warning finding
  new_open_check: the validator that emits the {new_spec_no_open_warning} when a status new spec has rules and no open markers
  invariant_placeholders: the validator that resolves every {local_placeholder} inside an {invariant_entry} against the Define block
  symbol_table: the validator that flags a dollar-sign symbol declared twice within either the References or the Targets block of a single spec
  define_no_file_ref_check: the validator that flags every {define_with_file_ref} input and directs the author to References or Targets

Boundary
  in:
    | the per-file lint layer , the Lint function contract , the Result and Severity types , the ordered validator catalog , the weasel word table and its scanning surface , the
    | required field set , the valid status set , the supported lang values , the placeholder resolution rules that run on a single spec in isolation , the generic non-emptiness
    | and boundary direction checks , and the Define-value file-reference rejection check that keeps domain terms separate from file anchors
  out:
    | reserved prefix validators for success and invariant dotted keys which are owned by lint-reserved-prefixes , the detailed rule status chip rules and rule id rules which are
    | owned by lint-per-file-chips , the extends and exports rules which are owned by lint-per-file-extends , the five per-file citation validators which are owned by cites , the
    | cross-spec linker layer that resolves dotted placeholders and verifies dependency graphs , the unified check entry point that joins per-file and linker outputs , the CLI
    | surface , the formatter

Compliance mast-governance
  certified: yes

Invariant I1.severity_values [active]
  {severity_level} is either Error with numeric value zero or Warning with numeric value one ; no other values exist

Invariant I2.attribution_exclusivity [active]
  | a {result_value} produced by this layer never sets the {linker_attribution} field , and the {per_file_attribution} field is populated by the caller , not by the validators
  | themselves

Invariant I3.no_io [active]
  the Lint function never reads the filesystem and never parses additional spec files

Invariant I4.define_file_ref_shape [active]
  a Define Value begins with the {at_file_prefix} only when the author has written an at-sign-file-equals literal ; no other value shape triggers the {define_file_ref_finding}

Rule R1 [active $lint_entry $result_type $severity_type]
  Given a parsed spec AST is passed to the {lint_entry}
  Then
    | the function returns a flat list of {result_value} findings , each carrying a {severity_level} , a message , a line number from the AST position , and neither the
    | {per_file_attribution} nor the {linker_attribution} field set
    MUST return_shape: the Lint function returns a single slice of Result values with no grouping by validator and no nested structure
    MUST no_io: the function performs no filesystem reads and no network access
    MUST severity_numeric: Error carries numeric value zero and Warning carries numeric value one
    MUST caller_fills_file: per-file attribution is populated by the caller , the validators leave both attribution fields empty

Rule R2 [active $header_fields]
  Cites lang-ast.R2
  Given a spec AST that omits one or more of the five {required_field} header inputs lang , spec , title , status , and version
  Then the {header_fields} validator emits one {error_finding} per missing field with a message that names the field
    MUST lang_missing: absence of the lang header produces an error finding with the token lang in the message
    MUST spec_missing: an empty spec id produces an error finding with the token spec in the message
    MUST title_missing: absence of the title header produces an error finding with the token title in the message
    MUST status_missing: absence of the status header produces an error finding with the token status in the message
    MUST version_missing:
      | an absent version header , distinguished from an explicit zero by the VersionSet marker on the AST , produces an error finding with the token version in the message
    MUST count: the validator emits exactly one error finding per missing field , not a single summary message

Rule R3 [active $header_fields]
  Cites custom-headers.R2, lint-per-file-chips.R5
  Given a spec AST whose lang header is present but is not a {supported_lang_value} , or whose status header is present but is not a {valid_status_value}
  Then
    | the {header_fields} validator emits one {error_finding} for the unsupported lang , and one {error_finding} for the invalid status , each routed through the schema type
    | validators for the core enum fields
    MUST lang_set: the supported lang values are mast/2 , and no other value is accepted
    MUST status_set: the valid status values are draft , pending , queued , active , amended , and retired , and no other value is accepted
    MUST queued_aliases_new:
      | the queued status value MUST be treated identically to new by every per-file validator that branches on status , including the {completeness_check} leniency that exempts
      | new from the active-or-amended rule-count requirement and the rule chip compatibility behavior that forbids active rule chips when the spec status signals no implementation
      | yet ; queued exists solely as a distinct filterable marker for agent-pickup queues and introduces no per-file validation behavior beyond what new already establishes
    MUST suppress_when_absent: when the header is absent entirely , the type validators emit no finding and the missing-field finding from R2 stands alone
    MUST line_attribution: the line number on the finding points at the header line , not at line zero
    MUST duplicate_key: two header fields sharing the same key produce one {error_finding} at the position of the second occurrence , citing the line of the first occurrence

Rule R4 [active $blocks_check]
  Given a spec AST in which one or more {declared_block} blocks among References , Targets , Depends on , Define , Boundary , Exports , and Invariants has an entry count of zero
  Then the {blocks_check} validator emits one {error_finding} per {empty_declared_block} naming the block
    MUST declared_detection: a block is declared when its position marker on the AST is non-zero , regardless of whether any entry follows
    MUST scope: the seven blocks scanned are References , Targets , Depends on , Define , Boundary , Exports , and Invariants
    MUST absent_block_ok: a block with a zero position marker is absent and produces no finding

Rule R5 [active $boundary_check]
  Given a spec AST whose Boundary block contains an entry whose {boundary_direction} is neither in nor out
  Then the {boundary_check} validator emits one {error_finding} per invalid entry that names the actual direction value
    MUST directions: the only valid {boundary_direction} values are in and out
    MUST count: one error finding per invalid entry , not one per spec

Rule R6 [active $dup_defines]
  Given a spec AST whose Define block contains a {duplicate_define_name}
  Then the {dup_defines} validator emits one {error_finding} on the second and subsequent entries that cites the line of the first occurrence
    MUST first_pass: the first occurrence of a name is not a finding
    MUST subsequent_pass: each later entry with the same name produces its own error finding
    MUST message_points_back: the message includes the line number where the name was first defined

Rule R7 [active $weasel_check $weasel_table]
  Given a spec AST whose text contains a {weasel_word} from the {weasel_catalog}
  Then the {weasel_check} validator scans the {weasel_scan_surface} and emits one {error_finding} per match
    MUST catalog:
      | the banned qualifier list lives inside check_weasel_words in lint/src/lib.rs ; this constraint binds the validator to that catalog and forbids duplicating the list in this
      | specification
    MUST case_insensitive: matching folds case so that mixed-case and upper-case forms of a banned qualifier are detected alongside the lower-case form
    MUST word_boundary: matching requires word boundaries on both sides so that a banned qualifier embedded as a substring of a longer identifier does not match
    MUST surface_coverage:
      | the scan covers rule Given text segments , rule When text segments , rule Then text segments , constraint values , open marker values , invariant segments , and define
      | values
    MUST file_ref_exemption: a define value whose prefix is at-sign file equals is excluded from weasel scanning because dotted paths can resemble weasel words
    MUST location_label: each finding message includes a location label such as Given text , Then text , constraint key , open marker , invariant , or definition name

Rule R8 [active $placeholders_check]
  Cites lang-ast.R6
  Given a spec AST in which a rule clause contains a {local_placeholder} whose name does not appear in the local Define block
  Then the {placeholders_check} validator emits one {error_finding} per unresolved local placeholder naming the placeholder
    MUST local_only: the validator resolves placeholders against the spec 's own Define entries and does not consult imports
    MUST dotted_skipped: a {dotted_placeholder} is left to the linker and is not a finding at this layer
    MUST extending_skipped: when the spec is an {extending_spec} the validator returns no findings so that the linker can resolve inherited terms
    MUST scan_surface: placeholders are collected from Given , When , Then , and invariant segments

Rule R9 [active $completeness_check]
  Given a spec AST whose status value is active or amended and whose rule count is zero
  Then the {completeness_check} validator emits one {error_finding} that names the status and requires at least one rule
    MUST trigger: only active and amended trigger this check ; draft , pending , queued , and retired never do
    MUST single_finding: the validator emits exactly one finding regardless of how many blocks are otherwise declared

Rule R10 [active $open_markers_check $rationale_check $new_open_check]
  Given a spec AST that contains {open_marker} entries , a {rationale_key} constraint , or is a status new spec with rules and no open markers
  Then
    | the {open_markers_check} validator emits one {warning_finding} per open marker , the {rationale_check} validator emits one {warning_finding} per rationale-or-reason
    | constraint key , and the {new_open_check} validator emits the {new_spec_no_open_warning} when the condition holds
    MUST open_warning_count: exactly one warning finding per open marker entry
    MUST rationale_key_set: the rationale-style keys flagged are rationale and reason ; other keys do not match
    MUST new_spec_condition: the {new_spec_no_open_warning} is emitted only when status equals new , the spec has at least one rule , and zero rules carry an open marker
    MUST warning_severity: all three findings carry Warning severity , not Error

Rule R11 [active $invariant_placeholders]
  Cites lang-sci.R3
  Given a spec AST whose Invariants block contains a {local_placeholder} whose name does not appear in the local Define block
  Then the {invariant_placeholders} validator emits one {error_finding} per unresolved placeholder
    MUST local_only: resolution is against the spec 's own Define entries and does not consult imports
    MUST dotted_skipped: a {dotted_placeholder} inside an {invariant_entry} is left to the linker
    MUST extending_skipped: when the spec is an {extending_spec} the validator returns no findings
    MUST independent_scan: invariant placeholder scanning is separate from rule placeholder scanning and runs even when rules are absent

Rule R12 [active $symbol_table]
  Given a spec AST whose References or Targets block declares the same dollar-sign symbol twice
  Then the {symbol_table} validator emits one {error_finding} per duplicate symbol that names the symbol and the containing block
    MUST within_block: duplication is detected within a single block ; the same symbol appearing once in References and once in Targets is not a duplicate per this validator
    MUST block_label: the message names the block , either References or Targets , where the duplicate occurs

Rule R13 [active $lint_entry]
  Given the per-file validator catalog implemented by the {lint_entry} function
  Then
    | the catalog is the union of the validators specified across the lint family: eleven general validators covered by this spec ; two chip and rule-id validators specified by
    | lint-per-file-chips and lint-per-file-rule-ids ; two extends and exports validators specified by lint-per-file-extends ; two reserved prefix validators specified by lang-sci
    | (success and invariant dotted keys) ; one completeness guard counted in this spec ; one Cites validator and one spec-file-not-allowed validator owned by cites ; and any style
    | validators (When-suggestion, success-oracle-shape, normative-style-mismatch) owned by their source specs ; no other validators run at the per-file layer
    MUST closed_set:
      | a new per-file validator MUST be introduced by an amendment to its owning spec before implementation , so the CORE_VALIDATORS registry stays declarative and traceable to a
      | spec
    MUST no_linker_work:
      | no validator in the catalog reads the filesystem , parses other specs , or resolves dotted placeholders ; all such work belongs to the linker per lint-linker-phases and
      | lint-linker-verify
    MUST severity_source: each validator sets its own severity and the unified check entry point MUST NOT rewrite severities based on message content

Rule R14 [retired]
  Given a spec AST that contains citation clause structure
  Then
    | the per-file citation validators previously enumerated here are now owned by the cites spec ; see cites for the authoritative behavior of the empty-clause , self-citation ,
    | duplicate-citation , unnamed-rule , and spec-file extension checks
    MUST retired_pointer: this rule is retained as a retired pointer so prior cross-spec citations resolve ; the active definition lives in cites

Rule R15 [active $define_no_file_ref_check]
  Given a spec AST whose Define block contains a {define_with_file_ref} entry
  Then the {define_no_file_ref_check} validator emits one {define_file_ref_finding} per offending entry that names the Define entry and directs the author to References or Targets
    MUST separation_of_concerns:
      | Define is reserved for domain terms while file references belong in References or Targets with a dollar-sign symbol declaration so that other validators such as rule anchor
      | checking can resolve them
    MUST detection: the validator flags any Value whose prefix is exactly at-sign file equals , regardless of what follows the equals sign
    MUST message: the message includes the entry name and advises moving the reference to References or Targets with a dollar-sign symbol
    MUST line: the finding line is the line of the offending Define entry
