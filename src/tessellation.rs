mod hexoban;
mod octoban;
mod sokoban;
mod trioban;

use std::error::Error;
use std::fmt::{Debug, Display};
use std::hash::Hash;

use crate::{Direction, DirectionsSet, TileShape};

/// Sokoban game variants.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Tessellation {
    /// Classic Sokoban game variant.
    ///
    /// Game board is grid of squares.
    ///
    /// [Direction](crate::Direction) <-> character mapping:
    ///
    /// | Direction          | Characters |
    /// | ------------------ | ---------- |
    /// | `Direction::Left`  | `l`, `L`   |
    /// | `Direction::Right` | `r`, `R`   |
    /// | `Direction::Up`    | `u`, `U`   |
    /// | `Direction::Down`  | `d`, `D`   |
    ///
    /// Example board
    ///
    /// ![Classic sokoban board](../static.files/sokoban-files/img/classic_sokoban_board.png)
    #[default]
    Sokoban,

    /// Hexoban game variant.
    ///
    /// Game board is grid of vertical, equilateral hexagons with following coordinate system:
    ///
    /// ![Hexoban coordinates](../static.files/sokoban-files/img/hexoban_coordinates.png)
    ///
    /// Textual representation uses two characters for each hexagon. This allows different encoding
    /// schemes.
    ///
    /// | Scheme 1             | Scheme 2             |
    /// | -------------------- | -------------------- |
    /// | ![][hexoban_scheme1] | ![][hexoban_scheme2] |
    ///
    /// [hexoban_scheme1]: ../static.files/sokoban-files/img/hexoban_scheme1.png
    /// [hexoban_scheme2]: ../static.files/sokoban-files/img/hexoban_scheme2.png
    ///
    /// As long as encoding of single board is consistent, all methods handle any scheme
    /// transparently - parsing of board strings 'Just Works ™'.
    ///
    /// [Direction](crate::Direction) <-> character mapping:
    ///
    /// | Direction              | Characters |
    /// | ---------------------- | ---------- |
    /// | `Direction::Left`      | `l`, `L`   |
    /// | `Direction::Right`     | `r`, `R`   |
    /// | `Direction::NorthWest` | `u`, `U`   |
    /// | `Direction::SouthWest` | `d`, `D`   |
    /// | `Direction::NorthEast` | `n`, `N`   |
    /// | `Direction::SouthEast` | `s`, `S`   |
    ///
    /// Example board
    ///
    /// ![Hexoban puzzle](../static.files/sokoban-files/img/hexoban_example_board.png)
    Hexoban,

    /// Trioban game variant.
    ///
    /// Game board is grid of alternating triangles with origin triangle pointing down.
    ///
    /// Depending on pusher position, not all move directions are allowed on all board positions:
    ///
    /// ![Trioban movement](../static.files/sokoban-files/img/trioban_am.png)
    ///
    /// [Direction](crate::Direction) <-> character mapping:
    ///
    /// | Direction              | Characters |
    /// | ---------------------- | ---------- |
    /// | `Direction::Left`      | `l`, `L`   |
    /// | `Direction::Right`     | `r`, `R`   |
    /// | `Direction::NorthWest` | `u`, `U`   |
    /// | `Direction::SouthWest` | `s`, `S`   |
    /// | `Direction::NorthEast` | `n`, `N`   |
    /// | `Direction::SouthEast` | `d`, `D`   |
    ///
    /// Example board
    ///
    /// ![Trioban puzzle](../static.files/sokoban-files/img/trioban_example_board.png)
    Trioban,

    /// Octoban game variant.
    ///
    /// Game board is grid of alternating squares and octagons with origin of coordinate system
    /// being octagon.
    ///
    /// ![Octoban coordinates](../static.files/sokoban-files/img/octoban_coordinates.png)
    ///
    /// This game variant allows usage of all 8 directions of movement from
    /// [Direction](crate::Direction). Depending on current pusher position, some of these
    /// directions may not result in successful move or may even be invalid (ie. trying to move
    /// north-west while standing on square tile).
    ///
    /// [Direction](crate::Direction) <-> character mapping:
    ///
    /// | Direction              | Characters |
    /// | ---------------------- | ---------- |
    /// | `Direction::Up`        | `u`, `U`   |
    /// | `Direction::NorthEast` | `n`, `N`   |
    /// | `Direction::Right`     | `r`, `R`   |
    /// | `Direction::SouthEast` | `e`, `E`   |
    /// | `Direction::Down`      | `d`, `D`   |
    /// | `Direction::SouthWest` | `s`, `S`   |
    /// | `Direction::Left`      | `l`, `L`   |
    /// | `Direction::NorthWest` | `w`, `W`   |
    ///
    /// Example board
    ///
    /// ![Octoban puzzle](../static.files/sokoban-files/img/octoban_example_board.png)
    Octoban,
}

impl Tessellation {
    pub fn known_directions(&self) -> &'static [Direction] {
        match self {
            Tessellation::Sokoban => &sokoban::KNOWN_DIRECTIONS,
            Tessellation::Trioban => &trioban::KNOWN_DIRECTIONS,
            Tessellation::Octoban => &octoban::KNOWN_DIRECTIONS,
            Tessellation::Hexoban => &hexoban::KNOWN_DIRECTIONS,
        }
    }

    pub fn tile_shapes(&self) -> &'static [TileShape] {
        match self {
            Tessellation::Sokoban => &sokoban::TILE_SHAPES,
            Tessellation::Trioban => &trioban::TILE_SHAPES,
            Tessellation::Octoban => &octoban::TILE_SHAPES,
            Tessellation::Hexoban => &hexoban::TILE_SHAPES,
        }
    }

    /// [TileShape] for given game board position.
    ///
    /// Doesn't check if `(x, y)` is off board position because planar tiling applies to whole 2D
    /// plane, not just to some part of it enclosed by some game board.
    pub const fn tile_shape_from_pos(&self, x: usize, y: usize) -> TileShape {
        match self {
            Tessellation::Hexoban => sokoban::tile_shape_from_pos(),
            Tessellation::Sokoban => hexoban::tile_shape_from_pos(),
            Tessellation::Octoban => octoban::tile_shape_from_pos(x, y),
            Tessellation::Trioban => trioban::tile_shape_from_pos(x, y),
        }
    }

    /// Calculates neighbor position in part of plane enclosed by some game board.
    ///
    /// It returns `None` if:
    ///
    /// - input coordinate `(x, y)` is off-board coordinate
    /// - output coordinate in direction `to` would've been off-board coordinate
    /// - `to` is not supported direction of movement for underlying [Tessellation] (for example,
    ///   trying to move north-west in [Tessellation::Sokoban] from any position)
    /// - `to` is supported direction of movement for underlying [Tessellation] but is not allowed
    ///   for `from` (for example, trying to move north-west in [Tessellation::Octoban] from
    ///   position of square tile)
    pub fn neighbor(
        &self, x: usize, y: usize, to: Direction, width: usize, height: usize,
    ) -> Option<(usize, usize)> {
        match self {
            Tessellation::Hexoban => sokoban::neighbor_checked(x, y, to, width, height).ok(),
            Tessellation::Sokoban => hexoban::neighbor_checked(x, y, to, width, height).ok(),
            Tessellation::Octoban => octoban::neighbor_checked(x, y, to, width, height).ok(),
            Tessellation::Trioban => trioban::neighbor_checked(x, y, to, width, height).ok(),
        }
    }

    // #[inline]
    // fn direction_to_dx_dy(_direction: Direction) -> Option<(i8, i8)> { todo!() }

    // #[inline]
    // fn dx_dy_to_direction_to_dx_dy(_dx: i8, _dy: i8) -> Option<Direction> {
    // todo!() }

    /// Calculates set of directions where all directions in output set lead to valid
    /// [Self::neighbor()] positions.
    ///
    /// If input coordinate `(x, y)` is off board position, returns `None`.
    pub fn neighbor_directions(
        &self, x: usize, y: usize, width: usize, height: usize,
    ) -> Option<DirectionsSet> {
        if x < width && y < height {
            Some(DirectionsSet::from_iter(
                self.known_directions()
                    .iter()
                    .filter_map(|d| self.neighbor(x, y, *d, width, height).map(|_| *d)),
            ))
        } else {
            None
        }
    }
}

/// Private, internal errors for `tessellation` module.
///
/// `tessellation` APIs that are exported from this module return `Option<T>` where internally
/// they'd produced `Result<T, TessellationError>`. This is by design which is motivated by:
///
/// - `Tessellation` methods usage in other places in this crate
/// - wish to simplify and declutter `Tessellation` API`
///
/// For example, exported, public method [Tessellation::neighbor()] returns `Option<Point2D>`. This
/// method also documents all possible causes for returning `None`. All these documented causes
/// could arguably be `TessellationError` variants and method could return `Result<Point2D,
/// TessellationError>`, but it we deliberately chose to return `Option` instead of `Result`:
///
/// - on call sites of this method, it is often already known what directions are or are not
///   supported: having this method return error that describes conditions on requested `Direction`
///   is redundant information
/// - at the call sites it is also usually already known what positions are on or off board so
///   having this method return errors describing these conditions is also redundant information
///
/// API is "cleaner" without cluttering it with unimportant error variants.
///
/// For more precise testing, internally, we still want to have these error variants.
///
/// In conclusion: `TessellationError` exists for internal, testing purposes, and remains private by
/// design.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TessellationError {
    CoordinateOverflow(usize, usize, Direction),
    OffBoard(usize, usize, Direction),
    IllegalDirection(Tessellation, Direction),
    InvalidDirectionForTile(Tessellation, Direction, usize, usize),
}

impl Error for TessellationError {}

impl Display for TessellationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CoordinateOverflow(x, y, d) => {
                write!(f, "CoordinateOverflow x:{} y:{}, d:{:?}", x, y, d)
            }
            Self::IllegalDirection(v, d) => {
                write!(f, "IllegalDirection {:?} {:?}", v, d)
            }
            Self::OffBoard(x, y, d) => {
                write!(f, "OffBoard x:{} y:{}, d:{:?}", x, y, d)
            }
            Self::InvalidDirectionForTile(v, d, x, y) => {
                write!(f, "InvalidDirectionForTile {:?} {:?} {} {}", v, d, x, y)
            }
        }
    }
}

fn validate_and_apply_delta(
    x: usize, y: usize, to: Direction, dx: i8, dy: i8, width: usize, height: usize,
) -> Result<(usize, usize), TessellationError> {
    if x >= width || y >= height {
        return Err(TessellationError::OffBoard(x, y, to));
    }

    let mut new_x = x;
    let mut new_y = y;

    if dx == 1 {
        if x == usize::MAX {
            return Err(TessellationError::CoordinateOverflow(x, y, to));
        } else if x >= width {
            return Err(TessellationError::OffBoard(x, y, to));
        }
        new_x += 1;
    } else if dx == -1 {
        if x == 0 {
            return Err(TessellationError::OffBoard(x, y, to));
        }
        new_x -= 1;
    }

    if dy == 1 {
        if y == usize::MAX {
            return Err(TessellationError::CoordinateOverflow(x, y, to));
        } else if y >= height {
            return Err(TessellationError::OffBoard(x, y, to));
        }
        new_y += 1;
    } else if dy == -1 {
        if y == 0 {
            return Err(TessellationError::OffBoard(x, y, to));
        }
        new_y -= 1;
    }

    if new_x >= width || new_y >= height {
        Err(TessellationError::OffBoard(x, y, to))
    } else {
        Ok((new_x, new_y))
    }
}
