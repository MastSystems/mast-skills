(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol md))
    (header_field
      (identifier title)
      :
      (text_to_eol Markdown to HTML conversion))
    (header_field
      (identifier status)
      :
      (text_to_eol retired))
    (header_field
      (identifier version)
      :
      (text_to_eol 5)))
  (define_block
    Define
    (define_entry
      (identifier input_document)
      :
      (text_to_eol a UTF-8 string containing CommonMark markdown))
    (define_entry
      (identifier output_document)
      :
      (text_to_eol a UTF-8 string containing valid HTML5))
    (define_entry
      (identifier block_element)
      :
      (text_to_eol a paragraph, heading, list, code block, or blockquote))
    (define_entry
      (identifier inline_element)
      :
      (text_to_eol emphasis, strong, code span, link, or image)))
  (rule
    (rule_header
      Rule
      (rule_id R1)
      (status_chip
        [
        (rule_status retired)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name input_document)
          })
        (text contains a heading line starting with 1-6 hash characters)))
    (then_clause
      Then
      (rule_text
        (text emit the corresponding h1-h6 HTML tag in)
        (placeholder
          {
          (name output_document)
          }))
      (constraint
        (identifier level)
        :
        (text_to_eol number of leading hashes determines heading level))))
  (rule
    (rule_header
      Rule
      (rule_id R2)
      (status_chip
        [
        (rule_status retired)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name input_document)
          })
        (text contains a blank-line-separated paragraph)))
    (then_clause
      Then
      (rule_text
        (text wrap the text in a p tag in)
        (placeholder
          {
          (name output_document)
          }))
      (constraint
        (identifier whitespace)
        :
        (text_to_eol collapse internal whitespace to single spaces))))
  (rule
    (rule_header
      Rule
      (rule_id R3)
      (status_chip
        [
        (rule_status retired)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name input_document)
          })
        (text contains a fenced code block)))
    (then_clause
      Then
      (rule_text
        (text emit a pre and code tag pair in)
        (placeholder
          {
          (name output_document)
          }))
      (constraint
        (identifier language)
        :
        (text_to_eol if info string present, add class attribute))
      (constraint
        (identifier escaping)
        :
        (text_to_eol HTML-escape all content inside the code block))))
  (rule
    (rule_header
      Rule
      (rule_id R4)
      (status_chip
        [
        (rule_status retired)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name input_document)
          })
        (text contains an unordered list)))
    (then_clause
      Then
      (rule_text
        (text emit a ul with li children in)
        (placeholder
          {
          (name output_document)
          }))
      (constraint
        (identifier nesting)
        :
        (text_to_eol nested lists produce nested ul elements))
      (constraint
        (identifier marker)
        :
        (text_to_eol dash, plus, or asterisk accepted))))
  (rule
    (rule_header
      Rule
      (rule_id R5)
      (status_chip
        [
        (rule_status retired)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name input_document)
          })
        (text contains an ordered list)))
    (then_clause
      Then
      (rule_text
        (text emit an ol with li children in)
        (placeholder
          {
          (name output_document)
          }))
      (constraint
        (identifier start)
        :
        (text_to_eol use the first item number as the start attribute))))
  (rule
    (rule_header
      Rule
      (rule_id R6)
      (status_chip
        [
        (rule_status retired)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name input_document)
          })
        (text contains)
        (placeholder
          {
          (name inline_element)
          })
        (text markers)))
    (then_clause
      Then
      (rule_text
        (text apply the corresponding HTML tags))
      (constraint
        (identifier precedence)
        :
        (text_to_eol code spans processed before emphasis))))
  (rule
    (rule_header
      Rule
      (rule_id R7)
      (status_chip
        [
        (rule_status retired)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name input_document)
          })
        (text contains a link)))
    (then_clause
      Then
      (rule_text
        (text emit an anchor tag with href in)
        (placeholder
          {
          (name output_document)
          }))
      (constraint
        (identifier sanitization)
        :
        (text_to_eol reject javascript: URLs))))
  (rule
    (rule_header
      Rule
      (rule_id R8)
      (status_chip
        [
        (rule_status retired)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name input_document)
          })
        (text contains an image)))
    (then_clause
      Then
      (rule_text
        (text emit an img tag with src and alt in)
        (placeholder
          {
          (name output_document)
          }))
      (constraint
        (identifier alt)
        :
        (text_to_eol use the bracket text as alt attribute)))))
