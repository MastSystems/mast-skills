(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol min))
    (header_field
      (identifier title)
      :
      (text_to_eol Minimal spec))
    (header_field
      (identifier status)
      :
      (text_to_eol active))
    (header_field
      (identifier version)
      :
      (text_to_eol 1)))
  (rule
    (rule_header
      Rule
      (rule_id R1))
    (given_clause
      Given
      (rule_text
        (text a request arrives)))
    (then_clause
      Then
      (rule_text
        (text return a response)))))
