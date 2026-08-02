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

## Converting reverse `SavedGame` into forward one?

`SokobanYASC` implements this, but they have full game engine / solver.

Do we need solver / game engine for this, or our replay mechanism is enough? Conversion would have
to include `GameBoard` as a parameter, of course.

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

What does it mean to switch boxes' and goals' positions when `Sokoban+` is active? This
is not specified by `Sokoban+` rules, we are flying solo here. How I see it, there are
two choices:

1. nothing, all boxes and goals are equal: switch first, assign IDs after
2. or, only boxes and goals in the same `Sokoban+` group may switch positions

Does defining this one or the other way even matter: does it change outcome of ie.
`is_solved()` for reverse mode saved games?

Which of the definitions seems "more correct", since neither is strictly defined by
`Sokoban+` rules?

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
