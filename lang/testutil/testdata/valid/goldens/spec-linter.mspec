lang: mast/2
spec: linter
title: Spec language parser, linter, and CLI for mast/2 files
status: active
version: 1

References
  $grammar @file=grammar/spec.ebnf

Targets
  $lexer @file=lexer/lexer.go#Lexer
  $token @file=token/token.go#Token
  $ast_file @file=ast/ast.go#SpecFile
  $parser @file=parser/parser.go#Parse
  $linter @file=linter/linter.go#Lint
  $lint_cmd @file=cli/lint.go#RunLintCheck
  $index @file=index/index.go#Build

Define
  spec_file: a UTF-8 text file with the .mspec extension conforming to the mast/2 grammar
  token_stream: the sequence of typed tokens produced by the lexer from a spec file
  ast: the abstract syntax tree produced by parsing a spec file
  parse_error: a structured error with line number, column number, and human-readable message
  lint_result: a severity, message, line number, and optional suggestion returned by the linter
  weasel_word: a vague or hedging word that weakens spec precision
  open_marker: an intentional ambiguity declared with the open: prefix inside a rule
  canonical_form: the deterministic output of lint fmt with strict block ordering, 2-space indentation, and trailing newline
  spec_index: a mapping from file paths to parsed spec metadata produced by lint ci

Boundary
  in: .mspec file parsing, validation, and formatting
  out: coordination server, agent dispatch, cross-spec linking beyond Depends on declarations

Rule R1 [active $token]
  Given a {spec_file} is provided to the lexer
  Then produce a {token_stream} with all words emitted as IDENT tokens
    keywords: the lexer never emits keyword-specific token types
    whitespace: skip blank lines between blocks
    indentation: detect exactly 2 leading spaces and emit an INDENT token
    strings: emit quoted content without surrounding quotes as STRING
    file_refs: emit @file=path as a single FILE_REF token
    lang_id: emit mast/N as a single IDENT token
    interpolation: emit { as LBRACE and } as RBRACE

Rule R2 [active $token]
  Given {token_stream} is provided to the parser
  Then produce an {ast} or collect one or more {parse_error} values
    header: parse lang, spec, status, version in strict order
    blocks: parse References, Targets, Depends on, Define, Boundary in strict order when present
    rules: parse one or more Given/Then pairs after all blocks
    recovery: on error, skip to the next recognized keyword and continue parsing
    empty_blocks: a block keyword followed by zero entries is a parse error
    trailing: verify EOF after the last production to detect trailing garbage

Rule R3 [active $ast_file]
  Given the parser encounters a block keyword out of the defined order
  Then emit a {parse_error} indicating the expected block position
    ordering: References before Targets before Depends on before Define before Boundary
    count: exactly 1 error per misordered block

Rule R4 [active $parser]
  Given the parser encounters keywords used as identifiers in Define or constraint context
  Then treat them as plain identifiers without special meaning
    context: words like status, version, in, open resolve as identifiers inside Define entries and constraint keys
    mechanism: the parser checks IDENT literal in context, not token type

Rule R5 [active $linter]
  Given {ast} is provided to the linter
  Then return zero or more {lint_result} values
    severity: each result is either error or warning, never both

Rule R6 [active $lint_cmd]
  Given {ast} contains a {weasel_word} in any Given text, Then text, constraint value, or definition
  Then emit a {lint_result} with severity error identifying the weasel word and its location
    scope: scan Given text, Then text, all constraint values, and all Define definition text
    count: 1 error per occurrence of each weasel word

Rule R7 [active $index]
  Given {ast} contains an {open_marker} in any rule
  Then emit a {lint_result} with severity warning for each open marker
    count: 1 warning per open marker

Rule R8 [active $linter]
  Given {ast} has status active or amended and contains zero rules
  Then emit a {lint_result} with severity error requiring at least 1 rule
    exception: status draft and status new do not require rules

Rule R9 [active $token]
  Given {ast} has a References or Targets entry with an @file= path that does not exist on disk
  Then emit a {lint_result} with severity warning identifying the missing file
    exception: skip file existence checks when status is new

Rule R10 [active $ast_file]
  Given {ast} is missing any required header field
  Then emit a {lint_result} with severity error for each missing field
    required: lang, spec, status, version are all mandatory
    count: 1 error per missing field

Rule R11 [active $parser]
  Given the parser encounters a duplicate block keyword
  Then emit a {parse_error} identifying the repeated block
    count: exactly 1 error per duplicate block
    recovery: skip the duplicate block entries and continue parsing

Rule R12 [active $linter]
  Given the parser encounters an unrecognized status value
  Then emit a {parse_error} listing the valid values
    valid: draft, new, active, amended, retired
    count: exactly 1 error per invalid status

Rule R13 [active $lint_cmd]
  Given {ast} contains a rule with a placeholder that does not match any Define entry
  Then emit a {lint_result} with severity error for each unresolved placeholder
    scope: scan all Given text and Then text for curly-brace placeholders
    count: 1 error per unresolved placeholder reference

Rule R14 [active $index]
  Given {ast} has status retired
  Then emit zero errors for missing rules or stale file references
    rationale: retired specs are historical records and not actively enforced

Rule R15 [active $lint_cmd]
  Given a {spec_file} is provided to lint fmt
  Then emit the {canonical_form} of that spec
    ordering: header lines, then blocks in canonical order, then rules
    indentation: exactly 2 spaces for all indented lines
    idempotency: applying lint fmt to the output of lint fmt produces identical output
    newline: output ends with exactly 1 trailing newline

Rule R16 [active $token]
  Given a {spec_file} is provided to lint check with --format=json
  Then emit a JSON array of {lint_result} objects
    fields: severity, message, line, suggestion
    encoding: UTF-8 JSON with no trailing comma
    empty: output is an empty array when no issues are found

Rule R17 [active $ast_file]
  Given one or more {spec_file} paths are provided to lint ci
  Then build a {spec_index}, lint each file, and exit nonzero if any errors exist
    discovery: recursively find all .mspec files under each path
    output: print spec ID, status, path, and error count for each file
    exit: 0 if zero errors across all files, 1 if any errors exist
