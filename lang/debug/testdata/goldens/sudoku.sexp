(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol sudoku))
    (header_field
      (identifier title)
      :
      (text_to_eol Sudoku puzzle solver constraints))
    (header_field
      (identifier status)
      :
      (text_to_eol pending))
    (header_field
      (identifier version)
      :
      (text_to_eol 1)))
  (define_block
    Define
    (define_entry
      (identifier grid)
      :
      (text_to_eol a 9x9 matrix of cells, each holding a digit 1-9 or empty))
    (define_entry
      (identifier row)
      :
      (text_to_eol a horizontal line of 9 cells in the grid))
    (define_entry
      (identifier column)
      :
      (text_to_eol a vertical line of 9 cells in the grid))
    (define_entry
      (identifier box)
      :
      (text_to_eol a 3x3 sub-grid within the grid))
    (define_entry
      (identifier candidate)
      :
      (text_to_eol a digit that could legally occupy a given cell)))
  (rule
    (rule_header
      Rule
      (rule_id R1)
      (status_chip
        [
        (rule_status pending)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name grid)
          })
        (text contains an empty cell)))
    (then_clause
      Then
      (rule_text
        (text assign exactly one)
        (placeholder
          {
          (name candidate)
          })
        (text to that cell))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 1))
      (constraint
        (identifier validity)
        :
        (text_to_eol the digit must not already appear in the same row, column, or box))))
  (rule
    (rule_header
      Rule
      (rule_id R2)
      (status_chip
        [
        (rule_status pending)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name row)
          })
        (text has a digit assigned)))
    (then_clause
      Then
      (rule_text
        (text no other cell in that)
        (placeholder
          {
          (name row)
          })
        (text contains the same digit))
      (constraint
        (identifier uniqueness)
        :
        (text_to_eol each digit 1-9 appears exactly once per row))))
  (rule
    (rule_header
      Rule
      (rule_id R3)
      (status_chip
        [
        (rule_status pending)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name column)
          })
        (text has a digit assigned)))
    (then_clause
      Then
      (rule_text
        (text no other cell in that)
        (placeholder
          {
          (name column)
          })
        (text contains the same digit))
      (constraint
        (identifier uniqueness)
        :
        (text_to_eol each digit 1-9 appears exactly once per column))))
  (rule
    (rule_header
      Rule
      (rule_id R4)
      (status_chip
        [
        (rule_status pending)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name box)
          })
        (text has a digit assigned)))
    (then_clause
      Then
      (rule_text
        (text no other cell in that)
        (placeholder
          {
          (name box)
          })
        (text contains the same digit))
      (constraint
        (identifier uniqueness)
        :
        (text_to_eol each digit 1-9 appears exactly once per box))))
  (rule
    (rule_header
      Rule
      (rule_id R5)
      (status_chip
        [
        (rule_status pending)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name grid)
          })
        (text is fully assigned)))
    (then_clause
      Then
      (rule_text
        (text every)
        (placeholder
          {
          (name row)
          })
        (text ,)
        (placeholder
          {
          (name column)
          })
        (text , and)
        (placeholder
          {
          (name box)
          })
        (text satisfies uniqueness))
      (constraint
        (identifier completeness)
        :
        (text_to_eol all 81 cells filled))
      (constraint
        (identifier correctness)
        :
        (text_to_eol no constraint violations)))))
