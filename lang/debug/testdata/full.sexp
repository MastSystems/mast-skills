(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol full))
    (header_field
      (identifier title)
      :
      (text_to_eol Full spec with all blocks, rules, constraints, and open marker))
    (header_field
      (identifier status)
      :
      (text_to_eol active))
    (header_field
      (identifier version)
      :
      (text_to_eol 2))
    (header_field
      (identifier extends)
      :
      (text_to_eol base >= 1)))
  (references_block
    References
    (ref_entry
      $
      (identifier grammar)
      (file_ref @file=grammar/spec.ebnf))
    (ref_entry
      $
      (identifier token)
      (file_ref @file=token/token.go#Token)))
  (targets_block
    Targets
    (ref_entry
      $
      (identifier parser)
      (file_ref @file=parser/parser.go#Parse))
    (ref_entry
      $
      (identifier ast_file)
      (file_ref @file=ast/ast.go#SpecFile)))
  (depends_block
    Depends
    on
    (dependency
      (identifier lexer)
      (version_constraint
        >=
        (integer 1))))
  (exports_block
    Exports
    (identifier token_stream)
    (identifier ast))
  (define_block
    Define
    (define_entry
      (identifier token_stream)
      :
      (text_to_eol the sequence of tokens produced by the lexer
including whitespace and comment tokens))
    (define_entry
      (identifier ast)
      :
      (text_to_eol the abstract syntax tree)))
  (boundary_block
    Boundary
    (boundary_entry
      (identifier in)
      :
      (text_to_eol parsing and validation of .mspec files))
    (boundary_entry
      (identifier out)
      :
      (text_to_eol agent dispatch and cross-spec linking)))
  (invariant_decl
    Invariant
    (invariant_id I1)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (placeholder
        {
        (name token_stream)
        })
      (text is never empty when input is non-empty)))
  (invariant_decl
    Invariant
    (invariant_id I2)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (placeholder
        {
        (name ast)
        })
      (text always has a valid lang field)))
  (rule
    (rule_header
      Rule
      (rule_id R1)
      (status_chip
        [
        (rule_status active)
        $
        (identifier parser)
        ]))
    (given_clause
      Given
      (rule_text
        (text a)
        (placeholder
          {
          (name token_stream)
          })
        (text is provided to the parser)))
    (when_clause
      When
      (rule_text
        (text the input contains valid mast syntax)))
    (then_clause
      Then
      (rule_text
        (text produce an)
        (placeholder
          {
          (name ast)
          })
        (text or collect errors))
      (constraint
        (normative MUST)
        (identifier header)
        :
        (text_to_eol parse lang, spec, status, version in strict order))
      (constraint
        (normative SHOULD)
        (identifier blocks)
        :
        (text_to_eol parse all optional blocks in strict order))
      (open_marker
        open
        :
        (text_to_eol should unknown constraint keys be errors or warnings?))))
  (rule
    (rule_header
      Rule
      (rule_id R2)
      (status_chip
        [
        (rule_status active)
        $
        (identifier ast_file)
        ]))
    (given_clause
      Given
      (rule_text
        (text the parser encounters garbage input)))
    (then_clause
      Then
      (rule_text
        (text emit a meaningful error without panicking))
      (constraint
        (normative MUST)
        (identifier recovery)
        :
        (text_to_eol skip to next known keyword))
      (constraint
        (identifier count)
        :
        (text_to_eol at least 1 error))
      (constraint
        (normative MAY)
        (identifier detail)
        :
        (pipe_block
          | include surrounding context
          | for better diagnostics)))))
