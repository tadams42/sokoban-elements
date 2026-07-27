/// Shape of single game board tile.
///
/// In different [Tessellation](crate::Tessellation)s, board tiles have different shapes.
///
/// Shape of board tile can also depend on position of that tile on game board.
///
/// For example, in [Trioban](crate::Tessellation::Trioban), origin of coordinate system is triangle
/// pointing upwards. Shape of all other triangles depends on orientation of origin and may be
/// either triangle pointing upwards or triangle pointing downwards.
///
/// In [Octoban](crate::Tessellation::Octoban) tessellation, board is laid on alternating squares
/// and octagons. Again, shape of each tile depends on position of that tile.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TileShape {
    Square,
    Hexagon,
    TriangleUp,
    TriangleDown,
    Octagon,
}

/// What kind of game board element is one tile of that board.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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

impl TileKind {
    pub fn is_wall(&self) -> bool { *self == Self::Wall }

    pub fn has_pusher(&self) -> bool { *self == Self::Pusher || *self == Self::PusherOnGoal }

    pub fn has_box(&self) -> bool { *self == Self::Box || *self == Self::BoxOnGoal }

    pub fn has_goal(&self) -> bool {
        *self == Self::Goal || *self == Self::BoxOnGoal || *self == Self::PusherOnGoal
    }

    pub fn is_empty_floor(&self) -> bool { *self == Self::Floor }

    pub fn is_border_element(&self) -> bool { self.is_wall() || self.has_box() }
}
