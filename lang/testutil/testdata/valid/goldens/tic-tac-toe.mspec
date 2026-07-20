lang: mast/2
spec: ttt
title: Tic-tac-toe game rules
status: active
version: 1

Targets
  $impl @file=main.go

Define
  board: a 3x3 grid of cells, each empty, X, or O
  player: the current player, either X or O

Boundary
  in: move validation and win detection
  out: UI rendering and player input handling

Rule R1 [active $impl]
  Given {player} places a mark on an occupied cell
  Then reject the move
    count: exactly 0 marks placed

Rule R2 [active $impl]
  Given {player} places a mark on an empty cell
  Then record the mark and switch to the other {player}
    count: exactly 1 mark placed
    open: should we enforce alternating turns at the spec level or the caller?

Rule R3 [active $impl]
  Given {board} has three identical marks in a row, column, or diagonal
  Then declare that {player} the winner
    detection: check all 8 possible lines
