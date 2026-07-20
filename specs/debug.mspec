spec: debug
title: AST debug printer: S-expression tree for parser development
status: active
version: 1

uses { component:Ast, component:Debug, component:LayerDispatch } from lang

Targets
  $tree @file=lang/debug/src/lib.rs#dump

Depends on
  lang-ast >= 1
  lang-parser >= 1
  grammar-contract >= 1

Define
  s_expression:
    | a parenthesized tree notation where each AST node is written as (node_name children), with structural tokens as bare literals and data values as (field_name value) pairs
  structural_token: a token consumed by the parser but not stored as a named AST field, such as block header words, punctuation, and clause keywords
  node_name: the S-expression label for an AST node, taken directly from the corresponding production name in the grammar, so that output and grammar stay in correspondence
  golden_file:
    | a committed .sexp file under lang/debug/testdata or lang/debug/testdata/goldens that carries the expected {s_expression} output for a given .mspec input, used for diff-based
    | regression detection
  token_coverage:
    | the property that every non-whitespace , non-EOF , non-NEWLINE token produced by the lexer for a given input appears at least once in the {s_expression} output , proving no
    | token was dropped or misattributed ; the property is enforced in Rust via the `corpus_goldens` byte-equality test in `lang/debug/tests/dump_test.rs` -- if any token were
    | dropped or relabeled , the rendered S-expression would no longer match its frozen `.sexp` companion

Boundary
  in: walking a parsed AST and emitting a textual S-expression that accounts for every token
  out: alternative output formats , colored terminal output , partial AST output for files with parse errors , and making the grammar machine-readable

Compliance mast-governance
  certified: yes

Invariant I1.deterministic_output [active]
  a call to {Debug.dump} on a non-nil {Ast.SpecFile} MUST produce deterministic output

Invariant I2.absent_blocks_omitted [active]
  absent optional blocks on a {Ast.SpecFile} MUST contribute no nodes to the {s_expression} output

Rule R1 [active $tree]
  Given a `.mspec` / `.march` / `.mtypes` file parses successfully and the {Debug.dump} is called with the resulting {Ast.SpecFile} (or layer-equivalent AST)
  Then it MUST produce an {s_expression} string where every {node_name} matches the grammar production that consumed its tokens
    MUST representation: each AST node type emits its own {structural_token} literals and child nodes so that {token_coverage} is a property of the design
    MUST data_values: each AST field value appears wrapped as (field_name value)
    MUST indentation: 2 spaces per nesting level , one child per line for block-level nodes
    MUST determinism: identical AST input always produces identical string output
    MUST ordering: nodes appear in the same order as the corresponding tokens in the source file

Rule R2 [active $tree]
  Given a block is absent from the {Ast.SpecFile}
  Then the {Debug.dump} MUST omit the block entirely from the {s_expression} output
    MUST correctness: absent blocks produced no tokens , so there is nothing to account for

Rule R3 [active $tree]
  Given a rule contains placeholders in any clause text (the Given clause , the conditional guard clause , or the Then clause)
  Then the {Debug.dump} MUST emit each text and placeholder segment as a separate child of the clause node
    MUST format: text segments appear as `(text content)` and placeholders as `(placeholder (name identifier))`

Rule R4 [active $tree]
  Given a constraint uses a pipe-block multi-line value
  Then the {Debug.dump} MUST emit a pipe_block node whose children are the body lines, each rendered as a "| line" {structural_token}
    MUST preservation: interior newlines in the value are preserved verbatim

Rule R5 [retired]
  Given the user runs mast lint debug with a file path
  Then the command invokes the {LayerDispatch.parse_file}, calls the {Debug.dump}, and writes the {s_expression} to stdout
    parse_failure: when the parser returns errors the command prints them to stderr and exits 1 without producing debug output
    single_file: the command accepts exactly one file path as a positional argument

Rule R6 [active $tree]
  Given an existing {golden_file} and its source file are both present under `lang/debug/testdata/` or `lang/debug/testdata/goldens/`
  Then the test suite MUST parse the source , call the {Debug.dump} , and compare the output to the {golden_file} byte-for-byte
    MUST diff_on_failure: on mismatch the test prints a unified diff rather than a bare pass or fail signal
    MUST coverage: every golden under `testdata/` (and `testdata/goldens/` for L7) has a corresponding source file with a matching stem

Rule R7 [active $tree]
  Given the {s_expression} output and the raw lexer token stream for the same input
  Then {token_coverage} MUST hold -- every non-NEWLINE , non-EOF token literal from the lexer appears in the {s_expression} output
    MUST method:
      | the byte-equality `corpus_goldens` test in `lang/debug/tests/dump_test.rs` indirectly enforces {token_coverage} -- a dropped or misattributed token would change the
      | rendered S-expression and break the golden compare
    MUST test_entrypoint:
      | `corpus_goldens` in `lang/debug/tests/dump_test.rs` is the Rust replacement for the historical Go `TestTreeTokenCoverage` ; it iterates every `.mspec` / `.march` /
      | `.mtypes` golden under `lang/debug/testdata/` and verifies byte-identical output against the matching `.sexp` companion
