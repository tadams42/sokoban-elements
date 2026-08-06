# sokoban-elements

`sokoban-elements` crate implements reading and writing various
[Sokoban](https://en.wikipedia.org/wiki/Sokoban) file formats.

- it supports representation of `Sokoban`, `Hexoban`, `Trioban` and `Octoban` game variants
- it supports `Classic`, `Sokoban+` and `Multiban` variants of game rules
- it supports reading and writing of common Sokoban file formats like [SokobanYASC] `.sok`, [Sokoban
  for Windows] `.slc` and traditional [XSokoban] `.xsb`
- it can read and write whole collections as `.json`, with the `json` feature

Intended use is for any kind of sokoban program that needs to be able to read game files, have a
nice API for representing objects it had read, edit game boards and write edits back to files. Crate
provides many elements needed to build puzzle editor for any of supported game variants. And, even
game engines can benefit from static board features (corners, walls, initial piece positions, ...)
detected and represented by this crate:

- single crate that reads many sokoban file formats with all their quirks and gotchas implemented
  and tested
- static board analysis already detects important game board features like walls, playable area,
  piece positions and identification, ...
- all game board editing primitives and transformations (mirroring/rotation) are implemented here:
  for all supported tessellations

This crate is neither a game engine nor a solver, and does not aim to become one: it will not play
Sokoban for you, it does not validate moves against the rules, and it does not search for solutions.
What it does cover is everything around that - reading and writing the files, editing the board and
reporting what is on it - so that an engine or a solver has somewhere to start.

## About Sokoban

From [Wikipedia Sokoban rules], classic game rules are:

> The game is played on a board of squares, where each square is a floor or a wall. Some floor
> squares contain boxes, and some floor squares are marked as storage locations.
>
> The player is confined to the board, and may move horizontally or vertically onto empty squares
> (never through walls or boxes). The player can also move into a box, which pushes it into the
> square beyond. Boxes may not be pushed into other boxes or walls, and they cannot be pulled. The
> number of boxes is equal to the number of storage locations. The puzzle is solved when all boxes
> are at storage locations.

### Game variants

Along classic, square grid Sokoban, there exists few more variants having different game grid (plane
`tessellation`):

1. `Sokoban` - game is played on grid of squares
2. `Trioban` - game is played on grid of alternating triangles (▽ and △) where bottom left tile is
   triangle pointing up (△)
3. `Hexoban` - game is played on grid of hexagons
4. `Octoban` - game is played on grid of alternating squares and octagons with bottom left tile
   being octagon

### Sokoban rules variants

For each variant of game grid, there are three variants of game rules:

1. `Classic Sokoban` rules

   There is only one pusher on game board.

2. `Multiban` rules

   More than one pusher is present on game board. Classic rules of game apply to each of the pushers
   on board with additional rule that *pusher can't move through another pusher*

3. `Sokoban+` rules

   Boxes and goals are tagged with numbers or colors. Game is considered solved when all boxes are
   on goals *and when tags of each box and goal match*

### Sokoban game solving mode

Any combination of game rules and game grid can also be played in two different modes:

1. `Forward solving`

   Pusher can't pull box and can't move through boxes, walls or other pushers.

2. `Reverse solving`

   > Reversed Solving reverses the game, working from the solution back to the original puzzle.
   > Pusher no longer pushes boxes, but pulls them instead. This method completely eliminates the
   > need for box deadlock detection and prevention, as undesired states related to the position of
   > the boxes can never be reached.

   When game is started, positions of boxes and goals are switched and game starts in solved state.

   Pusher can only pull boxes, not push them. If position allows a pull, that pull is optional
   (pusher is allowed to move without pull even if pull is possible).

   Pusher is allowed to jump over boxes, walls and other pushers. Jumps are allowed only before
   first box had been pulled.

   When game is started in reverse solving mode, pusher may end up standing "on top" of a box. In
   that case first move for that pusher must be jump.

   Jumping after first pull can be optionally enabled if that helps searching for board solution.

   A reverse solution is a forward solution played backwards, so it can be converted into the
   forward solution of the same puzzle - but this is out of scope for this crate.

## Usage

```rust
use sokoban_elements::*;

fn main() -> Result<(), BoardSyntaxError> {
   let board_text = [
      "    #####",
      "    #   #",
      "    #$  #",
      "  ###  $##",
      "  #  $ $ #",
      "### # ## #   ######",
      "#   # ## #####  ..#",
      "# $  $          ..#",
      "##### ### #@##  ..#",
      "    #     #########",
      "    #######",
   ]
   .join("\n");

   let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;

   assert!(board[(5, 2)] == TileKind::Box);

   Ok(())
}
```

## Dev notes

This repository is a `cargo` workspace. The library lives in `crates/sokoban-elements`;
`crates/manyban-engine` is an unpublished game engine built on top of it. Every command below is run
from the workspace root.

Formatting the code of this crate requires `nightly`:

```sh
cargo +nightly fmt
```

It can be useful to build docs with warnings:

```sh
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features --package sokoban-elements
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features --package manyban-engine
```

Linting requires `--all-targets` and `--all-features` so that it lints both, the code using optional
crate features and the code for tests:

```sh
cargo check --workspace --all-targets --all-features
cargo clippy --no-deps --workspace --all-targets --all-features
```

`clippy` skips re-linting files unchanged since the last build (incremental cache). To get a fresh
lint of all local source without recompiling dependencies use:

```sh
cargo clean --package sokoban-elements --package manyban-engine
cargo clippy --no-deps --workspace --all-targets --all-features
```

Running tests requires `--all-features` so that tests using optional crate features are also ran:

```sh
cargo test --all-features
```

There are `cargo` aliases set up for most of these commands in `./.cargo/config.toml`:

```sh
cargo chk
cargo clp
cargo docs
cargo tests
cargo nextests
cargo self-clean
```

Two grammar files are generated and must not be edited by hand:
`crates/sokoban-elements/src/rle/grammar.rs` and
`crates/sokoban-elements/src/saved_game/grammar.rs`. Edit the `grammar.peg` beside them and
regenerate; the commands, including the ones for the railroad diagram SVGs used in the docs, are
recorded at the top of the matching `parser.rs`.

This file and `crates/sokoban-elements/src/lib.rs.md` (the included crate documentation) share a
prefix: everything from the title down to and including the `## Usage` heading is byte-identical in
both, and they diverge deliberately below it. Nothing enforces that, so after editing either file
above that heading, check that this prints nothing:

```sh
diff <(sed '/^## Usage/q' README.md) <(sed '/^## Usage/q' crates/sokoban-elements/src/lib.rs.md)
```

[SokobanYASC]: https://sourceforge.net/projects/sokobanyasc/
[Wikipedia Sokoban rules]: https://en.wikipedia.org/wiki/Sokoban#Rules
[Sokoban for Windows]: https://www.sourcecode.se/sokoban/
[XSokoban]: https://www.cs.cornell.edu/andru/xsokoban.html
