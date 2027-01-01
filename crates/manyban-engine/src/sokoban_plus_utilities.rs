use sokoban_elements::{BoxID, GoalID, SokobanPlus};

/// `Sokoban+` rules applied to a [`SokobanPlus`].
///
/// This is only about playing a game. To check if `Sokoban+ IDs` fit a board, use
/// [`SokobanPlus::validate_for()`](sokoban_elements::SokobanPlus::validate_for()).
pub struct SokobanPlusUtilities;

impl SokobanPlusUtilities {
    /// The same `Sokoban+ IDs`, read from the other side: `boxorder` and `goalorder` exchanged.
    ///
    /// This is the whole `Sokoban+` half of switching a board into
    /// [`SolvingMode::Reverse`](sokoban_elements::SolvingMode::Reverse), where boxes start on the
    /// goals. It needs no board, and it is its own inverse.
    ///
    /// # Why this is the switch
    ///
    /// A reverse game's boxes are seeded from the cells that carry goals, and a box keeps the
    /// `Sokoban+ ID` of the cell it started on. The `n`-th such cell is the `n`-th
    /// [`Goal`](sokoban_elements::Goal), so the `n`-th reversed box is tagged by `goalorder` -
    /// which is exactly what exchanging the two sequences says. The reasoning is about how the
    /// two sequences are indexed, and deliberately *not* about a board with its `$` and `.`
    /// swapped: that board can't always be built, because a pusher standing on a goal would
    /// have to become a pusher standing on a box and there is no such
    /// [`TileKind`](sokoban_elements::TileKind).
    ///
    /// See [`SavedGameUtilities::is_solution()`](crate::SavedGameUtilities::is_solution()) for the
    /// rule this implements and why it is the one worth having, and
    /// [`GameBoardUtilities::starting_boxes_and_goals()`](crate::GameBoardUtilities::starting_boxes_and_goals())
    /// for the board-side counterpart.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use manyban_engine::*;
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), SokobanPlusSyntaxError> {
    /// let sokoban_plus = SokobanPlus::parsed("1 2 3", "3 1 2")?;
    /// let reversed = SokobanPlusUtilities::reversed(&sokoban_plus);
    ///
    /// assert_eq!(reversed.boxorder(), "3 1 2");
    /// assert_eq!(reversed.goalorder(), "1 2 3");
    ///
    /// // Reversing twice is a no-op.
    /// assert_eq!(SokobanPlusUtilities::reversed(&reversed), sokoban_plus);
    /// # Ok(())
    /// # }
    /// ```
    pub fn reversed(sokoban_plus: &SokobanPlus) -> SokobanPlus {
        let mut retv = SokobanPlus::new();

        // `BoxID` and `GoalID` share one maximum, so a position that indexes one side indexes the
        // other too and neither conversion can actually fail. Going through the setters rather than
        // asserting that keeps the exchange free of any panic.
        for (position, plus_id) in sokoban_plus.goal_plus_ids().into_iter().enumerate() {
            if let (Some(plus_id), Ok(box_id)) = (plus_id, BoxID::try_from(position)) {
                retv.set_box_plus_id(box_id, Some(plus_id));
            }
        }

        for (position, plus_id) in sokoban_plus.box_plus_ids().into_iter().enumerate() {
            if let (Some(plus_id), Ok(goal_id)) = (plus_id, GoalID::try_from(position)) {
                retv.set_goal_plus_id(goal_id, Some(plus_id));
            }
        }

        retv
    }
}

#[cfg(test)]
mod tests {
    use sokoban_elements::{PieceIdError, PlusID, SokobanPlusSyntaxError};

    use super::*;

    #[test]
    fn reversing_exchanges_boxorder_with_goalorder() -> Result<(), SokobanPlusSyntaxError> {
        // Crossed, so exchanging the two is observable.
        let sokoban_plus = SokobanPlus::parsed("1 2 3", "3 1 2")?;
        let reversed = SokobanPlusUtilities::reversed(&sokoban_plus);

        assert_eq!(reversed.boxorder(), sokoban_plus.goalorder());
        assert_eq!(reversed.goalorder(), sokoban_plus.boxorder());
        assert_eq!(
            reversed.get_box_plus_id(BoxID::from(0_u8)),
            sokoban_plus.get_goal_plus_id(GoalID::from(0_u8))
        );

        Ok(())
    }

    #[test]
    fn reversing_twice_changes_nothing() -> Result<(), SokobanPlusSyntaxError> {
        for sokoban_plus in [
            SokobanPlus::new(),
            SokobanPlus::parsed("1 2 3", "3 1 2")?,
            // Lopsided on purpose: `reversed()` doesn't need valid data.
            SokobanPlus::parsed("1 1 3 3", "1")?,
        ] {
            assert_eq!(
                SokobanPlusUtilities::reversed(&SokobanPlusUtilities::reversed(&sokoban_plus)),
                sokoban_plus
            );
        }

        assert!(SokobanPlusUtilities::reversed(&SokobanPlus::new()).is_empty());

        Ok(())
    }

    #[test]
    fn reversing_preserves_interior_gaps() -> Result<(), SokobanPlusSyntaxError> {
        // Rebuilding through the setters must not collapse an unassigned interior piece, which
        // would silently renumber every later one.
        let sokoban_plus = SokobanPlus::parsed("1 0 0 2", "2 0 0 1")?;
        let reversed = SokobanPlusUtilities::reversed(&sokoban_plus);

        assert_eq!(reversed.box_plus_ids(), sokoban_plus.goal_plus_ids());
        assert_eq!(reversed.goal_plus_ids(), sokoban_plus.box_plus_ids());

        Ok(())
    }

    #[test]
    fn reversing_keeps_a_plus_id_of_99() -> Result<(), PieceIdError> {
        // `99` is the legacy "no Sokoban+ ID" marker, so it is the value most likely to be lost by
        // a round trip through anything textual. This one goes through typed IDs and must not.
        let mut sokoban_plus = SokobanPlus::new();
        sokoban_plus.set_goal_plus_id(GoalID::from(0_u8), Some(PlusID::new(99)?));

        assert_eq!(
            SokobanPlusUtilities::reversed(&sokoban_plus).get_box_plus_id(BoxID::from(0_u8)),
            Some(PlusID::new(99)?)
        );

        Ok(())
    }
}
