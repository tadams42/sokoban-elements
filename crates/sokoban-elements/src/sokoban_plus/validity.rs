use std::fmt::{Display, Formatter};

/// Report of [`SokobanPlus::validate_for()`](crate::SokobanPlus::validate_for()).
///
/// It has one flag for each broken rule. Converting it to `bool` gives the summary, which is `true`
/// when no flag is set.
///
/// This is not an [`Error`](std::error::Error) on purpose. `Sokoban+` data that doesn't fit a board
/// can still be parsed, edited and written, and the board can still be played without `Sokoban+`
/// rules.
///
/// # Examples
///
/// ```rust
/// use sokoban_elements::*;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// #[rustfmt::skip]
/// let board_text = [
///     "######",
///     "#@$$ #",
///     "# .. #",
///     "######",
/// ]
/// .join("\n");
///
/// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
/// let validity = SokobanPlus::parsed("1 1", "1 2")?.validate_for(&board);
///
/// assert!(!bool::from(validity));
/// assert!(validity.has_different_box_and_goal_ids);
/// assert_eq!(
///     validity.to_string(),
///     "boxorder and goalorder must assign the same Sokoban+ IDs, each the same number of times"
/// );
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Copy, Clone, Default, Eq, PartialEq, Hash)]
pub struct SokobanPlusValidity {
    /// `boxorder` assigns a `Sokoban+ ID` to a box that the board doesn't have.
    pub has_ids_of_missing_boxes: bool,

    /// `goalorder` assigns a `Sokoban+ ID` to a goal that the board doesn't have.
    pub has_ids_of_missing_goals: bool,

    /// `boxorder` and `goalorder` don't assign the same `Sokoban+ IDs`, each the same number of
    /// times.
    ///
    /// For example, `boxorder = "1 1 3 3"` and `goalorder = "1 1 1 3"` set this flag, although
    /// both assign four IDs.
    pub has_different_box_and_goal_ids: bool,
}

impl From<SokobanPlusValidity> for bool {
    /// `true` when no flag is set, ie. when `Sokoban+` data is valid for the board.
    fn from(value: SokobanPlusValidity) -> Self {
        !value.has_ids_of_missing_boxes
            && !value.has_ids_of_missing_goals
            && !value.has_different_box_and_goal_ids
    }
}

impl Display for SokobanPlusValidity {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let mut msgs: Vec<&str> = Vec::default();

        if self.has_different_box_and_goal_ids {
            msgs.push(
                "boxorder and goalorder must assign the same Sokoban+ IDs, each the same number \
                 of times",
            );
        }

        if self.has_ids_of_missing_boxes {
            msgs.push("boxorder assigns a Sokoban+ ID to a box that is not on the board");
        }

        if self.has_ids_of_missing_goals {
            msgs.push("goalorder assigns a Sokoban+ ID to a goal that is not on the board");
        }

        if msgs.is_empty() {
            msgs.push("valid");
        }

        write!(f, "{}", msgs.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_describes_every_broken_rule() {
        assert_eq!(SokobanPlusValidity::default().to_string(), "valid");
        assert_eq!(
            SokobanPlusValidity {
                has_ids_of_missing_boxes:       true,
                has_ids_of_missing_goals:       true,
                has_different_box_and_goal_ids: true,
            }
            .to_string(),
            "boxorder and goalorder must assign the same Sokoban+ IDs, each the same number of \
             times; boxorder assigns a Sokoban+ ID to a box that is not on the board; goalorder \
             assigns a Sokoban+ ID to a goal that is not on the board"
        );
    }

    #[test]
    fn it_converts_to_true_only_when_no_flag_is_set() {
        assert!(bool::from(SokobanPlusValidity::default()));

        for validity in [
            SokobanPlusValidity {
                has_ids_of_missing_boxes: true,
                ..SokobanPlusValidity::default()
            },
            SokobanPlusValidity {
                has_ids_of_missing_goals: true,
                ..SokobanPlusValidity::default()
            },
            SokobanPlusValidity {
                has_different_box_and_goal_ids: true,
                ..SokobanPlusValidity::default()
            },
        ] {
            assert!(!bool::from(validity));
        }
    }
}
