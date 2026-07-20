lang: mast/2
spec: parser
title: Recursive-descent parser for mast spec files
status: active
version: 3

References
  $grammar @file=grammar/spec.ebnf
  $token @file=token/token.go#Token
  $ast_file @file=ast/ast.go#SpecFile

Targets
  $parser @file=parser/parser.go#Parse
  $lexer @file=lexer/lexer.go#Lexer

Define
  token_stream: the sequence of tokens produced by the lexer
  ast: the abstract syntax tree produced by the parser
  parse_error: a structured error with line, column, and message
  production: a single grammar rule mapping a non-terminal to its expansion

Rule R1 [active $parser]
  Given {token_stream} begins with a lang declaration
  Then parse the header declarations in order
    order: lang, spec, status, version
    recovery: on error, skip to next known keyword
    open: should we allow header declarations in any order? This would simplify error recovery but reduce strictness

Rule R2 [active $lexer]
  Given {token_stream} contains a block keyword
  Then dispatch to the matching {production}
    dispatch: References, Targets, Depends, Define, Boundary, Given
    open: should unknown block keywords be a parse error or a warning?

Rule R3 [active $parser]
  Given a Given/Then rule contains placeholders
  Then resolve each placeholder name against the Define block of the {ast}
    validation: every placeholder must reference a defined term
    format: curly braces around identifier
