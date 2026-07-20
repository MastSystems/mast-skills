spec: lang-lexer
title: Lexer tokenization contract and soft-keyword strategy
status: active
version: 2

uses { component:Lexer } from lang

Targets
  $lexer_new @file=lang/lexer/src/lib.rs#new
  $lexer_next @file=lang/lexer/src/lib.rs#next_token

Depends on
  lang-token >= 1

Define
  soft_keyword:
    | every bare word in the input , including words that carry syntactic meaning to the parser such as Given , Then , References , Define , Rule , and mast , emits an IDENT token
    | rather than a keyword-specific token type
  indent_pair: a sequence of exactly two leading spaces at column 1 that produces one INDENT token whose Literal is those two spaces and whose Col is the column of the first space
  pending_buffer:
    | the internal slice used to hold subsequent INDENT tokens emitted for one content line so that N indent pairs surface as N separate INDENT tokens across successive calls to
    | {Lexer.next_token}
  blank_line:
    | a line at column 1 that is either an immediate line feed or consists only of spaces followed by a line feed or end of input ; these lines produce no NEWLINE token and no
    | INDENT tokens
  bom_prefix: a UTF-8 byte order mark appearing as the first character of the input , which the lexer must not surface as any token before regular tokenization begins
  file_ref_literal:
    | a sequence that begins with the four characters @file= and continues until whitespace , stored whole in the Literal field of a FILE_REF token without internal splitting
  quoted_string:
    | a double-quoted run of characters from the opening double quote to the matching closing double quote on the same line , whose interior content populates the Literal of a
    | STRING token
  unterminated_string: a double-quoted run that reaches line feed or end of input before a closing quote , surfaced as an ILLEGAL token
  lang_slash_absorption:
    | the rule that converts a word starting with letters followed by a slash and digits , such as mast/2 , into a single IDENT token whose Literal includes the slash and digits
  gte_sequence: the two adjacent characters > followed by = that combine into a single GTE token
  arrow_sequence:
    | the two adjacent characters - followed by > that combine into a single ARROW token ; this token is used by the L6 .march syntax for directed edges between components per
    | lang-march
  arrow_precedence:
    | the rule that ARROW is matched before identifier extension on a longest-match basis ; when the lexer is extending an identifier and the next character is - , the lexer peeks
    | the character after the - and , if it is > , terminates the identifier without absorbing the - and emits ARROW instead
  dollar_char: a single $ character that emits a DOLLAR token used for code anchor declarations and references
  colon_char:
    | a single : character that emits a COLON token separating keys from values in header fields (spec: , title: , status: , version: , extends: , the optional lang: , and any
    | extension field per custom-headers) , in block entries , and in constraints
  brace_chars: the single characters { and } that emit LBRACE and RBRACE tokens bounding a placeholder
  bracket_chars: the single characters [ and ] that emit LBRACKET and RBRACKET tokens bounding a status chip
  integer_digits: a run of one or more decimal digits that emits a single INTEGER token whose Literal holds the digits verbatim
  standalone_dot: a single period character not adjacent to any other production , which emits an ILLEGAL token because there is no DOT token type

Boundary
  in:
    | tokenization behavior of single-character punctuation , double-quoted strings , integers , file references , the soft-keyword strategy , indentation , blank-line handling ,
    | BOM absorption , the mast-slash identifier special case , and the two-character ARROW token per {arrow_sequence} and {arrow_precedence}
  out:
    | the pipe-block grammar semantics and anchor+1 depth law (owned by lang-sci R2 and R10) and dotted identifier absorption (lang-sci R1) , parser-level keyword resolution , and
    | AST population

Compliance mast-governance
  certified: yes

Invariant I1.no_keyword_tokens [active]
  no call to {Lexer.next_token} MUST return a Token whose Type corresponds to a spec keyword such as Given or Then

Invariant I2.one_based_positions [active]
  every token returned by the lexer MUST carry 1-based Line and Col values

Rule R1 [active $lexer_new]
  Given a caller invokes {Lexer.new} with an ASCII-verified input buffer (`&AsciiBuffer` per corpus-encoding)
  Then the returned Lexer MUST be positioned at line 1 column 1 with no pending tokens buffered
    MUST initial_state: the first call to {Lexer.next_token} on the returned Lexer reports the first non-blank construct in the input

Rule R2 [active $lexer_next]
  Given the input contains a bare word that matches the identifier grammar rule
  Then {Lexer.next_token} MUST emit an IDENT token whose Literal is the exact word
    MUST soft_keyword_rule: {soft_keyword} is the only strategy used for every word in the input
    MUST no_keyword_types: no call path in the lexer emits a keyword-specific Type value

Rule R3 [active $lexer_next]
  Given the first character of a line at column 1 is a space and the next character is also a space
  Then
    | {Lexer.next_token} MUST count every contiguous leading space , divide by two to determine the indent count , advance past all counted spaces , and surface one INDENT token
    | per {indent_pair}
    MUST buffering: the first INDENT is returned immediately and the remaining INDENT tokens are stored in {pending_buffer} for subsequent calls
    MUST position: the i-th INDENT emitted for a line carries Col equal to 1 plus i times 2 where i starts at 0
    MUST literal: each INDENT Literal is exactly two spaces

Rule R4 [active $lexer_next]
  Given the input would begin with a {bom_prefix} whose bytes are non-ASCII and therefore rejected by the ASCII-verified buffer per corpus-encoding I1 before the lexer runs
  Then the lexer MUST rely on that ASCII-only buffer gate and MUST NOT carry any BOM-absorption path of its own ; BOM handling is owned by corpus-encoding , not the lexer
    MUST no_bom_path: no call path in {Lexer.next_token} inspects , consumes , or skips a {bom_prefix} ; the obsolete BOM-absorption behavior is removed

Rule R5 [active $lexer_next]
  Given the next construct at column 1 is a {blank_line}
  Then the lexer MUST produce neither a NEWLINE token nor any INDENT tokens for that line and MUST resume at the following line
    MUST whitespace_only: a line containing only spaces followed by line feed or end of input is treated the same as an empty line
    MUST consecutive: two or more consecutive blank lines collapse to no tokens

Rule R6 [active $lexer_next]
  Given the input contains a {file_ref_literal}
  Then {Lexer.next_token} MUST emit a single FILE_REF token whose Literal is the whole literal up to the next whitespace character
    MUST atomicity: the path segment , the optional fragment introduced by # or : , and the anchor name are captured inside one Literal
    MUST termination: whitespace ends the file reference , and a following newline is surfaced as a separate NEWLINE token

Rule R7 [active $lexer_next]
  Given the input contains a {quoted_string}
  Then {Lexer.next_token} MUST emit a STRING token whose Literal holds the interior characters without the surrounding double quotes
    MUST no_escapes: the lexer performs no escape processing inside single-quoted or double-quoted strings at this layer
    MUST unterminated: an {unterminated_string} emits an ILLEGAL token and the lexer resumes at the next line

Rule R8 [active $lexer_next]
  Given the input contains {integer_digits}
  Then {Lexer.next_token} MUST emit an INTEGER token whose Literal is the run of digits
    MUST no_sign: leading + or - is not part of the INTEGER production and is treated separately

Rule R9 [active $lexer_next]
  Given the input contains the {gte_sequence}
  Then {Lexer.next_token} MUST emit a single GTE token covering both characters
    MUST atomic: a > character not followed by = is not part of any lexer production and surfaces as ILLEGAL

Rule R10 [active $lexer_next]
  Given the input contains a {dollar_char} , a {colon_char} , a character in {brace_chars} , or a character in {bracket_chars}
  Then {Lexer.next_token} MUST emit exactly one token whose Type matches that character
    MUST one_char_one_token: each such character produces exactly one token and consumes exactly one input rune

Rule R11 [active $lexer_next]
  Given a bare word begins with a letter and is immediately followed by a slash and one or more digits
  Then {Lexer.next_token} MUST apply {lang_slash_absorption} and emit one IDENT token whose Literal includes the letters , the slash , and the digits
    MUST digit_gated: the slash is absorbed only when the character immediately after it is a decimal digit
    MUST no_digit_no_absorb: a slash not followed by a digit is not absorbed into the IDENT and is not part of any other lexer production

Rule R12 [active $lexer_next]
  Given the next input character is a {standalone_dot}
  Then {Lexer.next_token} MUST emit an ILLEGAL token
    MUST no_dot_type: there is no DOT value in the token type enum
    MUST dotted_identifier_exception: interior dots inside an identifier are handled under the dotted-identifier rule of lang-sci and do not apply here

Rule R13 [active $lexer_next]
  Given the input has been fully consumed
  Then every subsequent call to {Lexer.next_token} MUST return an EOF token
    MUST idempotent: repeated EOF returns carry the same Line and Col values

Rule R14 [active $lexer_next]
  Given the input contains the {arrow_sequence}
  Then {Lexer.next_token} MUST emit a single ARROW token covering both characters per {arrow_precedence}
    MUST atomic: the - and > are emitted as one ARROW token , not as a - token followed by a > token
    MUST precedence_over_identifier:
      | when extending an identifier and the next character is - , the lexer peeks the character after the - ; if it is > , the identifier terminates without absorbing the - and
      | ARROW is emitted instead
    MUST nonbreaking_for_mspec:
      | `.mspec` source files do not contain the two-character sequence `->` in any normative production , so this rule is non-breaking for mspec lexing ; lang-march R8
      | nonbreaking_for_mspec invariant is the source-of-truth for this property

Rule R15 [active $lexer_next]
  Cites lang-sci.R10
  Given the lexer encounters a run of `| body` pipe lines following a key
  Then the lexer MUST tokenize the run as a single PIPE_STRING token
    MUST framing_strip: the `| ` prefix (pipe plus exactly one space) is stripped symmetrically from each line before joining; a bare `|` contributes an empty body line
    MUST bodies_joined: body strings are joined with `\n` and emitted as one PIPE_STRING token whose literal is the joined body
    MUST single_buffer: the entire pipe block is accumulated into a single buffer before the token is emitted; intermediate partial tokens MUST NOT be surfaced
    MUST wrong_depth_rejected:
      | the opener's indent is the anchor; a `|` line inside the block at any other depth is rejected with an error per the anchor+1 law in lang-sci R10 -- rogue pipe lines are
      | never silently absorbed as continuations
