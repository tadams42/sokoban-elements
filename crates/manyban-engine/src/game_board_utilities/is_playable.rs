use std::fmt::{Display, Formatter};

/// Smallest board that can be played on.
///
/// A push needs three tiles in a line - the pusher, the box and the tile the box goes to - so
/// nothing smaller than that can ever be played, whichever shape those tiles are in.
pub(super) const MIN_PLAYABLE_TILES: usize = 3;

/// Report of [`GameBoardUtilities::is_playable()`](crate::GameBoardUtilities::is_playable()).
///
/// Aggregates the ways a [`GameBoard`](sokoban_elements::GameBoard) can be unplayable into a single
/// struct with a flag per cause. Converting to `bool` yields the summary: `true` when no flag is
/// set.
///
/// `Sokoban+` rules are out of scope here - see
/// [`SokobanPlusUtilities::is_playable()`](crate::SokobanPlusUtilities::is_playable()) for those.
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
///     "#@$$#",
///     "#####",
/// ]
/// .join("\n");
///
/// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
/// let is_playable = GameBoardUtilities::is_playable(&board);
///
/// assert!(!bool::from(is_playable));
/// assert!(is_playable.has_no_goal);
/// assert!(is_playable.count_of_boxes_and_goals_is_not_equal);
/// assert!(!is_playable.has_no_pusher);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Hash)]
pub struct GameBoardIsPlayable {
    /// Board has no [`Pusher`](sokoban_elements::Pusher), so there is nobody to play it.
    pub has_no_pusher: bool,

    /// Board has no [`Boxbox`](sokoban_elements::Boxbox), so there is nothing to push.
    pub has_no_box: bool,

    /// Board has no [`Goal`](sokoban_elements::Goal), so there is nowhere to push to.
    pub has_no_goal: bool,

    /// Board has boxes and goals, but not the same number of them, so it can never be solved.
    pub count_of_boxes_and_goals_is_not_equal: bool,

    /// Board is smaller than the smallest board a push fits on.
    pub size_is_too_small: bool,
}

impl From<GameBoardIsPlayable> for bool {
    /// `true` when no flag is set, ie. when the board is playable.
    fn from(value: GameBoardIsPlayable) -> Self {
        !value.has_no_pusher
            && !value.has_no_box
            && !value.has_no_goal
            && !value.count_of_boxes_and_goals_is_not_equal
            && !value.size_is_too_small
    }
}

impl Display for GameBoardIsPlayable {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let mut msgs: Vec<&str> = Vec::default();

        if self.size_is_too_small {
            msgs.push("board is too small to be played");
        }

        if self.has_no_pusher {
            msgs.push("board has no pusher");
        }

        if self.has_no_box {
            msgs.push("board has no box");
        }

        if self.has_no_goal {
            msgs.push("board has no goal");
        }

        if self.count_of_boxes_and_goals_is_not_equal {
            msgs.push("board doesn't have equal count of boxes and goals");
        }

        if msgs.is_empty() {
            msgs.push("playable");
        }

        write!(f, "{}", msgs.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use sokoban_elements::{BoardSyntaxError, GameBoard, Tessellation};

    use super::*;
    use crate::GameBoardUtilities;

    fn board_text() -> String {
        [
            "    #####",
            "    #   #",
            "    #$  #",
            "  ###  $##",
            "  #  $ $ #",
            "### # ## #   ######",
            "#   # ## #####  ..#",
            "# $  $          ..#",
            "##### ### #@##  ..#",
            "    #     #########",
            "    #######",
        ]
        .join("\n")
    }

    fn board() -> Result<GameBoard, BoardSyntaxError> {
        GameBoard::parsed(&board_text(), Tessellation::Sokoban)
    }

    #[test]
    fn it_reports_a_playable_board() -> Result<(), Box<dyn Error>> {
        let b = GameBoard::parsed("#####|#@$.#|#####", Tessellation::Sokoban)?;

        assert_eq!(GameBoardUtilities::is_playable(&b), GameBoardIsPlayable::default());
        assert_eq!(GameBoardUtilities::is_playable(&b).to_string(), "playable");

        // The crate's own bigger fixture, six boxes and six goals.
        assert_eq!(
            GameBoardUtilities::is_playable(&board()?),
            GameBoardIsPlayable::default()
        );

        Ok(())
    }

    #[test]
    fn it_reports_missing_pieces() -> Result<(), Box<dyn Error>> {
        let expectations = [
            (
                "#####|# $.#|#####",
                GameBoardIsPlayable {
                    has_no_pusher: true,
                    ..GameBoardIsPlayable::default()
                },
            ),
            (
                "#####|#@ .#|#####",
                GameBoardIsPlayable {
                    has_no_box: true,
                    count_of_boxes_and_goals_is_not_equal: true,
                    ..GameBoardIsPlayable::default()
                },
            ),
            (
                "#####|#@$ #|#####",
                GameBoardIsPlayable {
                    has_no_goal: true,
                    count_of_boxes_and_goals_is_not_equal: true,
                    ..GameBoardIsPlayable::default()
                },
            ),
            (
                "######|#@$$.#|######",
                GameBoardIsPlayable {
                    count_of_boxes_and_goals_is_not_equal: true,
                    ..GameBoardIsPlayable::default()
                },
            ),
        ];

        for (printed_board, expected) in expectations {
            let board = GameBoard::parsed(printed_board, Tessellation::Sokoban)?;

            assert_eq!(
                GameBoardUtilities::is_playable(&board),
                expected,
                "board {printed_board:?}"
            );
        }

        Ok(())
    }

    #[test]
    fn a_blank_board_is_missing_every_kind_of_piece() {
        let board = GameBoard::new(5, 5, Tessellation::Sokoban);

        assert_eq!(
            GameBoardUtilities::is_playable(&board),
            GameBoardIsPlayable {
                has_no_pusher: true,
                has_no_box: true,
                has_no_goal: true,
                ..GameBoardIsPlayable::default()
            }
        );
        assert_eq!(
            GameBoardUtilities::is_playable(&board).to_string(),
            "board has no pusher; board has no box; board has no goal"
        );
    }

    #[test]
    fn a_board_smaller_than_a_single_push_is_too_small() {
        for (width, height) in [(0, 0), (1, 1), (2, 1), (1, 2)] {
            let board = GameBoard::new(width, height, Tessellation::Sokoban);

            assert!(
                GameBoardUtilities::is_playable(&board).size_is_too_small,
                "{width}x{height}"
            );
        }

        // A corridor is a real board, in either direction.
        for (width, height) in [(1, 3), (3, 1), (2, 2)] {
            let board = GameBoard::new(width, height, Tessellation::Sokoban);

            assert!(
                !GameBoardUtilities::is_playable(&board).size_is_too_small,
                "{width}x{height}"
            );
        }
    }

    /// Pins which way the conversion runs: playable is `true`, and it takes only one flag to
    /// make it `false`.
    #[test]
    fn it_converts_to_true_only_when_playable() -> Result<(), Box<dyn Error>> {
        let board = GameBoard::parsed("#####|#@$.#|#####", Tessellation::Sokoban)?;
        assert!(bool::from(GameBoardUtilities::is_playable(&board)));

        let board = GameBoard::parsed("#####|# $.#|#####", Tessellation::Sokoban)?;
        assert!(!bool::from(GameBoardUtilities::is_playable(&board)));

        Ok(())
    }
}
