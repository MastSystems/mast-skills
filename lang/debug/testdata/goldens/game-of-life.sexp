(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol gol))
    (header_field
      (identifier title)
      :
      (text_to_eol Conway's Game of Life simulation rules))
    (header_field
      (identifier status)
      :
      (text_to_eol draft))
    (header_field
      (identifier version)
      :
      (text_to_eol 1)))
  (define_block
    Define
    (define_entry
      (identifier cell)
      :
      (text_to_eol a single position on the grid, either alive or dead))
    (define_entry
      (identifier neighbor_count)
      :
      (text_to_eol the number of live cells adjacent to a given cell)))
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
        (text a live)
        (placeholder
          {
          (name cell)
          })
        (text has)
        (placeholder
          {
          (name neighbor_count)
          })
        (text fewer than 2)))
    (then_clause
      Then
      (rule_text
        (text the)
        (placeholder
          {
          (name cell)
          })
        (text dies))))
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
        (text a live)
        (placeholder
          {
          (name cell)
          })
        (text has)
        (placeholder
          {
          (name neighbor_count)
          })
        (text of 2 or 3)))
    (then_clause
      Then
      (rule_text
        (text the)
        (placeholder
          {
          (name cell)
          })
        (text survives to the next generation))
      (constraint
        (identifier stability)
        :
        (text_to_eol cell state unchanged))))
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
        (text a live)
        (placeholder
          {
          (name cell)
          })
        (text has)
        (placeholder
          {
          (name neighbor_count)
          })
        (text more than 3)))
    (then_clause
      Then
      (rule_text
        (text the)
        (placeholder
          {
          (name cell)
          })
        (text dies))
      (constraint
        (identifier cause)
        :
        (text_to_eol overpopulation))))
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
        (text a dead)
        (placeholder
          {
          (name cell)
          })
        (text has)
        (placeholder
          {
          (name neighbor_count)
          })
        (text of exactly 3)))
    (then_clause
      Then
      (rule_text
        (text the)
        (placeholder
          {
          (name cell)
          })
        (text becomes alive))
      (constraint
        (identifier cause)
        :
        (text_to_eol reproduction))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 3 neighbors required)))))
