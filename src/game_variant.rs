/// Sokoban game variants.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum GameVariant {
    /// Classic Sokoban game variant.
    ///
    /// Game board is grid of squares.
    ///
    /// Mapping of movement directions to characters:
    ///
    /// | Direction | Characters |
    /// | --------- | ---------- |
    /// | LEFT      | `l`, `L`   |
    /// | RIGHT     | `r`, `R`   |
    /// | UP        | `u`, `U`   |
    /// | DOWN      | `d`, `D`   |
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
    /// Mapping of movement directions to characters:
    ///
    /// | Direction  | Characters |
    /// | ---------- | ---------- |
    /// | LEFT       | `l`, `L`   |
    /// | RIGHT      | `r`, `R`   |
    /// | NORTH-WEST | `u`, `U`   |
    /// | SOUTH-WEST | `d`, `D`   |
    /// | NORTH-EAST | `n`, `N`   |
    /// | SOUTH-EAST | `s`, `S`   |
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
    /// Mapping of movement directions to characters:
    ///
    /// | Direction  | Characters |
    /// | ---------- | ---------- |
    /// | LEFT       | `l`, `L`   |
    /// | RIGHT      | `r`, `R`   |
    /// | NORTH-WEST | `u`, `U`   |
    /// | SOUTH-WEST | `s`, `S`   |
    /// | NORTH-EAST | `n`, `N`   |
    /// | SOUTH-EAST | `d`, `D`   |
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
    /// This game variant allows usage of all 8 directions of movement. Depending on current pusher
    /// position, some of these directions may not result in successful move or may even be invalid
    /// (ie. trying to move north-west while standing on square tile).
    ///
    /// Mapping of movement directions to characters:
    ///
    /// | Direction  | Characters |
    /// | ---------- | ---------- |
    /// | UP         | `u`, `U`   |
    /// | NORTH-EAST | `n`, `N`   |
    /// | RIGHT      | `r`, `R`   |
    /// | SOUTH-EAST | `e`, `E`   |
    /// | DOWN       | `d`, `D`   |
    /// | SOUTH-WEST | `s`, `S`   |
    /// | LEFT       | `l`, `L`   |
    /// | NORTH-WEST | `w`, `W`   |
    ///
    /// Example board
    ///
    /// ![Octoban puzzle](../static.files/sokoban-files/img/octoban_example_board.png)
    Octoban,
}
