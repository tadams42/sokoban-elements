//! Adds and removes rows and columns of a board.
//!
//! Top and Left move the tiles that stay on board, so these go through [`Reindexing`], which may
//! add one line of floor on the other axis. Bottom and Right move nothing and go through
//! [`resized()`].
//!
//! There is no dispatch on [`Tessellation`] here. All that differs between tessellations is which
//! shifts are rigid, and [`Tessellation::shifted_raw()`] knows that.
//!
//! See also: `board-geometry-and-transformations.md` in `doc/dev-notes/`.

use super::edges::{HorizontalEdge, VerticalEdge};
use super::reindexing::{BoardRect, ExactOffset, Reindexing, to_i64};
use super::tile_grid::TileGrid;
use crate::Tessellation;

/// Board of exactly `width` columns and `height` rows, with every tile at its old position.
///
/// Lines are added and removed only on the right and at the bottom.
pub(super) fn resized(grid: &TileGrid, width: usize, height: usize) -> TileGrid {
    let mut retv = TileGrid::new(width, height);
    for y in 0..height.min(grid.height()) {
        for x in 0..width.min(grid.width()) {
            retv[(x, y)] = grid[(x, y)];
        }
    }

    retv
}

/// Keeps only tiles in `source` and moves them by `offset`.
fn moved(
    grid: &TileGrid, tessellation: Tessellation, source: BoardRect, offset: ExactOffset,
) -> TileGrid {
    Reindexing::new(
        source,
        offset,
        |x, y| (x, y),
        |(x, y), (dx, dy)| tessellation.shifted_raw(x, y, dx, dy),
    )
    .applied_to(grid)
}

/// Adds exactly `count` rows. An empty board has no width to give them, so it stays empty.
pub(super) fn add_rows(
    grid: &mut TileGrid, tessellation: Tessellation, edge: HorizontalEdge, count: usize,
) -> usize {
    let (width, height) = (grid.width(), grid.height());
    if width == 0 || count == 0 {
        return 0;
    }

    *grid = match edge {
        HorizontalEdge::Top => {
            moved(
                grid,
                tessellation,
                BoardRect::whole(width, height),
                ExactOffset::vertical(to_i64(count)),
            )
        }
        HorizontalEdge::Bottom => resized(grid, width, height.saturating_add(count)),
    };

    count
}

/// Removing more rows than board has removes all of them.
pub(super) fn remove_rows(
    grid: &mut TileGrid, tessellation: Tessellation, edge: HorizontalEdge, count: usize,
) -> usize {
    let (width, height) = (grid.width(), grid.height());
    let count = count.min(height);
    if count == 0 {
        return 0;
    }

    *grid = match edge {
        HorizontalEdge::Top => {
            moved(
                grid,
                tessellation,
                BoardRect {
                    top: count,
                    height: height - count,
                    ..BoardRect::whole(width, height)
                },
                ExactOffset::vertical(-to_i64(count)),
            )
        }
        HorizontalEdge::Bottom => resized(grid, width, height - count),
    };

    count
}

/// Adds exactly `count` columns. An empty board has no rows to widen, so it stays empty.
pub(super) fn add_columns(
    grid: &mut TileGrid, tessellation: Tessellation, edge: VerticalEdge, count: usize,
) -> usize {
    let (width, height) = (grid.width(), grid.height());
    if height == 0 || count == 0 {
        return 0;
    }

    *grid = match edge {
        VerticalEdge::Left => {
            moved(
                grid,
                tessellation,
                BoardRect::whole(width, height),
                ExactOffset::horizontal(to_i64(count)),
            )
        }
        VerticalEdge::Right => resized(grid, width.saturating_add(count), height),
    };

    count
}

/// Removing more columns than board has removes all of them.
pub(super) fn remove_columns(
    grid: &mut TileGrid, tessellation: Tessellation, edge: VerticalEdge, count: usize,
) -> usize {
    let (width, height) = (grid.width(), grid.height());
    let count = count.min(width);
    if count == 0 {
        return 0;
    }

    *grid = match edge {
        VerticalEdge::Left => {
            moved(
                grid,
                tessellation,
                BoardRect {
                    left: count,
                    width: width - count,
                    ..BoardRect::whole(width, height)
                },
                ExactOffset::horizontal(-to_i64(count)),
            )
        }
        VerticalEdge::Right => resized(grid, width - count, height),
    };

    count
}

/// Removes everything outside of `source`, all four edges at once.
pub(super) fn crop(grid: &mut TileGrid, tessellation: Tessellation, source: BoardRect) {
    *grid = moved(grid, tessellation, source, ExactOffset::default());
}

/// Crops board to tiles that are not floor.
pub(super) fn trim(grid: &mut TileGrid, tessellation: Tessellation) {
    let mut bounds: Option<(usize, usize, usize, usize)> = None;
    for (y, row) in grid.rows().enumerate() {
        for (x, tile) in row.iter().enumerate() {
            if !tile.is_empty_floor() {
                let (left, top, right, bottom) = bounds.unwrap_or((x, y, x, y));
                bounds = Some((left.min(x), top.min(y), right.max(x), bottom.max(y)));
            }
        }
    }

    let Some((left, top, right, bottom)) = bounds else {
        *grid = TileGrid::default();
        return;
    };

    crop(
        grid,
        tessellation,
        BoardRect {
            left,
            top,
            width: right - left + 1,
            height: bottom - top + 1,
        },
    );
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use indoc::indoc;

    use super::*;
    use crate::{BoardSyntaxError, GameBoard, Size2D, TileKind};

    /// Board data invariant: all rows have exactly `width()` tiles and a board with no columns is
    /// the empty board.
    fn assert_invariant(board: &GameBoard) {
        assert!(
            board.data.rows().all(|row| row.len() == board.width()),
            "rows are not width-normalized: {:?}",
            board.data
        );
        assert_eq!(
            board.width() == 0,
            board.height() == 0,
            "board is {}x{}, but a board with no columns must have no rows",
            board.width(),
            board.height()
        );
        assert_eq!(board.iter().count(), board.width() * board.height());
    }

    fn assert_empty(board: &GameBoard) {
        assert_invariant(board);
        assert_eq!(board.width(), 0);
        assert_eq!(board.height(), 0);
        assert!(board.data.tiles().is_empty());
        assert!(board.iter().next().is_none());
    }

    fn content_signature(board: &GameBoard) -> Vec<(usize, usize, TileKind)> {
        let non_floor: Vec<_> = board
            .iter()
            .filter(|(_, tile)| *tile != TileKind::Floor)
            .collect();
        let min_x = non_floor.iter().map(|((x, _), _)| *x).min().unwrap_or(0);
        let min_y = non_floor.iter().map(|((_, y), _)| *y).min().unwrap_or(0);
        non_floor
            .into_iter()
            .map(|((x, y), tile)| (x - min_x, y - min_y, tile))
            .collect()
    }

    fn adjacency_signature(
        board: &GameBoard, markers: &[TileKind],
    ) -> Vec<(TileKind, HashSet<TileKind>)> {
        markers
            .iter()
            .map(|marker| {
                let (position, _) = board.iter().find(|(_, tile)| *tile == *marker).unwrap();
                let neighbors = board
                    .tessellation()
                    .known_directions()
                    .iter()
                    .filter_map(|direction| {
                        board.tessellation().neighbor(
                            position.0,
                            position.1,
                            *direction,
                            board.width(),
                            board.height(),
                        )
                    })
                    .map(|neighbor| board[neighbor])
                    .filter(|tile| *tile != TileKind::Floor)
                    .collect();
                (*marker, neighbors)
            })
            .collect()
    }

    /// Return values of the four edge operations: additions apply `count` exactly,
    /// removals saturate at what is available.
    mod test_resizing {
        use super::*;

        #[test]
        fn top_and_left_resizing_applies_the_exact_count() {
            for tessellation in Tessellation::ALL {
                let mut rows = GameBoard::new(5, 5, tessellation);
                assert_eq!(rows.remove_rows(HorizontalEdge::Top, 1), 1, "{tessellation:?}");

                let mut columns = GameBoard::new(5, 5, tessellation);
                assert_eq!(columns.add_columns(VerticalEdge::Left, 1), 1, "{tessellation:?}");
            }
        }

        #[test]
        fn bottom_and_right_resizing_applies_the_exact_available_count() {
            let mut board = GameBoard::new(5, 5, Tessellation::Octoban);
            assert_eq!(board.add_rows(HorizontalEdge::Bottom, 1), 1);
            assert_eq!(board.add_columns(VerticalEdge::Right, 3), 3);
            assert_eq!(board.remove_rows(HorizontalEdge::Bottom, 2), 2);
            assert_eq!(board.remove_columns(VerticalEdge::Right, 42), 8);
        }

        #[test]
        fn adding_lines_to_an_empty_board_adds_nothing() {
            for tessellation in Tessellation::ALL {
                let mut board = GameBoard::new(0, 0, tessellation);

                for edge in [HorizontalEdge::Top, HorizontalEdge::Bottom] {
                    assert_eq!(board.add_rows(edge, 2), 0, "{tessellation:?} {edge:?}");
                    assert_empty(&board);
                }
                for edge in [VerticalEdge::Left, VerticalEdge::Right] {
                    assert_eq!(board.add_columns(edge, 2), 0, "{tessellation:?} {edge:?}");
                    assert_empty(&board);
                }
            }
        }

        #[test]
        fn saturated_removal_does_not_pad_an_empty_result() {
            for tessellation in Tessellation::ALL {
                let mut rows = GameBoard::new(3, 2, tessellation);
                assert_eq!(rows.remove_rows(HorizontalEdge::Top, 42), 2);
                assert_empty(&rows);

                let mut columns = GameBoard::new(3, 2, tessellation);
                assert_eq!(columns.remove_columns(VerticalEdge::Left, 42), 3);
                assert_empty(&columns);
            }
        }
    }

    /// A Top or Left edit shifts existing content, so on a parity-sensitive tiling it must be
    /// compensated with one perpendicular padding line. Trioban and Octoban share the rule:
    /// `is_rigid_translation` is `(dx + dy) % 2 == 0` for both. That is why these sweep the two
    /// together rather than living beside either tessellation.
    ///
    /// See `doc/dev-notes/board-geometry-and-transformations.md` sections 6 and 7.
    mod test_parity_padding {
        use super::*;

        #[test]
        fn odd_top_resizing_adds_one_left_column_on_trioban_and_octoban()
        -> Result<(), BoardSyntaxError> {
            let markers = [
                TileKind::Wall,
                TileKind::Pusher,
                TileKind::Box,
                TileKind::Goal,
            ];

            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                let mut added = GameBoard::parsed_from_tiles(&markers, 2, 2, tessellation)?;
                assert_eq!(added.add_rows(HorizontalEdge::Top, 1), 1);
                assert_eq!(added.size(), Size2D::new(3, 3));
                for y in 0..2 {
                    for x in 0..2 {
                        assert_eq!(added[(x + 1, y + 1)], markers[y * 2 + x]);
                    }
                }

                let mut removed = GameBoard::new(2, 3, tessellation);
                for (index, marker) in markers.iter().enumerate() {
                    removed[(index % 2, index / 2 + 1)] = *marker;
                }
                assert_eq!(removed.remove_rows(HorizontalEdge::Top, 1), 1);
                assert_eq!(removed.size(), Size2D::new(3, 2));
                for y in 0..2 {
                    for x in 0..2 {
                        assert_eq!(removed[(x + 1, y)], markers[y * 2 + x]);
                    }
                }
            }

            Ok(())
        }

        #[test]
        fn odd_left_resizing_adds_one_top_row_on_trioban_and_octoban()
        -> Result<(), BoardSyntaxError> {
            let markers = [
                TileKind::Wall,
                TileKind::Pusher,
                TileKind::Box,
                TileKind::Goal,
            ];

            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                let mut added = GameBoard::parsed_from_tiles(&markers, 2, 2, tessellation)?;
                assert_eq!(added.add_columns(VerticalEdge::Left, 1), 1);
                assert_eq!(added.size(), Size2D::new(3, 3));
                for y in 0..2 {
                    for x in 0..2 {
                        assert_eq!(added[(x + 1, y + 1)], markers[y * 2 + x]);
                    }
                }

                let mut removed = GameBoard::new(3, 2, tessellation);
                for (index, marker) in markers.iter().enumerate() {
                    removed[(index % 2 + 1, index / 2)] = *marker;
                }
                assert_eq!(removed.remove_columns(VerticalEdge::Left, 1), 1);
                assert_eq!(removed.size(), Size2D::new(2, 3));
                for y in 0..2 {
                    for x in 0..2 {
                        assert_eq!(removed[(x, y + 1)], markers[y * 2 + x]);
                    }
                }
            }

            Ok(())
        }

        #[test]
        fn even_top_and_left_resizing_needs_no_perpendicular_padding() {
            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                let mut rows = GameBoard::new(3, 2, tessellation);
                assert_eq!(rows.add_rows(HorizontalEdge::Top, 2), 2);
                assert_eq!(rows.size(), Size2D::new(3, 4));

                let mut columns = GameBoard::new(3, 2, tessellation);
                assert_eq!(columns.add_columns(VerticalEdge::Left, 2), 2);
                assert_eq!(columns.size(), Size2D::new(5, 2));
            }
        }

        #[test]
        fn even_batch_differs_from_two_odd_resizes_on_trioban_and_octoban()
        -> Result<(), BoardSyntaxError> {
            let markers = [
                TileKind::Wall,
                TileKind::Pusher,
                TileKind::Box,
                TileKind::Goal,
            ];

            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                let original = GameBoard::parsed_from_tiles(&markers, 2, 2, tessellation)?;
                let mut batched = original.clone();
                let mut sequential = original;

                batched.add_rows(HorizontalEdge::Top, 2);
                sequential.add_rows(HorizontalEdge::Top, 1);
                sequential.add_rows(HorizontalEdge::Top, 1);

                assert_eq!(batched.size(), Size2D::new(2, 4));
                assert_eq!(sequential.size(), Size2D::new(4, 4));
                assert_eq!(content_signature(&batched), content_signature(&sequential));

                let original = GameBoard::parsed_from_tiles(&markers, 2, 2, tessellation)?;
                let mut batched = original.clone();
                let mut sequential = original;
                batched.add_columns(VerticalEdge::Left, 2);
                sequential.add_columns(VerticalEdge::Left, 1);
                sequential.add_columns(VerticalEdge::Left, 1);

                assert_eq!(batched.size(), Size2D::new(4, 2));
                assert_eq!(sequential.size(), Size2D::new(4, 4));
                assert_eq!(content_signature(&batched), content_signature(&sequential));
            }

            Ok(())
        }

        #[test]
        fn perpendicular_padding_depends_on_dimensions_not_content() {
            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                let mut odd_rows = GameBoard::new(3, 2, tessellation);
                let mut even_rows = odd_rows.clone();
                let mut odd_columns = odd_rows.clone();

                odd_rows.add_rows(HorizontalEdge::Top, 1);
                even_rows.add_rows(HorizontalEdge::Top, 2);
                odd_columns.add_columns(VerticalEdge::Left, 1);

                assert_eq!(odd_rows.size(), Size2D::new(4, 3));
                assert_eq!(even_rows.size(), Size2D::new(3, 4));
                assert_eq!(odd_columns.size(), Size2D::new(4, 3));
                assert!(odd_rows.is_blank() && even_rows.is_blank() && odd_columns.is_blank());
            }
        }

        #[test]
        fn odd_resizing_still_compensates_when_one_source_dimension_is_one() {
            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                let mut added_rows = GameBoard::new(3, 1, tessellation);
                added_rows.add_rows(HorizontalEdge::Top, 1);
                assert_eq!(added_rows.size(), Size2D::new(4, 2));

                let mut removed_rows = GameBoard::new(3, 2, tessellation);
                removed_rows.remove_rows(HorizontalEdge::Top, 1);
                assert_eq!(removed_rows.size(), Size2D::new(4, 1));

                let mut added_columns = GameBoard::new(1, 3, tessellation);
                added_columns.add_columns(VerticalEdge::Left, 1);
                assert_eq!(added_columns.size(), Size2D::new(2, 4));

                let mut removed_columns = GameBoard::new(2, 3, tessellation);
                removed_columns.remove_columns(VerticalEdge::Left, 1);
                assert_eq!(removed_columns.size(), Size2D::new(1, 4));
            }
        }

        #[test]
        fn odd_batched_resizing_preserves_adjacency_and_tile_shapes() -> Result<(), BoardSyntaxError>
        {
            let markers = [
                TileKind::Wall,
                TileKind::Pusher,
                TileKind::Box,
                TileKind::Goal,
                TileKind::BoxOnGoal,
                TileKind::PusherOnGoal,
            ];

            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                let original = GameBoard::parsed_from_tiles(&markers, 3, 2, tessellation)?;
                let expected_adjacency = adjacency_signature(&original, &markers);
                let expected_shapes: Vec<_> = original
                    .iter()
                    .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                    .collect();

                for add_top in [true, false] {
                    let mut resized = original.clone();
                    let operation = if add_top {
                        resized.add_rows(HorizontalEdge::Top, 1);
                        "Top"
                    } else {
                        resized.add_columns(VerticalEdge::Left, 1);
                        "Left"
                    };

                    let actual_shapes: Vec<_> = resized
                        .iter()
                        .filter(|(_, tile)| *tile != TileKind::Floor)
                        .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                        .collect();
                    assert_eq!(actual_shapes, expected_shapes, "{tessellation:?} {operation}");
                    assert_eq!(
                        adjacency_signature(&resized, &markers),
                        expected_adjacency,
                        "{tessellation:?} {operation}"
                    );
                }
            }

            Ok(())
        }

        #[test]
        fn every_trioban_and_octoban_top_or_left_batch_is_rigid_and_injective() {
            #[derive(Debug, Copy, Clone)]
            enum Operation {
                AddTop,
                RemoveTop,
                AddLeft,
                RemoveLeft,
            }

            let sizes = [(1, 1), (1, 2), (2, 1), (3, 4), (4, 3)];
            let operations = [
                Operation::AddTop,
                Operation::RemoveTop,
                Operation::AddLeft,
                Operation::RemoveLeft,
            ];

            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                for (width, height) in sizes {
                    for count in [1, 2] {
                        for operation in operations {
                            let mut board = GameBoard::new(width, height, tessellation);
                            let mut positions = HashMap::new();

                            for y in 0..height {
                                for x in 0..width {
                                    let mapped = match operation {
                                        Operation::AddTop => Some((x + count % 2, y + count)),
                                        Operation::RemoveTop if y >= count.min(height) => {
                                            Some((x + count.min(height) % 2, y - count.min(height)))
                                        }
                                        Operation::AddLeft => Some((x + count, y + count % 2)),
                                        Operation::RemoveLeft if x >= count.min(width) => {
                                            Some((x - count.min(width), y + count.min(width) % 2))
                                        }
                                        Operation::RemoveTop | Operation::RemoveLeft => None,
                                    };
                                    if let Some(mapped) = mapped {
                                        positions.insert((x, y), mapped);
                                    }
                                }
                            }

                            match operation {
                                Operation::AddTop => {
                                    board.add_rows(HorizontalEdge::Top, count);
                                }
                                Operation::RemoveTop => {
                                    board.remove_rows(HorizontalEdge::Top, count);
                                }
                                Operation::AddLeft => {
                                    board.add_columns(VerticalEdge::Left, count);
                                }
                                Operation::RemoveLeft => {
                                    board.remove_columns(VerticalEdge::Left, count);
                                }
                            }

                            let image: HashSet<_> = positions.values().copied().collect();
                            assert_eq!(image.len(), positions.len());
                            for (source, destination) in &positions {
                                assert_eq!(
                                    tessellation.tile_shape_from_pos(source.0, source.1),
                                    tessellation.tile_shape_from_pos(destination.0, destination.1),
                                    "{tessellation:?} {width}x{height} {operation:?} {count}"
                                );

                                let mapped_neighbors: HashSet<_> = tessellation
                                    .known_directions()
                                    .iter()
                                    .filter_map(|direction| {
                                        tessellation
                                            .neighbor(source.0, source.1, *direction, width, height)
                                    })
                                    .filter_map(|neighbor| positions.get(&neighbor).copied())
                                    .collect();
                                let destination_neighbors: HashSet<_> = tessellation
                                    .known_directions()
                                    .iter()
                                    .filter_map(|direction| {
                                        tessellation.neighbor(
                                            destination.0,
                                            destination.1,
                                            *direction,
                                            board.width(),
                                            board.height(),
                                        )
                                    })
                                    .filter(|neighbor| image.contains(neighbor))
                                    .collect();
                                assert_eq!(
                                    mapped_neighbors, destination_neighbors,
                                    "{tessellation:?} {width}x{height} {operation:?} {count}: \
                                 {source:?} -> {destination:?}"
                                );
                            }
                        }
                    }
                }
            }
        }

        #[test]
        fn resized_trioban_and_octoban_round_trip_through_text() -> Result<(), BoardSyntaxError> {
            let markers = [
                TileKind::Wall,
                TileKind::Pusher,
                TileKind::Box,
                TileKind::Goal,
                TileKind::BoxOnGoal,
                TileKind::PusherOnGoal,
            ];

            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                let mut board = GameBoard::parsed_from_tiles(&markers, 3, 2, tessellation)?;
                board.add_rows(HorizontalEdge::Top, 1);
                board.add_columns(VerticalEdge::Left, 1);

                assert_eq!(GameBoard::parsed(&board.printed(true), tessellation)?, board);
            }

            Ok(())
        }
    }

    /// `trim()` crops all four edges together and adds the smaller line that keeps tile shapes,
    /// or a column when they are the same.
    mod test_trimming {
        use super::*;

        #[test]
        fn it_trims_empty_outer_rows_and_columns() -> Result<(), BoardSyntaxError> {
            let src = indoc! {"------------------------
                           ------------------------
                           ------#####-------------
                           ------#---#-------------
                           ------#$--#-------------
                           ----###--$##------------
                           ----#--$-$-#------------
                           --###-#-##-#---######---
                           --#---#-##-#####--..#---
                           --#-$--$----------..#---
                           --#####-###-#@##--..#---
                           ------#-----#########---
                           ------#######-----------
                           ------------------------
                           ------------------------
                           ------------------------"};

            let result = indoc! {"----#####----------
                              ----#---#----------
                              ----#$--#----------
                              --###--$##---------
                              --#--$-$-#---------
                              ###-#-##-#---######
                              #---#-##-#####--..#
                              #-$--$----------..#
                              #####-###-#@##--..#
                              ----#-----#########
                              ----#######--------"};

            let mut board = GameBoard::parsed(src, Tessellation::Sokoban)?;

            board.trim();

            assert_eq!(board.printed(true), result);
            assert_eq!(board.width(), 19);
            assert_eq!(board.height(), 11);

            Ok(())
        }

        #[test]
        fn trim_keeps_goal_only_and_pusher_only_edge_lines() -> Result<(), BoardSyntaxError> {
            // Every one of these is the whole board, so nothing may be cropped.
            for source in ["@--#", ".--#", "#--@", "#--.", "@", ".", "$", "*", "+"] {
                let mut board = GameBoard::parsed(source, Tessellation::Sokoban)?;
                board.trim();
                assert_eq!(board.printed(true), source, "{source}");
            }

            let source = indoc! {"--.--
                              -----
                              -###-
                              -----"};
            let result = indoc! {"-.-
                              ---
                              ###"};
            let mut board = GameBoard::parsed(source, Tessellation::Sokoban)?;
            board.trim();
            assert_eq!(board.printed(true), result);

            Ok(())
        }

        #[test]
        fn trim_preserves_tile_shapes_on_parity_sensitive_boards() {
            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                let mut board = GameBoard::new(6, 6, tessellation);
                board[(2, 2)] = TileKind::Wall;
                board[(3, 2)] = TileKind::Box;
                board[(2, 3)] = TileKind::BoxOnGoal;
                board[(4, 3)] = TileKind::Goal;
                board[(3, 4)] = TileKind::Pusher;
                let before: Vec<_> = board
                    .iter()
                    .filter(|(_, tile)| !tile.is_empty_floor())
                    .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                    .collect();

                board.trim();

                let after: Vec<_> = board
                    .iter()
                    .filter(|(_, tile)| !tile.is_empty_floor())
                    .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                    .collect();
                assert_eq!(after, before, "{tessellation:?}");
            }
        }

        #[test]
        fn trim_chooses_the_smallest_parity_compensation() {
            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                let mut wide = GameBoard::new(8, 4, tessellation);
                wide[(1, 0)] = TileKind::Wall;
                wide[(5, 1)] = TileKind::BoxOnGoal;
                let wide_shape = tessellation.tile_shape_from_pos(1, 0);
                wide.trim();
                assert_eq!(wide.size(), Size2D::new(6, 2));
                assert_eq!(wide[(1, 0)], TileKind::Wall);
                assert_eq!(tessellation.tile_shape_from_pos(1, 0), wide_shape);

                let mut tall = GameBoard::new(5, 8, tessellation);
                tall[(1, 0)] = TileKind::Wall;
                tall[(2, 4)] = TileKind::BoxOnGoal;
                let tall_shape = tessellation.tile_shape_from_pos(1, 0);
                tall.trim();
                assert_eq!(tall.size(), Size2D::new(2, 6));
                assert_eq!(tall[(0, 1)], TileKind::Wall);
                assert_eq!(tessellation.tile_shape_from_pos(0, 1), tall_shape);

                let mut tied = GameBoard::new(6, 5, tessellation);
                tied[(1, 0)] = TileKind::Wall;
                tied[(3, 2)] = TileKind::BoxOnGoal;
                tied.trim();
                assert_eq!(tied.size(), Size2D::new(4, 3));
                assert_eq!(tied[(1, 0)], TileKind::Wall);
            }
        }
    }
}
