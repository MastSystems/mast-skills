(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol inv))
    (header_field
      (identifier title)
      :
      (text_to_eol Golden: Invariants block, success criteria, and multi-line values))
    (header_field
      (identifier status)
      :
      (text_to_eol active))
    (header_field
      (identifier version)
      :
      (text_to_eol 1)))
  (boundary_block
    Boundary
    (boundary_entry
      (identifier in)
      :
      (text_to_eol exercising success and invariant reserved prefixes and pipe-prefixed multi-line bodies))
    (boundary_entry
      (identifier out)
      :
      (text_to_eol semantics of how criteria are satisfied)))
  (invariant_decl
    Invariant
    (invariant_id I1)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (text the parser never panics on any byte sequence)))
  (invariant_decl
    Invariant
    (invariant_id I2)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (text for every spec file F parseable by the lexer and parser,
format-of-parse-of-F equals format-of-parse-of-format-of-parse-of-F)))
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
        (text a Then clause declares a named success criterion)))
    (then_clause
      Then
      (rule_text
        (text the criterion is addressable by the linter and future inspector tooling))
      (constraint
        (dotted_key success.single_line)
        :
        (text_to_eol single-line form key : value is unchanged))
      (constraint
        (dotted_key success.multi_line)
        :
        (pipe_block
          | multi-line values preserve interior newlines verbatim and are re-emitted
          | as pipe-prefixed lines by the formatter))
      (constraint
        (dotted_key invariant.no_continuation)
        :
        (text_to_eol a line following a multi-line value is a new entry , not a continuation))
      (constraint
        (identifier rationale)
        :
        (text_to_eol keeps existing single-line constraints working alongside the new forms)))))
