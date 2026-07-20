spec: lang-format
title: Canonical formatter and idempotency law
status: active
version: 1

uses { component:Format } from lang

Targets
  $spec_function @file=lang/format/src/lib.rs#spec
  $render_segments @file=lang/format/src/lib.rs#render_segments
  $spec_template @file=lang/format/src/lib.rs#format_mspec
  $render_status_chip @file=lang/format/src/lib.rs#render_status_chip
  $fmt_define @file=lang/format/src/lib.rs#fmt_define
  $fmt_boundary @file=lang/format/src/lib.rs#fmt_boundary
  $fmt_constraint @file=lang/format/src/lib.rs#fmt_constraint
  $fmt_invariant @file=lang/format/src/lib.rs#fmt_invariant_decl
  $format_with_width @file=lang/format/src/lib.rs#format_with_width
  $reflow_pipe_block @file=lang/format/src/lib.rs#reflow_pipe_block

Depends on
  lang-ast >= 1
  lang-parser >= 1

Define
  canonical_output: the text emitted by the formatter for a given AST, fixed by the canonical emission helpers in `lang/format/src/lib.rs`
  embedded_template:
    | the canonical emission code path -- the per-kind body helpers (`format_mspec` , `format_march` , `format_mtypes`) sharing one preamble emitter ; the Go-era compiled text
    | template was replaced by direct string building in the Rust port
  template_function_map:
    | the named helpers the emission path delegates to -- `render_segments` , `render_status_chip` , `fmt_define` , `fmt_boundary` , `fmt_constraint` , `fmt_invariant_decl`
  base_indent: two spaces used as the indent unit for every indented entry inside a block or rule body
  block_continuation_indent: four spaces used as the continuation indent for Define, Boundary, and Invariants entries whose value spans multiple lines
  constraint_continuation_indent: six spaces used as the continuation indent for constraint values whose value spans multiple lines
  block_order: the canonical sequence in which preamble blocks are emitted, namely References, Targets, Depends on, Exports, Define, Boundary, Invariants
  header_field:
    | a key-value header line of shape `key: value` with exactly one space after the colon , no leading indentation , and a trailing newline ; emitted by the formatter for every
    | entry in the SpecFile HeaderFields list
  empty_block_omission: the rule that a block whose entry list is empty or nil is omitted from the canonical output rather than emitted as a bare header
  status_chip_rendering: the emission of a rule's status chip as a space, an opening bracket, the status word, zero or more space-dollar-anchor pairs, and a closing bracket
  normative_prefix_emission: the emission of a constraint's optional normative prefix as the prefix text followed by a single space before the key
  core_field_order:
    | the canonical ordering of core header fields emitted by the formatter, namely lang, spec, title, status, version, extends ; extension header fields follow in document order
    | after all core fields
  extends_line_emission:
    | the emission of the optional `extends` core header field as a colon-delimited {header_field} line , with its value rendered as the spec ID followed by the optional `>= N`
    | minimum-version suffix ; emitted inline in {core_field_order} , not as a separate pre-block line
  parse_roundtrip: the operation of feeding text through the parser to produce an AST
  idempotency_law:
    | the requirement that applying the {Format.format} to an AST obtained from parsing the {Format.format}'s own output produces the same text as the first application
  position_loss: the property that source-level whitespace and token positions are not round-tripped through the formatter; only the structure recorded on the AST survives
  fixed_point: a text string for which one cycle of parse then format produces the same string, which every formatter output is required to be
  cite_clause_emission:
    | the formatter behavior of emitting an optional cites_clause line as the first body line of a named rule when the rule's cites field is non-empty ; the line is emitted at one
    | indent immediately after the rule header and before the Given line , with entries joined by the literal `, ` separator

Boundary
  in: contract of the {Format.format} including input and output shape
  in: canonical emission driven by the {embedded_template} and the {template_function_map}
  in: block ordering in output matching the parser's phase map
  in: two-space base indent and the four- and six-space continuation indents
  in: omission of empty blocks
  in: rendering of the rule status chip
  in: emission of the normative prefix on constraint lines
  in: emission of the optional extends line
  in: the idempotency law that after one normalization pass the output is a fixed point under parse then format
  in: the width-carrying entry points `format_with_width` / `format_spec_with_width` and the single `reflow_pipe_block` re-wrap function they activate
  in: explicit loss of source-level whitespace and position information during formatting
  in: emission of the optional cites_clause line per {cite_clause_emission}
  out: parser behavior, which the parser spec owns
  out: lint output formatting, which is not produced by the formatter
  out: language-level additions already governed by the existing success-criteria-and-invariants spec

Compliance mast-governance
  certified: yes

Invariant I1.deterministic_output [active]
  the {Format.format} is deterministic: repeated calls with the same input AST return byte-identical output

Invariant I2.block_order_only [active]
  the formatter emits blocks only in the {block_order} sequence; a well-formed AST cannot be emitted in any other order

Invariant I3.empty_block_omitted [active]
  an AST with a nil or empty slice for a given block produces no header line for that block

Rule R1 [active $spec_function]
  Given a root `Ast` value is passed to the {Format.format}
  Then
    | the function dispatches on the `Ast` variant and emits the canonical text for that file kind ; one entry point covers every file kind in the corpus -- `.mspec` , `.march` ,
    | and `.mtypes`
    MUST entry_point:
      | the {Format.format} is the single exported entry into the formatter , typed `format(&Ast) -> String` ; a thin `format_spec(&SpecFile) -> String` wrapper remains for
      | backward compatibility with L7-only callers that already hold a `SpecFile`
    MUST ast_dispatch:
      | the body matches on the `Ast` variant and delegates to private per-kind emit helpers (`format_mspec` , `format_march` , `format_mtypes`) ; the helpers share the canonical
      | preamble emit code so the unified preamble blocks (References , Targets , Depends on , Exports , Define , Boundary , Invariants) are rendered identically across kinds
    MUST per_kind_body:
      | each kind has its own body-emit helper -- `.mspec` emits Rules and Cites clauses , `.march` emits component declarations and the Edges block per lang-march R6 / R7 ,
      | `.mtypes` emits the EdgeTypes block and the optional `default-edge-type:` header field per lang-march R9
    MUST corpus_framing:
      | the formatter operates on the corpus as a single body of artifacts ; the per-file output is a serialization of the slice of the corpus that originated from that path ;
      | formatting a slice is INDEPENDENT of other files in the corpus per {cross_file_independence}

Rule R2 [active $spec_template]
  Cites lang-parser.R5
  Given the {embedded_template} emits preamble blocks
  Then the emitted blocks appear in the {block_order}: References, Targets, Depends on, Exports, Define, Boundary, Invariants
    MUST matches_phase_map: the formatter's output order matches the parser's phase map so a parse-format-parse cycle preserves order
    MUST no_interleaving: preamble blocks never appear between rules

Rule R3 [active $spec_template]
  Given a block on the root AST node has a nil or empty entry slice
  Then the {embedded_template} omits the block header and all entries for that block
    MUST empty_block_omission_rule: the {empty_block_omission} policy applies uniformly to References, Targets, Depends on, Exports, Define, Boundary, and Invariants
    MUST no_blank_headers: the output never contains a block header followed by zero entries

Rule R4 [retired]
  Given a Define, Boundary, or Invariants entry whose value spans multiple lines
  Then the helper renders the first line inline with the entry key or direction and prefixes each subsequent line with the {block_continuation_indent}
    MUST block_continuation_indent_value: continuation lines inside these block entries are prefixed with exactly four spaces
    MUST newline_separator: lines are joined with a single newline character between them

Rule R5 [retired]
  Given a constraint value spans multiple lines and is not a pipe-block multiline body
  Then the helper renders the first line inline with the constraint key and prefixes each subsequent line with the {constraint_continuation_indent}
    MUST constraint_continuation_indent_value: continuation lines for constraint values are prefixed with exactly six spaces
    MUST key_position: the constraint line itself is indented at twice the {base_indent} under the rule body

Rule R6 [active $render_status_chip]
  Given a rule carries a non-empty status
  Then
    | the helper emits a {status_chip_rendering} appended to the rule header, using a leading space, an opening bracket, the status word, zero or more space-dollar-anchor pairs,
    | and a closing bracket
    MUST shape: the chip starts with a leading space and uses square brackets
    MUST anchors: each anchor in the rule's anchor list is emitted as space, dollar sign, and the anchor identifier

Rule R7 [active $fmt_constraint]
  Given a constraint carries a non-empty normative field
  Then the helper emits the {normative_prefix_emission} before the constraint key, separated by a single space
    MUST allowed_prefixes: the emitted prefix is one of the five normative keywords defined by the mast/2 grammar
    MUST no_prefix_when_empty: a constraint with an empty normative field emits no prefix and no leading space before the key

Rule R8 [active $spec_template]
  Cites lang-ast.R2
  Given the root AST node carries a HeaderFields list
  Then
    | the {embedded_template} emits every entry as a {header_field} line , with core fields first in {core_field_order} (lang , spec , title , status , version , extends) followed
    | by extension fields in document order , and a blank line separating the last header field from the first preamble block
    MUST core_order: the core header fields are emitted in the fixed sequence lang , spec , title , status , version , extends
    MUST extension_order: extension header fields are emitted after all core fields in the order they appear on the HeaderFields list
    MUST omit_absent_extends: the `extends` field is emitted only when the AST records it as present ; an absent extends produces no line
    MUST extends_value_shape:
      | when emitted , the value of the extends {header_field} is the parent spec ID followed by the optional `>= N` suffix when the AST records an explicit minimum-version
      | constraint , matching the {extends_line_emission} contract
    MUST single_space_after_colon: every {header_field} uses exactly one space between the colon and the value

Rule R9 [active $render_segments]
  Given a rule clause or invariant entry carries segment data
  Then the helper emits text segments verbatim and placeholders wrapped in curly braces, preserving inter-segment spacing from the gap field on each segment
    MUST segment_kinds: text segments are emitted as-is and placeholder segments are emitted as open-brace, identifier, close-brace
    MUST gap_preservation: the space gap recorded on each segment is emitted before that segment so authored spacing survives round-trip

Rule R10 [active $spec_function]
  Given the {Format.format} is applied once to an `Ast` value obtained from parsing arbitrary source text of any file kind in the corpus
  When that output is re-parsed with the matching `FileKind` and the {Format.format} is applied to the resulting `Ast`
  Then the two formatter outputs are byte-identical , satisfying the {idempotency_law}
    MUST fixed_point_property:
      | the output of one parse-then-format cycle is a {fixed_point} under further parse-then-format cycles , for every `FileKind` variant in the closed corpus set
    MUST canonical_after_one_pass: a single normalization pass is sufficient to reach the canonical form , for every file kind ; no further passes change the output
    MUST corpus_wide_proptest:
      | the idempotency property is enforced by a proptest in `lang/format/tests/format_test.rs` that fans out over the closed `FileKind` set -- `.mspec` , `.march` , and `.mtypes`
      | are each exercised at least once per proptest invocation
    MUST cross_file_independence:
      | formatting a slice of the corpus is independent across files -- the canonical output of one file does not depend on whether other files in the corpus are present ; per-file
      | `mast lint fmt path/to/file` produces the same bytes as a corpus-wide format pass over the same file

Rule R11 [active $spec_function]
  Given the {Format.format} is applied to an AST whose source had non-canonical whitespace
  Then the emitted output reflects the {position_loss} property: original whitespace and token positions are discarded, and only the structure recorded on the AST is emitted
    MUST structure_preserved: entries, rules, constraints, placeholders, and anchors are preserved across the format pass
    MUST whitespace_not_preserved: original indentation width, trailing spaces, and column positions are not preserved

Rule R12 [active $spec_template]
  Cites cites.R3
  Given a rule AST node whose cites field is non-empty
  Then the {embedded_template} MUST emit a {cite_clause_emission} line immediately after the rule header and before the Given line
    MUST emission_position: the cites_clause line is indented at one {base_indent} and precedes the Given line
    MUST separator: citation entries are joined by the literal `, ` with exactly one space after the comma
    MUST single_line: the cites_clause is emitted on a single line ; multi-line continuation is not supported in this version
    MUST omit_when_empty: a rule whose cites field is empty or nil produces no Cites line in the output
    MUST idempotent: formatting a spec that contains a cites_clause and reformatting again produces identical output , satisfying {idempotency_law}

Rule R13 [active $spec_function]
  Given the {Format.format} is invoked on an `Ast::March(mf)` or `Ast::MarchTypes(mf)` value
  Then the per-kind body helper MUST emit the L6 / L5 body productions in canonical order
    MUST uses_statement_emission:
      | the `uses { kind:name } from <id>` line-level statement (lang-march R10) is emitted by the shared preamble helper whenever the AST records uses entries ; the line shape
      | matches the grammar production at `grammar/spec.ebnf` and is layer-agnostic ; the formatter handles this in the shared preamble helper , NOT in any per-kind body helper
    MUST march_body_order:
      | the `parse_march_body` output emits in this canonical order -- zero-or-more `component` declarations followed by an optional `Edges` block ; each `component <Name>` line
      | carries the optional `: <TypeName>` then optional `extends <BaseName>` suffixes in THAT order ; component attribute lines (`port:` , `expose:`) are emitted at one indent
      | below the component header in document order
    MUST edges_block_emission:
      | the `Edges` block emits one `edge <id>: <from> <arrow_form> <to>` line per `EdgeDecl` ; `arrow_form` MUST be `-[<edge_type>]->` for a non-empty `edge_type` OR `-[]->` for
      | the empty-bracket default-edge-type case (lang-march R7) ; bidirectional and multi-name forms are forbidden by the grammar and unreachable here
    MUST mtypes_body_order:
      | the `parse_mtypes_body` output emits an optional `EdgeTypes` block ; each entry is `edge-type <name>` at the block-keyword indent followed by indented `<attr-key>: <value>`
      | attribute lines in document order ; the optional `default-edge-type:` header field is emitted via the standard header-field machinery in the shared preamble , NOT in this
      | body helper
    MUST empty_block_omission_l6_l5: empty `Edges` and `EdgeTypes` blocks are omitted from canonical output , consistent with the L7 {empty_block_omission} rule
    MUST round_trip_with_l6_l5:
      | the {idempotency_law} per R10 holds for `.march` and `.mtypes` text byte-identically -- the proptest fanout in `lang/format/tests/format_test.rs` exercises both kinds and
      | pins fixed-point convergence

Rule R14 [active $render_segments]
  Given the formatter emits a pipe-block value
  Then exactly one pipe-framing emitter function MUST exist in the formatter codebase
    MUST one_emitter: a single `emit_pipe_block` function (or equivalent) handles all pipe-block emission; no parallel reflow or wrap functions remain
    MUST one_space_framing: framing is `| ` (pipe followed by exactly one space); no other framing form is emitted
    MUST anchor_indent: emitted pipe lines are indented at the anchor depth plus one indent level, exactly matching the anchor+1 law in lang-sci R10
