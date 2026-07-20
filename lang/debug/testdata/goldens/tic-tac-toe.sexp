(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol ttt))
    (header_field
      (identifier title)
      :
      (text_to_eol Tic-tac-toe game rules))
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
  (define_block
    Define
    (define_entry
      (identifier board)
      :
      (text_to_eol a 3x3 grid of cells, each empty, X, or O))
    (define_entry
      (identifier player)
      :
      (text_to_eol the current player, either X or O)))
  (boundary_block
    Boundary
    (boundary_entry
      (identifier in)
      :
      (text_to_eol move validation and win detection))
    (boundary_entry
      (identifier out)
      :
      (text_to_eol UI rendering and player input handling)))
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
          (name player)
          })
        (text places a mark on an occupied cell)))
    (then_clause
      Then
      (rule_text
        (text reject the move))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 0 marks placed))))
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
          (name player)
          })
        (text places a mark on an empty cell)))
    (then_clause
      Then
      (rule_text
        (text record the mark and switch to the other)
        (placeholder
          {
          (name player)
          }))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 1 mark placed))
      (open_marker
        open
        :
        (text_to_eol should we enforce alternating turns at the spec level or the caller?))))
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
          (name board)
          })
        (text has three identical marks in a row, column, or diagonal)))
    (then_clause
      Then
      (rule_text
        (text declare that)
        (placeholder
          {
          (name player)
          })
        (text the winner))
      (constraint
        (identifier detection)
        :
        (text_to_eol check all 8 possible lines)))))
