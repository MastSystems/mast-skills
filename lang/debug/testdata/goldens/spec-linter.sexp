(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol linter))
    (header_field
      (identifier title)
      :
      (text_to_eol Spec language parser, linter, and CLI for mast/2 files))
    (header_field
      (identifier status)
      :
      (text_to_eol active))
    (header_field
      (identifier version)
      :
      (text_to_eol 1)))
  (references_block
    References
    (ref_entry
      $
      (identifier grammar)
      (file_ref @file=grammar/spec.ebnf)))
  (targets_block
    Targets
    (ref_entry
      $
      (identifier lexer)
      (file_ref @file=lexer/lexer.go#Lexer))
    (ref_entry
      $
      (identifier token)
      (file_ref @file=token/token.go#Token))
    (ref_entry
      $
      (identifier ast_file)
      (file_ref @file=ast/ast.go#SpecFile))
    (ref_entry
      $
      (identifier parser)
      (file_ref @file=parser/parser.go#Parse))
    (ref_entry
      $
      (identifier linter)
      (file_ref @file=linter/linter.go#Lint))
    (ref_entry
      $
      (identifier lint_cmd)
      (file_ref @file=cli/lint.go#RunLintCheck))
    (ref_entry
      $
      (identifier index)
      (file_ref @file=index/index.go#Build)))
  (define_block
    Define
    (define_entry
      (identifier spec_file)
      :
      (text_to_eol a UTF-8 text file with the .mspec extension conforming to the mast/2 grammar))
    (define_entry
      (identifier token_stream)
      :
      (text_to_eol the sequence of typed tokens produced by the lexer from a spec file))
    (define_entry
      (identifier ast)
      :
      (text_to_eol the abstract syntax tree produced by parsing a spec file))
    (define_entry
      (identifier parse_error)
      :
      (text_to_eol a structured error with line number, column number, and human-readable message))
    (define_entry
      (identifier lint_result)
      :
      (text_to_eol a severity, message, line number, and optional suggestion returned by the linter))
    (define_entry
      (identifier weasel_word)
      :
      (text_to_eol a vague or hedging word that weakens spec precision))
    (define_entry
      (identifier open_marker)
      :
      (text_to_eol an intentional ambiguity declared with the open: prefix inside a rule))
    (define_entry
      (identifier canonical_form)
      :
      (text_to_eol the deterministic output of lint fmt with strict block ordering, 2-space indentation, and trailing newline))
    (define_entry
      (identifier spec_index)
      :
      (text_to_eol a mapping from file paths to parsed spec metadata produced by lint ci)))
  (boundary_block
    Boundary
    (boundary_entry
      (identifier in)
      :
      (text_to_eol .mspec file parsing, validation, and formatting))
    (boundary_entry
      (identifier out)
      :
      (text_to_eol coordination server, agent dispatch, cross-spec linking beyond Depends on declarations)))
  (rule
    (rule_header
      Rule
      (rule_id R1)
      (status_chip
        [
        (rule_status active)
        $
        (identifier token)
        ]))
    (given_clause
      Given
      (rule_text
        (text a)
        (placeholder
          {
          (name spec_file)
          })
        (text is provided to the lexer)))
    (then_clause
      Then
      (rule_text
        (text produce a)
        (placeholder
          {
          (name token_stream)
          })
        (text with all words emitted as IDENT tokens))
      (constraint
        (identifier keywords)
        :
        (text_to_eol the lexer never emits keyword-specific token types))
      (constraint
        (identifier whitespace)
        :
        (text_to_eol skip blank lines between blocks))
      (constraint
        (identifier indentation)
        :
        (text_to_eol detect exactly 2 leading spaces and emit an INDENT token))
      (constraint
        (identifier strings)
        :
        (text_to_eol emit quoted content without surrounding quotes as STRING))
      (constraint
        (identifier file_refs)
        :
        (text_to_eol emit @file=path as a single FILE_REF token))
      (constraint
        (identifier lang_id)
        :
        (text_to_eol emit mast/N as a single IDENT token))
      (constraint
        (identifier interpolation)
        :
        (text_to_eol emit { as LBRACE and } as RBRACE))))
  (rule
    (rule_header
      Rule
      (rule_id R2)
      (status_chip
        [
        (rule_status active)
        $
        (identifier token)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name token_stream)
          })
        (text is provided to the parser)))
    (then_clause
      Then
      (rule_text
        (text produce an)
        (placeholder
          {
          (name ast)
          })
        (text or collect one or more)
        (placeholder
          {
          (name parse_error)
          })
        (text values))
      (constraint
        (identifier header)
        :
        (text_to_eol parse lang, spec, status, version in strict order))
      (constraint
        (identifier blocks)
        :
        (text_to_eol parse References, Targets, Depends on, Define, Boundary in strict order when present))
      (constraint
        (identifier rules)
        :
        (text_to_eol parse one or more Given/Then pairs after all blocks))
      (constraint
        (identifier recovery)
        :
        (text_to_eol on error, skip to the next recognized keyword and continue parsing))
      (constraint
        (identifier empty_blocks)
        :
        (text_to_eol a block keyword followed by zero entries is a parse error))
      (constraint
        (identifier trailing)
        :
        (text_to_eol verify EOF after the last production to detect trailing garbage))))
  (rule
    (rule_header
      Rule
      (rule_id R3)
      (status_chip
        [
        (rule_status active)
        $
        (identifier ast_file)
        ]))
    (given_clause
      Given
      (rule_text
        (text the parser encounters a block keyword out of the defined order)))
    (then_clause
      Then
      (rule_text
        (text emit a)
        (placeholder
          {
          (name parse_error)
          })
        (text indicating the expected block position))
      (constraint
        (identifier ordering)
        :
        (text_to_eol References before Targets before Depends on before Define before Boundary))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 1 error per misordered block))))
  (rule
    (rule_header
      Rule
      (rule_id R4)
      (status_chip
        [
        (rule_status active)
        $
        (identifier parser)
        ]))
    (given_clause
      Given
      (rule_text
        (text the parser encounters keywords used as identifiers in Define or constraint context)))
    (then_clause
      Then
      (rule_text
        (text treat them as plain identifiers without special meaning))
      (constraint
        (identifier context)
        :
        (text_to_eol words like status, version, in, open resolve as identifiers inside Define entries and constraint keys))
      (constraint
        (identifier mechanism)
        :
        (text_to_eol the parser checks IDENT literal in context, not token type))))
  (rule
    (rule_header
      Rule
      (rule_id R5)
      (status_chip
        [
        (rule_status active)
        $
        (identifier linter)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name ast)
          })
        (text is provided to the linter)))
    (then_clause
      Then
      (rule_text
        (text return zero or more)
        (placeholder
          {
          (name lint_result)
          })
        (text values))
      (constraint
        (identifier severity)
        :
        (text_to_eol each result is either error or warning, never both))))
  (rule
    (rule_header
      Rule
      (rule_id R6)
      (status_chip
        [
        (rule_status active)
        $
        (identifier lint_cmd)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name ast)
          })
        (text contains a)
        (placeholder
          {
          (name weasel_word)
          })
        (text in any Given text, Then text, constraint value, or definition)))
    (then_clause
      Then
      (rule_text
        (text emit a)
        (placeholder
          {
          (name lint_result)
          })
        (text with severity error identifying the weasel word and its location))
      (constraint
        (identifier scope)
        :
        (text_to_eol scan Given text, Then text, all constraint values, and all Define definition text))
      (constraint
        (identifier count)
        :
        (text_to_eol 1 error per occurrence of each weasel word))))
  (rule
    (rule_header
      Rule
      (rule_id R7)
      (status_chip
        [
        (rule_status active)
        $
        (identifier index)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name ast)
          })
        (text contains an)
        (placeholder
          {
          (name open_marker)
          })
        (text in any rule)))
    (then_clause
      Then
      (rule_text
        (text emit a)
        (placeholder
          {
          (name lint_result)
          })
        (text with severity warning for each open marker))
      (constraint
        (identifier count)
        :
        (text_to_eol 1 warning per open marker))))
  (rule
    (rule_header
      Rule
      (rule_id R8)
      (status_chip
        [
        (rule_status active)
        $
        (identifier linter)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name ast)
          })
        (text has status active or amended and contains zero rules)))
    (then_clause
      Then
      (rule_text
        (text emit a)
        (placeholder
          {
          (name lint_result)
          })
        (text with severity error requiring at least 1 rule))
      (constraint
        (identifier exception)
        :
        (text_to_eol status draft and status new do not require rules))))
  (rule
    (rule_header
      Rule
      (rule_id R9)
      (status_chip
        [
        (rule_status active)
        $
        (identifier token)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name ast)
          })
        (text has a References or Targets entry with an)
        (file_ref @file=)
        (text path that does not exist on disk)))
    (then_clause
      Then
      (rule_text
        (text emit a)
        (placeholder
          {
          (name lint_result)
          })
        (text with severity warning identifying the missing file))
      (constraint
        (identifier exception)
        :
        (text_to_eol skip file existence checks when status is new))))
  (rule
    (rule_header
      Rule
      (rule_id R10)
      (status_chip
        [
        (rule_status active)
        $
        (identifier ast_file)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name ast)
          })
        (text is missing any required header field)))
    (then_clause
      Then
      (rule_text
        (text emit a)
        (placeholder
          {
          (name lint_result)
          })
        (text with severity error for each missing field))
      (constraint
        (identifier required)
        :
        (text_to_eol lang, spec, status, version are all mandatory))
      (constraint
        (identifier count)
        :
        (text_to_eol 1 error per missing field))))
  (rule
    (rule_header
      Rule
      (rule_id R11)
      (status_chip
        [
        (rule_status active)
        $
        (identifier parser)
        ]))
    (given_clause
      Given
      (rule_text
        (text the parser encounters a duplicate block keyword)))
    (then_clause
      Then
      (rule_text
        (text emit a)
        (placeholder
          {
          (name parse_error)
          })
        (text identifying the repeated block))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 1 error per duplicate block))
      (constraint
        (identifier recovery)
        :
        (text_to_eol skip the duplicate block entries and continue parsing))))
  (rule
    (rule_header
      Rule
      (rule_id R12)
      (status_chip
        [
        (rule_status active)
        $
        (identifier linter)
        ]))
    (given_clause
      Given
      (rule_text
        (text the parser encounters an unrecognized status value)))
    (then_clause
      Then
      (rule_text
        (text emit a)
        (placeholder
          {
          (name parse_error)
          })
        (text listing the valid values))
      (constraint
        (identifier valid)
        :
        (text_to_eol draft, new, active, amended, retired))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 1 error per invalid status))))
  (rule
    (rule_header
      Rule
      (rule_id R13)
      (status_chip
        [
        (rule_status active)
        $
        (identifier lint_cmd)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name ast)
          })
        (text contains a rule with a placeholder that does not match any Define entry)))
    (then_clause
      Then
      (rule_text
        (text emit a)
        (placeholder
          {
          (name lint_result)
          })
        (text with severity error for each unresolved placeholder))
      (constraint
        (identifier scope)
        :
        (text_to_eol scan all Given text and Then text for curly-brace placeholders))
      (constraint
        (identifier count)
        :
        (text_to_eol 1 error per unresolved placeholder reference))))
  (rule
    (rule_header
      Rule
      (rule_id R14)
      (status_chip
        [
        (rule_status active)
        $
        (identifier index)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name ast)
          })
        (text has status retired)))
    (then_clause
      Then
      (rule_text
        (text emit zero errors for missing rules or stale file references))
      (constraint
        (identifier rationale)
        :
        (text_to_eol retired specs are historical records and not actively enforced))))
  (rule
    (rule_header
      Rule
      (rule_id R15)
      (status_chip
        [
        (rule_status active)
        $
        (identifier lint_cmd)
        ]))
    (given_clause
      Given
      (rule_text
        (text a)
        (placeholder
          {
          (name spec_file)
          })
        (text is provided to lint fmt)))
    (then_clause
      Then
      (rule_text
        (text emit the)
        (placeholder
          {
          (name canonical_form)
          })
        (text of that spec))
      (constraint
        (identifier ordering)
        :
        (text_to_eol header lines, then blocks in canonical order, then rules))
      (constraint
        (identifier indentation)
        :
        (text_to_eol exactly 2 spaces for all indented lines))
      (constraint
        (identifier idempotency)
        :
        (text_to_eol applying lint fmt to the output of lint fmt produces identical output))
      (constraint
        (identifier newline)
        :
        (text_to_eol output ends with exactly 1 trailing newline))))
  (rule
    (rule_header
      Rule
      (rule_id R16)
      (status_chip
        [
        (rule_status active)
        $
        (identifier token)
        ]))
    (given_clause
      Given
      (rule_text
        (text a)
        (placeholder
          {
          (name spec_file)
          })
        (text is provided to lint check with --format=json)))
    (then_clause
      Then
      (rule_text
        (text emit a JSON array of)
        (placeholder
          {
          (name lint_result)
          })
        (text objects))
      (constraint
        (identifier fields)
        :
        (text_to_eol severity, message, line, suggestion))
      (constraint
        (identifier encoding)
        :
        (text_to_eol UTF-8 JSON with no trailing comma))
      (constraint
        (identifier empty)
        :
        (text_to_eol output is an empty array when no issues are found))))
  (rule
    (rule_header
      Rule
      (rule_id R17)
      (status_chip
        [
        (rule_status active)
        $
        (identifier ast_file)
        ]))
    (given_clause
      Given
      (rule_text
        (text one or more)
        (placeholder
          {
          (name spec_file)
          })
        (text paths are provided to lint ci)))
    (then_clause
      Then
      (rule_text
        (text build a)
        (placeholder
          {
          (name spec_index)
          })
        (text , lint each file, and exit nonzero if any errors exist))
      (constraint
        (identifier discovery)
        :
        (text_to_eol recursively find all .mspec files under each path))
      (constraint
        (identifier output)
        :
        (text_to_eol print spec ID, status, path, and error count for each file))
      (constraint
        (identifier exit)
        :
        (text_to_eol 0 if zero errors across all files, 1 if any errors exist)))))
