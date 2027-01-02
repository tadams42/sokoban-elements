# TODO

## Reconstructing the board from `SavedGame`?

- `SavedGame` should be full solution, and verifying this is not in the scope - we should just
  assume it is
- we already have replay mechanism implemented
- this functionality belongs in `manyban-engine`

Can we reconstruct game board by replaying that `SavedGame`?

## Duplicate board checker?

Detects that ie. all following boards are 100% similar

```
######   ######   ######   ######
#@ $.#   # @$.#   #  $.#   #  $.#
#  $.#   #  $.#   #@ $.#   # @$.#
######   ######   ######   ######
```

Comparison of two boards:

- union of playable areas only: must use normalized board -> trim -> remove outer walls (or
  normalize them, fixing jagged edges)
- normalize position of every pusher (canonical position of pusher inside of it's reachable area
  mentioned in `./crates/manyban-engine/doc/dev-notes/zobrist-hash-canonical-pusher-position.md`)
- compare all combinations of rotated and mirrored boards between two boards
- of course, comparison should work only for boards of the same tessellation

## Titles with a colon?

SokobanYASC doesn't accept a title line that has `:` in it, because it looks like a tag, ie.
`Author: Name`. It also doesn't accept `=` in the title of the first puzzle. We write these titles
as they are. So when SokobanYASC opens our file, puzzle `Level 1: Intro` loses its title, and the
title line ends up in notes of whatever is before it.

We read such files correctly. This is only about other programs reading files written by us.

Known from the SokobanYASC source, `ConvertLastLinesToATitle()` in `SokFile_.pas`. It was not tried
in the program itself.

Possible solution: `SokWriter` already writes some titles into notes as `Title: ...`, and both
SokobanYASC and `SokReader` prefer that one over the title line. Do the same when the title has `:`
or `=`. To decide:

- What to write as the title line? With the real title, SokobanYASC still adds that line to notes of
  the previous puzzle. With the default one, ie. `Level 2`, it doesn't, but the file is less readable
  for humans.
- Is it worth it? Titles with a colon are common, so this changes how many ordinary files are
  written.
- `.xsb`, `.txt`, `.hsb` and `.tsb` are written without notes, so this can't help there.
- Titles of saved games have the same problem. `SokWriter` picks titles of puzzles and of saved games
  in two places, see "One place that decides how `SokWriter` writes a title".

## Adding and removing lines is written four times

`add_rows()`, `remove_rows()`, `add_columns()` and `remove_columns()` in
`src/game_board/resizing.rs` have the same structure: return early when there is nothing to do, then
call `moved()` for Top and Left, or `resized()` for Bottom and Right. They differ in the axis and in
the sign of the offset.

Two independent steps, the first one is easy:

1. Add a constructor for `BoardRect` that covers the whole board, ie. `TileGrid::rect()` or
   `BoardRect::whole(width, height)`. It replaces the literal with `left: 0, top: 0` in `add_rows()`,
   `add_columns()` and in `reindexing()` of `src/game_board/transform.rs`.
2. Join the four functions, or only add with remove. Before doing it, check that the result is easier
   to read than four short functions. Arguments for axis and sign may turn out worse.

Keep in mind:

- An early return for adding tests the _other_ dimension: rows can't be added to a board without
  columns. Removing limits `count` to what the board has.
- All four return the number of lines that the caller asked for, after that limit. A padding line on
  the other axis is not counted.
- Top and Left must keep going through `Reindexing`.

Tests are in `resizing.rs`, and expected results for each tessellation are in
`src/game_board/<tessellation>_board.rs`.

## `GameBoard::normalize()` can make the playable area larger

This is a bug. It affects Hexoban, Trioban and Octoban boards that are open, ie. the playable area
reaches the board edge. Closed boards and all Sokoban boards are fine.

```txt
##        -##
##   ->   -@-
@-
```

This Octoban board has two playable tiles before `normalize()` and four after it.

The cause: `normalize()` ends with `crop()`. To keep tile shapes and neighbors, cropping may move
tiles by one more position, and that adds a padding line. The line is floor, and when it is next to
the playable area, pushers can walk on it. `enclose()` had the same problem, fixed in `94c8003`.

Calling `enclose()` before `normalize()` avoids it, because the board is then closed.

To decide: what should the added tiles be?

1. Walls, like in `enclose()`. The same approach works: do the same crop on a copy of the board that
   has only walls, and floors in the result are the added tiles. But docs of `normalize()` promise
   that no wall is invented around tiles on the board edge, so they would have to change.
2. Walls, but only where an added tile touches the playable area. This leaves fewer extra walls.
3. Leave it as it is and document it.

Neither of the first two was tried. The test is described in "Test that edits every small board". If
the behavior changes, add an entry to `CHANGELOG.md`.

## Test that edits every small board

Tests with examples picked by hand missed the bug above. Add a test that goes through many small
inputs and checks a rule that has to hold for all of them. It fails until that bug is fixed, so add
it together with the fix.

Add it in `src/game_board.rs`. Use every board up to 3x3 that has one pusher, and walls or floors
everywhere else, in all tessellations. That is 11012 boards, and a prototype needed about 4 seconds
without compiler optimizations. Check that:

- parsing what `printed(true)` returns gives the same board
- `enclose()` doesn't change the number of playable tiles, and the board is closed after it
- `normalize()` doesn't change the number of playable tiles, with or without `enclose()` before it.
  Without it, this now fails for 546 boards: 190 Hexoban, 200 Trioban and 156 Octoban.

`it_round_trips_single_wall_boards_of_every_small_shape` in `src/game_board/hexoban_board.rs` and
`hard_titles_boards_and_notes_round_trip` in `src/io/sok_file_format.rs` are already tests like
this. Inputs are always the same, so a failure can be repeated, and no new dependency is needed. The
message of each assert has to print the input.

Don't check that a second `normalize()` changes nothing. For Hexoban and Trioban that isn't true even
after `enclose()`, and docs don't promise it. The playable area stays the same there.

Fuzzing with `cargo-fuzz` was considered and isn't worth it. It is best at finding panics, and 400000
random texts given to file readers on 2027-01-01 caused none. Bugs found here are mostly wrong results
without an error.
