use super::{BoxID, GoalID, PusherID};
use crate::{BoardSyntaxError, BoardSyntaxErrorKind, PlusID, SokobanPlus};

/// Pusher on game board.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Pusher {
    pub id: PusherID,
    pub x:  usize,
    pub y:  usize,
}

impl Pusher {
    /// Creates the `idx`-th pusher of a board, counted from `0` in row major order.
    ///
    /// # Errors
    ///
    /// [`BoardSyntaxErrorKind::TooManyPushers`] when `idx` is larger than [`PusherID::MAX`].
    pub fn new(idx: usize, x: usize, y: usize) -> Result<Self, BoardSyntaxError> {
        let id = PusherID::try_from(idx).map_err(|e| {
            BoardSyntaxError::new_with_source(BoardSyntaxErrorKind::TooManyPushers, Some(e))
        })?;

        Ok(Self { id, x, y })
    }
}

/// Box (crate, container) on game board.
///
/// Yes, Rust already has a `Box` type.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Boxbox {
    pub id:      BoxID,
    pub x:       usize,
    pub y:       usize,
    pub plus_id: Option<PlusID>,
}

impl Boxbox {
    /// Creates the `idx`-th box of a board, counted from `0` in row major order.
    ///
    /// `Sokoban+ ID` is looked up in `sokoban_plus` by that [`BoxID`].
    ///
    /// # Errors
    ///
    /// [`BoardSyntaxErrorKind::TooManyBoxes`] when `idx` is larger than [`BoxID::MAX`].
    pub fn new(
        idx: usize, x: usize, y: usize, sokoban_plus: Option<&SokobanPlus>,
    ) -> Result<Self, BoardSyntaxError> {
        let id = BoxID::try_from(idx).map_err(|e| {
            BoardSyntaxError::new_with_source(BoardSyntaxErrorKind::TooManyBoxes, Some(e))
        })?;

        Ok(Self {
            id,
            x,
            y,
            plus_id: sokoban_plus.and_then(|sp| sp.get_box_plus_id(id)),
        })
    }
}

/// Goal on game board.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Goal {
    pub id:      GoalID,
    pub x:       usize,
    pub y:       usize,
    pub plus_id: Option<PlusID>,
}

impl Goal {
    /// Creates the `idx`-th goal of a board, counted from `0` in row major order.
    ///
    /// `Sokoban+ ID` is looked up in `sokoban_plus` by that [`GoalID`].
    ///
    /// # Errors
    ///
    /// [`BoardSyntaxErrorKind::TooManyGoals`] when `idx` is larger than [`GoalID::MAX`].
    pub fn new(
        idx: usize, x: usize, y: usize, sokoban_plus: Option<&SokobanPlus>,
    ) -> Result<Self, BoardSyntaxError> {
        let id = GoalID::try_from(idx).map_err(|e| {
            BoardSyntaxError::new_with_source(BoardSyntaxErrorKind::TooManyGoals, Some(e))
        })?;

        Ok(Self {
            id,
            x,
            y,
            plus_id: sokoban_plus.and_then(|sp| sp.get_goal_plus_id(id)),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use super::*;

    #[test]
    fn it_looks_up_plus_id_of_boxes_and_goals() -> Result<(), Box<dyn std::error::Error>> {
        let sokoban_plus = SokobanPlus::parsed("0 42", "42 0")?;

        let second_box = Boxbox::new(1, 3, 4, Some(&sokoban_plus))?;
        assert_eq!((second_box.x, second_box.y), (3, 4));
        assert_eq!(second_box.id, BoxID::from(1_u8));
        assert_eq!(second_box.plus_id, Some(PlusID::new(42)?));
        assert_eq!(Boxbox::new(1, 3, 4, None)?.plus_id, None);

        // goals have their own IDs, so the second one has none
        assert_eq!(
            Goal::new(0, 3, 4, Some(&sokoban_plus))?.plus_id,
            Some(PlusID::new(42)?)
        );
        assert_eq!(Goal::new(1, 3, 4, Some(&sokoban_plus))?.plus_id, None);
        Ok(())
    }

    #[test]
    fn when_idx_is_larger_than_max_id_it_errors() {
        let idx = usize::from(u16::MAX);

        assert_matches!(
            Pusher::new(idx, 0, 0)
                .as_ref()
                .map_err(BoardSyntaxError::kind),
            Err(BoardSyntaxErrorKind::TooManyPushers)
        );
        assert_matches!(
            Boxbox::new(idx, 0, 0, None)
                .as_ref()
                .map_err(BoardSyntaxError::kind),
            Err(BoardSyntaxErrorKind::TooManyBoxes)
        );
        assert_matches!(
            Goal::new(idx, 0, 0, None)
                .as_ref()
                .map_err(BoardSyntaxError::kind),
            Err(BoardSyntaxErrorKind::TooManyGoals)
        );
    }
}
