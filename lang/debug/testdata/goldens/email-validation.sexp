(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol email))
    (header_field
      (identifier title)
      :
      (text_to_eol Email address validation rules))
    (header_field
      (identifier status)
      :
      (text_to_eol active))
    (header_field
      (identifier version)
      :
      (text_to_eol 2)))
  (targets_block
    Targets
    (ref_entry
      $
      (identifier impl)
      (file_ref @file=main.go)))
  (exports_block
    Exports
    (identifier validation_result)
    (identifier input_address))
  (define_block
    Define
    (define_entry
      (identifier local_part)
      :
      (text_to_eol the portion of the email address before the @ symbol
limited to 64 bytes per RFC 5321))
    (define_entry
      (identifier domain_part)
      :
      (text_to_eol the portion of the email address after the @ symbol
consisting of dot-separated labels))
    (define_entry
      (identifier at_symbol)
      :
      (text_to_eol the @ character separating local and domain parts))
    (define_entry
      (identifier label)
      :
      (text_to_eol a single segment of the domain between dots))
    (define_entry
      (identifier tld)
      :
      (text_to_eol the top-level domain, the rightmost label in the domain))
    (define_entry
      (identifier display_name)
      :
      (text_to_eol an optional human-readable name preceding the address))
    (define_entry
      (identifier quoted_string)
      :
      (text_to_eol a local part enclosed in double quotes allowing special characters))
    (define_entry
      (identifier input_address)
      :
      (text_to_eol the raw string provided for validation))
    (define_entry
      (identifier validation_result)
      :
      (text_to_eol a structured pass/fail with error code and position)))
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
          (name input_address)
          })
        (text is missing the)
        (placeholder
          {
          (name at_symbol)
          })))
    (then_clause
      Then
      (rule_text
        (text return)
        (placeholder
          {
          (name validation_result)
          })
        (text with error code MISSING_AT))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 1 at symbol required))
      (constraint
        (identifier position)
        :
        (text_to_eol report character index of expected at symbol))
      (constraint
        (identifier severity)
        :
        (text_to_eol reject))
      (constraint
        (identifier format)
        :
        (text_to_eol no whitespace around the at symbol))
      (constraint
        (identifier encoding)
        :
        (text_to_eol input must be UTF-8))))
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
          (name local_part)
          })
        (text exceeds 64 characters)))
    (then_clause
      Then
      (rule_text
        (text return)
        (placeholder
          {
          (name validation_result)
          })
        (text with error code LOCAL_TOO_LONG))
      (constraint
        (identifier limit)
        :
        (text_to_eol 64 bytes maximum per RFC 5321))
      (constraint
        (identifier count)
        :
        (text_to_eol measured before any encoding))
      (constraint
        (identifier severity)
        :
        (text_to_eol reject))
      (constraint
        (identifier format)
        :
        (text_to_eol byte length, not character length))
      (constraint
        (identifier encoding)
        :
        (text_to_eol UTF-8 bytes counted))))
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
          (name domain_part)
          })
        (text contains a)
        (placeholder
          {
          (name label)
          })
        (text that exceeds 63 characters)))
    (then_clause
      Then
      (rule_text
        (text return)
        (placeholder
          {
          (name validation_result)
          })
        (text with error code LABEL_TOO_LONG))
      (constraint
        (identifier limit)
        :
        (text_to_eol 63 bytes maximum per RFC 1035))
      (constraint
        (identifier count)
        :
        (text_to_eol each label checked independently))
      (constraint
        (identifier severity)
        :
        (text_to_eol reject))
      (constraint
        (identifier format)
        :
        (text_to_eol labels separated by dots))
      (constraint
        (identifier encoding)
        :
        (text_to_eol punycode-encoded length measured))))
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
          (name domain_part)
          })
        (text has a valid)
        (placeholder
          {
          (name tld)
          })))
    (then_clause
      Then
      (rule_text
        (text accept the)
        (placeholder
          {
          (name domain_part)
          })
        (text as structurally valid))
      (constraint
        (identifier validation)
        :
        (text_to_eol tld must be at least 2 characters))
      (constraint
        (identifier format)
        :
        (text_to_eol case-insensitive comparison))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 1 tld per address))
      (constraint
        (identifier registry)
        :
        (text_to_eol IANA registered tlds only))
      (constraint
        (identifier severity)
        :
        (text_to_eol accept))))
  (rule
    (rule_header
      Rule
      (rule_id R5)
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
          (name local_part)
          })
        (text is a)
        (placeholder
          {
          (name quoted_string)
          })))
    (then_clause
      Then
      (rule_text
        (text allow special characters inside the quotes))
      (constraint
        (identifier format)
        :
        (text_to_eol must start and end with double quote))
      (constraint
        (identifier escaping)
        :
        (text_to_eol backslash escapes double quote and backslash))
      (constraint
        (identifier count)
        :
        (text_to_eol at most 1 quoted string per local part))
      (constraint
        (identifier severity)
        :
        (text_to_eol accept))
      (constraint
        (identifier length)
        :
        (text_to_eol total including quotes must not exceed 64 characters)))))
