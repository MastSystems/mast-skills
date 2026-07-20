lang: mast/2
spec: gol
title: Conway's Game of Life simulation rules
status: draft
version: 1

Define
  cell: a single position on the grid, either alive or dead
  neighbor_count: the number of live cells adjacent to a given cell

Rule R1 [pending]
  Given a live {cell} has {neighbor_count} fewer than 2
  Then the {cell} dies

Rule R2 [pending]
  Given a live {cell} has {neighbor_count} of 2 or 3
  Then the {cell} survives to the next generation
    stability: cell state unchanged

Rule R3 [pending]
  Given a live {cell} has {neighbor_count} more than 3
  Then the {cell} dies
    cause: overpopulation

Rule R4 [pending]
  Given a dead {cell} has {neighbor_count} of exactly 3
  Then the {cell} becomes alive
    cause: reproduction
    count: exactly 3 neighbors required
