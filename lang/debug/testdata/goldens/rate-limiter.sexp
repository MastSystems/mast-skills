(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol rl))
    (header_field
      (identifier title)
      :
      (text_to_eol Token bucket rate limiter))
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
      (identifier bucket)
      :
      (text_to_eol a counter of available tokens, replenished at a fixed rate))
    (define_entry
      (identifier request)
      :
      (text_to_eol an incoming API call that consumes one token))
    (define_entry
      (identifier refill_interval)
      :
      (text_to_eol the time period between token replenishments)))
  (invariant_decl
    Invariant
    (invariant_id I1)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (placeholder
        {
        (name bucket)
        })
      (text token count is never negative)))
  (invariant_decl
    Invariant
    (invariant_id I2)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (placeholder
        {
        (name bucket)
        })
      (text token count never exceeds the configured maximum)))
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
          (name bucket)
          })
        (text has at least 1 token and a)
        (placeholder
          {
          (name request)
          })
        (text arrives)))
    (when_clause
      When
      (rule_text
        (text the)
        (placeholder
          {
          (name request)
          })
        (text passes authentication)))
    (then_clause
      Then
      (rule_text
        (text allow the)
        (placeholder
          {
          (name request)
          })
        (text and decrement)
        (placeholder
          {
          (name bucket)
          })
        (text by 1))
      (constraint
        (normative MUST)
        (identifier count)
        :
        (text_to_eol exactly 1 token consumed per request))
      (constraint
        (normative SHOULD)
        (identifier timing)
        :
        (pipe_block
          | check-and-decrement is atomic using compare-and-swap
          | on the token counter))))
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
          (name bucket)
          })
        (text has 0 tokens and a)
        (placeholder
          {
          (name request)
          })
        (text arrives)))
    (then_clause
      Then
      (rule_text
        (text reject the)
        (placeholder
          {
          (name request)
          })
        (text with HTTP 429))
      (constraint
        (normative MUST)
        (identifier timing)
        :
        (text_to_eol response within 5ms))
      (constraint
        (identifier count)
        :
        (text_to_eol 0 tokens consumed))
      (constraint
        (normative MAY)
        (identifier retry)
        :
        (text_to_eol include Retry-After header with {refill_interval})))))
