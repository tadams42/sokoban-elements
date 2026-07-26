use std::fmt::{Debug, Display};

/// Direction of movement.
///
/// Not all directions are legal (or even supported) by all [GameVariant](crate::GameVariant)s.
///
/// For example, in [Sokoban](crate::GameVariant::Sokoban), it is completely illegal to make a move
/// in north-west direction.
///
/// On the other hand, in [Octoban](crate::GameVariant::Octoban) it is allowed to try making a
/// north-west move, but success will depend on concrete board position. If that concrete position
/// happens to be square, then that move is not allowed.
///
/// Note though that [Direction] doesn't try to encode or resolve what is or isn't allowed, it just
/// enumerates all possible directions.
#[repr(u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    Up        = 0,
    NorthEast = 1,
    Right     = 2,
    SouthEast = 3,
    Down      = 4,
    SouthWest = 5,
    Left      = 6,
    NorthWest = 7,
}

impl Direction {
    pub const COUNT: usize = 8;

    #[allow(clippy::as_conversions)]
    pub fn opposite(&self) -> Direction { OPPOSITES[usize::from(*self as u8)] }
}

impl Display for Direction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Direction::{:?}", self)
    }
}

const OPPOSITES: [Direction; Direction::COUNT] = [
    Direction::Down,
    Direction::SouthWest,
    Direction::Left,
    Direction::NorthWest,
    Direction::Up,
    Direction::NorthEast,
    Direction::Right,
    Direction::SouthEast,
];
