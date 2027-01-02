# CLAUDE.md

This file records what an edit can break with **no compiler, test or CI signal**. It leaves out
anything that a red build, a failing test or a `///` comment at the point of edit already tells you.

## What this repository is

A `cargo` workspace with two members:

| crate                     | role                                                                      |
| ------------------------- | ------------------------------------------------------------------------- |
| `crates/sokoban-elements` | the library, for parsing and writing boards, saved games and file formats |
| `crates/manyban-engine`   | game engine built on it, `publish = false`                                |

Bare `src/…` and `doc/…` paths below are relative to **`crates/sokoban-elements/`**. The engine has
its own `CLAUDE.md`, with paths relative to its own crate. Commands run from the **workspace root**.

**The dependency edge is one-way: `manyban-engine → sokoban-elements`.** Nothing in
`sokoban-elements` may call the engine, not even a test, because a dev-dependency back would be a
cycle. Check this first when something "obviously" belongs on the other side.

## Commands

```sh
cargo +nightly fmt                              # ALWAYS nightly, see below
cargo test                                      # lib tests + doctests
cargo test game_board::tests                    # one module, submodules included
cargo test it_pads_short_rows                   # substring filter, may match several tests
cargo test game_board::tests::test_parsing::it_pads_short_rows_to_board_width -- --exact   # one
```

`.cargo/config.toml` defines aliases with the flags this workspace needs. Prefer them over the long
forms:

```sh
cargo chk        # check   --workspace --all-targets
cargo clp        # clippy  --no-deps --workspace --all-targets
cargo tests      # test    --workspace   (`cargo tests --doc` for doctests only)
cargo docs       # doc     --no-deps --package sokoban-elements
cargo nextests   # nextest run --workspace --show-progress only
cargo self-clean # cleans build artifacts only for crates in this workspace
```

- `cargo nextests` is much faster but **runs no doctests**, and a lot of behavior is covered only
  there. Pair it with `cargo tests --doc`.
- `cargo docs` denies rustdoc warnings through `[build] rustdocflags` in `.cargo/config.toml`. Don't
  change that key to `[env] RUSTDOCFLAGS`, which does nothing. The comment on it explains why.
- docs.rs is configured by `[package.metadata.docs.rs]` in `crates/sokoban-elements/Cargo.toml`. The
  same block in the workspace `Cargo.toml` would have no effect.

**Formatting requires nightly.** `.rustfmt.toml` uses nightly-only options. Plain `cargo fmt` on
stable warns about them, then **reformats everything without them** and exits with 0. Run
`cargo +nightly fmt`, then `git diff --stat`. If it changed files you didn't touch,
`git checkout --` them. This used to happen with the two generated `grammar.rs` files.

## Architecture

Both crates are library-only. Don't add `src/main.rs` or `src/bin/` unless a binary is wanted:
`cargo` finds them on its own and adds a binary target to every build and test run.

Every module in `src/lib.rs` is private, and the public API is a flat list of `pub use`. So:

- Inside the crate, refer to types as `crate::TileKind`, never by module path. Doc examples use
  `use sokoban_elements::*;`.
- A new public type has to be added to that list, otherwise callers can't name it.
- **Moving a type between modules is not a public API change.** Files can be reorganized freely.

Submodules are usually grouped around one main type: `game_board` declares `GameBoard` and has its
helpers in `game_board/`. `saved_game`, `piece` and `sokoban_plus` follow the same pattern.

## Tessellation dispatch

Most behavior depends on the tessellation of the board. To keep the API simple, **no public traits
and no generics** are used for this. The parent type does `match self.tessellation` and calls into a
submodule for that tessellation. `Tessellation` and `SavedGame` do exactly that.

Board text is shared between tessellations, so `parsed()` and `printed()` of `GameBoard` call types
that implement the internal traits `BoardParser` and `BoardPrinter` from `src/game_board/parser.rs`.
`Hexoban` overrides both and the others use the defaults.

**Don't try to unify these two systems.** Follow the local pattern.

Editing a board has no dispatch of its own. `resizing.rs` and `transform.rs` take `Tessellation` as
an argument, and ask it which moves are allowed: `shifted_raw()` for resizing,
`is_rigid_translation()` and `transformed_raw()` for mirroring and rotation.

- **Never add a `_` arm to a `match` on `Tessellation`.** Without one, a new variant is a compile
  error at every `match`. That is also why the enum has no `#[non_exhaustive]`.
- **A wrong arm compiles.** `Tessellation::Sokoban` that calls `hexoban_board::do_something()` is
  caught only by tests.
- **`variant_name()` and `SokNotesTags::tessellation_named()` have to agree.** They are in
  `writer.rs` and `reader.rs` under `src/io/sok_file_format/`. The writer matches on the variant, so
  a new one is a compile error there. The reader matches on text, so a new tessellation would be
  written under a name that the reader rejects.

## GameBoard

1. All rows have the same width.
2. A board without columns or without rows is empty.

The private type `TileGrid` from `src/game_board/tile_grid.rs` enforces this, so methods that edit
a board don't have to. **Keep its fields private, and don't add a method that changes the number of
tiles in place.** An edit that changes the size makes a new grid.

**An edit that moves tiles must go through `Reindexing`** from `src/game_board/reindexing.rs`. It
finds an offset that keeps tile shapes and neighbors. Copying tiles to other positions directly
compiles, and breaks every tessellation except Sokoban.

`GameBoard::normalize()` is a _destructive_ operation. It rewrites board content: turns every
non-playable tile into floor, reconstructs walls and crops. Two things are easy to break:

- It keeps `playable_area ∪ significant_walls`, and crops to the same set. Cropping only to
  `bounds(significant_walls)` would delete a playable tile on the board edge, because there is no
  position next to it that could become a significant wall.
- `playable_area()` is a flood fill that starts from pushers. A board with **no pusher** has no
  playable area and no significant walls, so `normalize()` returns early.

**The order in which `enclose()` grows the board matters: Bottom, Right, Top, Left.** Only Top and
Left move content and may add a perpendicular padding line. In another order, a board that is open
on two edges would get different dimensions.

Resizing, mirroring, rotation and enclosing are described in docs of `GameBoard` and its methods.
The theory is in `doc/dev-notes/board-geometry-and-transformations.md`.

## The manyban-engine crate

The engine answers questions about _playing_ a board: replaying a saved game, playability, pusher
paths, Zobrist hashing. `sokoban-elements` handles what is written on it. See
**`crates/manyban-engine/CLAUDE.md`**, which is loaded when you work in that directory.

`StaticBoardAnalysis` and `SokobanPlus::validate_for()` stay in `sokoban-elements`, because they look
at a single board state and never at a series of them. When engine work needs something from this
side, add an accessor here.

## Text formats and generated PEG parsers

Boards and saved games may be run-length encoded, and `Rle` decodes them before parsing. Both RLE
and saved games have PEG grammars parsed with `peginator`.

**This crate reads RLE and never writes it.** Writing was removed on purpose, together with
`Rle::encode()` and `WriterSettings::rle_encode`. No test would fail if someone added it back.

`src/rle/grammar.rs` and `src/saved_game/grammar.rs` are **generated, never edit them by hand**.
Edit the `grammar.peg` next to them and regenerate. The commands, including the ones for SVG
diagrams in docs, are at the top of `src/rle/parser.rs` and `src/saved_game/parser.rs`. Run them
from `crates/sokoban-elements/`.

**Nothing in `.sok` marks a board or moves, so both are recognized by their characters.** `Bob`
looks like a board row and `Dull` looks like moves. Read
`doc/dev-notes/file-formats.md` before changing any of this. Two things break silently:

- **`SokReader` decides for blocks of lines, never for a single line.** `is_board_line()` and
  `is_saved_game_line()` only look at characters. `is_board_row()` with `is_board_block()`, and
  `is_moves_line()` with `is_moves_block()`, decide.
- **In `SokWriter`, titles go through `WrittenTitle`**, notes through `write_notes()` and one-line
  values through `construct_tagged()`. Free text written in any other way can be read back as an
  extra puzzle, or make the whole file unreadable. `FileFormat::check_puzzles()` refuses boards that
  would be read as text. It has to test what `SokWriter::board_text()` returns, because that is what
  gets written. Text printed in any other way can have rows of a different width.

The rules are public, in docs of `FileFormat::SokobanYASC`, so keep them up to date.

## Error type convention

Each subsystem that can fail has a public `XxxErrorKind` enum and a newtype
`XxxError(Box<ErrorPayload>)` with `kind()`, a hand-written `Display` and `Error::source`. The `Box`
keeps `Result` small. A boxed source is `Box<dyn Error + Send + Sync>`, otherwise the whole error is
neither `Send` nor `Sync`. Do the same for new errors. There is no `thiserror` or `anyhow` dependency.

`SokobanPlus::validate_for()` is not an error but a report, a struct with a `bool` flag for each
broken rule. **Don't call it from `parsed()`, file readers or `Puzzle`.** One bad `goalorder` would
make a whole collection unreadable, and that puzzle can still be played without `Sokoban+`.

## ID newtypes and piece structs

`BoxID`, `GoalID` and `PusherID` are in `src/piece/piece_id.rs`, `PlusID` is in
`src/sokoban_plus/plus_id.rs`. Each file has its own `macro_rules!` for trait impls, and they differ
on purpose:

- `BoxID`, `GoalID` and `PusherID` have `From<u8>`, because every `u8` is valid, and `TryFrom` for
  the other nine integer types.
- `PlusID` wraps a `NonZeroU16`. `PlusID::new(0)` is an error, so it has **no `From` at all**.
- `PartialEq` in the other direction is left out on purpose. See the comment in either file.

`src/piece/board_pieces.rs` has plain structs `Pusher`, `Boxbox` and `Goal`. `Boxbox` has that name
because `Box` is taken. Their `new()` checks ID limits and is `pub` because the engine needs two of
them. `GameBoardUtilities::starting_boxes_and_goals()` builds boxes from goal tiles and goals from
box tiles in `SolvingMode::Reverse`.

## Serde and JSON

Both are always available, and the crate has no cargo features. JSON is one of the file formats this
crate exists to read and write, so don't make it optional again.

`FileFormat::Json` is in `src/io/json_file_format.rs`. `src/io/tests_data/small_collection.json` is
generated from its `.sok` twin, so regenerate both together.

Most types only need `serde::Serialize, serde::Deserialize` in their `#[derive(..)]`, with full
paths.

`GameBoard`, `SavedGame` and `SokobanPlus` have private fields and rules that only their
constructors enforce. Each has a hand-written impl in `mod serde_impl` at the bottom of its file,
which uses a private `XxxRepr` struct with `deny_unknown_fields`:

- `GameBoard` → `{ tessellation, board }`. It writes `printed(true)` and reads with `parsed()`.
  **`printed(true)` matters.** With `false`, floor columns on the right edge are lost.
- `SavedGame` → `{ tessellation, moves, title, solved_by, notes, current_move_idx }`. There is no
  `solving_mode`, because a reverse game starts with `[]`. Empty `moves` is the empty forward game.
  That is a special case, because `parsed("")` fails.
- `SokobanPlus` → `{ boxorder, goalorder }` as dense `Vec<Option<PlusID>>`. Clients in other
  languages then don't have to know that "no ID" is `0` in the text form, or `99` under
  `parsed_legacy()`. The text form is made from the same expansion, `plus_ids()` in
  `src/sokoban_plus.rs`, so don't add a second one.

The four ID newtypes use `serde(try_from = "u16", into = "u16")`. A bare `derive` would silently
skip their limits.

`skip_serializing`, `skip_serializing_if`, `skip_deserializing`, `flatten` and `untagged` are
**banned in the whole crate**, because compact formats write fields by position. `#[serde(default)]`
is fine. `deny_unknown_fields` is allowed only on the three `XxxRepr` structs, never on `Puzzle`,
`Collection` or settings. Nothing enforces any of this. The reasons are in the comments at the top
of `src/lib.rs` and in `src/puzzle.rs`.

Edition 2024 reserves `"#` inside raw strings, and board text is full of `#`. JSON fixtures with
boards need `r##"..."##`.

## Doc images are hosted, not shipped

Doc comments link images by absolute URL that points at `main`:

```text
https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/foo.png
```

**This is the only way that works on docs.rs.** Relative links to bundled images work locally and
are 404 once published. `exclude = ["doc/img/**"]` keeps the images out of the package.

**Never rename or delete a file in `doc/img/`.** Docs of every published version link to these
names, so pages that are already published would silently lose the image. Replacing the contents is
fine and updates all published versions without a release.

`scripts/check_doc_images.py` (the `doc image links` CI job) checks the names, also against all `v*`
tags. It works offline, and `cargo doc` doesn't check images either, so nothing tells you that a URL
is broken. After adding an image, push it and run the `curl` command from "Adding a new image" in
`DEV_NOTES.md`.

## Ignored directories

`scratchpad/` is for temporary scripts, notes and experiments. The codebase doesn't use it, so skip
it when analyzing the code.

## Conventions

### Lints

Lints are configured in the workspace `Cargo.toml`, and both crates use them unchanged. In practice:

- No bare `panic!`, `.unwrap()` or `.expect()` in library code. Use `unwrap_or_else`, `ok_or` or
  `checked_*`. Where a panic is the contract, ie. in `Index` impls, put `#[expect(clippy::panic)]`
  on the method.
- Give numeric literals an explicit type: `let position: usize = 4;`.
- Use `usize::from` and `TryFrom` instead of `as`.
- `unwrap` and `expect` are allowed in tests.

There are **zero** warnings now, keep it that way. Two things can hide one: warnings in test code
show up only with `--all-targets`, and `clippy` skips files it has already checked. Run
`cargo self-clean` first.

### Tests

Tests are in `#[cfg(test)] mod tests` at the bottom of the file they test. There is no `tests/`
directory.

- `use super::*;` and plain `#[test]` with `assert!`, `assert_eq!` or `assert_matches!`. No
  `rstest`, no `pretty_assertions`.
- Tests that can fail early return `Result<(), XxxError>` and use `?`.
- Names read like sentences, ie. `it_*` and `when_*`.
- A test may look at private state, ie. `board.data`, only when that state is what it is about.
- When leading spaces in board rows matter, write the board as an array with `.join("\n")` and not
  with `indoc!`.
- **A large `mod tests` is split by topic into `mod test_*`**, each with its own `use super::*;`.

**A test belongs to the module that has the code it tests.** That is not always where the public
function is:

- **`game_board.rs`**: what `GameBoard` itself promises. Each dispatching method reaches the right
  implementation, rules for empty boards, checks over `Tessellation::ALL`, and methods implemented
  there (`grow()`, `normalize()`, `enclose()`, serde).
- **`game_board/tile_grid.rs`**: the two rules about board shape.
- **`game_board/parser.rs`**: default bodies of `BoardParser` and `BoardPrinter`, which Sokoban,
  Trioban and Octoban share.
- **`game_board/resizing.rs`**: adding and removing lines, and trimming. That includes parity
  padding for Trioban and Octoban, which is one rule for both.
- **`game_board/transform.rs`**: mirroring and rotation, and the rule that picks an offset.
- **`game_board/<tessellation>_board.rs`**: text of Hexoban boards, and expected results of edits
  for that tessellation.
- **`src/tessellation/<tessellation>.rs`**: the coordinate maps, in `mod test_transforms`.
- **`manyban-engine`**: anything about _playing_ a board, even if the test looks like a board test.

Three traps:

- **A test that uses only Sokoban is usually not about Sokoban.** Most use it as the simplest board
  for something `GameBoard` promises. Move a test down only when it is _about_ the tessellation.
- **`trioban_board.rs` and `octoban_board.rs` are almost empty on purpose.** A test placed there
  would really test `game_board/parser.rs`, `game_board/resizing.rs` or `src/tessellation/`.
- **A parsing test that checks something about playing is still a parsing test.**

Test modules are **self-contained**. Each has its own copy of fixtures and helpers, and shares
nothing with its parent or siblings. This is on purpose, so don't merge the copies.
`assert_invariant()` and `assert_empty()` encode the two `GameBoard` rules, so if those change,
update every copy: `grep -rn 'fn assert_invariant' crates/`.

When you move a test into a submodule, its path changes, so update `--exact` filters and docs that
name it. If it has `#[rustfmt::skip]`, `rustfmt` won't fix its indentation either, so do that by
hand.

### Docs

- **Public docs of `sokoban-elements` should make sense without the engine**, which is unpublished.
  Avoid relying on its API or docs. Where it has to be mentioned, don't write `manyban-engine` but
  "game engine", "solver" or "optimizer". This covers `///` comments, `README.md`, `src/lib.rs.md`
  and `CHANGELOG.md`.
- `///` on public items, with headings like `# Examples`, `# Grammar` and `# Todo`.
- Use the shortest link that works: `[TileKind]` if the type is already imported, otherwise
  `[TileKind](crate::TileKind)`.
- Quotes from file format specifications use a `sok_file_format` or `txt` fence, so they aren't
  compiled.
- `# Todo` sections are design notes. Read them before changing code next to them.
- Doc examples are compiled and run. They hide `main`:

````rust
/// ```rust
/// use sokoban_elements::*;
///
/// # fn main() -> Result<(), BoardSyntaxError> {
/// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
/// #     Ok(())
/// # }
/// ```
````

Crate docs are in `src/lib.rs.md`. The real `README.md` and `LICENSE` are in
`crates/sokoban-elements/`, and the ones in the workspace root are symlinks for GitHub. Don't turn
that around, because `cargo` needs the real files inside the package.

**`README.md` and `src/lib.rs.md` are byte-identical from the title through the `## Examples`
heading**, badges included. Below it they differ on purpose. Nothing enforces this and it has gone
wrong before, so make every edit above that heading in both files, then run the `diff` command from
`DEV_NOTES.md`. When they disagree, `README.md` is right.

### Board text in examples

Doc examples write a board as an array of rows joined with `"\n"`, so that a reader can see the
board:

````rust
/// ```rust
/// #[rustfmt::skip]
/// let board_text = [
///     "#####",
///     "#@$.#",
///     "#####",
/// ]
/// .join("\n");
````

Don't use the one-line form `"#####|#@$.#|#####"`, except in examples about run-length encoding and
in the JSON example in docs of `GameBoard`, which shows the exact serialized string.

**`#[rustfmt::skip]` is needed.** `rustfmt` formats code in doc comments too, and it would put the
whole board on one line. Only a few of the widest boards survive without it.

- The attribute must be a **visible** line. `# #[rustfmt::skip]` does nothing, because `rustfmt`
  never sees hidden lines.
- It covers only the `let`. `rustfmt` still wraps the `GameBoard::parsed(..)` call below it.

Older tests write boards in all kinds of ways, and that is fine. In new tests prefer `indoc!`.

### Public API stability

`sokoban-elements` **is published on crates.io**, but it is pre-1.0 and has no known users. Breaking
the public API is fine: rename it, change it or delete it, with no deprecation period and no
`#[deprecated]`. Mark the commit subject with `!`, ie. `feat!:` or `refactor!:`.

Under semver rules of `cargo`, a breaking `0.x` release has to bump the **minor** version:
`0.3.x → 0.4.0`. Both crates always have the same version.

### Git

Conventional commit subjects (`feat:`, `fix:`, `refactor:`, `docs:`, `build:`), with type names in
backticks.

- Commit straight to `main`. Ordinary work needs no branch and no PR.
- Pushing `main` is fine without asking, because the user is the only maintainer. Wait until the
  commits need no more amends or rebases.
- **Never push a tag outside `/release`.** See "CI and releasing".

### Changelog

`CHANGELOG.md` is written by hand, never generated from commits. A commit that changes something a
user of `sokoban-elements` would notice adds its entry under `## unreleased` in the same commit. If
it changes something that is itself unreleased, edit the existing entry instead.

- Subsections, in this order and only when needed: `### Breaking changes`, `### Added`,
  `### Changed`, `### Fixed`. `/release` picks the version from them, so an entry in the wrong one
  gives a wrong version number.
- Entries are about `sokoban-elements` and don't say so. `manyban-engine` is unpublished and
  normally gets none.
- **Keep each entry on one line, however long.** The section becomes the GitHub release notes, and
  GitHub shows a line break inside an entry as a line break.
- **Don't rename the `## unreleased` heading**, and keep it when it is empty. `cargo release` finds
  it by exact text and adds `## vX.Y.Z (YYYY-MM-DD)` below it.

### CI and releasing

`ci.yml` runs on push and PR. It uses floating `stable` on purpose, so a new Rust release can turn
CI red on an unrelated commit. When that happens, fix the code and don't pin the toolchain.

`publish.yml` runs when a **`v*` tag is pushed**. It uploads `sokoban-elements` to crates.io, which
can't be undone, and then creates the GitHub release from `CHANGELOG.md`. Two things are easy to
break:

- crates.io ties trusted publishing to **this repository and the name of this workflow file**.
  Renaming the file breaks publishing until crates.io is updated.
- Upload and GitHub release have to stay in one workflow. A release created with the built-in
  `GITHUB_TOKEN` starts no other workflow, so an upload triggered by `release:` would never run.

`cargo release` only bumps, updates the changelog heading, commits and tags. Both crates move
together because `manyban-engine` names the version of `sokoban-elements` it depends on. **The full
procedure is the `/release` skill, `.claude/skills/release/SKILL.md`.** Only the user starts it.
