/// Shape of game board [Tile](crate::Tile).
///
/// These tiles can have different shapes (ie. in [Hexoban](crate::GameVariant::Hexoban) they are
/// - hexagons).
///
/// Shape of the tile can also depend on concrete position on game board.
///
/// For example, in [Trioban](crate::GameVariant::Trioban), origin of coordinate system is triangle
/// pointing upwards. Shape of all other triangles depends on orientation of origin and may be
/// either triangle pointing upwards or triangle pointing downwards.
///
/// In [Octoban](crate::GameVariant::Octoban) variant, board is laid on alternating squares and
/// octagons. Again, shape of individual tile depends on concrete game board position.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TileShape {
    Square,
    Hexagon,
    TriangleUp,
    TriangleDown,
    Octagon,
}

/// What kind of game element does game board [Tile](crate::Tile) represent?
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Default)]
pub enum TileKind {
    Box,
    BoxOnGoal,
    Pusher,
    PusherOnGoal,
    #[default]
    Floor,
    Goal,
    Wall,
}

/// Smallest element of game board.
///
/// Every game board consists of 2D matrix of `Tile`s.
///
/// `Tile` enumerates all puzzle elements: wall, floor, pusher, box and goal.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct Tile {
    pub shape: TileShape,
    pub kind:  TileKind,
}
