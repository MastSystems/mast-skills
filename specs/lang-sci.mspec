spec: lang-sci
title: Language augmentation: success criteria, invariants, and multi-line constraint values
status: active
version: 4

uses { component:Token, component:Lexer, component:Ast, component:Parser, component:Format } from lang
uses { component:PerFileLint } from lint
uses { component:Grammar } from grammar

Targets
  $lexer @file=lang/lexer/src/lib.rs
  $ast_specfile @file=lang/ast/src/lib.rs#SpecFile
  $ast_constraint @file=lang/ast/src/lib.rs#Constraint
  $formatter @file=lang/format/src/lib.rs

Depends on
  lang-token >= 1
  lang-lexer >= 1
  lang-ast >= 1
  lang-parser >= 1
  lang-format >= 1

Define
  success_criterion:
    | an indented line of the form "success.name : value" under a Then clause , declaring a named , independently-verifiable scenario criterion that a compliance inspector can cite
    | by stable dotted name
  invariant_criterion:
    | an indented line of the form "invariant.name : value" , declaring a universal property scoped by the spec Boundary that must hold across all inputs ; appears per-clause under
    | a Then
  pipe_block:
    | a verbatim multi-line value written as a run of indented "| body" lines on the lines following a "key :" line , preserving interior newlines and alignment verbatim ; the
    | lexer strips the "| " framing from each line , joins the bodies with newlines , and emits a single PIPE_STRING token ; it replaces the retired triple-quote form
  dotted_key:
    | a constraint key containing exactly one period , produced when the lexer absorbs an interior dot followed by an identifier-start character into a single IDENT token ; enables
    | reserved prefixes without adding keyword tokens or a DOT token type

Boundary
  in:
    | grammar additions for pipe-block multi-line values and dotted constraint keys ; lexer PIPE_STRING token and dotted identifier absorption into IDENT ; AST fields for
    | multi-line values ; formatter round-trip for new constructs ; linter recognition of reserved prefixes ; example spec rewrite
  out:
    | export - - json subcommand , GitHub Actions or inspector bots , status complete enforcement , lifecycle chips on criteria , cross-spec linker changes , semantic evaluation of
    | whether criteria are satisfied

Compliance mast-governance
  certified: yes

Invariant I1.single_dot_absorption [active]
  the lexer MUST absorb at most ONE interior dot per identifier ; a second period after the absorbed segment emits ILLEGAL for the remainder per {dotted_key}

Invariant I2.pipe_block_verbatim [active]
  | a pipe-block multi-line value MUST be tokenized as a single PIPE_STRING token with the raw interior body preserved verbatim after the "| " framing is stripped from each line ;
  | no escape processing applies inside the body per {pipe_block}

Rule R1 [active $lexer]
  Given an identifier is immediately followed by a period and another identifier-start character
  Then the lexer MUST absorb the dot and following identifier into a single IDENT token and produce a {dotted_key}
    MUST limit: at most one dot is absorbed per token ; a second period produces ILLEGAL for the remaining characters
    MUST no_dot_token: no separate DOT token type exists ; the parser receives the full dotted literal as one IDENT
    MUST existing_tests: lexer tests verify that `foo.bar` yields one IDENT and `a.b.c` yields IDENT then ILLEGAL then IDENT

Rule R2 [active $lexer $ast_constraint]
  Given the lines following a "key :" line each begin (after leading indent) with a "|" character
  Then
    | the lexer MUST gather the run of "| body" lines into a single PIPE_STRING token whose literal is the bodies joined with newlines , and the parser MUST store it as a
    | {pipe_block} with Multiline true on the Constraint , Define , or Boundary node
    MUST raw_body: interior newlines , interior leading whitespace after the "| " framing , and embedded single or double quotes are preserved verbatim
    MUST framing_strip: each line's leading indent , the "|" , and exactly one following space (when present) are stripped ; a bare "|" contributes an empty body line
    MUST no_escapes: the lexer performs no escape processing inside a pipe-block body
    MUST round_trip: the formatter re-emits the body as "| "-prefixed lines so that `format(parse(x))` is idempotent
    MUST block_end: the block ends at the first line that does not begin with "|" after its indent ; there is no separate close delimiter and no unterminated-block error
    MUST no_continuation: after a pipe-block value the parser does not treat the next indented line as a continuation of the previous entry

Rule R3 [retired]
  Given the parser is asked to recognize a top-level Invariants preamble block
  Then this construct has been removed in the mast/3 migration and is no longer owned by lang-sci
    removed:
      | the mast/2 Invariants preamble block and parse_invariants_block parser handler were deleted ; spec-wide invariants now live in mast/3 Invariant I-number entries in the
      | rules section
    archival: this rule body is retained for history

Rule R4 [active $formatter]
  Given the formatter is asked to re-emit a SpecFile containing a {pipe_block} value
  Then the output MUST be canonical and idempotent and MUST pass `mast lint fmt --check` on the next run
    MUST multiline_indent:
      | multi-line values are emitted with the bare "key :" line followed by one "| body" line per body line , each indented one level beyond the key ; an empty body line is
      | emitted as a bare "|" ; there is no closing delimiter

Rule R5 [retired]
  Given the success-criterion linter is recognizing reserved success keys
  Then this responsibility has moved to lint-reserved-prefixes R1 and is no longer owned by lang-sci
    moved_to: lint-reserved-prefixes R1 owns shape , placement , and dedup validation for success keys
    archival: this rule body is retained for history ; the active contract lives in lint-reserved-prefixes

Rule R6 [retired]
  Given the invariant-criterion linter is recognizing per-clause invariant keys
  Then this responsibility has moved to lint-reserved-prefixes R2 and is no longer owned by lang-sci
    moved_to: lint-reserved-prefixes R2 owns placement validation for per-clause invariant keys
    archival: this rule body is retained for history ; the active contract lives in lint-reserved-prefixes

Rule R7 [retired]
  Given the Invariants-block linter is validating block entries
  Then this responsibility was removed in the mast/3 migration and is no longer owned by lang-sci
    removed: the mast/2 Invariants preamble block and its prefix validator were deleted ; mast/3 invariant entries are validated as rules-section Invariant I-number entries
    archival: this rule body is retained for history

Rule R8 [retired]
  Given the existing example spec specs / spec-file-signature.mspec is updated additively
  Then it contains at least two success entries under Then clauses and at least one per-clause invariant entry
    preserves_semantics: the rewrite does not change the original Given / Then text or existing single-line constraint keys
    round_trip: mast lint fmt - - check stays green on the updated file
    linker: mast lint ci stays green on the updated file

Rule R9 [retired]
  Given the implementation is complete and all tests pass
  Then grammar / spec.ebnf has been updated to document the {pipe_block} values and {dotted_key} constraint keys and remains within the 100 - line budget
    budget: the final line count of grammar / spec.ebnf is at most 100 lines
    no_keywords: the lexer does not gain keyword tokens for success or invariant ; these remain ordinary identifiers resolved by the parser and linter
    soft_keyword: the soft-keyword strategy documented in lang / AGENTS.md continues to hold unchanged

Rule R10 [active $lexer]
  Given a pipe block appears in any position in the spec
  Then a pipe_line indent MUST equal anchor depth plus one exactly
    MUST exact_indent: the lexer MUST reject a `|` line at any depth other than anchor plus one ; there is no silent absorption of rogue pipe lines
    success.rogue_rejected: a column-0 `|` line after a pipe block errors and is never absorbed as a continuation of the block

Rule R11 [active $ast_specfile $formatter]
  Given an Invariant I-number entry with a multi-line body
  Then pipe blocks MUST be its sole multi-line carrier , whether the body is authored as "| " lines or as plain continuation lines
    MUST clause_parity: the bare pipe-block decision is shared with rule clause bodies and constraint values through one pipe-aware value parse , never re-implemented per call site
    MUST fold_plain: a plain body that spills onto continuation lines normalizes to a {pipe_block} with Multiline true ; a single-line body stays Multiline false
    MUST width_aware: the formatter reflows a Multiline invariant body through the shared pipe reflow so it honors the line-width budget , the same as Define and Boundary values
    MUST round_trip: the formatter re-emits a Multiline invariant body as "| "-prefixed lines through the single pipe emitter so that format-of-parse is idempotent
    success.plain_folds_to_pipe:
      | an `Invariant I1.x` authored as two plain 2-space continuation lines re-emits as "| " lines under `mast lint fmt` while a single-line body stays inline
