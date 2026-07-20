spec: grammar-contract
title: Grammar file as the canonical surface contract for .mspec
status: active
version: 2

uses { component:Grammar, component:LineCapTest } from grammar

Targets
  $grammar_file @file=grammar/spec.ebnf
  $grammar_test @file=grammar/tests/line_cap.rs

Depends on
  lang-sci >= 2

Define
  line_budget:
    | the hard maximum of 200 lines , including blank lines and comment lines , imposed on the {Grammar.EBNF} ; the cap was raised from 100 to 200 in version 2 to accommodate the
    | additive L6 and L5 productions while keeping all three layer grammars in one file per the shared-core architecture in lang-march
  iso_ebnf:
    | the dialect ISO 14977 Extended Backus Naur Form , in which concatenation is denoted by a comma , alternation by a vertical bar , repetition by braces , optional groups by
    | square brackets , and terminal literals by double or single quotes
  soft_keyword_correspondence:
    | the property that each named production in the {Grammar.EBNF} resolves to lexer output consisting of soft-keyword IDENT tokens and punctuation tokens rather than
    | keyword-specific token types
  constraint_key_namespace:
    | the set of identifier names permitted as the key of a constraint line ; the grammar treats this namespace as open , meaning that any identifier is syntactically valid and the
    | linter enforces semantic constraints
  reserved_prefix_namespace: the dotted constraint key prefixes success and invariant , which are reserved by the linter for success criteria and invariant criteria respectively
  grammar_line_cap:
    | the numeric bound of 200 that the {LineCapTest.grammar_line_count_under_200} compares against ; the test asserts `line_count <= 200` , so a count strictly greater than 200 is
    | a CI failure while a count exactly equal to 200 still passes ; the bound was raised from 100 to 200 in version 2 to accommodate the unified-grammar architecture from
    | lang-march
  header_field_production:
    | the unified `header_field = identifier , ":" , text_to_eol , newline ;` production in the {Grammar.EBNF} that replaces the former per-field header productions (lang_line ,
    | spec_line , status_line , version_line , extends_line) ; the `header` production is now `header = header_field , { header_field } ;` and the preamble no longer references
    | extends_line since `extends` is a {header_field}
  cites_clause_extension:
    | the four-line addition to {Grammar.EBNF} that introduces `cites_clause = indent , "Cites" , cite_entry , { "," , cite_entry } , newline ;` and `cite_entry = identifier , "."
    | , "R" , integer ;` and updates the `rule` production to optionally wrap `cites_clause` in square brackets between rule_header and given_clause ; the addition uses only
    | existing terminal types `indent` , `identifier` , `integer` , and `newline` plus literal-string terminals , consistent with {soft_keyword_correspondence}

Boundary
  in:
    | the status of grammar/spec.ebnf as the canonical surface contract , the line budget and its enforcement , the chosen EBNF dialect , the correspondence of productions to lexer
    | token types , and the documentation of constraint-key namespace rules
  out:
    | the inner shape of individual productions , the lexer implementation , the parser dispatch , and the full set of reserved-prefix semantic rules which live in lang-sci and in
    | lint/

Compliance mast-governance
  certified: yes

Invariant I1.line_count_cap [active]
  the line count of the {Grammar.EBNF} MUST be less than or equal to {grammar_line_cap}

Invariant I2.soft_keyword_tokens [active]
  every production in the {Grammar.EBNF} MUST correspond to lexer output consisting of tokens defined by the token type enum , consistent with {soft_keyword_correspondence}

Invariant I3.unified_header_field [active]
  | the {Grammar.EBNF} MUST use {header_field_production} exclusively for header metadata ; the removed per-field productions (lang_line , lang_token , spec_line , status_line ,
  | status_value , version_line , extends_line) MUST NOT be reintroduced

Rule R1 [active $grammar_file]
  Given any contributor modifies the surface syntax accepted by any of the three file kinds (`.mspec` , `.march` , or `.mtypes`)
  Then the {Grammar.EBNF} MUST be updated in the same change to reflect the new or changed production
    MUST canonical_source: the {Grammar.EBNF} is the canonical source of truth for the surface syntax of every file kind in the corpus
    MUST drift_prevention: a change to the lexer or parser that affects surface syntax without a matching update to the {Grammar.EBNF} is treated as a missed requirement

Rule R2 [active $grammar_test]
  Given the {LineCapTest.grammar_line_count_under_200} runs during cargo test
  Then the test MUST fail when the line count of the {Grammar.EBNF} is strictly greater than {grammar_line_cap}
    MUST enforcement: the {line_budget} is enforced by CI via the {LineCapTest.grammar_line_count_under_200}
    MUST assertion_shape: the test uses `assert!(line_count <= 200)` so the boundary value 200 is accepted ; only counts in the strict-greater-than-200 region fail
    MUST count_method: the test counts lines via `mast_grammar::EBNF.lines().count()` , which yields the number of `\n`-delimited lines in the embedded grammar string

Rule R3 [active $grammar_file]
  Given the dialect choice for the {Grammar.EBNF}
  Then the file MUST follow {iso_ebnf} , using comma for concatenation , vertical bar for alternation , square brackets for optional , and braces for repetition
    MUST header_comment: the opening comment lines of the file declare the dialect and the line-budget constraint
    MUST consistency: mixing alternative EBNF dialects inside the same file is a violation of this rule

Rule R4 [active $grammar_file]
  Given a production in the {Grammar.EBNF} that mentions an identifier , indent , or punctuation terminal
  Then the terminal MUST match exactly one token category produced by the lexer and documented on the token type enum
    MUST indent_token: the grammar terminal named indent represents the INDENT token and equals two spaces at column 1 per pair
    MUST ident_token: the grammar terminal named identifier represents the IDENT token
    MUST newline_token: the grammar terminal named newline represents the NEWLINE token
    MUST no_keyword_tokens: no production introduces a keyword-specific terminal because {soft_keyword_correspondence} requires all words to remain IDENT at the token layer

Rule R5 [active $grammar_file]
  Given the {Grammar.EBNF} documents constraint keys
  Then
    | the {constraint_key_namespace} MUST be declared open and the {reserved_prefix_namespace} MUST be named explicitly in a comment so readers know that success and invariant are
    | enforced by the linter rather than the grammar
    MUST reserved_comment: an inline comment on the dotted_key production notes that success and invariant prefixes are reserved by the linter
    MUST open_namespace: any identifier is syntactically valid as a constraint key ; semantic restrictions live in the linter

Rule R6 [retired]
  Given the mast/2 grammar is extended to support rule-to-rule citations
  Then
    | {Grammar.EBNF} MUST declare the {cites_clause_extension} and the net line count of {Grammar.EBNF} after the additions MUST NOT exceed the prior 100-line cap that was in force
    | in version 1
    MUST productions:
      | {Grammar.EBNF} declares both `cites_clause` and `cite_entry` productions and wraps `cites_clause` in optional brackets within the `rule` production between rule_header and
      | given_clause
    MUST budget:
      | the four lines added by {cites_clause_extension} bring the total to at most 92 lines which was strictly less than the prior 100-line cap before this spec's version 2 raised
      | the cap to 200 per {grammar_line_cap}
    MUST no_lexer_change:
      | the new productions use only existing terminal types so the lexer requires no modification ; `Cites` tokenizes as an IDENT via the existing soft-keyword path consistent
      | with {soft_keyword_correspondence}
