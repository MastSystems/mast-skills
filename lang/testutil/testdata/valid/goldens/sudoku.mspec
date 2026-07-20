lang: mast/2
spec: sudoku
title: Sudoku puzzle solver constraints
status: pending
version: 1

Define
  grid: a 9x9 matrix of cells, each holding a digit 1-9 or empty
  row: a horizontal line of 9 cells in the grid
  column: a vertical line of 9 cells in the grid
  box: a 3x3 sub-grid within the grid
  candidate: a digit that could legally occupy a given cell

Rule R1 [pending]
  Given {grid} contains an empty cell
  Then assign exactly one {candidate} to that cell
    count: exactly 1
    validity: the digit must not already appear in the same row, column, or box

Rule R2 [pending]
  Given {row} has a digit assigned
  Then no other cell in that {row} contains the same digit
    uniqueness: each digit 1-9 appears exactly once per row

Rule R3 [pending]
  Given {column} has a digit assigned
  Then no other cell in that {column} contains the same digit
    uniqueness: each digit 1-9 appears exactly once per column

Rule R4 [pending]
  Given {box} has a digit assigned
  Then no other cell in that {box} contains the same digit
    uniqueness: each digit 1-9 appears exactly once per box

Rule R5 [pending]
  Given {grid} is fully assigned
  Then every {row}, {column}, and {box} satisfies uniqueness
    completeness: all 81 cells filled
    correctness: no constraint violations
