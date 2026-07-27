use std::fmt::{Debug, Display};

/// Direction of movement.
///
/// Not all directions are legal (or even supported) by all [Tessellation](crate::Tessellation)s.
///
/// For example, in [Sokoban](crate::Tessellation::Sokoban), it is completely illegal to make a move
/// in north-west direction.
///
/// On the other hand, in [Octoban](crate::Tessellation::Octoban) it is allowed to try making a
/// north-west move, but success will depend on concrete board position. If that concrete position
/// happens to be square, then that move is not allowed.
///
/// Note though that [Direction] doesn't try to encode or resolve what is or isn't allowed, it just
/// enumerates all possible directions.
#[repr(u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_calculates_opposite_direction() {
        assert_eq!(Direction::Up.opposite(), Direction::Down);
        assert_eq!(Direction::Down.opposite(), Direction::Up);
        assert_eq!(Direction::Left.opposite(), Direction::Right);
        assert_eq!(Direction::Right.opposite(), Direction::Left);
        assert_eq!(Direction::NorthWest.opposite(), Direction::SouthEast);
        assert_eq!(Direction::SouthEast.opposite(), Direction::NorthWest);
        assert_eq!(Direction::NorthEast.opposite(), Direction::SouthWest);
        assert_eq!(Direction::SouthWest.opposite(), Direction::NorthEast);
    }
}
