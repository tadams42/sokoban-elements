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

## Move-like titles in other programs' files?

`.sok` and similar formats don't mark where moves begin, so `SokReader` treats every line that has
only move characters as moves. `is_saved_game_line()` in `src/saved_game.rs` accepts move characters
of all tessellations: `l u r d w e n s`, in both cases. Some words have no other letters, so a title
or a note line that is one of them is read as moves:

- `Dull` before a board becomes a saved game of the previous puzzle
- `Dull` directly above moves is joined with them, and `R` becomes `DullR`
- `Sue` in a Sokoban file makes reading the whole file fail, because `S` and `e` are not Sokoban
  moves

This affects only files written by other programs. `SokWriter` never writes such lines: it puts the
title into notes as `Title: Dull` and writes note lines in quotes. Titles that look like a *board*
are already solved for other programs' files too, by `SokReader::find_text_lines()`. See "Special
cases not covered by the specification" in docs of `FileFormat::SokobanYASC`.

What SokobanYASC does: it accepts only `u d l r` as moves, so `Sue` is not a problem there. It reads
`Dull` as moves, same as we do. Its own titles can't look like that, because it puts quotes around
them.

Options:

1. Accept only move characters of the puzzle's tessellation. This solves `Sue` in Sokoban files, but
   not `Dull`.
   - Tessellation has to be known before `split_into_saved_games()`, but it is read from notes only
     after that, in `parse_notes()`.
   - The downside is why this wasn't done: when a file has wrong or missing tessellation info, moves
     would silently become notes. Now reading that file fails with an error.
2. Like 1, but only for lines that are also where a title would be: a single line, after a blank
   line and before a board or moves. Longer runs of wrong moves would still be an error.
3. Leave it as it is. It is documented, and `Dull` can't be told apart from a real untitled solution.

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

## One place that decides how `SokWriter` writes a title

`puzzle_writer()` and `write_saved_game()` in `src/io/sok_file_format/writer.rs` have the same steps,
written twice:

1. make the title a single line with `single_line()`
2. test it with `is_ambiguous()`
3. write the title line, either the real title or a default one
4. if the title was ambiguous, write `Title: ...` into notes with `construct_tagged()`

A new rule for titles, like the one in "Titles with a colon?", has to be added to both. If one is
missed, nothing fails to compile. Do this before that one.

The two differ in details that have to stay:

|                             | puzzle                                | saved game                            |
| --------------------------- | ------------------------------------- | ------------------------------------- |
| default title               | `Level N`                             | `Save game <moves + pushes>/<pushes>` |
| empty title                 | replaced by default before testing it | tested while empty, then replaced     |
| formats without notes       | ambiguous title is quoted             | saved games are not written at all    |
| blank line after title line | yes                                   | no, moves follow directly             |
| other reason for `Title:`   | board starts with a floor-only row    | none                                  |

Idea: a small private struct made from the title, the default title and `suppress_extra`. It has the
text of the title line and an optional text for `Title:` in notes. Both methods then only write it.
The floor-only row can be a `bool` argument.

Written files must not change. Existing tests in `src/io/sok_file_format.rs` cover titles that look
like a board or moves.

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

## Board characters are listed by hand in three functions

`is_board_line()`, `is_floor_line()` and `is_walled_line()` in `src/game_board/parser.rs` each have
their own list of whitespace, digits, floors and RLE characters. A new board character, or a change
in RLE, has to be added to each of them, and nothing reports one that was missed. They already
disagree, and that causes the bug in "Walled one-row board with RLE floors on the right is read as a
title".

What each of them accepts:

| function                                 | floors and whitespace | digits    | `(`       | `)` | `\|` | pieces and walls |
| ---------------------------------------- | --------------------- | --------- | --------- | --- | ---- | ---------------- |
| `is_board_line()`                        | yes                   | yes       | yes       | yes | yes  | yes              |
| `is_floor_line()`                        | yes                   | yes       | yes       | yes | yes  | no               |
| `is_walled_line()`, ignored around walls | both sides            | left only | left only | no  | no   | no               |

`is_board_line()` also rejects lines that have only whitespace and digits. The other two call it
first.

It is not decided how to solve this. Ideas:

- One predicate for characters that carry no piece, used by all three. This removes the repeated
  lists, but doesn't fix `is_walled_line()`, because there a digit has a different meaning on the
  left and on the right. See the next section.
- Decode RLE first and look only at the decoded row. Then floors are the only thing to ignore, and
  digits and groups are handled by `Rle`. This was tried for `is_walled_line()` and works. For
  `is_board_line()` it is not obvious: it is called for every line of a file, and text that is not
  valid RLE still has to be recognized as a broken board in order to report an error.

`is_saved_game_line()` in `src/saved_game.rs` is a similar list, for moves.

## Walled one-row board with RLE floors on the right is read as a title

This is a bug. `SokReader::find_text_lines()` has to tell a title from a board with one row. A row
that starts and ends with a wall is a board, and `is_walled_line()` in `src/game_board/parser.rs`
tests that. It should ignore floors around the walls, but on the right it doesn't ignore run-length
encoded ones.

```txt
A

4-#@$.#4-

#@#
###
```

This should be two puzzles, and the first one should have the title `A`. Instead it is one puzzle
with the title `4-#@$.#4-`, and its board is lost without an error. `#@$.#(2-)` has the same problem,
while `4-#@$.#` is read correctly. It affects only files from other programs, because this crate
never writes RLE.

The cause: only floors and whitespace are trimmed on the right, so `#4-` becomes `#4`, which doesn't
end with a wall. This is a consequence of "Board characters are listed by hand in three functions",
so decide about that one first.

**Don't fix it by also trimming digits on the right.** The title `#1` would then become `#` and be
read as a board. Titles like that have to work, see docs of `FileFormat::SokobanYASC`. In RLE a digit
belongs to the character _after_ it, so a digit at the end of a line is never a count.

A fix that was tried in a copy of the repository, on 2027-01-01:

```rust
pub(crate) fn is_walled_line(line: &str) -> bool {
    is_board_line(line)
        && Rle::decode(line, false).is_ok_and(|decoded| {
            let row = decoded
                .trim_matches(|c: char| ParserCommon::is_empty_floor(c) || c.is_whitespace());
            row.starts_with(ParserCommon::WALL) && row.ends_with(ParserCommon::WALL)
        })
}
```

All existing tests passed. Both examples were read correctly, and `#1` was still a title because it
is not valid RLE. One thing changed: the title `#1-` is now read as a board, because it decodes to
`#-`. Requiring more than one wall would solve that, but decide first what to do with the board `#`.

Tests to add: all rows mentioned here, in `src/game_board/parser.rs` for the function and in
`src/io/sok_file_format.rs` for reading.

## One-row board is lost when its notes start with a separator

This is a bug, and a silent loss of data. `SokWriter` can write a file that `SokReader` then reads
without the puzzle.

```txt
Level 1

@$.

-----
foo
```

This should be one puzzle with the title `Level 1` and notes `-----` and `foo`. Instead there are no
puzzles, and all of the text is in notes of the collection. There is no error. The same happens when
the first line of notes is `-`, `|`, `(`, `)` or `3(`, because `is_board_line()` accepts RLE
characters too. Only boards with one row and without walls on both ends are affected, so `#@$.#` is
fine.

The cause is `is_before_board` in `SokReader::find_text_lines()`, in
`src/io/sok_file_format/reader.rs`. A line is a title when a board comes after it, and that is tested
with `is_board_line()` on the next line that is not blank. `-----` passes the test, although the same
function treats lines with only floors as text. So `@$.` becomes a title.

`SokWriter::write_notes()` leaves lines with only floors unquoted on purpose. Quoting them would not
help with files that already exist, or with files from other programs.

A fix that was tried in a copy of the repository, on 2027-01-01:

```rust
let is_before_board = after
    .iter()
    .skip_while(|l| is_blank(&l.ln))
    .take_while(|l| is_board_line(&l.ln))
    .any(|l| !is_floor_line(&l.ln));
```

It looks at all consecutive board lines and not only at the first one, because a board may start with
a floor-only row. All existing tests passed and the example above was read correctly. So were all the
other first lines of notes listed above.

To decide before using it: text `Bob`, then `-----`, then a board, with blank lines between them.
`Bob` is now kept as text, in notes of the collection. With the fix it becomes a board with one row,
because what comes after it is a separator and not a board. It has the same shape as the example
above, so one of them has to be wrong unless something else tells them apart. Options:

1. Accept it. A lost puzzle is worse than an extra one.
2. Also look at characters of the line: `Bob` has only letters, while boards are mostly written with
   `@$.*+#`. This is a guess, and boards may be written with letters too.

Tests to add in `src/io/sok_file_format.rs`: the example above, notes `-`, `|` and `(`, the same with
another puzzle after it, a title before a board that starts with a floor-only row, and writing then
reading a puzzle with such a board and notes. Update "Special cases not covered by the specification"
in docs of `FileFormat::SokobanYASC` if the rule changes, and add an entry to `CHANGELOG.md`.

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

Neither of the first two was tried. Tests are described in "Tests that try many small inputs". If
the behavior changes, add an entry to `CHANGELOG.md`.

## Tests that try many small inputs

Tests with examples picked by hand missed the two bugs above. Add two tests that go through many
small inputs and check a rule that has to hold for all of them. Both fail until these bugs are fixed,
so add each one together with its fix.

1. **Editing boards**, in `src/game_board.rs`. Use every board up to 3x3 that has one pusher, and
   walls or floors everywhere else, in all tessellations. That is 11012 boards, and a prototype
   needed about 4 seconds without compiler optimizations. Check that:
   - parsing what `printed(true)` returns gives the same board
   - `enclose()` doesn't change the number of playable tiles, and the board is closed after it
   - `normalize()` doesn't change the number of playable tiles, with or without `enclose()` before it.
     Without it, this now fails for 546 boards: 190 Hexoban, 200 Trioban and 156 Octoban.
2. **Writing and reading `.sok`**, in `src/io/sok_file_format.rs`. Use all combinations of about 10
   titles, 10 boards and 10 notes that are hard to read back. Check that the board, title and notes
   are the same after writing and reading. Include:
   - titles and notes `Bob`, `Dull`, `Sue`, `#1`, `-----`, `|`, `(`, `3(` and `Level 1: Intro`
   - boards with one row, with and without walls on both ends, and boards that start or end with a
     floor-only row
   - `print_visible_floor: true`, because without it floors on the right edge are lost on purpose

`it_round_trips_single_wall_boards_of_every_small_shape` in `src/game_board/hexoban_board.rs` is
already a test like this. Inputs are always the same, so a failure can be repeated, and no new
dependency is needed. The message of each assert has to print the input.

Don't check that a second `normalize()` changes nothing. For Hexoban and Trioban that isn't true even
after `enclose()`, and docs don't promise it. The playable area stays the same there.

Fuzzing with `cargo-fuzz` was considered and isn't worth it. It is best at finding panics, and 400000
random texts given to file readers on 2027-01-01 caused none. Bugs found here are mostly wrong results
without an error.
