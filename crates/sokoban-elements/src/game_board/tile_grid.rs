use std::ops::{Index, IndexMut};

use crate::TileKind;
use crate::utilities::checked_index_1d;

/// Tiles of a board, as a rectangle that can't be broken.
///
/// - All rows have the same width.
/// - A grid without columns or without rows is the empty grid. Width and height are then both zero.
///
/// Fields are private and no method gives out anything that could change the number of tiles. An
/// edit that changes the size makes a new grid.
///
/// Position `(0, 0)` is top left, `y` grows downward.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct TileGrid {
    /// Zero only when `tiles` is empty
    width: usize,

    /// Row major, length is always a multiple of `width`
    tiles: Vec<TileKind>,
}

impl TileGrid {
    /// Grid of floors
    pub(super) fn new(width: usize, height: usize) -> Self {
        if width == 0 || height == 0 {
            return Self::default();
        }

        Self {
            width,
            tiles: vec![TileKind::Floor; width.saturating_mul(height)],
        }
    }

    /// Grid as wide as the longest of `rows`. Shorter rows are padded with floors on the right.
    pub(super) fn from_rows(rows: &[Vec<TileKind>]) -> Self {
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);

        let mut retv = Self::new(width, rows.len());
        for (y, row) in rows.iter().enumerate() {
            for (x, tile) in row.iter().enumerate() {
                retv[(x, y)] = *tile;
            }
        }

        retv
    }

    /// Grid of row major `tiles`, or `None` if there are not exactly `width * height` of them.
    pub(super) fn from_tiles(tiles: &[TileKind], width: usize, height: usize) -> Option<Self> {
        if width.checked_mul(height) != Some(tiles.len()) {
            return None;
        }

        Some(Self {
            width: if tiles.is_empty() { 0 } else { width },
            tiles: tiles.to_vec(),
        })
    }

    pub(super) const fn width(&self) -> usize { self.width }

    pub(super) fn height(&self) -> usize { self.tiles.len().checked_div(self.width).unwrap_or(0) }

    /// All tiles in row major order
    pub(super) fn tiles(&self) -> &[TileKind] { &self.tiles }

    /// All tiles in row major order. Tiles can be replaced, but not added or removed.
    pub(super) fn tiles_mut(&mut self) -> &mut [TileKind] { &mut self.tiles }

    pub(super) fn rows(&self) -> impl Iterator<Item = &[TileKind]> {
        // An empty grid has no tiles to split, but chunks of zero length panic even then.
        self.tiles.chunks_exact(self.width.max(1))
    }

    pub(super) fn get(&self, x: usize, y: usize) -> Option<&TileKind> {
        self.tiles.get(self.position(x, y)?)
    }

    pub(super) fn get_mut(&mut self, x: usize, y: usize) -> Option<&mut TileKind> {
        let position = self.position(x, y)?;
        self.tiles.get_mut(position)
    }

    /// `x` is checked here, because one that is too large would end up in some of the next rows.
    fn position(&self, x: usize, y: usize) -> Option<usize> {
        if x < self.width {
            checked_index_1d(x, y, self.width)
        } else {
            None
        }
    }
}

impl Index<(usize, usize)> for TileGrid {
    type Output = TileKind;

    #[expect(clippy::panic)]
    fn index(&self, (x, y): (usize, usize)) -> &Self::Output {
        self.get(x, y)
            .unwrap_or_else(|| panic!("Invalid TileGrid index {:?}!", (x, y)))
    }
}

impl IndexMut<(usize, usize)> for TileGrid {
    #[expect(clippy::panic)]
    fn index_mut(&mut self, (x, y): (usize, usize)) -> &mut Self::Output {
        self.get_mut(x, y)
            .unwrap_or_else(|| panic!("Invalid TileGrid index {:?}!", (x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_either_dimension_is_zero_grid_is_empty() {
        for (width, height) in [(0, 0), (3, 0), (0, 3)] {
            assert_eq!(TileGrid::new(width, height), TileGrid::default());
            assert_eq!(TileGrid::from_tiles(&[], width, height), Some(TileGrid::default()));
        }
        assert_eq!(TileGrid::from_rows(&[]), TileGrid::default());
        assert_eq!(TileGrid::from_rows(&[vec![], vec![]]), TileGrid::default());

        let empty = TileGrid::default();
        assert_eq!((empty.width(), empty.height()), (0, 0));
        assert_eq!(empty.rows().count(), 0);
        assert_eq!(empty.get(0, 0), None);
    }

    #[test]
    fn it_pads_short_rows_with_floors() {
        let (wall, floor) = (TileKind::Wall, TileKind::Floor);
        let grid = TileGrid::from_rows(&[vec![wall], vec![], vec![wall, wall, wall]]);

        assert_eq!((grid.width(), grid.height()), (3, 3));
        assert_eq!(
            grid.rows().collect::<Vec<_>>(),
            [
                [wall, floor, floor],
                [floor, floor, floor],
                [wall, wall, wall]
            ]
        );
    }

    #[test]
    fn when_number_of_tiles_does_not_match_size_there_is_no_grid() {
        let tiles = [TileKind::Wall; 6];

        assert!(TileGrid::from_tiles(&tiles, 3, 2).is_some());
        for (width, height) in [(3, 1), (3, 3), (0, 6), (4, 2), (usize::MAX, 2)] {
            assert_eq!(TileGrid::from_tiles(&tiles, width, height), None, "{width}x{height}");
        }
    }

    #[test]
    fn positions_outside_of_grid_do_not_wrap_into_the_next_row() {
        let mut grid = TileGrid::new(3, 2);

        assert!(grid.get(2, 1).is_some());
        for (x, y) in [(3, 0), (0, 2), (4, 0), (0, usize::MAX)] {
            assert_eq!(grid.get(x, y), None, "({x}, {y})");
            assert_eq!(grid.get_mut(x, y), None, "({x}, {y})");
        }
    }
}
