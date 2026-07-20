lang: mast/2
spec: full
title: Full spec with all blocks, rules, constraints, and open marker
status: active
version: 2
extends: base >= 1

References
  $grammar @file=grammar/spec.ebnf
  $token @file=token/token.go#Token

Targets
  $parser @file=parser/parser.go#Parse
  $ast_file @file=ast/ast.go#SpecFile

Depends on
  lexer >= 1

Exports
  token_stream
  ast

Define
  token_stream:
    | the sequence of tokens produced by the lexer
    | including whitespace and comment tokens
  ast: the abstract syntax tree

Boundary
  in: parsing and validation of .mspec files
  out: agent dispatch and cross-spec linking

Invariant I1 [active]
  {token_stream} is never empty when input is non-empty

Invariant I2 [active]
  {ast} always has a valid lang field

Rule R1 [active $parser]
  Given a {token_stream} is provided to the parser
  When the input contains valid mast syntax
  Then produce an {ast} or collect errors
    MUST header: parse lang, spec, status, version in strict order
    SHOULD blocks: parse all optional blocks in strict order
    open: should unknown constraint keys be errors or warnings?

Rule R2 [active $ast_file]
  Given the parser encounters garbage input
  Then emit a meaningful error without panicking
    MUST recovery: skip to next known keyword
    count: at least 1 error
    MAY detail:
      | include surrounding context
      | for better diagnostics
