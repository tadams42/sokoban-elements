//! Conversion of a [`SolvingMode::Reverse`](sokoban_elements::SolvingMode::Reverse) [`SavedGame`]
//! into an equivalent [`SolvingMode::Forward`](sokoban_elements::SolvingMode::Forward) one.
//!
//! A reverse game's trajectory, played backwards, *is* a forward trajectory: a pull becomes a push
//! in the opposite direction, a move becomes a move in the opposite direction, and the sequence
//! runs the other way. [`Step::PushOrPull`](sokoban_elements::Step::PushOrPull) is one variant for
//! both, disambiguated by the game's [`SolvingMode`], so no step ever changes variant - only its
//! [`Direction`](sokoban_elements::Direction) flips.
//!
//! Three things this rests on, all of them checked rather than assumed:
//!
//! - **The input must be a solution.** A reverse game's final box placement is the forward game's
//!   starting one, so only a solution ends where the board says a forward game begins.
//! - **[`Direction::opposite()`](sokoban_elements::Direction::opposite()) is the geometric inverse
//!   of neighbor lookup** in every tessellation. Pinned by
//!   `tessellation::tests::opposite_is_the_geometric_inverse_of_neighbor`, which is also where the
//!   reasoning per tessellation is written down.
//! - **The board has one pusher.** See [`SavedGameConversionErrorKind::MultiplePushers`].
//!
//! # Only the steps between the first and the last box move are kept
//!
//! Everything before the reverse game's first pull, and everything after its last, is discarded.
//! Neither moves a box: inverted, the prefix becomes a trailing walk a forward solution has no use
//! for, and the suffix becomes a leading one that is replaced by a fresh walk from where the board
//! puts the pusher.
//!
//! That is not only pruning. In reverse solving the pusher may stand *on* a box - a `PusherOnGoal`
//! cell seeds one under it, and a jump may land on one - and then walk away, and inverted that move
//! would have to step *onto* a box, which no forward game may do. A pull cannot start from a
//! box-occupied cell, so the pusher is provably box-free from the first pull onward: the kept
//! window is exactly the region where the one reverse-mode phenomenon with no forward counterpart
//! cannot occur. It is also what disposes of jumps, since a game following the reverse-mode rules
//! has all of them before the first pull.

use sokoban_elements::{
    GameBoard, Point2D, SavedGame, SokobanPlus, SolvingMode, StaticBoardAnalysis, Step,
};

use super::{SavedGameConversionError, SavedGameConversionErrorKind, replay};
use crate::{PathUtilities, SavedGameUtilities};

/// Converts `saved_game` into a [`SolvingMode::Forward`](sokoban_elements::SolvingMode::Forward)
/// game solving `board`.
///
/// See [`SavedGameUtilities::converted_to_forward()`](crate::SavedGameUtilities::converted_to_forward()) for the contract.
pub(super) fn to_forward(
    saved_game: &SavedGame, board: &GameBoard, sokoban_plus: Option<&SokobanPlus>,
) -> Result<SavedGame, SavedGameConversionError> {
    if !SavedGameUtilities::is_solution(saved_game, board, sokoban_plus) {
        return Err(SavedGameConversionError::new(
            SavedGameConversionErrorKind::NotASolution,
        ));
    }

    // Checked against the board first, so the method means the same thing whichever mode it is
    // handed: given a solution, yield a forward solution.
    if saved_game.solving_mode() == SolvingMode::Forward {
        return Ok(saved_game.clone());
    }

    let pushers_count = board.pushers_count();
    if pushers_count != 1 {
        return Err(SavedGameConversionError::new(
            SavedGameConversionErrorKind::MultiplePushers { pushers_count },
        ));
    }

    let steps = saved_game.steps();
    let first = steps
        .iter()
        .position(|step| matches!(step, Step::PushOrPull(_)));
    let last = steps
        .iter()
        .rposition(|step| matches!(step, Step::PushOrPull(_)));

    // No box ever moves, and this is a solution, so `board` is already solved - every box of it
    // stands on a goal. The empty forward game solves it just as well.
    let (Some(first), Some(last)) = (first, last) else {
        return converted_from(&[], saved_game);
    };

    let Some(window) = steps.get(first..=last) else {
        return Err(SavedGameConversionError::new(
            SavedGameConversionErrorKind::ResultIsNotASolution,
        ));
    };

    if let Some(offset) = window.iter().position(|step| matches!(step, Step::Jump(_))) {
        return Err(SavedGameConversionError::new(
            SavedGameConversionErrorKind::JumpInsideSolution {
                position: first.saturating_add(offset),
            },
        ));
    }

    // Where the inverted sequence has to start. `is_solution` already replayed the whole game, so
    // `None` here would mean the two disagree about that.
    let Some(target) = replay::pusher_after_last_push_or_pull(saved_game, board) else {
        return Err(SavedGameConversionError::new(
            SavedGameConversionErrorKind::ResultIsNotASolution,
        ));
    };

    let analysis = StaticBoardAnalysis::new(
        board.iter().map(|(_, tile)| tile),
        board.size(),
        board.tessellation(),
        None,
    )
    .map_err(|err| {
        SavedGameConversionError::new_with_source(
            SavedGameConversionErrorKind::BoardNotAnalyzable,
            err,
        )
    })?;

    let Some(pusher) = analysis.pushers().first() else {
        return Err(SavedGameConversionError::new(
            SavedGameConversionErrorKind::NotASolution,
        ));
    };
    let start = Point2D::new(pusher.x, pusher.y);

    // The board's own box and pusher positions are the forward game's starting occupancy, which is
    // exactly what `pusher_path` walks through - and boxes stand still until the first push.
    let Some(walk) = PathUtilities::pusher_path(&analysis, start, target) else {
        return Err(SavedGameConversionError::new(
            SavedGameConversionErrorKind::PusherCannotReach {
                from: start,
                to:   target,
            },
        ));
    };

    let mut converted: Vec<Step> = walk.into_iter().map(Step::Move).collect();

    for step in window.iter().rev() {
        match step {
            Step::Move(direction) => converted.push(Step::Move(direction.opposite())),
            Step::PushOrPull(direction) => {
                converted.push(Step::PushOrPull(direction.opposite()));
            }
            // With one pusher a `{...}` run can only ever reselect that pusher, so it moves nobody
            // and says nothing once inverted. Jumps were rejected above, so none reach here.
            Step::Jump(_) | Step::PusherChange(_) => {}
        }
    }

    let converted = converted_from(&converted, saved_game)?;

    // The conversion leans on a geometric property of four separate coordinate systems, and this
    // crate's job is to keep saved games faithful. One more replay turns a wrong answer into an
    // error.
    if !SavedGameUtilities::is_solution(&converted, board, sokoban_plus) {
        return Err(SavedGameConversionError::new(
            SavedGameConversionErrorKind::ResultIsNotASolution,
        ));
    }

    Ok(converted)
}

/// A forward [`SavedGame`] of `steps`, carrying `saved_game`'s metadata.
///
/// `current_move_idx` is left at the `0`
/// [`SavedGame::from_steps()`](sokoban_elements::SavedGame::from_steps()) assigns: it indexes steps
/// that no longer exist.
fn converted_from(
    steps: &[Step], saved_game: &SavedGame,
) -> Result<SavedGame, SavedGameConversionError> {
    let mut converted =
        SavedGame::from_steps(steps, saved_game.tessellation(), Some(SolvingMode::Forward))
            .map_err(|err| {
                SavedGameConversionError::new_with_source(
                    SavedGameConversionErrorKind::ResultIsNotASolution,
                    err,
                )
            })?;

    converted.title = saved_game.title.clone();
    converted.solved_by = saved_game.solved_by.clone();
    converted.notes = saved_game.notes.clone();

    Ok(converted)
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use const_format::concatcp;
    use sokoban_elements::{Tessellation, TileKind};

    use super::*;

    // Two boxes and two goals, solved by pushing the top box to its goal and then walking around to
    // push the bottom one to the other.
    #[rustfmt::skip]
    const TWO_BOX_BOARD: &str = concatcp!(
        "#######\n",
        "#@$  .#\n",
        "#     #\n",
        "# $  .#\n",
        "#######"
    );
    const TWO_BOX_SOLUTION: &str = "RRRdllldRRR";

    /// [`TWO_BOX_SOLUTION`] played backwards, written by hand: reversed step order, every direction
    /// flipped, and a leading jump putting the pusher where the forward game left it.
    ///
    /// Converting this has to reproduce [`TWO_BOX_SOLUTION`] exactly, which is what
    /// `Self::it_pins_the_converted_steps` asserts.
    const TWO_BOX_REVERSE_SOLUTION: &str = "[rrrdd]LLLurrruLLL";

    /// One box to push right, with the pusher starting below and away from it.
    #[rustfmt::skip]
    const WALK_BOARD: &str = concatcp!(
        "#######\n",
        "#     #\n",
        "# $ . #\n",
        "#  @  #\n",
        "#######"
    );

    fn converted(
        board: &str, steps: &str, tessellation: Tessellation,
    ) -> Result<Result<SavedGame, SavedGameConversionError>, Box<dyn Error>> {
        let board = GameBoard::parsed(board, tessellation)?;
        let saved_game = SavedGame::parsed(steps, tessellation)?;

        Ok(SavedGameUtilities::converted_to_forward(&saved_game, &board, None))
    }

    /// Returns `Result` rather than the kind directly so a fixture that fails to parse can't pass
    /// for an expected failure.
    fn conversion_error(
        board: &str, steps: &str,
    ) -> Result<SavedGameConversionErrorKind, Box<dyn Error>> {
        match converted(board, steps, Tessellation::Sokoban)? {
            Ok(converted) => {
                Err(format!("expected a failure, converted to {:?}", converted).into())
            }
            Err(err) => Ok(*err.kind()),
        }
    }

    #[test]
    fn it_pins_the_converted_steps() -> Result<(), Box<dyn Error>> {
        let converted = converted(TWO_BOX_BOARD, TWO_BOX_REVERSE_SOLUTION, Tessellation::Sokoban)??;

        // The hand-written inversion of the forward solution converts back into it, character for
        // character. Here the walk comes out empty, because the reverse game ended on the cell the
        // board starts its pusher on.
        assert_eq!(converted.printed_steps(), TWO_BOX_SOLUTION);
        assert_eq!(converted.solving_mode(), SolvingMode::Forward);

        Ok(())
    }

    #[test]
    fn a_converted_reverse_solution_solves_the_same_board() -> Result<(), Box<dyn Error>> {
        for (board_text, steps) in [
            (TWO_BOX_BOARD, TWO_BOX_REVERSE_SOLUTION),
            (WALK_BOARD, "[u]LL"),
        ] {
            let board = GameBoard::parsed(board_text, Tessellation::Sokoban)?;
            let reverse = SavedGame::parsed(steps, Tessellation::Sokoban)?;
            let converted = SavedGameUtilities::converted_to_forward(&reverse, &board, None)?;

            assert!(
                SavedGameUtilities::is_solution(&converted, &board, None),
                "{steps:?} converted does not solve"
            );
            assert_eq!(converted.solving_mode(), SolvingMode::Forward);
            assert!(
                !converted
                    .steps()
                    .iter()
                    .any(|step| matches!(step, Step::Jump(_))),
                "{steps:?} converted still contains a jump"
            );
            assert_eq!(converted.current_move_idx, 0);
        }

        Ok(())
    }

    /// Pushes are the same ones in the same order, and both box metrics count changes between
    /// neighboring pushes - which mirroring the sequence leaves alone. `moves_count` is
    /// deliberately not asserted: the walking is rebuilt, not inverted.
    #[test]
    fn it_preserves_pushes_and_box_metrics() -> Result<(), Box<dyn Error>> {
        let board = GameBoard::parsed(TWO_BOX_BOARD, Tessellation::Sokoban)?;
        let reverse = SavedGame::parsed(TWO_BOX_REVERSE_SOLUTION, Tessellation::Sokoban)?;
        let converted = SavedGameUtilities::converted_to_forward(&reverse, &board, None)?;

        let before = SavedGameUtilities::metrics(&reverse, Some(&board));
        let after = SavedGameUtilities::metrics(&converted, Some(&board));

        assert_eq!(after.pushes_count, before.pushes_count);
        assert_eq!(after.box_lines, before.box_lines);
        assert_eq!(after.box_changes, before.box_changes);

        // Not vacuous: this fixture pushes two different boxes, in runs.
        assert_eq!(after.pushes_count, 6);
        assert_eq!(after.box_lines, Some(2));
        assert_eq!(after.box_changes, Some(1));

        Ok(())
    }

    /// Every geometry, each with a direction of its own, so the flip is not just `Left`/`Right`
    /// everywhere. Boards are built from tiles rather than text, which keeps Hexoban's
    /// two-character scheme out of it.
    ///
    /// Each fixture puts goal, box and pusher in a line along `d`: the reverse game walks the
    /// pusher onto the box cell, pulls the box off the goal, and ends back where it started, so
    /// converting leaves a single push in the opposite direction.
    #[test]
    fn it_converts_a_reverse_solution_in_every_tessellation() -> Result<(), Box<dyn Error>> {
        #[rustfmt::skip]
        let expectations = [
            // (tessellation, pusher, box, goal, reverse steps, converted steps)
            (Tessellation::Sokoban, (2, 1), (2, 2), (2, 3), "[]dU", "D"),
            (Tessellation::Hexoban, (3, 2), (2, 3), (2, 4), "[]sN", "S"),
            (Tessellation::Trioban, (3, 1), (2, 1), (2, 2), "[]sN", "S"),
            (Tessellation::Octoban, (4, 2), (3, 3), (2, 4), "[]sN", "S"),
        ];

        for (tessellation, pusher, boxbox, goal, steps, expected) in expectations {
            let mut board = GameBoard::new(6, 6, tessellation);
            board[pusher] = TileKind::Pusher;
            board[boxbox] = TileKind::Box;
            board[goal] = TileKind::Goal;

            let reverse = SavedGame::parsed(steps, tessellation)?;
            assert!(
                SavedGameUtilities::is_solution(&reverse, &board, None),
                "{tessellation:?} fixture is not a reverse solution"
            );

            let converted = SavedGameUtilities::converted_to_forward(&reverse, &board, None)?;

            assert_eq!(converted.printed_steps(), expected, "{tessellation:?}");
            assert!(
                SavedGameUtilities::is_solution(&converted, &board, None),
                "{tessellation:?}"
            );
        }

        Ok(())
    }

    #[test]
    fn an_already_solved_board_converts_to_the_empty_forward_game() -> Result<(), Box<dyn Error>> {
        // The one box already stands on the one goal, so no box has anywhere to go in either mode.
        let converted = converted("#####|#@* #|#####", "[]", Tessellation::Sokoban)??;

        assert!(converted.is_empty());
        assert_eq!(converted.solving_mode(), SolvingMode::Forward);
        assert_eq!(converted.printed_steps(), "");

        Ok(())
    }

    #[test]
    fn a_forward_solution_converts_to_itself() -> Result<(), Box<dyn Error>> {
        let board = GameBoard::parsed(TWO_BOX_BOARD, Tessellation::Sokoban)?;
        let forward = SavedGame::parsed(TWO_BOX_SOLUTION, Tessellation::Sokoban)?;

        assert_eq!(
            SavedGameUtilities::converted_to_forward(&forward, &board, None)?,
            forward
        );

        // ... and converting is therefore idempotent.
        let reverse = SavedGame::parsed(TWO_BOX_REVERSE_SOLUTION, Tessellation::Sokoban)?;
        let once = SavedGameUtilities::converted_to_forward(&reverse, &board, None)?;
        assert_eq!(SavedGameUtilities::converted_to_forward(&once, &board, None)?, once);

        Ok(())
    }

    #[test]
    fn a_no_op_pusher_change_between_pulls_is_dropped() -> Result<(), Box<dyn Error>> {
        // `{lr}` walks off the single pusher and back onto it, so it reselects that same pusher.
        let with_change = converted(WALK_BOARD, "[u]L{lr}L", Tessellation::Sokoban)??;
        let without = converted(WALK_BOARD, "[u]LL", Tessellation::Sokoban)??;

        assert_eq!(with_change.printed_steps(), without.printed_steps());
        assert_eq!(with_change.printed_steps(), "lluRR");
        assert!(
            !with_change
                .steps()
                .iter()
                .any(|step| matches!(step, Step::PusherChange(_)))
        );

        Ok(())
    }

    #[test]
    fn it_carries_over_metadata() -> Result<(), Box<dyn Error>> {
        let board = GameBoard::parsed(WALK_BOARD, Tessellation::Sokoban)?;
        let mut reverse = SavedGame::parsed("[u]LL", Tessellation::Sokoban)?;
        reverse.title = "a title".into();
        reverse.solved_by = "somebody".into();
        reverse.notes = "some notes".into();
        reverse.current_move_idx = 2;

        let converted = SavedGameUtilities::converted_to_forward(&reverse, &board, None)?;

        assert_eq!(converted.title, "a title");
        assert_eq!(converted.solved_by, "somebody");
        assert_eq!(converted.notes, "some notes");
        // Reset, not carried: it indexed steps that no longer exist.
        assert_eq!(converted.current_move_idx, 0);

        Ok(())
    }

    #[test]
    fn a_partial_reverse_game_is_not_converted() -> Result<(), Box<dyn Error>> {
        // Only the first of the two boxes gets home, so the final placement is not the one `board`
        // starts a forward game from - there is nothing to convert into.
        assert_eq!(
            conversion_error(TWO_BOX_BOARD, "[rrrdd]LLL")?,
            SavedGameConversionErrorKind::NotASolution
        );

        Ok(())
    }

    #[test]
    fn a_jump_after_the_first_pull_cannot_be_converted() -> Result<(), Box<dyn Error>> {
        // `TWO_BOX_REVERSE_SOLUTION` with its middle walk replaced by a jump over the same cells.
        // Still a solution, but the jump now sits between the first and the last pull.
        let steps = "[rrrdd]LLL[urrru]LLL";
        assert!(SavedGameUtilities::is_solution(
            &SavedGame::parsed(steps, Tessellation::Sokoban)?,
            &GameBoard::parsed(TWO_BOX_BOARD, Tessellation::Sokoban)?,
            None
        ));

        assert_eq!(
            conversion_error(TWO_BOX_BOARD, steps)?,
            SavedGameConversionErrorKind::JumpInsideSolution { position: 8 }
        );

        Ok(())
    }

    #[test]
    fn a_multi_pusher_game_is_not_converted() -> Result<(), Box<dyn Error>> {
        assert_eq!(
            conversion_error("#######|#@ $ .#|#@    #|#######", "[rrr]LL")?,
            SavedGameConversionErrorKind::MultiplePushers { pushers_count: 2 }
        );

        Ok(())
    }

    /// A reverse solution of a board with no forward solution at all: the pusher is sealed into a
    /// cell of its own, and only a jump - which forward games don't have - gets it out.
    #[test]
    fn a_pusher_walled_off_from_the_boxes_has_no_forward_solution() -> Result<(), Box<dyn Error>> {
        let board = "#########|#@# $ . #|#########";

        assert!(SavedGameUtilities::is_solution(
            &SavedGame::parsed("[rrrr]LL", Tessellation::Sokoban)?,
            &GameBoard::parsed(board, Tessellation::Sokoban)?,
            None
        ));

        assert_eq!(
            conversion_error(board, "[rrrr]LL")?,
            SavedGameConversionErrorKind::PusherCannotReach {
                from: Point2D::new(1, 1),
                to:   Point2D::new(3, 1),
            }
        );

        Ok(())
    }
}
