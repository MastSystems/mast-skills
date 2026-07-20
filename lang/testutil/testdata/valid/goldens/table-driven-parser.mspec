lang: mast/2
spec: tdp
title: Table-driven LR parser implementation
status: active
version: 1

Targets
  $impl @file=main.go

Depends on
  lexer >= 1
  grammar >= 2

Define
  parse_table: a 2D lookup from state and symbol to action
  action: one of shift, reduce, accept, or error
  state_stack: a stack of parser states tracking the current position

Rule R1 [active $impl]
  Given {parse_table} receives a shift {action}
  Then push the current state onto {state_stack} and advance input
    count: exactly 1 token consumed per shift

Rule R2 [active $impl]
  Given {parse_table} receives a reduce {action}
  Then pop states matching the production length and apply the goto entry
    correctness: number of pops equals the number of symbols on the right-hand side

Rule R3 [active $impl]
  Given {parse_table} receives an accept {action}
  Then return the completed parse tree
    completeness: entire input consumed
    count: exactly 1 accept action per parse

Rule R4 [active $impl]
  Given {parse_table} receives an error {action}
  Then report the error with current state and unexpected token
    recovery: panic-mode recovery skipping to synchronization token
