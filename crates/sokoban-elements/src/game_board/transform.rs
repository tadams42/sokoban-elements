//! Rigid transformations of board coordinates.
//!
//! Raw tessellation maps may produce negative coordinates, and [`Reindexing`] moves the result back
//! on board.
//!
//! Hexoban could sometimes save a padding row by moving odd rows by half a tile, as resizing does.
//! Transforms deliberately use integer translations only. Otherwise every horizontal mirror of a
//! board with an even number of rows would add a column, instead of adding one row the first time
//! and nothing after that.
//!
//! See also: `board-geometry-and-transformations.md` in `doc/dev-notes/`.

use super::parser::ParsedBoard;
use super::reindexing::{BoardRect, ExactOffset, Reindexing};
use crate::Tessellation;

/// Axis reflected across by [`GameBoard::mirror()`](crate::GameBoard::mirror).
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum MirrorAxis {
    /// Reflect across a horizontal axis, exchanging the top and bottom edges.
    Horizontal,

    /// Reflect across a vertical axis, exchanging the left and right edges.
    Vertical,
}

/// Direction of one tessellation-specific [`GameBoard::rotate()`](crate::GameBoard::rotate) step.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum Rotation {
    Clockwise,
    CounterClockwise,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) enum BoardTransform {
    MirrorHorizontal,
    MirrorVertical,
    RotateClockwise,
    RotateCounterClockwise,
}

fn reindexing(
    width: usize, height: usize, tessellation: Tessellation, transform: BoardTransform,
) -> Reindexing {
    Reindexing::new(
        BoardRect {
            left: 0,
            top: 0,
            width,
            height,
        },
        ExactOffset::default(),
        |x, y| tessellation.transformed_raw(transform, x, y),
        |(x, y), (dx, dy)| {
            tessellation
                .is_rigid_translation(dx, dy)
                .then_some((x + dx, y + dy))
        },
    )
}

/// Keeps the complete bounding box, whatever its tiles are.
pub(super) fn transformed(
    body: &ParsedBoard, tessellation: Tessellation, transform: BoardTransform,
) -> ParsedBoard {
    let width = body.first().map_or(0, Vec::len);

    reindexing(width, body.len(), tessellation, transform).applied_to(body)
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use super::*;
    use crate::TileKind;

    const TESSELLATIONS: [Tessellation; 4] = [
        Tessellation::Sokoban,
        Tessellation::Hexoban,
        Tessellation::Trioban,
        Tessellation::Octoban,
    ];
    const TRANSFORMS: [BoardTransform; 4] = [
        BoardTransform::MirrorHorizontal,
        BoardTransform::MirrorVertical,
        BoardTransform::RotateClockwise,
        BoardTransform::RotateCounterClockwise,
    ];
    const SIZES: [(usize, usize); 6] = [(4, 4), (4, 5), (5, 4), (5, 5), (7, 3), (1, 5)];

    type Position = (usize, usize);
    type PositionMap = HashMap<Position, Position>;

    fn mapping(
        tessellation: Tessellation, transform: BoardTransform, width: usize, height: usize,
    ) -> (Position, PositionMap) {
        let reindexing = reindexing(width, height, tessellation, transform);
        (
            (reindexing.width, reindexing.height),
            reindexing.moves.into_iter().collect(),
        )
    }

    fn neighbors(
        tessellation: Tessellation, position: (usize, usize), width: usize, height: usize,
    ) -> HashSet<(usize, usize)> {
        tessellation
            .known_directions()
            .iter()
            .filter_map(|direction| {
                tessellation.neighbor(position.0, position.1, *direction, width, height)
            })
            .collect()
    }

    /// The re-anchoring rule of section 5 of
    /// `doc/dev-notes/board-geometry-and-transformations.md`, which that document calls "the only
    /// free choice in the whole design" - and which nothing pinned until now.
    ///
    /// Expected sizes are computed from the section 4 maps plus the documented rule (smallest area
    /// over the candidate offsets, first found wins), cross-checked against an independent
    /// implementation. Deliberately *not* taken from the probe run recorded in section 11: that
    /// probe takes the first valid candidate rather than the smallest-area one, so its figures are
    /// not the engine's.
    mod test_anchoring {
        use super::super::super::reindexing::to_i64;
        use super::*;

        /// A source size and the size it anchors to under each of `TRANSFORMS`, in that order.
        type SizeExpectation = (Tessellation, Position, [Position; 4]);

        #[rustfmt::skip]
        #[test]
        fn it_anchors_to_the_smallest_area() {
            // (tessellation, source, [MirrorH, MirrorV, RotateCW, RotateCCW])
            let expectations: [SizeExpectation; 8] = [
                (Tessellation::Sokoban, (5, 4), [(5, 4), (5, 4), (4, 5), (4, 5)]),
                (Tessellation::Sokoban, (4, 3), [(4, 3), (4, 3), (3, 4), (3, 4)]),
                (Tessellation::Hexoban, (4, 4), [(4, 5), (5, 4), (4, 6), (5, 6)]),
                (Tessellation::Hexoban, (4, 3), [(4, 3), (5, 3), (4, 5), (4, 6)]),
                (Tessellation::Trioban, (4, 4), [(4, 4), (5, 4), (7, 4), (7, 4)]),
                (Tessellation::Trioban, (5, 5), [(6, 5), (5, 5), (10, 5), (10, 5)]),
                (Tessellation::Octoban, (5, 4), [(6, 4), (5, 4), (4, 6), (4, 5)]),
                (Tessellation::Octoban, (4, 3), [(4, 3), (5, 3), (3, 4), (3, 5)]),
            ];

            for (tessellation, (width, height), wanted) in expectations {
                for (transform, want) in TRANSFORMS.iter().zip(wanted) {
                    let (size, _) = mapping(tessellation, *transform, width, height);
                    assert_eq!(
                        size, want,
                        "{tessellation:?} {width}x{height} under {transform:?}"
                    );
                }
            }
        }

        /// When the column-adding and row-adding candidates have *exactly* the same area, the
        /// column wins. Only the order of candidates in `Reindexing::new()` and the strict `<`
        /// there decide that. Relaxing either flips precisely these cases and
        /// nothing else in the suite notices.
        #[test]
        fn it_breaks_an_exact_area_tie_by_adding_a_column() {
            let ties = [
                (
                    Tessellation::Octoban,
                    (2, 2),
                    BoardTransform::MirrorHorizontal,
                    (3, 2),
                ),
                (Tessellation::Octoban, (2, 2), BoardTransform::RotateClockwise, (3, 2)),
                (
                    Tessellation::Octoban,
                    (4, 4),
                    BoardTransform::MirrorHorizontal,
                    (5, 4),
                ),
                (
                    Tessellation::Trioban,
                    (3, 3),
                    BoardTransform::MirrorHorizontal,
                    (4, 3),
                ),
                (
                    Tessellation::Trioban,
                    (5, 5),
                    BoardTransform::MirrorHorizontal,
                    (6, 5),
                ),
                (Tessellation::Trioban, (4, 4), BoardTransform::MirrorVertical, (5, 4)),
            ];

            for (tessellation, (width, height), transform, wanted) in ties {
                let (size, positions) = mapping(tessellation, transform, width, height);
                assert_eq!(size, wanted, "{tessellation:?} {width}x{height} under {transform:?}");

                // Adding a row really is possible and gives the same area, so the choice above is
                // the tie-break and not just the smaller option.
                let mapped: Vec<_> = positions
                    .keys()
                    .map(|(x, y)| tessellation.transformed_raw(transform, to_i64(*x), to_i64(*y)))
                    .collect();
                let min_x = mapped.iter().map(|(x, _)| *x).min().unwrap();
                let min_y = mapped.iter().map(|(_, y)| *y).min().unwrap();

                assert!(!tessellation.is_rigid_translation(-min_x, -min_y));
                assert!(tessellation.is_rigid_translation(-min_x + 1, -min_y));
                assert!(tessellation.is_rigid_translation(-min_x, -min_y + 1));
                let row_area = (size.0 - 1) * (size.1 + 1);
                assert_eq!(
                    size.0 * size.1,
                    row_area,
                    "{tessellation:?} {width}x{height} {transform:?} should tie on area"
                );
            }
        }

        /// A transform may leave destination cells with no source cell mapping onto them. Section 5
        /// says this "is not a bug" - the anchored bounding box is what the tiling admits, not a
        /// tight fit - so pin it rather than leave it to be "fixed" later.
        #[test]
        fn it_leaves_padding_cells_with_no_preimage() {
            let expectations = [
                // A whole column, because Trioban's horizontal mirror shifts every row.
                (
                    Tessellation::Trioban,
                    (4, 3),
                    BoardTransform::MirrorHorizontal,
                    vec![(0, 0), (0, 1), (0, 2)],
                ),
                // Hexoban's row parities mirror to different columns, so the holes alternate
                // between the two edges. Listed row-major, as the scan below yields them.
                (
                    Tessellation::Hexoban,
                    (4, 3),
                    BoardTransform::MirrorVertical,
                    vec![(0, 0), (4, 1), (0, 2)],
                ),
            ];

            for (tessellation, (width, height), transform, wanted) in expectations {
                let ((transformed_width, transformed_height), positions) =
                    mapping(tessellation, transform, width, height);
                let covered: HashSet<Position> = positions.values().copied().collect();

                let holes: Vec<Position> = (0..transformed_height)
                    .flat_map(|y| (0..transformed_width).map(move |x| (x, y)))
                    .filter(|position| !covered.contains(position))
                    .collect();

                assert_eq!(holes, wanted, "{tessellation:?} {width}x{height} under {transform:?}");
            }
        }
    }

    #[test]
    fn every_transform_is_injective_and_preserves_adjacency() {
        for tessellation in TESSELLATIONS {
            for (width, height) in SIZES {
                for transform in TRANSFORMS {
                    let ((new_width, new_height), positions) =
                        mapping(tessellation, transform, width, height);
                    let image: HashSet<_> = positions.values().copied().collect();
                    assert_eq!(
                        image.len(),
                        width * height,
                        "{tessellation:?} {width}x{height} {transform:?} is not injective"
                    );

                    for (source, destination) in &positions {
                        let mapped_neighbors: HashSet<_> =
                            neighbors(tessellation, *source, width, height)
                                .iter()
                                .map(|neighbor| positions[neighbor])
                                .collect();
                        let destination_neighbors: HashSet<_> =
                            neighbors(tessellation, *destination, new_width, new_height)
                                .intersection(&image)
                                .copied()
                                .collect();

                        assert_eq!(
                            mapped_neighbors, destination_neighbors,
                            "{tessellation:?} {width}x{height} {transform:?}: {source:?} -> \
                             {destination:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_transform_preserves_the_multiset_of_non_floor_tiles() {
        const MARKERS: [TileKind; 6] = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
            TileKind::BoxOnGoal,
            TileKind::PusherOnGoal,
        ];

        for tessellation in TESSELLATIONS {
            for (width, height) in SIZES {
                let body: ParsedBoard = (0..height)
                    .map(|y| {
                        (0..width)
                            .map(|x| MARKERS[(y * width + x) % MARKERS.len()])
                            .collect()
                    })
                    .collect();
                for transform in TRANSFORMS {
                    let result = transformed(&body, tessellation, transform);
                    let actual = MARKERS.map(|marker| {
                        result
                            .iter()
                            .flatten()
                            .filter(|&&tile| tile == marker)
                            .count()
                    });
                    let expected = MARKERS.map(|marker| {
                        body.iter()
                            .flatten()
                            .filter(|&&tile| tile == marker)
                            .count()
                    });
                    assert_eq!(actual, expected, "{tessellation:?} {width}x{height} {transform:?}");
                }
            }
        }
    }

    /// A horizontal mirror of an even number of Hexoban rows adds a row. The number of rows is then
    /// odd, so the next one adds nothing. With half column shifts every mirror would add a column.
    #[test]
    fn repeated_horizontal_mirror_grows_a_hexoban_board_only_once() {
        let transform = BoardTransform::MirrorHorizontal;
        let (once, _) = mapping(Tessellation::Hexoban, transform, 6, 4);
        let (twice, _) = mapping(Tessellation::Hexoban, transform, once.0, once.1);

        assert_eq!(once, (6, 5));
        assert_eq!(twice, (6, 5));
    }

    #[test]
    fn empty_boards_are_unchanged_by_every_transform() {
        for tessellation in TESSELLATIONS {
            for transform in TRANSFORMS {
                assert!(transformed(&ParsedBoard::new(), tessellation, transform).is_empty());
            }
        }
    }
}
