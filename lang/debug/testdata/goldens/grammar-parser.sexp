(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol parser))
    (header_field
      (identifier title)
      :
      (text_to_eol Recursive-descent parser for mast spec files))
    (header_field
      (identifier status)
      :
      (text_to_eol active))
    (header_field
      (identifier version)
      :
      (text_to_eol 3)))
  (references_block
    References
    (ref_entry
      $
      (identifier grammar)
      (file_ref @file=grammar/spec.ebnf))
    (ref_entry
      $
      (identifier token)
      (file_ref @file=token/token.go#Token))
    (ref_entry
      $
      (identifier ast_file)
      (file_ref @file=ast/ast.go#SpecFile)))
  (targets_block
    Targets
    (ref_entry
      $
      (identifier parser)
      (file_ref @file=parser/parser.go#Parse))
    (ref_entry
      $
      (identifier lexer)
      (file_ref @file=lexer/lexer.go#Lexer)))
  (define_block
    Define
    (define_entry
      (identifier token_stream)
      :
      (text_to_eol the sequence of tokens produced by the lexer))
    (define_entry
      (identifier ast)
      :
      (text_to_eol the abstract syntax tree produced by the parser))
    (define_entry
      (identifier parse_error)
      :
      (text_to_eol a structured error with line, column, and message))
    (define_entry
      (identifier production)
      :
      (text_to_eol a single grammar rule mapping a non-terminal to its expansion)))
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
        (placeholder
          {
          (name token_stream)
          })
        (text begins with a lang declaration)))
    (then_clause
      Then
      (rule_text
        (text parse the header declarations in order))
      (constraint
        (identifier order)
        :
        (text_to_eol lang, spec, status, version))
      (constraint
        (identifier recovery)
        :
        (text_to_eol on error, skip to next known keyword))
      (open_marker
        open
        :
        (text_to_eol should we allow header declarations in any order? This would simplify error recovery but reduce strictness))))
  (rule
    (rule_header
      Rule
      (rule_id R2)
      (status_chip
        [
        (rule_status active)
        $
        (identifier lexer)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name token_stream)
          })
        (text contains a block keyword)))
    (then_clause
      Then
      (rule_text
        (text dispatch to the matching)
        (placeholder
          {
          (name production)
          }))
      (constraint
        (identifier dispatch)
        :
        (text_to_eol References, Targets, Depends, Define, Boundary, Given))
      (open_marker
        open
        :
        (text_to_eol should unknown block keywords be a parse error or a warning?))))
  (rule
    (rule_header
      Rule
      (rule_id R3)
      (status_chip
        [
        (rule_status active)
        $
        (identifier parser)
        ]))
    (given_clause
      Given
      (rule_text
        (text a Given/Then rule contains placeholders)))
    (then_clause
      Then
      (rule_text
        (text resolve each placeholder name against the Define block of the)
        (placeholder
          {
          (name ast)
          }))
      (constraint
        (identifier validation)
        :
        (text_to_eol every placeholder must reference a defined term))
      (constraint
        (identifier format)
        :
        (text_to_eol curly braces around identifier)))))
