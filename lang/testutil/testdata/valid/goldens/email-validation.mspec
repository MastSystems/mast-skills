lang: mast/2
spec: email
title: Email address validation rules
status: active
version: 2

Targets
  $impl @file=main.go

Exports
  validation_result
  input_address

Define
  local_part:
    | the portion of the email address before the @ symbol
    | limited to 64 bytes per RFC 5321
  domain_part:
    | the portion of the email address after the @ symbol
    | consisting of dot-separated labels
  at_symbol: the @ character separating local and domain parts
  label: a single segment of the domain between dots
  tld: the top-level domain, the rightmost label in the domain
  display_name: an optional human-readable name preceding the address
  quoted_string: a local part enclosed in double quotes allowing special characters
  input_address: the raw string provided for validation
  validation_result: a structured pass/fail with error code and position

Rule R1 [active $impl]
  Given {input_address} is missing the {at_symbol}
  Then return {validation_result} with error code MISSING_AT
    count: exactly 1 at symbol required
    position: report character index of expected at symbol
    severity: reject
    format: no whitespace around the at symbol
    encoding: input must be UTF-8

Rule R2 [active $impl]
  Given {local_part} exceeds 64 characters
  Then return {validation_result} with error code LOCAL_TOO_LONG
    limit: 64 bytes maximum per RFC 5321
    count: measured before any encoding
    severity: reject
    format: byte length, not character length
    encoding: UTF-8 bytes counted

Rule R3 [active $impl]
  Given {domain_part} contains a {label} that exceeds 63 characters
  Then return {validation_result} with error code LABEL_TOO_LONG
    limit: 63 bytes maximum per RFC 1035
    count: each label checked independently
    severity: reject
    format: labels separated by dots
    encoding: punycode-encoded length measured

Rule R4 [active $impl]
  Given {domain_part} has a valid {tld}
  Then accept the {domain_part} as structurally valid
    validation: tld must be at least 2 characters
    format: case-insensitive comparison
    count: exactly 1 tld per address
    registry: IANA registered tlds only
    severity: accept

Rule R5 [active $impl]
  Given {local_part} is a {quoted_string}
  Then allow special characters inside the quotes
    format: must start and end with double quote
    escaping: backslash escapes double quote and backslash
    count: at most 1 quoted string per local part
    severity: accept
    length: total including quotes must not exceed 64 characters
