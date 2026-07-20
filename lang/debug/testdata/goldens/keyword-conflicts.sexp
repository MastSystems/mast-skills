(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol api))
    (header_field
      (identifier title)
      :
      (text_to_eol REST API request lifecycle))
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
      (identifier handler)
      (file_ref @file=src/api/handler.go#Handler))
    (ref_entry
      $
      (identifier router)
      (file_ref @file=src/api/router.go#Route)))
  (define_block
    Define
    (define_entry
      (identifier status)
      :
      (text_to_eol the HTTP response status code returned to the client))
    (define_entry
      (identifier version)
      :
      (text_to_eol the API version extracted from the Accept header))
    (define_entry
      (identifier in)
      :
      (text_to_eol the deserialized request body after validation))
    (define_entry
      (identifier open)
      :
      (text_to_eol whether the connection remains open for keep-alive)))
  (boundary_block
    Boundary
    (boundary_entry
      (identifier in)
      :
      (text_to_eol HTTP request parsing and response serialization))
    (boundary_entry
      (identifier out)
      :
      (text_to_eol database queries and downstream service calls)))
  (rule
    (rule_header
      Rule
      (rule_id R1)
      (status_chip
        [
        (rule_status active)
        $
        (identifier handler)
        ]))
    (given_clause
      Given
      (rule_text
        (text a client sends a request with)
        (placeholder
          {
          (name version)
          })
        (text in the Accept header)))
    (then_clause
      Then
      (rule_text
        (text route to the matching API version handler))
      (constraint
        (identifier version)
        :
        (text_to_eol exactly one handler per API version))
      (constraint
        (identifier status)
        :
        (text_to_eol 404 if no handler matches the requested version))))
  (rule
    (rule_header
      Rule
      (rule_id R2)
      (status_chip
        [
        (rule_status active)
        $
        (identifier router)
        ]))
    (given_clause
      Given
      (rule_text
        (text the handler produces a response and the connection is)
        (placeholder
          {
          (name open)
          })))
    (then_clause
      Then
      (rule_text
        (text serialize the response with the correct)
        (placeholder
          {
          (name status)
          }))
      (constraint
        (identifier status)
        :
        (text_to_eol must be a valid HTTP status code))
      (open_marker
        open
        :
        (text_to_eol should we support streaming responses on open connections?))))
  (rule
    (rule_header
      Rule
      (rule_id R3)
      (status_chip
        [
        (rule_status active)
        $
        (identifier handler)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name in)
          })
        (text fails schema validation)))
    (then_clause
      Then
      (rule_text
        (text reject with)
        (placeholder
          {
          (name status)
          })
        (text 400 and include field-level errors))
      (constraint
        (identifier count)
        :
        (text_to_eol exactly 1 error entry per invalid field))
      (constraint
        (identifier format)
        :
        (text_to_eol JSON object with Boundary-like structure for nested errors)))))
