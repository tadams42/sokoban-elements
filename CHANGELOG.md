# Changelog

Notable changes to `sokoban-elements`.

## unreleased

## v0.4.0 (2027-01-02)

### Breaking changes

- `DirectionsSetIter` and the iterator returned by `Point2D::neighbors()` are no longer `Copy`. Advancing a copy left the original where it was. Use `clone()` where a copy is needed.
- `FileFormat::save_to_file()` has no `self` argument. Call `FileFormat::save_to_file(&collection, path, None)`. The format was always taken from the file extension, so `FileFormat::Json.save_to_file(..)` with a `.sok` path wrote a `.sok` file.
- `SokobanPlus::parsed()` and `parsed_legacy()` return the new `SokobanPlusSyntaxErrorKind::InvalidPlusID` for a `Sokoban+ ID` larger than `PlusID::MAX`, with `PieceIdError` as its source. Before, they returned `ParseIntError`.
- The `serde` and `json` cargo features are removed, and what they enabled is always available. Remove them from `features` in your `Cargo.toml`, because `cargo` rejects unknown features.
- `StaticBoardAnalysis::new()` takes a `&GameBoard` and optional `SokobanPlus`, instead of tiles, size, tessellation and `SokobanPlus`. If you have only tiles, make a board with `GameBoard::parsed_from_tiles()` first.
- `StaticBoardAnalysis::build_pusher()`, `build_box()` and `build_goal()` are now `Pusher::new()`, `Boxbox::new()` and `Goal::new()`. Arguments and errors are the same.
- Reading `.sok` and the other text formats follows the rules of SokobanYASC for boards. A board has at least three rows that are at least three tiles wide and have something besides floors, and each row starts with a wall or a box on goal. When there is a pusher, only one of these rows has to be that wide, because floors at the end of a row may be left out. Anything else is read as text, without an error. Before, boards of any size and shape were read.
- Writing such a board to `.sok` and the other text formats returns the new `IoWriteErrorKind::BoardNotAllowedByFileFormat`, and nothing is written. `.json` and `.slc` still accept it.
- Reading `.sok` and the other text formats takes a line for moves only if all its letters are moves in the tessellation of the puzzle. If the `Game:` tag is missing or wrong, moves can become notes without an error. Before, reading the file failed.
- `GameBoard::normalize()` calls `enclose()` first, so its result is always a closed board and can be larger than the original. Before, a playable area that reached the board edge got no walls there, and on Trioban, Hexoban and Octoban boards it could become larger.

### Added

- `IoWriteErrorKind` and `IoWriteError::kind()`, which tell why writing failed. Before, only the message did.
- `PlusID::MAX`, the largest valid `PlusID`. `BoxID`, `GoalID` and `PusherID` already had `MAX`.
- `SokobanPlus::validate_for()` checks `Sokoban+ IDs` against a board and returns the new `SokobanPlusValidity`. It reports IDs of boxes and goals that the board doesn't have, and IDs of boxes that don't match IDs of goals. Parsing and reading files still accept such data.

### Changed

- The minimum supported Rust version is 1.96. Before, it was 1.88.
- `FileFormat::read()` needs only `BufRead`, and no longer `Seek`. It can read from `std::io::stdin().lock()` or from `&[u8]`.
- Messages of `TooManyBoxes`, `TooManyGoals` and `TooManyPushers` errors name the limit, like `BoxID::MAX + 1`, instead of printing it as a number.

### Fixed

- Reading `.slc` keeps rows without text, like `<L></L>`, as floors. Before, they were left out and the board had fewer rows.
- `ln` in all variants of `IoReadErrorKind`, and in error messages, is a line number that starts from 1. Before, it was one too low for `.sok` and the other text formats, and a byte offset or `0` for some `.slc` errors. An error in `boxorder` no longer has the line of `goalorder`.
- `IoReadError`, `IoWriteError`, `BoardSyntaxError` and `SavedGameSyntaxError` are `Send` and `Sync`. They can be sent to another thread and converted to `Box<dyn Error + Send + Sync>` or `anyhow::Error` with `?`.
- `InvalidHexobanLayout` errors have the position of the first character that breaks the layout. Before, it was usually one column too far, or `(0, 0)` when that character was the last one in its row.
- `SokobanPlusSyntaxErrorKind::TooManyPlusIDs` errors have `PieceIdError` as their source, and their message gives the correct maximum, `BoxID::MAX + 1` or `GoalID::MAX + 1`. Before, it was one too low.
- Deserializing `SokobanPlus` returns an error when `boxorder` has more than `BoxID::MAX + 1` slots or `goalorder` more than `GoalID::MAX + 1`, even if the extra ones are `null`. `SokobanPlus::parsed()` already did the same for extra zeros.
- `GameBoard::printed(false)` prints a floor-only row as `-` instead of a blank line. Before, writing a board with such a row with default settings lost data: `.sok` and the other text formats read it back as two puzzles or without its outer rows, and `.slc` dropped the row.
- `SavedGame::parsed()` sets the correct `current_move_idx` when moves before the `*` marker are run-length encoded. Before, `3u*r` gave 1 instead of 3.
- Writing `.sok` keeps the title of the first puzzle when the collection has no title, author or notes.
- Writing `.sok` keeps titles that look like a board row, moves or a tag, like `Bob`, `Dull` or `Author: Me`, by writing them as `Title: Bob` in notes. `.xsb`, `.txt`, `.hsb` and `.tsb` have no notes, so there the title is written in quotes. Before, such titles were read back as extra puzzles or saved games, or the whole file failed to load.
- Writing `.sok` also writes titles with `:` or `=`, like `Level 1: Intro`, as `Title: Level 1: Intro` in notes, and the title line is a default one. SokobanYASC doesn't accept such title lines, so it lost these titles.
- Writing `.sok` puts quotes around lines in notes that look like a board row or moves. Before, they were read back as extra puzzles or saved games, or the whole file failed to load.
- Writing `.sok` and the other text formats replaces line breaks in titles, authors and other one-line values with spaces. Before, the title was lost.
- Reading `.sok` and the other text formats accepts titles and notes that look like a board row or moves, like `#1`, `Bob`, `Sue` or `dws001`. Before, they were read as an extra puzzle, or the whole file failed to load. Titles like `Mop` and `#1` can also be directly above the board.
- Reading `.sok` and the other text formats doesn't use tags as titles, except for `Game: 2` and others with an unknown tessellation name. Before, `Title: Foo` directly below a board became the title of the next puzzle, and its own puzzle had none.
- Reading `.sok` and the other text formats keeps a saved game when a line that ends with a digit, like `r1`, is directly below it. The line becomes a note. Before, reading the file failed.
- Reading `.sok` and the other text formats keeps lines like `-----` and `***` in notes as text. Before, they were read as an extra puzzle.
- `GameBoard::enclose()` no longer makes the playable area larger. On Trioban, Hexoban and Octoban boards that are open on more than one edge, some of the added tiles stayed floor, and the board could stay open. Now all of them are walls.
- Writing a puzzle that isn't Sokoban to `.slc` returns an error, as documented. Before, the puzzle was left out without an error.
- `FileFormat::save_to_file()` keeps the existing file when the collection has a puzzle with a tessellation that the file format doesn't allow. Before, it returned an error, but the file was already overwritten. `FileFormat::write()` also writes nothing in that case.
- Reading boards and saved games no longer panics on some run-length encoded data. Counts that are too large, like `99999999999999999999999#`, are an error, and so is anything that decodes to more than 16 MiB. Characters outside of ASCII can have a count.
- `WriterSettings::wrap_savegame_lines_at` can be zero, which means no wrapping. Before, writing a saved game panicked.

## v0.3.0 (2026-12-29)

### Breaking changes

- `StaticBoardAnalysis::new()` returns `InputSizeNotMatchedByDeclaredSize` when it gets too few tiles. Before, only too many tiles were an error.
- `StaticBoardAnalysis::significant_walls()` returns every non-playable position that shares an edge or a vertex with the playable area. Trioban results now include triangles that touch it only at a point. Sokoban results no longer include positions next to unreachable floors. `GameBoard::normalize()` keeps these walls, so its results can change too.
- Writing run-length encoded data is no longer supported. `WriterSettings::rle_encode` is removed. Reading it still works.

### Added

- `StaticBoardAnalysis::enclosed_area()` returns walls and floors inside of the board outline that no pusher can reach or touch. Renderers can draw them as wall tops.
- `StaticBoardAnalysis::outer_walls()` and `inner_walls()` split significant walls into the board outline and everything inside of it.
- A glossary of board analysis terms, and more example images, in the `StaticBoardAnalysis` docs.

### Fixed

- `StaticBoardAnalysis::corners()` finds Hexoban corners whose walls are not next to each other.
- `StaticBoardAnalysis::corners()` no longer reports Octoban octagons that a box can still leave diagonally, and finds ones it used to miss.
- `StaticBoardAnalysis::corners()` treats the board edge as blocking a box, which matters for boards that are not closed.
- `StaticBoardAnalysis::outer_area()` no longer panics when only one board dimension is zero.
