# sokoban-files

`sokoban-files` project implements reading and writing various
[Sokoban](https://en.wikipedia.org/wiki/Sokoban) file formats.

It supports `Sokoban`, `Hexoban`, `Trioban` and `Octoban`  game variants.

It supports `Classic`, `Sokoban+` and `Multiban` variants of game rules.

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

### Sokoban game variants

Along classic, square grid Sokoban, there exists few more variants having different game grid
(plane tessellation):

1. `Sokoban` - game is played on grid of squares
2. `Trioban` - game is played on grid of triangles where bottom left game board tile is triangle
   pointing up
3. `Hexoban` - game is played on grid of hexagons
4. `Octoban` - game is played on grid of alternating squares and octagons with bottom left board
   tile being octagon

### Sokoban rules variants

For each variant of game grid, there are three variants of game rules:

1. `Classic Sokoban` rules

   There is only one pusher on game board.

2. `Multiban` rules

   More than one pusher is present on game board. Classic rules of game apply to each of the
   pushers on board with additional rule that *pusher can't move through another pusher*

3. `Sokoban+` rules

   Boxes and goals are tagged with numbers or colors. Game is considered solved when all boxes
   are on goals *and when tags of each box and goal match*

### Sokoban game solving mode

Any combination of game rules and game grid can also be played in two different modes:

1. `Forward solving`

   Pusher can't pull box and can't move through boxes, walls or other pushers.

2. `Reverse solving`

   When game is started, positions of boxes and goals are switched and game starts in solved state.

   Pusher can only pull boxes, not push them. If position allows a pull, that pull is optional
   (pusher is allowed to move without pull even if pull is possible).

   Pusher is allowed to jump over boxes, walls and other pushers. Jumps are allowed only before
   first box had been pulled.

   When game is started in reverse solving mode, pusher may end up standing "on top" of a box. I
   that case first move for that pusher must be jump.

   Jumping after first pull can be optionally enabled if that helps searching for board
   solution.

## Dev notes

- use `cargo +nightly fmt` to format the code
- use `cargo check --workspace` and `cargo clippy --no-deps` to lint the code
- `cargo clippy` skips re-linting files unchanged since the last build (incremental cache); to get a
  fresh lint of all local source without recompiling dependencies use
  `cargo clean -p sokoban-files && cargo clippy --no-deps`

[SokobanYASC]: https://sourceforge.net/projects/sokobanyasc/
[Wikipedia Sokoban rules]: https://en.wikipedia.org/wiki/Sokoban#Rules
[Sokoban for Windows]: https://www.sourcecode.se/sokoban/
[XSokoban]: https://www.cs.cornell.edu/andru/xsokoban.html
