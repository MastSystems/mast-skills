lang: mast/2
spec: inv
title: Golden: Invariants block, success criteria, and multi-line values
status: active
version: 1

Boundary
  in: exercising success and invariant reserved prefixes and pipe-prefixed multi-line bodies
  out: semantics of how criteria are satisfied

Invariant I1 [active]
  the parser never panics on any byte sequence

Invariant I2 [active]
  for every spec file F parseable by the lexer and parser,
    format-of-parse-of-F equals format-of-parse-of-format-of-parse-of-F

Rule R1 [pending]
  Given a Then clause declares a named success criterion
  Then the criterion is addressable by the linter and future inspector tooling
    success.single_line: single-line form key : value is unchanged
    success.multi_line:
      | multi-line values preserve interior newlines verbatim and are re-emitted
      | as pipe-prefixed lines by the formatter
    invariant.no_continuation: a line following a multi-line value is a new entry , not a continuation
    rationale: keeps existing single-line constraints working alongside the new forms
