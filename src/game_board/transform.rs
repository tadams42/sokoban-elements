//! Rigid transformations of board coordinates.
//!
//! Raw tessellation maps may produce negative coordinates. Re-anchoring starts with the tight
//! bounding box, then considers adding zero or one column and row. Of the anchors that are rigid
//! translations, this module chooses the smallest resulting area, with candidate order as the
//! deterministic tie-breaker.
//!
//! Hexoban could sometimes save a padding column by reindexing odd and even rows independently.
//! The shared engine deliberately uses integer translations only; the simpler rule is sufficient
//! for every transform and keeps anchoring uniform across tessellations.

use super::parser::{ParsedBoard, assert_width_normalized};
use crate::{Tessellation, TileKind};

/// Axis reflected across by [GameBoard::mirror](crate::GameBoard::mirror).
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum MirrorAxis {
    /// Reflect across a horizontal axis, exchanging the top and bottom edges.
    Horizontal,

    /// Reflect across a vertical axis, exchanging the left and right edges.
    Vertical,
}

/// Direction of one tessellation-specific [GameBoard::rotate](crate::GameBoard::rotate) step.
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

fn to_i64(value: usize) -> i64 {
    // Boards are orders of magnitude smaller than this bound; saturation is unreachable.
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn to_usize(value: i64) -> usize {
    // Anchoring makes every coordinate non-negative and real boards fit comfortably in `usize`.
    usize::try_from(value).unwrap_or(0)
}

fn raw_bounds(
    body: &ParsedBoard, tessellation: Tessellation, transform: BoardTransform,
) -> (i64, i64, i64, i64) {
    let mut min_x = i64::MAX;
    let mut min_y = i64::MAX;
    let mut max_x = i64::MIN;
    let mut max_y = i64::MIN;

    for (y, row) in body.iter().enumerate() {
        for x in 0..row.len() {
            let (mapped_x, mapped_y) =
                tessellation.transformed_raw(transform, to_i64(x), to_i64(y));
            min_x = min_x.min(mapped_x);
            min_y = min_y.min(mapped_y);
            max_x = max_x.max(mapped_x);
            max_y = max_y.max(mapped_y);
        }
    }

    (min_x, min_y, max_x, max_y)
}

fn anchored_size(max_x: i64, max_y: i64, dx: i64, dy: i64) -> (usize, usize) {
    (to_usize(max_x + dx + 1), to_usize(max_y + dy + 1))
}

fn best_anchor(
    tessellation: Tessellation, min_x: i64, min_y: i64, max_x: i64, max_y: i64,
) -> (i64, i64, usize, usize) {
    let tight_dx = -min_x;
    let tight_dy = -min_y;
    let mut best: Option<(i64, i64, usize, usize, usize)> = None;

    for (extra_x, extra_y) in [(0_i64, 0_i64), (1, 0), (0, 1), (1, 1)] {
        let dx = tight_dx + extra_x;
        let dy = tight_dy + extra_y;
        if !tessellation.is_rigid_translation(dx, dy) {
            continue;
        }

        let (width, height) = anchored_size(max_x, max_y, dx, dy);
        let area = width.saturating_mul(height);
        if best.is_none_or(|(_, _, _, _, best_area)| area < best_area) {
            best = Some((dx, dy, width, height, area));
        }
    }

    // Every supported translation lattice has period at most two on each axis, so one of the
    // four candidates above is always rigid.
    best.map_or((tight_dx, tight_dy, 0, 0), |(dx, dy, width, height, _)| {
        (dx, dy, width, height)
    })
}

pub(super) fn transformed(
    body: &ParsedBoard, tessellation: Tessellation, transform: BoardTransform,
) -> ParsedBoard {
    assert_width_normalized(body);
    if body.is_empty() {
        return ParsedBoard::new();
    }

    let (min_x, min_y, max_x, max_y) = raw_bounds(body, tessellation, transform);
    let (dx, dy, width, height) = best_anchor(tessellation, min_x, min_y, max_x, max_y);
    let mut transformed = vec![vec![TileKind::Floor; width]; height];

    for (y, row) in body.iter().enumerate() {
        for (x, tile) in row.iter().enumerate() {
            let (mapped_x, mapped_y) =
                tessellation.transformed_raw(transform, to_i64(x), to_i64(y));
            transformed[to_usize(mapped_y + dy)][to_usize(mapped_x + dx)] = *tile;
        }
    }

    transformed
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use super::*;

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
        let body = vec![vec![TileKind::Floor; width]; height];
        let (min_x, min_y, max_x, max_y) = raw_bounds(&body, tessellation, transform);
        let (dx, dy, transformed_width, transformed_height) =
            best_anchor(tessellation, min_x, min_y, max_x, max_y);
        let positions = (0..height)
            .flat_map(|y| {
                (0..width).map(move |x| {
                    let (mapped_x, mapped_y) =
                        tessellation.transformed_raw(transform, to_i64(x), to_i64(y));
                    ((x, y), (to_usize(mapped_x + dx), to_usize(mapped_y + dy)))
                })
            })
            .collect();
        ((transformed_width, transformed_height), positions)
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

    #[test]
    fn empty_boards_are_unchanged_by_every_transform() {
        for tessellation in TESSELLATIONS {
            for transform in TRANSFORMS {
                assert!(transformed(&ParsedBoard::new(), tessellation, transform).is_empty());
            }
        }
    }
}
