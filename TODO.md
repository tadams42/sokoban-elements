# TODO

## SokobanYASC board conditions

They probably exist for a reason, but we are not currently checking them... On the other hand, that
reasoning may be needed only when game session starts (out of scope for this crate) and may be
completely irrelevant when editing boards (which is actually in scope of this crate).

- first non empty square in each row must be a wall or a box on goal
- allow empty rows / cols

## Reconstructing the board from `SavedGame`?

- `SavedGame` should be full solution, and verifying this is not in the scope - we should just
  assume it is
- we already have replay mechanism implemented

Can we reconstruct game board by simply replaying the `SavedGame`?

## Converting reverse `SavedGame` into forward one?

Do we need solver / game engine for this, or our replay mechanism is enough? Conversion would have
to include `GameBoard`, of course.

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

## SaveGame replay - reverse mode

What does it mean to switch boxes' and goals' positions when `Sokoban+` is active?

1. Nothing, all boxes and goals are equal. Switch first, assign IDs after.
2. Only boxes and goals in the same `Sokoban+` group may switch positions. This means that blindly
   switching positions without taking into account "before" and "after" IDs may give different
   results.

Do the two above result in different replay of the same `SavedGame`? Or in different `is_solved()`
outcome for reverse mode saved games?

## Duplicate board checker?

Detects that ie. all following boards are 100% similar

```
######   ######   ######   ######
#@ $.#   # @$.#   #  $.#   #  $.#
#  $.#   #  $.#   #@ $.#   # @$.#
######   ######   ######   ######
```

Maybe we can even calculate some kind of similarity percentage?

Comparison of two boards:

- union of playable areas only: must use normalized board -> trim -> remove outer walls (or
  normalize them, fixing jagged edges)
- normalize position for every pusher (canonical position of pusher inside of it's reachable area
  mentioned in section on Zobrist hashing)
- compare all combinations of rotated and mirrored boards

## Rotating boards?

How can we even rotate boards in our current representation?

- in some kind of UI, it is "easy" - we don't rotate the board, only the view of it and then
  translate coordinates and directions from view onto underlying board
- `Sokoban` tessellation is straightforward
- for other tessellations, applying rotation matrix will result in `float` coordinates that need
  to be retrofitted onto discrete 2D grid - and then outer ones need to be filled with floors
  - this is prone to infinitely many edge cases (?)
- also, definition of "size" of rotation step depends on `Tessellation`:
  - for `Sokoban` it is in steps of 90 degrees
  - for `Hexoban` that step is 60 degrees
  - ...
- `Hexoban` maybe has more than one valid mirroring axis?
- maybe alternative (internal) board representation could solve this? Graph? Not sure how would that
  help, just noting it here to remember later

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
