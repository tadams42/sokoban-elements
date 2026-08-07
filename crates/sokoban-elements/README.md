# sokoban-elements

[![CI](https://github.com/tadams42/sokoban-elements/actions/workflows/ci.yml/badge.svg)](https://github.com/tadams42/sokoban-elements/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/sokoban-elements.svg)](https://crates.io/crates/sokoban-elements)
[![Documentation](https://img.shields.io/docsrs/sokoban-elements)](https://docs.rs/sokoban-elements)
[![Rust](https://img.shields.io/badge/rust-1.88%2B-blue.svg?maxAge=3600)](https://github.com/tadams42/sokoban-elements)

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

## Examples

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

See [DEV_NOTES.md](https://github.com/tadams42/sokoban-elements/blob/main/DEV_NOTES.md) for how to
build, test and release this crate.

[SokobanYASC]: https://sourceforge.net/projects/sokobanyasc/
[Wikipedia Sokoban rules]: https://en.wikipedia.org/wiki/Sokoban#Rules
[Sokoban for Windows]: https://www.sourcecode.se/sokoban/
[XSokoban]: https://www.cs.cornell.edu/andru/xsokoban.html
