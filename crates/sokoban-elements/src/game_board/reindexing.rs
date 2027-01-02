//! Moves tiles of a board to new positions without changing board geometry.
//!
//! Shape and neighbors of a tile are not stored anywhere, they follow from its `(x, y)`. So tiles
//! can't be moved by any offset: shifting a Trioban board by one column turns every triangle upside
//! down. Every edit that moves tiles has to find an offset that is a rigid motion of the tiling,
//! and this module is the only place that does it.
//!
//! See also: `board-geometry-and-transformations.md` in `doc/dev-notes/`.

use super::tile_grid::TileGrid;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) struct BoardRect {
    pub(super) left:   usize,
    pub(super) top:    usize,
    pub(super) width:  usize,
    pub(super) height: usize,
}

impl BoardRect {
    /// Covers the whole board of given size.
    pub(super) const fn whole(width: usize, height: usize) -> Self {
        Self {
            left: 0,
            top: 0,
            width,
            height,
        }
    }

    fn positions(self) -> impl Iterator<Item = (usize, usize)> {
        (self.top..self.top.saturating_add(self.height)).flat_map(move |y| {
            (self.left..self.left.saturating_add(self.width)).map(move |x| (x, y))
        })
    }
}

/// Offset that the caller asked for. Axis without one is free: tiles are moved next to the edge of
/// the new board, or one line away from it if that is what it takes to be rigid.
#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub(super) struct ExactOffset {
    pub(super) dx: Option<i64>,
    pub(super) dy: Option<i64>,
}

impl ExactOffset {
    pub(super) const fn horizontal(dx: i64) -> Self {
        Self {
            dx: Some(dx),
            dy: None,
        }
    }

    pub(super) const fn vertical(dy: i64) -> Self {
        Self {
            dx: None,
            dy: Some(dy),
        }
    }
}

/// New board size, and new position for each of the moved tiles.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Reindexing {
    pub(super) width:  usize,
    pub(super) height: usize,

    /// Pairs of old and new position
    pub(super) moves: Vec<((usize, usize), (usize, usize))>,
}

impl Reindexing {
    /// Finds new positions for tiles in `source`.
    ///
    /// `map` is the geometric part, and may return negative coordinates. `shift` moves its results
    /// by `(dx, dy)`, or returns `None` if that is not a rigid motion.
    ///
    /// Tiles are moved next to the top and left edge if that is rigid. Otherwise one line of floor
    /// is added there, a column or a row, whichever gives the smaller board. If they are the same,
    /// it is a column.
    ///
    /// Result depends only on positions, never on which tiles are floor.
    pub(super) fn new(
        source: BoardRect, exact: ExactOffset, map: impl Fn(i64, i64) -> (i64, i64),
        shift: impl Fn((i64, i64), (i64, i64)) -> Option<(i64, i64)>,
    ) -> Self {
        let mapped: Vec<_> = source
            .positions()
            .map(|(x, y)| ((x, y), map(to_i64(x), to_i64(y))))
            .collect();

        let (Some(min_x), Some(min_y)) = (
            mapped.iter().map(|(_, (x, _))| *x).min(),
            mapped.iter().map(|(_, (_, y))| *y).min(),
        ) else {
            // Nothing is left of the board, so there is nothing to keep rigid either.
            return Self::default();
        };

        // Extra `-1` is for shifts that move tiles to the right on their own, as Hexoban does in
        // odd rows. If all tiles are in such rows, they leave the first column empty. In all other
        // cases it puts tiles off board and is skipped.
        //
        // Adding both a column and a row is never needed. Trioban and Octoban are then rigid
        // without either of them, and Hexoban with only the row.
        let mut best: Option<((bool, usize), Self)> = None;
        for (extra_x, extra_y) in [(-1_i64, 0_i64), (0, 0), (1, 0), (0, 1)] {
            if (exact.dx.is_some() && extra_x != 0) || (exact.dy.is_some() && extra_y != 0) {
                continue;
            }
            let offset = (
                exact.dx.unwrap_or(-min_x) + extra_x,
                exact.dy.unwrap_or(-min_y) + extra_y,
            );

            let Some(moves) = mapped
                .iter()
                .map(|(from, to)| {
                    let (x, y) = shift(*to, offset)?;
                    Some((*from, (usize::try_from(x).ok()?, usize::try_from(y).ok()?)))
                })
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };

            let width = moves.iter().map(|(_, (x, _))| x + 1).max().unwrap_or(0);
            let height = moves.iter().map(|(_, (_, y))| y + 1).max().unwrap_or(0);

            // Strict `<` and order of candidates are what makes a column win over a row.
            let is_line_added = extra_x > 0 || extra_y > 0;
            let cost = (is_line_added, width.saturating_mul(height));
            if best.as_ref().is_none_or(|(best_cost, _)| cost < *best_cost) {
                best = Some((
                    cost,
                    Self {
                        width,
                        height,
                        moves,
                    },
                ));
            }
        }

        // Every tessellation has a rigid offset, so this fallback is not expected to be used. Not
        // moving tiles is always rigid, and unlike an empty board, it doesn't lose any of them.
        best.map_or_else(|| Self::unmoved(source), |(_, reindexing)| reindexing)
    }

    /// Keeps tiles in `source` at their old positions.
    fn unmoved(source: BoardRect) -> Self {
        Self {
            width:  source.left.saturating_add(source.width),
            height: source.top.saturating_add(source.height),
            moves:  source.positions().map(|at| (at, at)).collect(),
        }
    }

    /// Grid with tiles at their new positions, and floor everywhere else.
    pub(super) fn applied_to(&self, grid: &TileGrid) -> TileGrid {
        let mut retv = TileGrid::new(self.width, self.height);
        for (from, to) in &self.moves {
            retv[*to] = grid[*from];
        }

        retv
    }
}

pub(super) fn to_i64(value: usize) -> i64 {
    // Boards are orders of magnitude smaller than this bound; saturation is unreachable.
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_no_offset_is_rigid_tiles_stay_where_they_are() {
        let source = BoardRect {
            left:   1,
            top:    2,
            width:  2,
            height: 1,
        };

        let reindexing =
            Reindexing::new(source, ExactOffset::default(), |x, y| (-y, x), |_, _| None);

        assert_eq!(
            reindexing,
            Reindexing {
                width:  3,
                height: 3,
                moves:  vec![((1, 2), (1, 2)), ((2, 2), (2, 2))],
            }
        );
    }
}
