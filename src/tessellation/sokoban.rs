use super::{Tessellation, TessellationError, validate_and_apply_delta};
use crate::game_board::BoardTransform;
use crate::{Direction, TileShape};

pub static KNOWN_DIRECTIONS: [Direction; 4] = [
    Direction::Left,
    Direction::Up,
    Direction::Right,
    Direction::Down,
];
pub static TILE_SHAPES: [TileShape; 1] = [TileShape::Square];
pub const ROTATION_STEP_DEGREES: u16 = 90;

pub const fn tile_shape_from_pos() -> TileShape { TileShape::Square }

pub const fn is_rigid_translation(_dx: i64, _dy: i64) -> bool { true }

pub fn transformed_raw(transform: BoardTransform, x: i64, y: i64) -> (i64, i64) {
    match transform {
        BoardTransform::MirrorHorizontal => (x, -y),
        BoardTransform::MirrorVertical => (-x, y),
        BoardTransform::RotateClockwise => (-y, x),
        BoardTransform::RotateCounterClockwise => (y, -x),
    }
}

pub fn neighbor_checked(
    x: usize, y: usize, to: Direction, width: usize, height: usize,
) -> Result<(usize, usize), TessellationError> {
    let dx: i8;
    let dy: i8;

    match to {
        Direction::Left => {
            dx = -1;
            dy = 0;
        }
        Direction::Up => {
            dx = 0;
            dy = -1;
        }
        Direction::Right => {
            dx = 1;
            dy = 0;
        }
        Direction::Down => {
            dx = 0;
            dy = 1;
        }
        _ => {
            return Err(TessellationError::IllegalDirection(Tessellation::Sokoban, to));
        }
    }

    validate_and_apply_delta(x, y, to, dx, dy, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Size2D;

    // type Expectation = (Direction, Result<(usize, usize), TessellationError>);

    #[rustfmt::skip]
    #[test]
    fn test_top_left() {
        let size = Size2D::new(10, 10);
        let width = size.width;
        let height = size.height;
        let row: usize = 0;
        let column: usize = 0;
        let expectations = [
            (Direction::Left     , Err(TessellationError::OffBoard(column, row, Direction::Left))),
            (Direction::Right    , Ok((1, 0))),
            (Direction::Up       , Err(TessellationError::OffBoard(column, row, Direction::Up))),
            (Direction::Down     , Ok((0, 1))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_top_right() {
        let size = Size2D::new(10, 10);
        let width = size.width;
        let height = size.height;
        let row: usize = 0;
        let column: usize = 9;

        let expectations = [
            (Direction::Left     , Ok((8, 0))),
            (Direction::Right    , Err(TessellationError::OffBoard(column, row, Direction::Right))),
            (Direction::Up       , Err(TessellationError::OffBoard(column, row, Direction::Up))),
            (Direction::Down     , Ok((9, 1))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_bottom_left() {
        let size = Size2D::new(10, 10);
        let width = size.width;
        let height = size.height;
        let row: usize = 9;
        let column: usize = 0;

        let expectations = [
            (Direction::Left     , Err(TessellationError::OffBoard(column, row, Direction::Left))),
            (Direction::Right    , Ok((1, 9))),
            (Direction::Up       , Ok((0, 8))),
            (Direction::Down     , Err(TessellationError::OffBoard(column, row, Direction::Down))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_bottom_right() {
        let size = Size2D::new(10, 10);
        let width = size.width;
        let height = size.height;
        let row: usize = 9;
        let column: usize = 9;

        let expectations = [
            (Direction::Left     , Ok((8, 9))),
            (Direction::Right    , Err(TessellationError::OffBoard(column, row, Direction::Right))),
            (Direction::Up       , Ok((9, 8))),
            (Direction::Down     , Err(TessellationError::OffBoard(column, row, Direction::Down))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_middle_top() {
        let size = Size2D::new(10, 10);
        let width = size.width;
        let height = size.height;
        let row: usize = 0;
        let column: usize = 5;

        let expectations = [
            (Direction::Left     , Ok((4, 0))),
            (Direction::Right    , Ok((6, 0))),
            (Direction::Up       , Err(TessellationError::OffBoard(column, row, Direction::Up))),
            (Direction::Down     , Ok((5, 1))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_middle_bottom() {
        let size = Size2D::new(10, 10);
        let width = size.width;
        let height = size.height;
        let row: usize = 9;
        let column: usize = 5;

        let expectations = [
            (Direction::Left     , Ok((4, 9))),
            (Direction::Right    , Ok((6, 9))),
            (Direction::Up       , Ok((5, 8))),
            (Direction::Down     , Err(TessellationError::OffBoard(column, row, Direction::Down))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_middle_left() {
        let size = Size2D::new(10, 10);
        let width = size.width;
        let height = size.height;
        let row: usize = 5;
        let column: usize = 0;

        let expectations = [
            (Direction::Left     , Err(TessellationError::OffBoard(column, row, Direction::Left))),
            (Direction::Right    , Ok((1, 5))),
            (Direction::Up       , Ok((0, 4))),
            (Direction::Down     , Ok((0, 6))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_middle_right() {
        let size = Size2D::new(10, 10);
        let width = size.width;
        let height = size.height;
        let row: usize = 5;
        let column: usize = 9;

        let expectations = [
            (Direction::Left     , Ok((8, 5))),
            (Direction::Right    , Err(TessellationError::OffBoard(column, row, Direction::Right))),
            (Direction::Up       , Ok((9, 4))),
            (Direction::Down     , Ok((9, 6))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_board1x1() {
        let size = Size2D::new(1, 1);
        let width = size.width;
        let height = size.height;
        let row: usize = 0;
        let column: usize = 0;

        let expectations = [
            (Direction::Left     , Err(TessellationError::OffBoard(column, row, Direction::Left))),
            (Direction::Right    , Err(TessellationError::OffBoard(column, row, Direction::Right))),
            (Direction::Up       , Err(TessellationError::OffBoard(column, row, Direction::Up))),
            (Direction::Down     , Err(TessellationError::OffBoard(column, row, Direction::Down))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_board2x1_left() {
        let size = Size2D::new(2, 1);
        let width = size.width;
        let height = size.height;
        let row: usize = 0;
        let column: usize = 0;

        let expectations = [
            (Direction::Left     , Err(TessellationError::OffBoard(column, row, Direction::Left))),
            (Direction::Right    , Ok((1, 0))),
            (Direction::Up       , Err(TessellationError::OffBoard(column, row, Direction::Up))),
            (Direction::Down     , Err(TessellationError::OffBoard(column, row, Direction::Down))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_boar_d2x1_right() {
        let size = Size2D::new(2, 1);
        let width = size.width;
        let height = size.height;
        let row: usize = 0;
        let column: usize = 1;

        let expectations = [
            (Direction::Left     , Ok((0, 0))),
            (Direction::Right    , Err(TessellationError::OffBoard(column, row, Direction::Right))),
            (Direction::Up       , Err(TessellationError::OffBoard(column, row, Direction::Up))),
            (Direction::Down     , Err(TessellationError::OffBoard(column, row, Direction::Down))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_1x2_top() {
        let size = Size2D::new(1, 2);
        let width = size.width;
        let height = size.height;
        let row: usize = 0;
        let column: usize = 0;

        let expectations = [
            (Direction::Left     , Err(TessellationError::OffBoard(column, row, Direction::Left))),
            (Direction::Right    , Err(TessellationError::OffBoard(column, row, Direction::Right))),
            (Direction::Up       , Err(TessellationError::OffBoard(column, row, Direction::Up))),
            (Direction::Down     , Ok((0, 1))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }

    #[rustfmt::skip]
    #[test]
    fn test_1x2_bottom() {
        let size = Size2D::new(1, 2);
        let width = size.width;
        let height = size.height;
        let row: usize = 1;
        let column: usize = 0;

        let expectations = [
            (Direction::Left     , Err(TessellationError::OffBoard(column, row, Direction::Left))),
            (Direction::Right    , Err(TessellationError::OffBoard(column, row, Direction::Right))),
            (Direction::Up       , Ok((0, 0))),
            (Direction::Down     , Err(TessellationError::OffBoard(column, row, Direction::Down))),
            (Direction::NorthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthWest))),
            (Direction::NorthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::NorthEast))),
            (Direction::SouthWest, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthWest))),
            (Direction::SouthEast, Err(TessellationError::IllegalDirection(Tessellation::Sokoban, Direction::SouthEast))),
        ];

        for (direction, result) in &expectations {
            assert_eq!(
                neighbor_checked(column, row, *direction, width, height),
                *result
            );
        }
    }
}
