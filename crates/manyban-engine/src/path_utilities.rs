use sokoban_elements::{BoardArea, Direction, Point2D, StaticBoardAnalysis};

/// Walking a pusher over a board.
///
/// [StaticBoardAnalysis](sokoban_elements::StaticBoardAnalysis) reports where the pieces are;
/// deciding which of those pieces a pusher may walk through is a rule of the game, so it lives
/// here. Both functions share one notion of an obstacle - walls, boxes and other pushers - which is
/// why `to` is reachable by [pusher_path()](Self::pusher_path()) exactly when
/// [pusher_reachable_area()](Self::pusher_reachable_area()) contains it.
///
/// Both read the board as `analysis` captured it, so a pusher walks around the boxes in their
/// *starting* positions. Mid-game reachability needs an analysis of the mid-game board.
pub struct PathUtilities;

impl PathUtilities {
    /// What stops a walking pusher: walls, boxes and other pushers.
    ///
    /// Shared by [pusher_reachable_area()](Self::pusher_reachable_area()) and
    /// [pusher_path()](Self::pusher_path()) so the two can't disagree about what is walkable.
    fn is_pusher_obstacle(analysis: &StaticBoardAnalysis, position: Point2D) -> bool {
        analysis.walls_positions().contains(position)
            || analysis.boxes_positions().contains(position)
            || analysis.pushers_positions().contains(position)
    }

    /// If pusher was standing on `at`, return all board positions reachable by that pusher without
    /// pushing any boxes or moving "through" other pushers or walls.
    ///
    /// Returns [None] if `at` is off-board coordinate.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use manyban_engine::*;
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), BoardSyntaxError> {
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "#####",
    ///     "#@  #",
    ///     "#$ $#",
    ///     "#. .#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    /// let analysis = StaticBoardAnalysis::new(
    ///     board.iter().map(|(_, tile)| tile),
    ///     board.size(),
    ///     board.tessellation(),
    ///     None,
    /// )?;
    ///
    /// let reachable = PathUtilities::pusher_reachable_area(&analysis, Point2D::new(1, 1))
    ///     .expect("(1, 1) is on the board");
    ///
    /// // The gap between the two boxes is open, so the whole floor is reachable - including the
    /// // goal below the left box, by walking around it.
    /// assert!(reachable.contains(Point2D::new(2, 2)));
    /// assert!(reachable.contains(Point2D::new(1, 3)));
    ///
    /// // A box is an obstacle, so a pusher can never stand on one. Neither can it stand in a wall.
    /// assert!(!reachable.contains(Point2D::new(1, 2)));
    /// assert!(!reachable.contains(Point2D::new(0, 0)));
    /// #     Ok(())
    /// # }
    /// ```
    pub fn pusher_reachable_area(analysis: &StaticBoardAnalysis, at: Point2D) -> Option<BoardArea> {
        StaticBoardAnalysis::flood_fill(
            at,
            |position| Self::is_pusher_obstacle(analysis, position),
            analysis.size(),
            analysis.tessellation(),
        )
    }

    /// Shortest walk from `from` to `to` for a pusher standing on `from`, as the
    /// [Direction](sokoban_elements::Direction)s to step in.
    ///
    /// Same movement rules as [pusher_reachable_area()](Self::pusher_reachable_area()): no box is
    /// pushed and nothing steps through a wall or another pusher. `to` is therefore reachable here
    /// exactly when that area contains it.
    ///
    /// Returns [Some] empty path when `from == to`, and [None] when:
    ///
    /// - `from` or `to` is off-board
    /// - `to` cannot be reached from `from`
    /// - `to` holds a wall, a box or another pusher - all obstacles, so no pusher can stand there
    ///
    /// # Examples
    ///
    /// ```rust
    /// use manyban_engine::*;
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), BoardSyntaxError> {
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "#####",
    ///     "#@  #",
    ///     "#$ $#",
    ///     "#. .#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    /// let analysis = StaticBoardAnalysis::new(
    ///     board.iter().map(|(_, tile)| tile),
    ///     board.size(),
    ///     board.tessellation(),
    ///     None,
    /// )?;
    ///
    /// // The box at (1, 2) blocks the direct way down, so the pusher walks around it.
    /// assert_eq!(
    ///     PathUtilities::pusher_path(&analysis, Point2D::new(1, 1), Point2D::new(1, 3)),
    ///     Some(vec![
    ///         Direction::Right,
    ///         Direction::Down,
    ///         Direction::Down,
    ///         Direction::Left
    ///     ])
    /// );
    ///
    /// // Going nowhere takes no steps.
    /// assert_eq!(
    ///     PathUtilities::pusher_path(&analysis, Point2D::new(1, 1), Point2D::new(1, 1)),
    ///     Some(vec![])
    /// );
    ///
    /// // A box is an obstacle, so it is not a place a pusher can walk to.
    /// assert_eq!(
    ///     PathUtilities::pusher_path(&analysis, Point2D::new(1, 1), Point2D::new(1, 2)),
    ///     None
    /// );
    /// #     Ok(())
    /// # }
    /// ```
    pub fn pusher_path(
        analysis: &StaticBoardAnalysis, from: Point2D, to: Point2D,
    ) -> Option<Vec<Direction>> {
        StaticBoardAnalysis::flood_path(
            from,
            to,
            |position| Self::is_pusher_obstacle(analysis, position),
            analysis.size(),
            analysis.tessellation(),
        )
    }
}

#[cfg(test)]
mod tests {
    use indoc::indoc;
    use sokoban_elements::{BoardSyntaxError, GameBoard, Size2D, Tessellation, TileKind};

    use super::*;

    // A fifth `Tessellation` variant is a compile error at every `match` on one, but not here: the
    // length is annotated, so this array keeps compiling with four entries and every sweep using it
    // silently stops covering the new variant. Two more copies of it exist, both in
    // `sokoban-elements` - `grep -rn 'ALL_TESSELLATIONS: \[' crates/`.
    const ALL_TESSELLATIONS: [Tessellation; 4] = [
        Tessellation::Sokoban,
        Tessellation::Hexoban,
        Tessellation::Trioban,
        Tessellation::Octoban,
    ];

    /// Two rooms with no way between them, and a box sitting between the pusher at `(1, 1)` and
    /// the goal at `(1, 3)` directly below it.
    fn two_rooms() -> &'static str {
        indoc! {"##########
                 #@  ##  .#
                 #$  ##   #
                 #.  ##  $#
                 ##########"}
    }

    fn analyzed(
        src: &str, tessellation: Tessellation,
    ) -> Result<(GameBoard, StaticBoardAnalysis), BoardSyntaxError> {
        let board = GameBoard::parsed(src, tessellation)?;
        let analysis = StaticBoardAnalysis::new(
            board.iter().map(|(_, t)| t),
            board.size(),
            board.tessellation(),
            None,
        )?;

        Ok((board, analysis))
    }

    /// Walks `path` from `from`, asserting every step stays on board and lands on a cell a
    /// pusher may occupy, and returns where it ends up.
    ///
    /// Reaches for the private obstacle predicate deliberately: "a returned path is walkable"
    /// is a claim about exactly that predicate.
    fn walked(
        analysis: &StaticBoardAnalysis, from: Point2D, path: &[Direction], size: Size2D,
        tessellation: Tessellation,
    ) -> Point2D {
        let mut position = from;

        for direction in path {
            let next = position
                .neighbor(tessellation, *direction, size)
                .expect("every step of a path stays on the board");

            assert!(
                !PathUtilities::is_pusher_obstacle(analysis, next),
                "path from {} steps onto the obstacle at {}",
                from,
                next
            );
            position = next;
        }

        position
    }

    #[test]
    fn it_walks_around_an_obstacle_by_the_shortest_way() -> Result<(), BoardSyntaxError> {
        let (board, analysis) = analyzed(two_rooms(), Tessellation::Sokoban)?;
        let from = Point2D::new(1, 1);
        let to = Point2D::new(1, 3);

        // Two cells apart, but the box at (1, 2) is in the way, so the shortest walk is four.
        let path = PathUtilities::pusher_path(&analysis, from, to).expect("target is reachable");
        assert_eq!(
            path,
            vec![
                Direction::Right,
                Direction::Down,
                Direction::Down,
                Direction::Left
            ]
        );
        assert_eq!(
            walked(&analysis, from, &path, board.size(), Tessellation::Sokoban),
            to
        );

        Ok(())
    }

    #[test]
    fn a_path_to_where_the_pusher_stands_is_empty() -> Result<(), BoardSyntaxError> {
        let (_board, analysis) = analyzed(two_rooms(), Tessellation::Sokoban)?;
        let at = Point2D::new(1, 1);

        assert_eq!(PathUtilities::pusher_path(&analysis, at, at), Some(Vec::new()));

        Ok(())
    }

    #[test]
    fn there_is_no_path_to_an_obstacle_or_off_board() -> Result<(), BoardSyntaxError> {
        let (board, analysis) = analyzed(two_rooms(), Tessellation::Sokoban)?;
        let from = Point2D::new(1, 1);
        let path_to = |to| PathUtilities::pusher_path(&analysis, from, to);

        // A box, a wall and a cell in the sealed off room.
        assert_eq!(path_to(Point2D::new(1, 2)), None);
        assert_eq!(path_to(Point2D::new(0, 0)), None);
        assert_eq!(path_to(Point2D::new(7, 2)), None);

        // Off board, in either argument.
        let off_board = Point2D::new(board.width(), 0);
        assert_eq!(path_to(off_board), None);
        assert_eq!(PathUtilities::pusher_path(&analysis, off_board, from), None);

        Ok(())
    }

    /// The two searches must answer the same question about reachability, which is what makes
    /// `pusher_path` usable as "walk there if you can". They share
    /// [PathUtilities::is_pusher_obstacle], so this pins the searches themselves.
    #[test]
    fn a_path_exists_exactly_where_the_reachable_area_reaches() -> Result<(), BoardSyntaxError> {
        let (board, analysis) = analyzed(two_rooms(), Tessellation::Sokoban)?;
        let size = board.size();
        let from = Point2D::new(1, 1);
        let reachable =
            PathUtilities::pusher_reachable_area(&analysis, from).expect("pusher is on board");

        for y in 0..size.height {
            for x in 0..size.width {
                let to = Point2D::new(x, y);

                assert_eq!(
                    PathUtilities::pusher_path(&analysis, from, to).is_some(),
                    reachable.contains(to),
                    "path and reachable area disagree about {}",
                    to
                );
            }
        }

        Ok(())
    }

    /// Every geometry, without hand-computing a single path: whatever the search returns has to
    /// walk to the cell it was asked for. Built from an empty board rather than text, so no
    /// tessellation needs its own fixture.
    #[test]
    fn every_reachable_cell_has_a_walkable_path_in_every_tessellation()
    -> Result<(), BoardSyntaxError> {
        for tessellation in ALL_TESSELLATIONS {
            let mut board = GameBoard::new(5, 5, tessellation);
            board[(1, 1)] = TileKind::Pusher;
            board[(2, 2)] = TileKind::Wall;
            board[(3, 1)] = TileKind::Box;

            let (board, analysis) = analyzed(&board.printed(true), tessellation)?;
            let size = board.size();
            let from = Point2D::new(1, 1);
            let reachable =
                PathUtilities::pusher_reachable_area(&analysis, from).expect("pusher is on board");

            // The obstacles are there to make this interesting, so a board where the pusher
            // can go nowhere would pass vacuously.
            assert!(reachable.len() > 1, "{:?} reachable area is trivial", tessellation);

            for to in reachable.iter() {
                let path = PathUtilities::pusher_path(&analysis, from, to);
                assert!(path.is_some(), "{:?}: no path to reachable {}", tessellation, to);

                assert_eq!(
                    walked(&analysis, from, &path.unwrap_or_default(), size, tessellation),
                    to,
                    "{:?}: path to {} walks somewhere else",
                    tessellation,
                    to
                );
            }
        }

        Ok(())
    }
}
