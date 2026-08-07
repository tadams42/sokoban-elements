mod is_playable;

use sokoban_elements::{
    BoardSyntaxError, Boxbox, GameBoard, Goal, SokobanPlus, SolvingMode, StaticBoardAnalysis,
};

pub use self::is_playable::GameBoardIsPlayable;
use self::is_playable::MIN_PLAYABLE_TILES;
use crate::SokobanPlusUtilities;

/// A [`GameBoard`](sokoban_elements::GameBoard) read as a puzzle to be played.
///
/// `GameBoard` is the end result of parsing and editing and places no restrictions on itself - it
/// happily holds a board with nine pushers and no goals, and it says nothing about which pieces a
/// game would start from. Both are questions only a player has, so both are answered here.
pub struct GameBoardUtilities;

impl GameBoardUtilities {
    /// Validates that `board` is a puzzle that can be played at all.
    ///
    /// Nothing in `sokoban-elements` calls this on a caller's behalf, and nothing here does either
    /// except [`SavedGameUtilities::is_solution()`](crate::SavedGameUtilities::is_solution()),
    /// which needs it so that a board with no boxes does not report itself solved by every
    /// game. It is otherwise for game engines and solvers to check a board against the one
    /// requirement they all share, before doing anything with it.
    ///
    /// What it does *not* cover: whether a solution exists, whether every box can reach a goal, and
    /// `Sokoban+` rules - for those see
    /// [`SokobanPlusUtilities::is_playable()`](crate::SokobanPlusUtilities::is_playable()).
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
    ///     "#@$.#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    /// assert!(bool::from(GameBoardUtilities::is_playable(&board)));
    ///
    /// // Empty board of floor tiles: no pieces of any kind.
    /// let board = GameBoard::new(5, 5, Tessellation::Sokoban);
    /// let is_playable = GameBoardUtilities::is_playable(&board);
    ///
    /// assert!(!bool::from(is_playable));
    /// assert_eq!(
    ///     is_playable.to_string(),
    ///     "board has no pusher; board has no box; board has no goal"
    /// );
    /// # Ok(())
    /// # }
    /// ```
    pub fn is_playable(board: &GameBoard) -> GameBoardIsPlayable {
        let boxes_count = board.boxes_count();
        let goals_count = board.goals_count();

        GameBoardIsPlayable {
            has_no_pusher:                         board.pushers_count() == 0,
            has_no_box:                            boxes_count == 0,
            has_no_goal:                           goals_count == 0,
            count_of_boxes_and_goals_is_not_equal: boxes_count != goals_count,
            // `Size2D::size()` saturates instead of overflowing.
            size_is_too_small:                     board.size().size() < MIN_PLAYABLE_TILES,
        }
    }

    /// Boxes and goals of `board` as `solving_mode` starts them.
    ///
    /// [`SolvingMode::Forward`](sokoban_elements::SolvingMode::Forward) is just
    /// [`boxes()`](sokoban_elements::GameBoard::boxes()) and
    /// [`goals()`](sokoban_elements::GameBoard::goals()) taken together.
    /// [`SolvingMode::Reverse`](sokoban_elements::SolvingMode::Reverse) starts from the solved
    /// position, so the two trade places: boxes stand on the cells that carry goals, and the cells
    /// the puzzle's own boxes started on are what they must return to.
    ///
    /// Pushers are deliberately not part of this. A switch to reverse solving mode does not move
    /// them, so [`pushers()`](sokoban_elements::GameBoard::pushers()) answers for either mode - and
    /// in reverse a pusher may share a cell with a box, which is why boxes, goals and pushers
    /// are separate collections rather than tiles of one board.
    ///
    /// # `Sokoban+ IDs`
    ///
    /// The `n`-th reversed [`Boxbox`](sokoban_elements::Boxbox) stands where the `n`-th
    /// [`Goal`](sokoban_elements::Goal) is and is tagged by `goalorder`, and the `n`-th reversed
    /// `Goal` stands where the `n`-th `Boxbox` is and is tagged by `boxorder`. That is
    /// [`SokobanPlusUtilities::reversed()`](crate::SokobanPlusUtilities::reversed()), and
    /// [`SavedGameUtilities::is_solution()`](crate::SavedGameUtilities::is_solution()) documents
    /// why the tags belong to the cells this way.
    ///
    /// This is deliberately *not* defined as "the pieces of a board with its `$` and `.` swapped".
    /// Such a board can't always be built - a pusher standing on a goal would have to become a
    /// pusher standing on a box, and there is no such [`TileKind`](sokoban_elements::TileKind) -
    /// and building it would re-derive every `Sokoban+ ID` from the swapped scan order, which
    /// is a different and wrong pairing.
    ///
    /// # The returned IDs are re-derived
    ///
    /// [`BoxID`](sokoban_elements::BoxID) and [`GoalID`](sokoban_elements::GoalID) of reversed
    /// pieces number the *reversed* arrangement, so they are not interchangeable with the ones
    /// `boxes()` and `goals()` hand out. A board is free to carry unequal counts of boxes and
    /// goals, in which case the two even span different ranges. Reading a reversed `Boxbox`'s
    /// tag out of the original `SokobanPlus` by its `id` is therefore always wrong - the tag is
    /// already on the piece, and `SokobanPlusUtilities::reversed()` is what a lookup by `id`
    /// needs.
    ///
    /// # Errors
    ///
    /// [`TooManyBoxes`](sokoban_elements::BoardSyntaxErrorKind::TooManyBoxes) or
    /// [`TooManyGoals`](sokoban_elements::BoardSyntaxErrorKind::TooManyGoals) when a board has more
    /// pieces than the ID of the collection it lands in can represent. In
    /// [`Reverse`](sokoban_elements::SolvingMode::Reverse) that is the goals counted against
    /// [`BoxID`](sokoban_elements::BoxID) and the boxes against
    /// [`GoalID`](sokoban_elements::GoalID).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use manyban_engine::*;
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "#####",
    ///     "#@$.#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    /// let sokoban_plus = SokobanPlus::parsed("42", "42")?;
    ///
    /// let (boxes, goals) = GameBoardUtilities::starting_boxes_and_goals(
    ///     &board,
    ///     SolvingMode::Reverse,
    ///     Some(&sokoban_plus),
    /// )?;
    ///
    /// // The box starts on the goal at (3, 1), and is home on (2, 1) where the puzzle's box is.
    /// assert_eq!((boxes[0].x, boxes[0].y), (3, 1));
    /// assert_eq!((goals[0].x, goals[0].y), (2, 1));
    /// assert_eq!(boxes[0].plus_id, Some(PlusID::new(42)?));
    ///
    /// // The pusher is where it always was.
    /// let pushers = board.pushers()?;
    /// assert_eq!((pushers[0].x, pushers[0].y), (1, 1));
    /// # Ok(())
    /// # }
    /// ```
    pub fn starting_boxes_and_goals(
        board: &GameBoard, solving_mode: SolvingMode, sokoban_plus: Option<&SokobanPlus>,
    ) -> Result<(Vec<Boxbox>, Vec<Goal>), BoardSyntaxError> {
        match solving_mode {
            SolvingMode::Forward => Ok((board.boxes(sokoban_plus)?, board.goals(sokoban_plus)?)),
            SolvingMode::Reverse => {
                let reversed = sokoban_plus.map(SokobanPlusUtilities::reversed);
                let reversed = reversed.as_ref();

                let boxes = board
                    .iter()
                    .filter(|(_, tile)| tile.has_goal())
                    .enumerate()
                    .map(|(idx, ((x, y), _))| StaticBoardAnalysis::build_box(idx, x, y, reversed))
                    .collect::<Result<Vec<Boxbox>, _>>()?;
                let goals = board
                    .iter()
                    .filter(|(_, tile)| tile.has_box())
                    .enumerate()
                    .map(|(idx, ((x, y), _))| StaticBoardAnalysis::build_goal(idx, x, y, reversed))
                    .collect::<Result<Vec<Goal>, _>>()?;

                Ok((boxes, goals))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use sokoban_elements::{BoxID, GoalID, SokobanPlus, Tessellation};

    use super::*;
    // Three goals against two boxes, so reversed `BoxID`s and `GoalID`s span different ranges -
    // a board is allowed to be unplayable, and `starting_boxes_and_goals()` asks nothing of it.
    //
    // `PusherOnGoal` at `(1, 1)` is there on purpose: it is a goal, so a reverse game starts a
    // box on it, and it is the tile that makes a `$`/`.` swapped board impossible to
    // build.
    #[rustfmt::skip]
    fn pieces_board() -> String {
        [
            "######",
            "#+ $ #",
            "# .$.#",
            "######",
        ]
        .join("\n")
    }

    #[test]
    fn forward_mode_starts_boxes_and_goals_where_they_are() -> Result<(), Box<dyn Error>> {
        let board = GameBoard::parsed(&pieces_board(), Tessellation::Sokoban)?;
        let sokoban_plus = SokobanPlus::parsed("1 2", "2 1")?;

        for plus in [None, Some(&sokoban_plus)] {
            let (boxes, goals) =
                GameBoardUtilities::starting_boxes_and_goals(&board, SolvingMode::Forward, plus)?;

            assert_eq!(boxes, board.boxes(plus)?);
            assert_eq!(goals, board.goals(plus)?);
        }

        Ok(())
    }

    #[test]
    fn reversed_boxes_and_goals_take_their_tags_from_the_cells_they_stand_on()
    -> Result<(), Box<dyn Error>> {
        let board = GameBoard::parsed(&pieces_board(), Tessellation::Sokoban)?;
        let sokoban_plus = SokobanPlus::parsed("1 2", "2 1")?;

        let (boxes, goals) = GameBoardUtilities::starting_boxes_and_goals(
            &board,
            SolvingMode::Reverse,
            Some(&sokoban_plus),
        )?;
        let (forward_boxes, forward_goals) = GameBoardUtilities::starting_boxes_and_goals(
            &board,
            SolvingMode::Forward,
            Some(&sokoban_plus),
        )?;

        // A reversed box stands on the n-th goal and is tagged like it; a reversed goal stands
        // on the n-th box and is tagged like it. That is what
        // `SokobanPlusUtilities::reversed()` says.
        assert_eq!(
            boxes
                .iter()
                .map(|b| (b.x, b.y, b.plus_id))
                .collect::<Vec<_>>(),
            forward_goals
                .iter()
                .map(|g| (g.x, g.y, g.plus_id))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            goals
                .iter()
                .map(|g| (g.x, g.y, g.plus_id))
                .collect::<Vec<_>>(),
            forward_boxes
                .iter()
                .map(|b| (b.x, b.y, b.plus_id))
                .collect::<Vec<_>>()
        );

        // IDs number the reversed arrangement, not the forward one. This board has three goals
        // and two boxes, so the two collections don't even span the same range.
        assert_eq!(
            boxes.iter().map(|b| b.id).collect::<Vec<_>>(),
            (0..3).map(BoxID::from).collect::<Vec<_>>()
        );
        assert_eq!(
            goals.iter().map(|g| g.id).collect::<Vec<_>>(),
            (0..2).map(GoalID::from).collect::<Vec<_>>()
        );

        Ok(())
    }

    #[test]
    fn a_pusher_standing_on_a_goal_gets_a_reversed_box_and_stays_put() -> Result<(), Box<dyn Error>>
    {
        let board = GameBoard::parsed(&pieces_board(), Tessellation::Sokoban)?;

        let (boxes, _goals) =
            GameBoardUtilities::starting_boxes_and_goals(&board, SolvingMode::Reverse, None)?;
        let pushers = board.pushers()?;

        // The reverse game starts with a box under the pusher at (1, 1). No `TileKind` can hold
        // that, which is why this is a piece collection and not a switched board.
        assert_eq!((pushers[0].x, pushers[0].y), (1, 1));
        assert!(boxes.iter().any(|b| (b.x, b.y) == (1, 1)));

        // Switching solving mode moves no pusher.
        assert_eq!(pushers, board.pushers()?);

        Ok(())
    }
}
