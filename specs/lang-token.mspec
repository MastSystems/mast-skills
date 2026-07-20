spec: lang-token
title: Token type enum and Token struct contract
status: active
version: 2

uses { component:Token } from lang

Targets
  $token_type @file=lang/token/src/lib.rs#Type
  $token_struct @file=lang/token/src/lib.rs#Token
  $type_string @file=lang/token/src/lib.rs

Define
  illegal_token: the Type value emitted when the lexer encounters a byte sequence that does not match any other token production; a lone period is one example
  eof_token: the Type value emitted once when the lexer has consumed all input; the parser uses it to terminate the token loop
  newline_token: the Type value emitted for a single line feed character, produced at end of content lines but suppressed for blank and whitespace-only lines
  ident_token: the Type value emitted for every bare word including keywords, Define names, constraint keys, status values, and the lang identifier mast/N
  string_token:
    | the Type value emitted for a double-quoted sequence whose Literal holds the interior content without surrounding quotes ; double-quoted headers are no longer in the surface
    | syntax after the unified {header_field} migration per custom-headers , but the STRING token is still produced for any double-quoted literal inside a rule or block value
  pipe_string_token:
    | the Type value emitted for a pipe-prefixed multi-line value whose Literal holds the raw interior body (the "| " framing stripped from each line) with interior newlines
    | preserved
  integer_token: the Type value emitted for a decimal integer whose Literal holds the digits verbatim
  file_ref_token: the Type value emitted for a reference literal beginning with @file= and continuing up to whitespace, held in Literal as a single atomic value
  lbrace_token: the Type value emitted for a single open curly brace used to open placeholder interpolation
  rbrace_token: the Type value emitted for a single close curly brace used to close placeholder interpolation
  lbracket_token: the Type value emitted for a single open square bracket used to open a rule status chip
  rbracket_token: the Type value emitted for a single close square bracket used to close a rule status chip
  colon_token:
    | the Type value emitted for a single colon separating a key from a value ; the COLON token now appears at three layers of the grammar: between the identifier key and the text
    | value of every {header_field} at the top of a spec (spec: , title: , status: , version: , extends: , the optional lang: , and any extension field per custom-headers) ,
    | between the direction or term and value on block entries , and between a constraint key and its value
  gte_token: the Type value emitted for the two-character sequence >= used in version constraints
  dollar_token: the Type value emitted for a single dollar sign used to declare or reference a code anchor name
  arrow_token:
    | the Type value emitted for the two-character sequence `->` used by L6 `.march` edge declarations per lang-march and lang-lexer R14 ; added in v2 and enumerated by R1
    | alongside the original v1 token set
  indent_token:
    | the Type value emitted once per pair of leading spaces at the start of a content line, with Literal set to exactly two spaces and Col set to the column of the first space of
    | that pair
  literal_field:
    | the string field named Literal on {Token.Token} holding the verbatim surface text for IDENT, INTEGER, STRING, PIPE_STRING, FILE_REF, INDENT, NEWLINE, and the empty string for
    | EOF
  line_field: the integer field named Line on {Token.Token} recording the 1-based line number where the token begins
  col_field: the integer field named Col on {Token.Token} recording the 1-based column number where the token begins
  type_string_method: the String method on {Token.Type} returning the human-readable type name such as IDENT or FILE_REF, returning UNKNOWN for an out-of-range value

Boundary
  in: the set of exported Token type names , their meanings , their producer expectations , and the four Token struct fields with their position conventions
  out: lexer implementation details such as buffering strategy , parser consumption order , soft-keyword resolution , and formatter round-trip behavior

Compliance mast-governance
  certified: yes

Invariant I1.closed_token_set [active]
  every value produced by the lexer MUST have a {Token.Type} defined in this spec (or the additive ARROW variant introduced by lang-lexer R14) ; no other value is valid

Invariant I2.line_min_one [active]
  the {line_field} on every emitted Token MUST be greater than or equal to 1

Invariant I3.col_min_one [active]
  the {col_field} on every emitted Token MUST be greater than or equal to 1

Rule R1 [active $token_type]
  Given a {Token.Type} enum value is referenced by the lexer or the parser
  Then
    | the value MUST be one of {illegal_token}, {eof_token}, {newline_token}, {ident_token}, {string_token}, {pipe_string_token}, {integer_token}, {file_ref_token}, {lbrace_token},
    | {rbrace_token}, {lbracket_token}, {rbracket_token}, {colon_token}, {gte_token}, {dollar_token}, {indent_token}, or {arrow_token}
    MUST closed_set: adding a new Type value requires updating this spec and its version before merging
    MUST no_keyword_types: no Type value corresponds to a keyword such as Given, Then, References, or Rule; keywords are resolved by matching on the IDENT Literal
    MUST arrow_additive:
      | {arrow_token} is the v2 additive extension contributed by lang-lexer R14 for the `->` operator in L6 `.march` edge declarations ; it does NOT change any pre-existing
      | variant

Rule R2 [active $token_struct]
  Given the lexer produces a Token for consumption by the parser
  Then every emitted value MUST be a {Token.Token} with the four fields Type, {literal_field}, {line_field}, {col_field} populated
    MUST literal_empty_for_eof: Literal is the empty string when Type is {eof_token}
    MUST literal_newline_for_newline: Literal is the single character line feed when Type is {newline_token}
    MUST literal_indent_shape: Literal is exactly two spaces when Type is {indent_token}
    MUST literal_file_ref_shape: Literal begins with the four characters @file= when Type is {file_ref_token}
    MUST literal_string_shape: Literal holds interior content without the surrounding double quotes when Type is {string_token}
    MUST literal_pipe_string_shape: Literal holds the verbatim interior body with newlines preserved when Type is {pipe_string_token}
    MUST literal_arrow_shape: Literal is exactly the two characters `->` when Type is {arrow_token}

Rule R3 [active $token_struct]
  Given the parser receives a Token from the lexer
  Then the {line_field} and {col_field} values MUST use a 1-based convention where the first character of the input sits at line 1 column 1
    MUST one_based_line: the first content line has {line_field} equal to 1
    MUST one_based_col: the first character of a line has {col_field} equal to 1

Rule R4 [active $type_string]
  Given a Type value is passed to the {type_string_method}
  Then the method MUST return the human-readable name matching the token type constant
    MUST exact_name: the returned name matches the identifier used in the source constant declaration such as IDENT or FILE_REF
    MUST unknown_fallback: a Type value outside the declared range or without a registered name returns the string UNKNOWN
