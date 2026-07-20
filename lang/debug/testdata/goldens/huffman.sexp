(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol huffman))
    (header_field
      (identifier title)
      :
      (text_to_eol Huffman encoding and decoding))
    (header_field
      (identifier status)
      :
      (text_to_eol active))
    (header_field
      (identifier version)
      :
      (text_to_eol 2)))
  (references_block
    References
    (ref_entry
      $
      (identifier freq_table)
      (file_ref @file=src/encoding/frequency.go#FrequencyTable))
    (ref_entry
      $
      (identifier bitstream)
      (file_ref @file=src/encoding/bitstream.go#BitStream)))
  (targets_block
    Targets
    (ref_entry
      $
      (identifier encoder)
      (file_ref @file=src/encoding/huffman.go#Encode))
    (ref_entry
      $
      (identifier tree_builder)
      (file_ref @file=src/encoding/tree.go#BuildTree)))
  (depends_block
    Depends
    on
    (dependency
      (identifier io)
      (version_constraint
        >=
        (integer 1))))
  (define_block
    Define
    (define_entry
      (identifier frequency_table)
      :
      (text_to_eol a table mapping each symbol to its occurrence count))
    (define_entry
      (identifier tree)
      :
      (text_to_eol a binary tree where leaves represent symbols and paths represent codes))
    (define_entry
      (identifier code_table)
      :
      (text_to_eol a mapping from each symbol to its variable-length bit string))
    (define_entry
      (identifier symbol)
      :
      (text_to_eol a byte value appearing in the input stream))
    (define_entry
      (identifier prefix_property)
      :
      (text_to_eol no code is a prefix of any other code))
    (define_entry
      (identifier encoded_output)
      :
      (text_to_eol the compressed bitstream produced by encoding))
    (define_entry
      (identifier decoded_output)
      :
      (text_to_eol the original byte sequence reconstructed from the bitstream))
    (define_entry
      (identifier eof_marker)
      :
      (text_to_eol a special symbol appended to signal end of encoded data)))
  (boundary_block
    Boundary
    (boundary_entry
      (identifier in)
      :
      (text_to_eol byte streams and symbol frequency analysis))
    (boundary_entry
      (identifier out)
      :
      (text_to_eol file I/O and stream transport)))
  (rule
    (rule_header
      Rule
      (rule_id R1)
      (status_chip
        [
        (rule_status active)
        $
        (identifier encoder)
        ]))
    (given_clause
      Given
      (rule_text
        (text input bytes are provided for encoding)))
    (then_clause
      Then
      (rule_text
        (text build a)
        (placeholder
          {
          (name frequency_table)
          })
        (text and construct the Huffman)
        (placeholder
          {
          (name tree)
          }))
      (constraint
        (identifier ordering)
        :
        (text_to_eol lower frequency nodes are combined first))
      (constraint
        (identifier tie-breaking)
        :
        (text_to_eol left child has lower frequency))))
  (rule
    (rule_header
      Rule
      (rule_id R2)
      (status_chip
        [
        (rule_status active)
        $
        (identifier tree_builder)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name tree)
          })
        (text is constructed)))
    (then_clause
      Then
      (rule_text
        (text derive the)
        (placeholder
          {
          (name code_table)
          })
        (text preserving the)
        (placeholder
          {
          (name prefix_property)
          }))
      (constraint
        (identifier uniqueness)
        :
        (text_to_eol every {symbol} maps to exactly one code))
      (constraint
        (identifier optimality)
        :
        (text_to_eol more frequent symbols get shorter codes))))
  (rule
    (rule_header
      Rule
      (rule_id R3)
      (status_chip
        [
        (rule_status active)
        $
        (identifier encoder)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name encoded_output)
          })
        (text and the)
        (placeholder
          {
          (name tree)
          })
        (text are provided for decoding)))
    (then_clause
      Then
      (rule_text
        (text produce)
        (placeholder
          {
          (name decoded_output)
          })
        (text matching the original input byte-for-byte))
      (constraint
        (identifier correctness)
        :
        (text_to_eol round-trip encode then decode yields identical bytes))
      (constraint
        (identifier termination)
        :
        (text_to_eol stop at {eof_marker})))))
