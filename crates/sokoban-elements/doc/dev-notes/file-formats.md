# File formats

Internal reference for crate developers.

Read this before touching `src/io/`, `is_board_row()` and `is_board_block()` in
`src/game_board/parser.rs`, or `is_moves_line()` and `is_moves_block()` in `src/saved_game.rs`. It
explains what each format can store, how `.sok` text is read, and why the rules are what they are.
The rules that matter to users are in docs of `FileFormat::SokobanYASC`.

- [1. What each format stores](#1-what-each-format-stores)
- [2. Why `.sok` is hard to read](#2-why-sok-is-hard-to-read)
- [3. How `SokReader` works](#3-how-sokreader-works)
- [4. What is a board](#4-what-is-a-board)
- [5. What are moves](#5-what-are-moves)
- [6. Titles and tags](#6-titles-and-tags)
- [7. What `SokWriter` does to be read correctly](#7-what-sokwriter-does-to-be-read-correctly)
- [8. Known limits](#8-known-limits)
- [9. What SokobanYASC reads and we don't](#9-what-sokobanyasc-reads-and-we-dont)
- [10. Rejected ideas](#10-rejected-ideas)
- [11. How this was checked](#11-how-this-was-checked)

Statements about SokobanYASC come from its Delphi source, mostly `SokFile_.pas`. Statements about
JSoko come from `DataParser.java`. Neither was tried in the running program.

## 1. What each format stores

| format                         | tessellations      | puzzle                                            | collection                                 |
| ------------------------------ | ------------------ | ------------------------------------------------- | ------------------------------------------ |
| `.sok`                         | all, can be mixed  | most of it, see below                             | everything except `email` and `url`        |
| `.xsb`, `.txt`, `.hsb`, `.tsb` | one, by extension  | board and title                                   | nothing                                    |
| `.slc`                         | Sokoban            | board, title and author                           | title, author, email, url and notes        |
| `.json`                        | all, can be mixed  | everything                                        | everything                                 |

- `.xsb`, `.txt`, `.hsb` and `.tsb` are read and written by the same code as `.sok`. The writer gets
  `suppress_extra`, and then writes no notes, tags or saved games. The reader accepts all of these
  in any text format.
- `.slc` is XML, so nothing has to be guessed there. The same is true for `.json`.
- `.sok` doesn't keep `current_move_idx`, saved games without moves, and floors at the right edge,
  unless `print_visible_floor` is on. Small and open boards are an error, see
  [section 7](#7-what-sokwriter-does-to-be-read-correctly).
- In `.sok`, the author of a puzzle is not written when it is the same as the author of the
  collection. After reading it back, the author of that puzzle is empty.
- In `.sok`, blank lines in notes of the collection are not kept.

## 2. Why `.sok` is hard to read

Nothing in the format marks where a title, a board, notes or moves begin. A reader has only two
things to go by:

1. **Blank lines** separate these parts from each other.
2. **Characters** tell what a line is. Many of them are also letters, digits and punctuation.

| text                     | what it looks like                                                     |
| ------------------------ | ---------------------------------------------------------------------- |
| `Bob`                    | box on goal, goal, box                                                 |
| `Mop`                    | pusher on goal, goal, pusher                                           |
| `#1`                     | a wall and a run-length count                                          |
| `-----`, `***`           | a row of floors or boxes on goals, but people use it as a separator    |
| `Dull`                   | moves, in all tessellations                                            |
| `Sue`                    | moves in Octoban only                                                  |

### Blank lines and floors

A space is a floor, so a line of spaces could be a floor-only row. It is never read as one, because
then there would be no separators left. Who writes the file has to write at least one visible floor,
`-` or `_`, in such a row. The specification says the same: "An empty interior row must be written
with at least one `-` or `_`". `BoardPrinter::print()` follows it for every tessellation.

This is why `is_board_line()` and `is_saved_game_line()` reject lines with only whitespace. Lines
with only digits are rejected too, because digits only count what comes after them. `12` is usually a
title.

## 3. How `SokReader` works

The reader used to decide about each line from its own characters, and then corrected itself by
looking at the lines around it. Every correction had cases that it got wrong. Now it decides for
blocks of consecutive lines, and only once:

1. `split_into_puzzles()` takes consecutive lines for which `is_board_row()` is true. If
   `is_board_block()` accepts them, they are a board. Otherwise they are text.
2. `find_puzzle_tessellation()` looks for a `Game:` tag in text after the board. Only tags above the
   first saved game count. Without one, the `Game:` tag of the file is used, then the tessellation
   of the file format, then Sokoban. A `Game:` tag with an unknown name is skipped here, because it
   may be a title. Step 5 reports the error if it isn't one.
3. `split_into_saved_games()` does the same as the first step for moves, with `is_moves_line()` and
   `is_moves_block()`. It needs the tessellation.
4. `parse_title_lines()` takes title lines out of the remaining text.
5. `parse_notes()` takes tags out of it. What is left are notes.

`is_board_line()` and `is_saved_game_line()` are only a quick look at characters. They don't tell if
a line is valid, and they should stay that way.

SokobanYASC works in a similar way. Its `Load()` is a state machine, and `IsBoard()` looks ahead to
see if the following lines are enough for a board.

## 4. What is a board

The rules are taken from `IsABoardLine()` and `IsBoard()` in SokobanYASC. They apply to decoded rows,
because one line can have several rows, separated by `|`.

- **A row starts with a wall or a box on goal**, not counting floors before it. The specification
  requires it for both ends of a row. SokobanYASC checks only the start, and so do we.
- **A row has no count without something to repeat.** In `#1`, `#1)` and `#1|` the digit is not a
  count, so the line is a title.
- **A floor-only row is fine**, but it is not enough to make a board.
- **At least three rows** are at least three tiles wide and have something besides floors. A smaller
  board can't be closed and have room to push a box, in any tessellation.
- **Short rows count too if there is a pusher and one row is wide enough.** Floors at the end of a row
  are often left out. Closed Sokoban, Hexoban and Octoban boards still have three wide rows then, but
  Trioban boards may not, because one wall is enough to close a triangle from above. Tessellation is
  not known yet at this point, so the rule is the same for all. The pusher is there to keep `***`,
  `*`, `***` text.

A line that can't be a row ends the board, and no blank line is needed. That is how `Mop` or `#1`
directly above a board is read as its title.

These things differ from SokobanYASC:

- SokobanYASC never counts short rows, with or without a pusher.
- Floor-only rows at the top and bottom are a part of our boards. SokobanYASC leaves them out.
- We don't limit the size of a board, only the length of decoded text, `Rle::MAX_DECODED_LEN`.
  SokobanYASC reads a line with a count that is too large as text.
- Run-length encoding with unpaired brackets is an error here.

### Broken run-length encoding

Text that can't be decoded must not silently become notes. `is_board_block()` then counts rows as
they are written, and ignores their width, because `5#` is two characters. The block is accepted as a
board, and parsing it reports the error with a line number.

## 5. What are moves

- **All letters of the line are moves in the tessellation of the puzzle.** SokobanYASC accepts only
  `u d l r`, so there `Sue` is always text. We get the same result for Sokoban puzzles.
- **The block has at least one move or bracket.** `*` marks the current move, so without this rule
  `***` in notes would be a saved game.
- **The block doesn't end with a digit.** That makes `ur2` text. When there are moves above such a
  line, only that line is text, and it goes to notes of the saved game.

The last rule is about the end of the block and not about each line. `MovesToTextLines()` in SokobanYASC
breaks moves after every 70 characters and doesn't look at what it breaks, so `4U` can end up as `4`
at the end of one line and `U` at the start of the next.

These things differ from SokobanYASC, see `IsAMoveLine()` and `LEGAL_MOVE_CHARACTERS`:

- `***` is moves there, because `*` is enough.
- Moves can end with a digit there. `ur2` is moves, and the count at the end is ignored.
- `{` and `}` are not move characters there. Lines with pusher changes are text, so SokobanYASC takes
  our saved games that have them for notes.

## 6. Titles and tags

From the specification: a title line is the last non-blank line before a board or moves, if there is
a blank line before it or if it is the only line there.

- **A known tag is never a title line.** `Title: Foo` directly below a board belongs to that board.
  The specification doesn't say this. Without the rule, it was used as the title of the next puzzle,
  and its own puzzle had no title. Known tags are in `KNOWN_TAGS` in `helpers.rs`.
- **`Game:` is a tag only with a known tessellation name.** `Game: 2` is a title where a title can be.
  Anywhere else it is an error, so that a typing error in the name isn't missed.
- **Other lines with a colon can be titles.** SokobanYASC rejects every line with `:`, and before the
  first puzzle also every line with `=`. See `ConvertLastLinesToATitle()`. We read
  `Level 1: Intro` as a title.
- **SokobanYASC removes `: \ * ? [ ] ; < > |` from titles**, also from those in a `Title:` tag.
  `Level 1: Intro` is shown there as `Level 1 Intro`. See `TITLE_ILLEGAL_CHARACTERS`.
- **A `Title:` tag wins over the title line.** SokobanYASC and JSoko do the same.

## 7. What `SokWriter` does to be read correctly

Each of these is there because something was lost without it.

- **Titles** go through `WrittenTitle`. If the title looks like a board or moves, or has `:` or `=`
  in it, the title line is a default one, ie. `Level 2`, and the real title is a `Title:` tag in
  notes. SokobanYASC would add the real title line to notes of the previous puzzle.
- **In formats without notes**, titles that we would misread ourselves are written in quotes.
  SokobanYASC also quotes titles that look like moves. Titles like `Level 1: Intro` stay as they are.
- **Lines in notes** that look like a board or moves are written in quotes. The quotes stay there
  after reading. Separators like `-----` are not quoted, because they are never read as a board.
- **Floor-only rows** have at least one `-`. If it is the first row, the title is also written as a
  tag, because SokobanYASC takes that row for the title line.
- **Short rows** get visible floors up to three tiles. Without them, a board with floors on the right
  could be written with too few wide rows, and SokobanYASC would take it for text.
- **Boards that would be read as text** are an error, `BoardNotAllowedByFileFormat`.
  `FileFormat::check_puzzles()` tests it with the functions that the reader uses, before anything is
  written. It has to test what `SokWriter::board_text()` returns and not `printed()`. Blank boards are
  silently left out.

`is_ambiguous()` is stricter than the reader. `Bob` in notes can't become a board any more, but other
programs may have weaker rules.

## 8. Known limits

- **`Dull` is always read as moves.** It is a valid saved game in every tessellation. SokobanYASC does
  the same.
- **`Dull` directly above moves is joined with them**, and `R` becomes `DullR`.
- **`Bob` directly above a board is its first row**, because it starts with a box on goal.
  SokobanYASC does the same.
- **Open boards are read in part or as text**, without an error. The first line that doesn't start
  with a wall ends the board. If three good rows follow, they are read as a board without its top
  rows. SokobanYASC does the same.
- **Moves can become notes** without an error, if the `Game:` tag is missing or wrong. Before, such a
  file failed to load. SokobanYASC does the same with moves it doesn't know.
- **A digit at the end of a board row** makes that line text, so a typing error there can cut the
  board in two.
- **`email` and `url` of a collection** are not written to `.sok`.

## 9. What SokobanYASC reads and we don't

None of this is in the specification, except for what is quoted in docs of `FileFormat`. It is listed
in `TODO.md`.

- Tabs in a board, as floors. We report an error.
- `W` as a wall.
- `>` at the start of a line, as in quoted e-mail.
- `<board>` and `</board>` tags around a board.
- `<...>` for jumps, an older form of `[...]`.
- Moves in chess notation, and comment lines between moves.
- Moves before the first board. They become a level without a board.
- `\` at the end of a line of moves.
- `; Foo` as a title line, also below the board.

## 10. Rejected ideas

- **A PEG grammar for the whole file**, like the ones for moves and run-length encoding. Every line
  can be text, so a grammar would need the same rules as above to decide when it isn't.
- **Patching single-line rules.** One fix for one-row boards made `Bob`, followed by `-----`, a board.
  Without the fix, the board `@$.` with notes `-----` was lost. Both have the same shape, so one of
  them had to be wrong.
- **Making the whole block text when one row can't be a row.** Open boards would then never be read in
  part. But `Mop` directly above a board would lose the puzzle, and SokobanYASC reads it correctly.
- **Accepting `Sue` as text only where a title can be.** It would keep the error for moves with a
  wrong `Game:` tag. But `Sue` inside notes or directly above moves would still make the whole file
  fail, and SokobanYASC reads both.
- **Writing small and open boards anyway, or leaving them out.** Both lose a puzzle without telling
  anyone.

## 11. How this was checked

On 2027-01-02 the old and the new reader were compared on 946 files with 69892 puzzles, from
SokobanYASC, JSoko, this repository and several puzzle archives.

- Of 69862 boards with three or more rows, 69859 were the same. The other three are open boards: two
  in `hexoban_parser_tests.sok` and one in a JSoko test file. The first two are now text, and the
  third is read without its top rows.
- The remaining 30 boards had one row. 29 were lines of ordinary text, like `.` or `#`, and one was
  `*+` in a forum quote.
- Seven more files could be read. One of them is `SokoSave_hexoban.sok`, where the title `dws001` was
  read as moves. That file is now in `hexoban-online-fr/` of the `sokoban-puzzles-archive` repository.
- 82 puzzles in two collections had the title of another puzzle, because of `Title:` tags directly
  below boards. 250 titles had a colon in them.
- No saved game became text.

`hard_titles_boards_and_notes_round_trip` in `src/io/sok_file_format.rs` writes and reads many
combinations of titles, boards and notes. When you find a new case, add it there.
