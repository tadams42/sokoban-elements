# TODO

## Reconstructing the board from `SavedGame`?

- `SavedGame` should be full solution, and verifying this is not in the scope - we should just
  assume it is
- we already have replay mechanism implemented
- this functionality belongs in `manyban-engine`

Can we reconstruct game board by replaying that `SavedGame`?

## Regenerate `octoban_corners.png`

It marks the octagon at `(10, 6)` as a corner. That was a bug in `StaticBoardAnalysis::corners()`: a
box can still be pushed away from there diagonally. Keep the file name, since published docs link to
it.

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
