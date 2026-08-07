use std::fmt::{Display, Formatter};

use itertools::Itertools;
use sokoban_elements::{BoxID, GoalID, PlusID, SokobanPlus};

/// `Sokoban+` rules applied to a [`SokobanPlus`].
///
/// [`SokobanPlus`] itself stores and round trips `Sokoban+ IDs` without ever judging them - it is
/// happy to hold data no session could start from. Deciding what those IDs *mean* for a game is
/// this crate's job, and both of the questions worth asking live here.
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

    /// Validates `sokoban_plus` against a board with `for_boxes_count` boxes.
    ///
    /// Validity rules are:
    ///
    /// - `boxorder` and `goalorder` must define ids for equal number of boxes and goals. Having ie.
    ///   `boxorder = "1 2 3"` and `goalorder = "1 2 3 4"` is invalid.
    /// - `boxorder` and `goalorder` must assign equivalent sets of `Sokoban+` IDs. Having ie.
    ///   `boxorder = "1 1 3 3"` and `goalorder = "1 1 1 3"` is invalid.
    /// - `boxorder` and `goalorder` can't define more `Sokoban+` IDs than there are actual boxes
    ///   and goals on the game board (`for_boxes_count`).
    ///
    /// The second rule compares the assigned IDs themselves, not how many there are: the example
    /// above assigns four of them on either side and is still invalid. And since only *assigned*
    /// IDs take part, a piece without one is invisible to all three rules - which makes an
    /// ["empty"](sokoban_elements::SokobanPlus::new()) `SokobanPlus` playable for any board.
    ///
    /// [`SokobanPlus`] does not enforce validity rules. For example, it is perfectly fine to
    /// [parse](sokoban_elements::SokobanPlus::parsed()) invalid `SokobanPlus` and it is also
    /// perfectly fine to export invalid `boxorder` and `goalorder`. This is a state to ask about,
    /// not an error: the result names each broken rule, and converts to `bool` for the summary.
    ///
    /// This method is relevant only when starting puzzle solving session (either automated or
    /// interactive) with `Sokoban+` rules enabled for that session.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use manyban_engine::*;
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), SokobanPlusSyntaxError> {
    /// let sokoban_plus = SokobanPlus::parsed("1 2", "2 1")?;
    /// assert!(bool::from(SokobanPlusUtilities::is_playable(&sokoban_plus, 2)));
    ///
    /// // More `Sokoban+ IDs` than the board has pieces for.
    /// let is_playable = SokobanPlusUtilities::is_playable(&sokoban_plus, 1);
    ///
    /// assert!(!bool::from(is_playable));
    /// assert!(is_playable.has_more_boxes_than_board);
    /// assert!(is_playable.has_more_goals_than_board);
    /// assert!(!is_playable.has_non_equal_count_of_boxes_and_goals);
    /// # Ok(())
    /// # }
    /// ```
    pub fn is_playable(
        sokoban_plus: &SokobanPlus, for_boxes_count: usize,
    ) -> SokobanPlusIsPlayable {
        // Only *assigned* IDs take part in any of the three rules, so the dense `None` slots are
        // flattened away rather than compared.
        let b: Vec<PlusID> = sokoban_plus
            .box_plus_ids()
            .into_iter()
            .flatten()
            .sorted()
            .collect();
        let g: Vec<PlusID> = sokoban_plus
            .goal_plus_ids()
            .into_iter()
            .flatten()
            .sorted()
            .collect();

        SokobanPlusIsPlayable {
            has_more_boxes_than_board:              b.len() > for_boxes_count,
            has_more_goals_than_board:              g.len() > for_boxes_count,
            has_non_equal_count_of_boxes_and_goals: b != g,
        }
    }
}

/// Report of [`SokobanPlusUtilities::is_playable()`].
///
/// Aggregates the ways `Sokoban+` data can be unplayable into a single struct with a flag per
/// cause. Converting to `bool` yields the summary: `true` when no flag is set.
///
/// This is deliberately not an [Error](std::error::Error). Invalid `Sokoban+` data parses, exports
/// and round trips like any other - it only stops a solving session from starting, which is a
/// question a caller asks rather than a failure the crate reports.
///
/// # Examples
///
/// ```rust
/// use manyban_engine::*;
/// use sokoban_elements::*;
///
/// # fn main() -> Result<(), SokobanPlusSyntaxError> {
/// let sokoban_plus = SokobanPlus::parsed("1 1", "1 2")?;
///
/// assert!(!bool::from(SokobanPlusUtilities::is_playable(&sokoban_plus, 2)));
/// assert_eq!(
///     SokobanPlusUtilities::is_playable(&sokoban_plus, 2).to_string(),
///     "boxorder and goalorder must assign equal sets of Sokoban+ IDs"
/// );
///
/// // "Empty" `Sokoban+` assigns no IDs at all, so there is nothing to be wrong with it.
/// assert_eq!(
///     SokobanPlusUtilities::is_playable(&SokobanPlus::new(), 2),
///     SokobanPlusIsPlayable::default()
/// );
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Copy, Clone, Default, Eq, PartialEq, Hash)]
pub struct SokobanPlusIsPlayable {
    /// `boxorder` assigns more `Sokoban+ IDs` than the board has boxes.
    pub has_more_boxes_than_board: bool,

    /// `goalorder` assigns more `Sokoban+ IDs` than the board has goals.
    pub has_more_goals_than_board: bool,

    /// `boxorder` and `goalorder` don't assign the same `Sokoban+ IDs`.
    ///
    /// This compares the IDs themselves and not merely how many of them there are, so
    /// `boxorder = "1 1 3 3"` against `goalorder = "1 1 1 3"` sets this flag.
    pub has_non_equal_count_of_boxes_and_goals: bool,
}

impl From<SokobanPlusIsPlayable> for bool {
    /// `true` when no flag is set, ie. when `Sokoban+` data is playable.
    fn from(value: SokobanPlusIsPlayable) -> Self {
        !value.has_more_boxes_than_board
            && !value.has_more_goals_than_board
            && !value.has_non_equal_count_of_boxes_and_goals
    }
}

impl Display for SokobanPlusIsPlayable {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let mut msgs: Vec<&str> = Vec::default();

        if self.has_non_equal_count_of_boxes_and_goals {
            msgs.push("boxorder and goalorder must assign equal sets of Sokoban+ IDs");
        }

        if self.has_more_boxes_than_board {
            msgs.push("boxorder assigns more Sokoban+ IDs than there are boxes on board");
        }

        if self.has_more_goals_than_board {
            msgs.push("goalorder assigns more Sokoban+ IDs than there are goals on board");
        }

        if msgs.is_empty() {
            msgs.push("playable");
        }

        write!(f, "{}", msgs.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use sokoban_elements::{PieceIdError, SokobanPlusSyntaxError};

    use super::*;

    fn is_playable(
        boxorder: &str, goalorder: &str, for_boxes_count: usize,
    ) -> Result<SokobanPlusIsPlayable, SokobanPlusSyntaxError> {
        let sokoban_plus = SokobanPlus::parsed(boxorder, goalorder)?;

        Ok(SokobanPlusUtilities::is_playable(&sokoban_plus, for_boxes_count))
    }

    #[test]
    fn it_can_validate_that_plus_ids_sets_are_equal() -> Result<(), SokobanPlusSyntaxError> {
        assert_eq!(
            is_playable("1 1 3 3", "1 1 1 3", 4)?,
            SokobanPlusIsPlayable {
                has_non_equal_count_of_boxes_and_goals: true,
                ..SokobanPlusIsPlayable::default()
            }
        );

        // Same multiset, differently ordered, is fine - the order is what assigns IDs to pieces.
        assert_eq!(
            is_playable("1 1 3 3", "3 1 3 1", 4)?,
            SokobanPlusIsPlayable::default()
        );

        // Unequal counts of assigned IDs set the same flag.
        assert_eq!(
            is_playable("1 2 3", "1 2 3 4", 4)?,
            SokobanPlusIsPlayable {
                has_non_equal_count_of_boxes_and_goals: true,
                ..SokobanPlusIsPlayable::default()
            }
        );

        Ok(())
    }

    #[test]
    fn it_can_validate_that_there_are_not_more_plus_ids_than_pieces()
    -> Result<(), SokobanPlusSyntaxError> {
        assert_eq!(is_playable("1 2 3", "3 1 2", 3)?, SokobanPlusIsPlayable::default());

        assert_eq!(
            is_playable("1 2 3", "3 1 2", 2)?,
            SokobanPlusIsPlayable {
                has_more_boxes_than_board: true,
                has_more_goals_than_board: true,
                ..SokobanPlusIsPlayable::default()
            }
        );

        Ok(())
    }

    #[test]
    fn an_empty_sokoban_plus_is_playable_for_any_board() {
        let empty = SokobanPlus::new();

        assert_eq!(
            SokobanPlusUtilities::is_playable(&empty, 0),
            SokobanPlusIsPlayable::default()
        );
        assert_eq!(
            SokobanPlusUtilities::is_playable(&empty, 42),
            SokobanPlusIsPlayable::default()
        );
    }

    /// Only *assigned* ids take part in validation, so unassigned pieces can't make data
    /// unplayable.
    #[test]
    fn a_piece_without_an_id_takes_part_in_no_rule() -> Result<(), SokobanPlusSyntaxError> {
        // Four slots each, but only two IDs assigned per side, so `for_boxes_count` of 2 is enough.
        assert_eq!(
            is_playable("1 0 0 2", "2 0 0 1", 2)?,
            SokobanPlusIsPlayable::default()
        );

        // Explicit "no ID" markers assign nothing, so they cannot be counted against a board.
        assert_eq!(is_playable("0 0", "0 0", 2)?, SokobanPlusIsPlayable::default());

        // Two of four boxes tagged, and the same two goals.
        assert_eq!(is_playable("1 2", "1 2", 4)?, SokobanPlusIsPlayable::default());

        Ok(())
    }

    #[test]
    fn it_converts_to_true_only_when_playable() -> Result<(), SokobanPlusSyntaxError> {
        assert!(bool::from(is_playable("1 2", "2 1", 2)?));
        assert!(!bool::from(is_playable("1 2", "2 1", 1)?));

        Ok(())
    }

    #[test]
    fn it_describes_what_makes_it_unplayable() -> Result<(), SokobanPlusSyntaxError> {
        assert_eq!(
            is_playable("1 1", "1 2", 2)?.to_string(),
            "boxorder and goalorder must assign equal sets of Sokoban+ IDs"
        );

        assert_eq!(
            is_playable("1 2", "2 1", 1)?.to_string(),
            "boxorder assigns more Sokoban+ IDs than there are boxes on board; goalorder assigns \
             more Sokoban+ IDs than there are goals on board"
        );

        assert_eq!(is_playable("1 2", "2 1", 2)?.to_string(), "playable");

        Ok(())
    }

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
            // Lopsided on purpose: `reversed()` asks nothing of playability.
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
