(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol tdp))
    (header_field
      (identifier title)
      :
      (text_to_eol Table-driven LR parser implementation))
    (header_field
      (identifier status)
      :
      (text_to_eol active))
    (header_field
      (identifier version)
      :
      (text_to_eol 1)))
  (targets_block
    Targets
    (ref_entry
      $
      (identifier impl)
      (file_ref @file=main.go)))
  (depends_block
    Depends
    on
    (dependency
      (identifier lexer)
      (version_constraint
        >=
        (integer 1)))
    (dependency
      (identifier grammar)
      (version_constraint
        >=
        (integer 2))))
  (define_block
    Define
    (define_entry
      (identifier parse_table)
      :
      (text_to_eol a 2D lookup from state and symbol to action))
    (define_entry
      (identifier action)
      :
      (text_to_eol one of shift, reduce, accept, or error))
    (define_entry
      (identifier state_stack)
      :
      (text_to_eol a stack of parser states tracking the current position)))
  (rule
    (rule_header
      Rule
      (rule_id R1)
      (status_chip
        [
        (rule_status active)
        $
        (identifier impl)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name parse_table)
          })
        (text receives a shift)
        (placeholder
          {
          (name action)
          })))
    (then_clause
      Then
      (rule_text
        (text push the current state onto)
        (placeholder
          {
          (name state_stack)
          })
        (text and advance input))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 1 token consumed per shift))))
  (rule
    (rule_header
      Rule
      (rule_id R2)
      (status_chip
        [
        (rule_status active)
        $
        (identifier impl)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name parse_table)
          })
        (text receives a reduce)
        (placeholder
          {
          (name action)
          })))
    (then_clause
      Then
      (rule_text
        (text pop states matching the production length and apply the goto entry))
      (constraint
        (identifier correctness)
        :
        (text_to_eol number of pops equals the number of symbols on the right-hand side))))
  (rule
    (rule_header
      Rule
      (rule_id R3)
      (status_chip
        [
        (rule_status active)
        $
        (identifier impl)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name parse_table)
          })
        (text receives an accept)
        (placeholder
          {
          (name action)
          })))
    (then_clause
      Then
      (rule_text
        (text return the completed parse tree))
      (constraint
        (identifier completeness)
        :
        (text_to_eol entire input consumed))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 1 accept action per parse))))
  (rule
    (rule_header
      Rule
      (rule_id R4)
      (status_chip
        [
        (rule_status active)
        $
        (identifier impl)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name parse_table)
          })
        (text receives an error)
        (placeholder
          {
          (name action)
          })))
    (then_clause
      Then
      (rule_text
        (text report the error with current state and unexpected token))
      (constraint
        (identifier recovery)
        :
        (text_to_eol panic-mode recovery skipping to synchronization token)))))
