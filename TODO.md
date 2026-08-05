# TODO

## SokobanYASC board conditions

They probably exist for a reason, but we are not currently checking them... On the other hand, that
reasoning may be needed only when game session starts (out of scope for this crate) and may be
completely irrelevant when editing boards (which is actually in scope of this crate).

- first non empty square in each row must be a wall or a box on goal — `TileKind::can_start_a_row()`
  is that predicate, but nothing calls it yet
- allow empty rows / cols

## Reconstructing the board from `SavedGame`?

- `SavedGame` should be full solution, and verifying this is not in the scope - we should just
  assume it is
- we already have replay mechanism implemented

Can we reconstruct game board by replaying that `SavedGame`?

## Converting reverse `SavedGame` into forward one — done, with two limits

`SavedGame::converted_to_forward()`. The replay was enough: no solver and no game engine, only
pusher pathfinding (`StaticBoardAnalysis::pusher_path()`) to walk from the board's pusher cell to
where the inverted sequence has to start. See `CLAUDE.md`, "Inverting a reverse solution".

Two cases are rejected rather than converted, and **one design would lift both**: invert the sequence
while re-simulating it forwards, so the box occupancy at each point is known.

- **Multi-pusher boards** (`MultiplePushers`). Not intrinsically unconvertible: pushers are tracked
  by position only, never by identity, so the real precondition is that the *set* of reverse-final
  pusher positions equals the board's. With one pusher a prepended walk repairs the single
  difference; with several it is multi-agent routing — they block each other, order matters, and it
  can deadlock — plus every `{...}` section's endpoint has to be recomputed.
- **A jump between the first and the last pull** (`JumpInsideSolution`). Such a game already broke the
  reverse-mode rule that jumps precede the first pull. Note the reason it is rejected is *cost*, not
  impossibility: a jump across open floor could be replaced by a walk, but finding one needs the box
  occupancy at that moment, which is a second forward simulation with a BFS per jump.

## Static analysis - outer walls?

- it is useful to distinguish between inner and outer walls
- when rendering boards, inner walls can have shadow rendered

## Static analysis - corners?

We already have rudimentary but somewhat convoluted implementation. What it is missing is more
pathological edge cases for tessellations other than `Sokoban`. And tests...

> Note that a corner is defined by its two direct neighbours, a position `(x, y)` is a bottom-left
> corner if positions `(x − 1, y)` and `(x, y − 1)` are walls.

Detecting corners is again one of those things that solvers can use - it improves deadlock
detection. For our static, non game engine use cases, detecting corners is interesting as another
layer that sokoban puzzle editing can render while designing puzzles.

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
  mentioned in `./doc/dev-notes/zobrist-hash-canonical-pusher-position.md`)
- compare all combinations of rotated and mirrored boards between two boards
- of course, comparison should work only for boards of the same tessellation

## some useful links

[wrapping_coords2d](https://crates.io/crates/wrapping_coords2d)
Rust crate to translate between 1D indices and 2D coordinates with wrapping.

[Array2D](https://docs.rs/array2d/latest/array2d/)
Array2D provides a fixed sized two-dimensional array. It is more efficient and is easier to use than
a vector of vectors, i.e. `Vec<Vec<T>>`.

[hexgrid](https://github.com/RoguishStudios/hexgrid)
Hexagonal Grid Map Utility library based on [RedBlogGames hexagon
page](https://www.redblobgames.com/grids/hexagons/) and [Hex2d-rs](https://github.com/dpc/hex2d-rs)

[Grid parts and relationships](https://www.redblobgames.com/grids/parts/)
General overview of square, triangular and hexagonal grids

[Hexagonal Grids](https://www.redblobgames.com/grids/hexagons/)
Probably everything ever known about hexagonal grids...ever... :-)
