spec: lang-parser
title: Parser contract and structural guarantees
status: active
version: 2

uses { component:Parser } from lang

Targets
  $parse @file=lang/parser/src/lib.rs#parse
  $parse_file @file=lang/layer-dispatch/src/lib.rs#parse_file
  $parse_spec_file @file=lang/parser/src/lib.rs#parse_mspec_body
  $skip_to_next_keyword @file=lang/parser/src/lib.rs#skip_to_next_keyword

Depends on
  lang-token >= 1
  lang-lexer >= 1
  lang-ast >= 1

Exports
  parse_function
  parse_file_function
  spec_file_ast
  parse_error
  non_nil_guarantee
  nil_ast_on_io_failure
  deferred_validation

Define
  parse_function: the top-level parser entry point that accepts spec source text and returns a root AST node plus a slice of errors
  parse_file_function: the disk-reading wrapper that loads a path and delegates to the parse entry point
  spec_file_ast: the root AST node representing a parsed spec, carrying header fields, block fields, rule list, and position metadata
  parse_error: a structured error value produced by the parser, carrying the offending line and column captured from the current token
  header:
    | the leading region of a spec that consists of zero or more key-value header fields of the form `identifier ":" text_to_eol newline` ; the parser detects each line by its
    | `IDENT COLON` shape rather than by keyword ordering , populates typed convenience fields on the root AST node when the key matches a core field name (lang , spec , title ,
    | status , version , extends) , and appends every field to the HeaderFields list in document order
  phase_map:
    | the fixed ordering table that assigns References to 1 , Targets to 2 , Depends on to 3 , Exports to 4 , Define to 5 , Boundary to 6 , and Tiers to 7 ; spec-wide invariants
    | are not a preamble phase -- they are singular `Invariant I<n>` entries in the rules section ; the block-level Imports phase that v2 reserved for the L6 cross-layer mechanism
    | is retired and replaced by the line-level `uses { kind:name } from <id>` statement owned by lang-march R10 (the production at `grammar/spec.ebnf`) which is NOT a preamble
    | block and therefore consumes no phase number
  block_order_error: a parse error emitted when a block keyword appears earlier than the current phase or matches the current phase exactly, indicating duplication or misplacement
  recovery_routine:
    | the helper that advances tokens until a known block keyword or end-of-file is reached, used after every error so parsing continues across the remainder of the document
  rule_section: the tail of the document containing zero or more named rule blocks that follow all preamble blocks
  rule_header: the opening line of a rule block, shaped as the word Rule followed by R and a positive integer, optionally followed by a status chip
  when_clause: an optional rule clause that appears between Given and Then, parsed into a segment list on the rule node
  normative_prefix:
    | an optional leading word on a constraint line, drawn from the closed set of five normative keywords defined by the grammar as imperative, negated-imperative, recommended,
    | negated-recommended, and permitted
  constraint_indent: the two-indent token count that introduces a constraint line under a Then clause
  continuation_block_indent: the two-indent token count that introduces a continuation line for a Define, Boundary, or Invariants entry
  continuation_constraint_indent: the three-indent token count that introduces a continuation line for a constraint value
  trailing_token_error: a parse error emitted when any non end-of-file token remains after the last rule has been consumed
  deferred_validation:
    | the parser policy of accepting semantically suspect content, including unknown status strings, unknown lang values, and unknown boundary directions, and leaving their
    | rejection to the linter
  non_nil_guarantee: the invariant that the parse function always returns a non-nil root AST node, even when the error slice is non-empty
  nil_ast_on_io_failure: the contract that the disk-reading wrapper returns a nil root AST node and a single-element error slice when the underlying file read fails
  cite_clause_recognition:
    | the parser behavior of detecting the soft keyword `Cites` as the opening of an optional cites_clause when it appears as the first non-blank line at one indent inside a named
    | rule body ; the parser populates the cites field and cites_pos field on the rule AST node from the parsed tokens and accepts the clause on rules of any chip status without
    | semantic validation ; a malformed cites_clause produces a parse error and a partial AST with the cites field populated up to the point of failure

Boundary
  in: signature of the parse and parse-file entry points
  in: non-nil root AST guarantee on parse entry even when the error slice is non-empty
  in: nil root AST with a single-element error slice when the disk-reading wrapper fails to read the file
  in: optional extends line position after the version header and before any block
  in: phase-based ordering of preamble blocks via the phase map
  in: rejection of out-of-order block keywords with a block-order error
  in: rejection of duplicate block keywords with a block-order error
  in: placement of the rule section after all preamble blocks
  in: trailing-token error when any token other than end-of-file remains after the last rule
  in: error-recovery policy of advancing to the next known keyword instead of returning on the first per-line error
  in: deferred validation for unknown status strings, unknown lang values, and unknown boundary directions
  in: two-indent continuation for block entries versus three-indent continuation for constraint values
  in: rule-header shape with an optional status chip and optional code anchors
  in: optional When clause accepted between Given and Then
  in: optional normative prefix accepted on any constraint line
  in: optional cites_clause recognized as the first body line of a named rule per {cite_clause_recognition}
  out: linter validation of semantics beyond the deferred set above
  out: formatter emission and idempotency, which the formatter spec owns
  out: language-level additions already governed by the existing success-criteria-and-invariants spec
  out: the line-level `uses { kind:name } from <id>` statement (lang-march R10) including its entry semantics and cross-layer name resolution , all of which are owned by lang-march

Compliance mast-governance
  certified: yes

Invariant I1.non_nil_ast [active]
  the parse function returns a non-nil root AST node regardless of how many entries the error slice contains

Invariant I2.nil_ast_on_io_failure [active]
  the parse-file wrapper returns a nil root AST node when and only when the file read itself fails

Invariant I3.error_position_tracking [active]
  every error recorded by the parser carries the current token's line and column from the lexer

Rule R1 [active $parse]
  Given spec source text is passed to the {parse_function}
  Then the parser MUST return a non-nil {spec_file_ast} and a slice of {parse_error} values describing any structural problems
    MUST return_shape: the returned root AST node is never nil, even when the error slice contains one or more entries
    MUST ide_integration: the {non_nil_guarantee} lets editor integrations traverse partial results while surfacing errors

Rule R2 [active $parse_file]
  Given
    | a filesystem path is passed to the {parse_file_function} (which since the lang-march L6 introduction lives in the `mast-lang-layer-dispatch` crate at
    | `lang/layer-dispatch/src/lib.rs#parse_file` , not in `lang/parser/`)
  When the operating system read of the path fails
  Then the wrapper MUST return a typed `ParseError::Io` error rather than a partial AST so callers can distinguish IO failures from parse-time partial-AST cases
    MUST io_failure_shape:
      | the {nil_ast_on_io_failure} contract is satisfied by returning `Result<(Ast, Vec<ParseError>), ParseError>` where the outer `Err` carries `ParseError::Io { path, message }`
      | for IO failure paths ; the partial-AST `Ok((ast, errors))` shape is reserved for the post-read parser path
    MUST delegation: once the read succeeds the wrapper MUST defer to the unified `parse_tokens(tokens, kind)` entry in `mast-lang-parser` and the {non_nil_guarantee} applies again
    MUST unknown_extension:
      | an unrecognized extension (outside `{.mspec, .march, .mtypes}`) MUST surface as `ParseError::UnknownExtension { extension }` before any read or lex is attempted

Rule R3 [active $parse_spec_file]
  Cites lang-ast.R2
  Given the token stream at the top of a spec contains lines of shape `IDENT COLON text_to_eol NEWLINE`
  Then
    | the parser recognizes each line as a {header} field , extracts the key from the IDENT literal and the value from the trimmed text between the colon and the newline , and
    | routes core-field keys (lang , spec , title , status , version , extends) to typed convenience fields on the root AST node while appending every field to the HeaderFields
    | list in document order
    MUST key_based_detection:
      | header field recognition is by `IDENT COLON` shape , not by a fixed ordering of keyword names ; missing or out-of-order core fields are not a parse error and are instead
      | reported by the linter via the {core_schema}
    MUST termination: header parsing stops when the next non-blank line begins with a capitalized block keyword or the Rule keyword
    MUST value_extraction: the value preserves any additional colons verbatim ; only leading and trailing whitespace are trimmed
    MUST error_missing_colon:
      | an IDENT not followed by COLON , and not matching a block keyword , records one {parse_error} at the IDENT position and {recovery_routine} advances to the next newline
    MUST error_empty_value: a line shaped `IDENT COLON NEWLINE` records one {parse_error} at the COLON position
    MUST error_indented_header: a header-shaped line that begins with whitespace before the first named block records one {parse_error} at the first non-whitespace column

Rule R4 [active $parse_spec_file]
  Cites lang-ast.R4
  Given a {header} field with the key `extends` appears in the source
  Then
    | the parser accepts it as an ordinary {header} field , stores the value verbatim in the HeaderFields list , and populates the typed extends convenience fields on the root AST
    | node (ExtendsID , ExtendsMinVersion , ExtendsSet , ExtendsPos) by parsing the value as an identifier optionally followed by whitespace , the two-character sequence
    | greater-than-equals , whitespace , and a non-negative integer
    MUST no_position_requirement: there is no fixed ordering between extends and the other core {header} fields ; the parser accepts extends at any position in the header region
    MUST optional: a spec with no `extends` header field is parsed without error and the extends convenience fields remain unset
    MUST value_shape:
      | the value after the colon is parsed as an identifier optionally followed by whitespace , `>=` , whitespace , and a non-negative integer ; a malformed value still populates
      | HeaderFields but leaves the typed convenience fields at their zero value for the linter to flag

Rule R5 [active $parse_spec_file]
  Given a preamble block keyword appears in the token stream
  Then the parser consults the {phase_map} and advances the phase counter to that keyword's phase number
    MUST phase_values:
      | the phase numbers are: 1 References 2 Targets 3 Depends on 4 Exports 5 Define 6 Boundary 7 Tiers ; the v2 Imports phase slot has been retired and spec-wide invariants moved
      | to singular `Invariant I<n>` rules-section entries ; cross-layer and cross-domain identifier resolution is performed by the line-level `uses { kind:name } from <id>`
      | statement owned by lang-march R10 , which is NOT a preamble block and consumes no phase number
    MUST single_pass: once the phase counter advances past a number, the block at that number cannot appear again
    MUST closed_block_set:
      | the seven phase numbers exhaust the closed set of preamble block keywords accepted by the parser ; any other capitalized block keyword is rejected by {block_order_error}

Rule R6 [active $parse_spec_file]
  Given a block keyword appears whose phase number is less than the current phase counter
  Then the parser records a {block_order_error} and invokes the {recovery_routine}
    MUST order_enforcement: out-of-order blocks do not mutate the root AST node
    MUST message_includes_keyword: the recorded error identifies the offending block keyword

Rule R7 [active $parse_spec_file]
  Given a block keyword appears whose phase number equals the current phase counter
  Then the parser records a {block_order_error} flagged as a duplicate and invokes the {recovery_routine}
    MUST duplicate_detection: a block keyword repeated at its own phase number is rejected, not silently merged
    MUST progress: the parser advances past the duplicated keyword so the {recovery_routine} cannot loop

Rule R8 [active $parse_spec_file]
  Given the parser finishes the preamble phase and encounters the Rule keyword
  Then the parser enters the {rule_section} and consumes zero or more rule blocks until a non-rule token appears
    MUST rule_placement: rules are accepted only after every preamble block has been parsed or skipped
    MUST loop_termination: the rule loop exits when the current token is no longer the Rule keyword

Rule R9 [active $parse_spec_file]
  Given the last rule has been consumed
  Then the parser emits a {trailing_token_error} if any token other than end-of-file remains
    MUST trailing_guard: leftover content after the last rule is rejected
    MUST post_rules_invariants_guard:
      | if an Invariants block appears after the first Given, the parser records a distinct ordering error rather than only the generic trailing-token message

Rule R10 [active $skip_to_next_keyword]
  Given a per-line error has been recorded by the parser
  Then control returns to the block or rule dispatch loop via the {recovery_routine} rather than returning from the parse entry point
    MUST multi_error_collection: one malformed line does not prevent the parser from reporting later errors in the same file
    MUST advance_guarantee: the {recovery_routine} always consumes at least one token before returning so no error site can loop

Rule R11 [active $parse_spec_file]
  Given a spec contains an unknown status string, an unknown lang value, or an unknown boundary direction
  Then the parser accepts the token as written and records no {parse_error} for that choice
    MUST deferred_validation: the {deferred_validation} policy keeps semantic rejection out of the parser
    MUST partial_ast: accepted-but-suspect values populate the corresponding AST fields so the linter can inspect them

Rule R12 [retired]
  Given a line under a Define, Boundary, or Invariants entry is indented at the {continuation_block_indent}
  Then the parser appends the text to the previous entry's value with a newline separator rather than treating it as a new entry
    MUST indent_level: continuation inside these blocks is recognized only at exactly the {continuation_block_indent}
    MUST separator: successive continuation lines are joined with a single newline character

Rule R13 [retired]
  Given a line under a constraint is indented at the {continuation_constraint_indent}
  Then the parser appends the text to the previous constraint's value with a newline separator
    MUST indent_level: constraint continuation is recognized only at exactly the {continuation_constraint_indent}
    MUST nested_under_two_indent: the governing constraint itself sits at the {constraint_indent}

Rule R14 [active $parse_spec_file]
  Given a {rule_header} appears in the source
  Then the parser reads Rule, then R, then a positive integer, then an optional status chip, and stores the integer on the rule node
    MUST positive_id: the integer after R is stored on the rule node and is validated for positivity by the linter, not the parser
    MUST optional_chip: the status chip is optional at parse time and its presence is recorded along with any code anchors

Rule R15 [active $parse_spec_file]
  Given a rule body contains a {when_clause}
  Then the parser stores its segments on the rule node and records its line position
    MUST placement: the {when_clause} is accepted only after Given and before Then
    MUST segments: the {when_clause} text is split into the same placeholder and plain-text segments used for Given and Then

Rule R16 [active $parse_spec_file]
  Given a constraint line begins with a {normative_prefix}
  Then the parser stores the prefix on the constraint node separately from the key and value
    MUST allowed_prefixes: the accepted prefixes are exactly the five keywords enumerated by the grammar's `normative` production
    MUST optional: a constraint without a prefix is accepted and its normative field is left empty

Rule R17 [active $parse_spec_file]
  Cites lang-lexer.R2, cites.R3
  Given a named rule body whose first non-blank line at one indent begins with the literal `Cites` followed by whitespace
  Then
    | the parser MUST recognize this line as a cites_clause per {cite_clause_recognition} , populate the cites field and cites_pos field on the rule node , and accept the clause on
    | rules of any chip status
    MUST recognition: `Cites` is detected as a soft keyword at one indent inside a named rule body ; the lexer emits it as IDENT and the parser identifies it by string comparison
    MUST entry_parsing:
      | each comma-separated token is split on the first literal `.` ; the right-hand side MUST begin with the literal `R` followed by a non-negative integer ; the resulting
      | `(spec_id, rule_id)` pair is stored on a CiteEntry node
    MUST position_tracking: cites_pos is populated from the start of the `Cites` keyword ; each CiteEntry pos is populated from the start of its identifier token
    MUST when_clause_compatibility: the parser accepts a cites_clause whether or not a When clause follows ; the cites_clause sits before Given and is independent of When
    MUST chip_status_independence: the parser accepts a cites_clause on rules whose chip status is `pending` , `active` , `amended` , or `retired`

Rule R18 [active $parse_spec_file]
  Given the parser encounters an indented line that does not match any known mast/3 construct
  When the line shape suggests it is a mast/2 continuation (indented text following a block entry)
  Then the parser MUST emit a migration error whose message contains the literal `| block` and names `mast/3`
    MUST message_literal: the error text MUST contain both `| block` and `mast/3` so tooling can identify and route the migration
    MUST partial_ast: the partial AST accumulated up to the error point MUST be returned alongside the error; the AST MUST NOT be nil

Rule R19 [active $parse_spec_file]
  Given a pipe block value appears at any of the newly-accepted positions
  Then the parser MUST accept pipe blocks at header fields, `open:` markers, and rules-section `Invariant I<n>` blocks
    MUST header_pipe: a header field whose value begins on the next line as a pipe block is parsed and stored with Multiline true on the HeaderField node
    MUST open_pipe: an `open:` marker value may be a pipe block; the parser MUST store the pipe body on the open marker node
    MUST invariant_i_pipe: a rules-section `Invariant I<n>` body may be a pipe block
