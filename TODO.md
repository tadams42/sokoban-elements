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

## Read more of what SokobanYASC reads?

SokobanYASC reads some things in `.sok` and similar files that this crate doesn't. They are known
from its source, and listed in `crates/sokoban-elements/doc/dev-notes/file-formats.md`:

- tabs in a board, as floors. Now it is an error, ie. for `Parsing.sok` from tests of JSoko.
- `W` as a wall
- `>` at the start of a line, as in quoted e-mail
- `<board>` and `</board>` tags around a board
- `<...>` for jumps, an older form of `[...]`
- moves in chess notation, and comment lines between moves
- `; Foo` as a title line

Tabs are the only one that was seen in a real file that fails to load.

`.sok` also doesn't keep `email` and `url` of a `Collection`. JSoko writes and reads `Email:` and
`Homepage:` tags.

## Tessellation depends on which letters the moves have

`SokNotesTags::find_puzzle_tessellation()` in `src/io/sok_file_format/reader.rs` stops looking for a
`Game:` tag at the first saved game. To see one, it needs the tessellation that it is looking for. It
uses the last one found, or the default, so the result depends on letters in the moves:

```txt
nnS                  llR

Game: Hexoban        Game: Hexoban
```

On the left the puzzle is Hexoban, because `n` is not a move in Sokoban and the search goes on. On the
right it is Sokoban, because `llR` are moves there. Docs say that a tag below a saved game never
counts. On the left the tag also stays in notes of the saved game.

A wrong tessellation isn't reported. The Hexoban board is read as a Sokoban board with twice as many
columns.

To decide:

1. Stop at lines that are moves in any tessellation. This is what docs say, and both examples are then
   Sokoban. But `nnS` becomes notes, and words like `Sue` above a `Game:` tag hide it.
2. Use the tag below saved games too when there is none above. Both examples are then Hexoban. But
   `Game: chess` in notes of a saved game is only a note now, and that has to stay so.

## Saved games of another tessellation are lost in `.sok`

Nothing checks that `SavedGame::tessellation()` is the same as `GameBoard::tessellation()`, and docs of
`Puzzle::saved_games` say so. `SokWriter` writes only one `Game:` tag, for the board. Octoban moves
`nnS` of a Sokoban puzzle are written without an error, and read back as notes. Before the reader knew
which letters are moves, reading such a file failed.

Moves that have only letters of both tessellations, ie. `llR`, are read as moves of the wrong one.

To decide:

1. `FileFormat::check_puzzles()` returns an error, as for boards that would be read as text. It needs a
   new `IoWriteErrorKind`, or `VariantNotAllowedByFileFormat`. Formats without saved games have
   nothing to check.
2. Leave it and describe the loss in docs of `Puzzle::saved_games` and `FileFormat::SokobanYASC`.

## Other text that `.sok` loses or can't read back

Each of these is a separate decision:

- **Notes with text that looks like a tag.** `SokWriter` writes them as they are. `Game: chess` in
  notes of a collection or of a puzzle, and `boxorder: abc` in notes of a puzzle, make the written file
  unreadable. `Title: Foo` and `Author: Me` replace the real title and author. `write_notes()` already
  quotes lines that look like a board or moves, so it could do the same here, with different tags for
  a collection, a puzzle and a saved game. Lines in notes of a collection that start with `::` are
  lost.
- **`Title:` tag above each board.** With a blank line on both sides, the tag belongs to the board
  above it. Every title moves to the previous puzzle, the first one becomes the title of the
  collection, and the last puzzle has none. SokobanYASC does the same. No such file was seen. The
  order could be recognized from the whole file, ie. when there is a tag above the first board and
  none below the last one.
- **`[1]` and a single `[`.** A bracket is enough for a block to be moves, and then parsing fails and
  the whole file with it. `[1]` is a likely title, and brackets are likely in notes. `(ur2)` fails too.
  `Rle::has_dangling_count()` already solves this for boards. Broken moves like `R[u` should stay an
  error.
- **A count before `|`.** `5#2|#@$.#|5#` was read as a board with an empty row in the middle. Now it is
  text, because `2|` has nothing to repeat. SokobanYASC reads it as text too. `5#||#@$.#|5#` still
  works.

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
