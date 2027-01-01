mod convert;
mod errors;
mod replay;

use itertools::Itertools;
use sokoban_elements::{Direction, GameBoard, SavedGame, SokobanPlus, Step};

pub use self::errors::{SavedGameConversionError, SavedGameConversionErrorKind};

/// Metrics for [`SavedGame`](sokoban_elements::SavedGame).
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct SavedGameMetrics {
    /// Total number of [`Step::Move`] steps in this [`SavedGame`](sokoban_elements::SavedGame).
    pub moves_count:  usize,
    /// Total number of [`Step::PushOrPull`] steps in this
    /// [`SavedGame`](sokoban_elements::SavedGame).
    pub pushes_count: usize,
    /// Total number of [`Step::Jump`] sequences.
    ///
    /// <div class="warning">
    ///
    /// This is not a total number of individual jump steps!
    ///
    /// </div>
    pub jumps_count:  usize,

    /// Number of runs of pushes of the same box in the same direction.
    ///
    /// Walking the pusher between two pushes of the same box in the same direction does not end a
    /// box line - only a change of direction or a push of another box does.
    ///
    /// `None` when [`metrics()`](crate::SavedGameUtilities::metrics()) was given no board, or a
    /// board this [`SavedGame`](sokoban_elements::SavedGame) can't be replayed on, which includes
    /// boards with too many boxes or goals.
    pub box_lines: Option<usize>,

    /// Number of times pushing switched from one box to another.
    ///
    /// The first push is not a switch. Coming back to a box that was pushed before counts, since
    /// pushing switched away from it in between.
    ///
    /// `None` when [`metrics()`](crate::SavedGameUtilities::metrics()) was given no board, or a
    /// board this [`SavedGame`](sokoban_elements::SavedGame) can't be replayed on, which includes
    /// boards with too many boxes or goals.
    pub box_changes: Option<usize>,

    /// Number of runs of consecutive [`Step::PushOrPull`] steps.
    ///
    /// Any other kind of step ends a pushing session.
    pub pushing_sessions: usize,

    /// Number of runs of [`Step::Move`] and [`Step::PushOrPull`] steps sharing a single direction.
    ///
    /// A change of direction ends a pusher line, and so does a [`Step::Jump`] or a
    /// [`Step::PusherChange`] - neither of which is a pusher line of its own.
    pub pusher_lines: usize,
}

/// A [`SavedGame`](sokoban_elements::SavedGame) replayed against the board it was recorded on.
///
/// All four functions here are the same replay asking a different question. That replay is private
/// and stays that way: it is not a game engine either, it has no state type, no legality API and no
/// undo - it exists so that these four questions can be answered about archived games.
///
/// Any illegality answers `None` or `false` rather than reporting an error - walking into a wall, a
/// push with no box, a pusher-change path ending nowhere. That is also how a mismatched board is
/// detected, so a game and a board that have nothing to do with each other are simply not a
/// solution, and replay nothing.
pub struct SavedGameUtilities;

impl SavedGameUtilities {
    /// Solution metrics for this [`SavedGame`](sokoban_elements::SavedGame).
    ///
    /// `board` is the board this game was played on, and is needed only for
    /// [`box_lines`](SavedGameMetrics::box_lines) and
    /// [`box_changes`](SavedGameMetrics::box_changes): which box a push moved follows from the
    /// board, not from the steps. Pass `None` when those two are not wanted - the other four
    /// metrics are unaffected.
    ///
    /// A board this game can't be played on is not an error: the two box metrics come back as
    /// `None`. That covers a board of another [`Tessellation`](sokoban_elements::Tessellation), a
    /// board whose boxes and pushers stand somewhere else, and a board from a different puzzle
    /// entirely. It also covers a board with more boxes than [`BoxID`](sokoban_elements::BoxID) can
    /// number or more goals than [`GoalID`](sokoban_elements::GoalID) can, which is never replayed.
    ///
    /// A [`SolvingMode::Reverse`](sokoban_elements::SolvingMode::Reverse) game is replayed from the
    /// solved position, with box and goal positions switched, so `board` is the puzzle's board
    /// in both solving modes.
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
    ///     "#######",
    ///     "#     #",
    ///     "#     #",
    ///     "# $$  #",
    ///     "# @   #",
    ///     "#######",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    /// let saved_game = SavedGame::parsed("UUddrU", Tessellation::Sokoban)?;
    ///
    /// let metrics = SavedGameUtilities::metrics(&saved_game, Some(&board));
    ///
    /// assert_eq!(metrics.moves_count, 3);
    /// assert_eq!(metrics.pushes_count, 3);
    /// assert_eq!(metrics.box_lines, Some(2));
    /// assert_eq!(metrics.box_changes, Some(1));
    /// assert_eq!(metrics.pushing_sessions, 2);
    /// assert_eq!(metrics.pusher_lines, 4);
    ///
    /// // Without a board, the two box metrics are unknown.
    /// assert_eq!(SavedGameUtilities::metrics(&saved_game, None).box_lines, None);
    /// #     Ok(())
    /// # }
    /// ```
    pub fn metrics(saved_game: &SavedGame, board: Option<&GameBoard>) -> SavedGameMetrics {
        let (box_lines, box_changes) =
            match board.and_then(|board| replay::box_metrics(saved_game, board)) {
                Some((box_lines, box_changes)) => (Some(box_lines), Some(box_changes)),
                None => (None, None),
            };

        SavedGameMetrics {
            moves_count: saved_game.moves_count(),
            pushes_count: saved_game.pushes_count(),
            jumps_count: saved_game
                .steps()
                .iter()
                .chunk_by(|step| matches!(**step, Step::Jump(_)))
                .into_iter()
                .filter(|(key, _group)| *key)
                .count(),

            box_lines,
            box_changes,

            pushing_sessions: saved_game
                .steps()
                .iter()
                .chunk_by(|step| matches!(**step, Step::PushOrPull(_)))
                .into_iter()
                .filter(|(key, _group)| *key)
                .count(),
            pusher_lines: saved_game
                .steps()
                .iter()
                .chunk_by(|step| Self::pusher_line_key(**step))
                .into_iter()
                .filter(|(key, _group)| key.is_some())
                .count(),
        }
    }

    /// Tests if replaying `self` on `to` ends in a solved position.
    ///
    /// `to` is the puzzle's board, in either [`SolvingMode`](sokoban_elements::SolvingMode) - a
    /// [`SolvingMode::Reverse`](sokoban_elements::SolvingMode::Reverse) game is replayed from the
    /// solved position, with box and goal positions switched, and is solved when every box is
    /// back where the puzzle's boxes started.
    ///
    /// `sokoban_plus` enables `Sokoban+` rules, under which a box may only be paired with a goal
    /// carrying the same [`PlusID`](sokoban_elements::PlusID) - and a box without one only with a
    /// goal without one. Pass `None` for classic rules. For a whole
    /// [`Puzzle`](sokoban_elements::Puzzle) that is `puzzle.sokoban_plus.as_ref()`.
    ///
    /// # `Sokoban+` in reverse mode
    ///
    /// `Sokoban+` rules say nothing about switching box and goal positions, so this crate has to
    /// pick a reading. It picks this one: **`Sokoban+ IDs` belong to board cells, not to the
    /// pieces standing on them.** A reverse game's box starts on a goal cell and carries that
    /// goal's ID for the whole game; it is home once it stands on a cell where one of the puzzle's
    /// own boxes started, carrying that same ID.
    ///
    /// That keeps the pairing rule identical to the forward one - cell of box `ID` with cell of
    /// goal `ID` - and only inverts the direction of the mapping, which is what makes a reverse
    /// solution be a forward solution played backwards. Equivalently: reversing the pieces means
    /// exchanging `boxorder` with `goalorder`, nothing else.
    ///
    /// The alternative reading - switch the positions first, then assign `Sokoban+ IDs` to the
    /// result by scanning the switched board - *transposes* the pairing rather than inverting it,
    /// and reversing such a game does not generally yield a forward solution. The two readings
    /// agree for one and two boxes whatever the tags, and disagree from three boxes up: with
    /// `boxorder` `"1 2 3"` and `goalorder` `"3 1 2"` they accept disjoint sets of final
    /// placements.
    ///
    /// The rejected reading is easy to arrive at by accident. Rebuilding pieces from a board whose
    /// `$` and `.` have been swapped, and reading their tags back out of the same
    /// [`SokobanPlus`](sokoban_elements::SokobanPlus), re-derives every ID from the new scan order
    /// - which is exactly it.
    ///
    /// # This asks about boxes, not about the rules of the mode
    ///
    /// The question is geometry and occupancy only: replay the steps, and see whether every box
    /// ends on a target cell. Rules of
    /// [`SolvingMode::Reverse`](sokoban_elements::SolvingMode::Reverse) that no part of this crate
    /// enforces - jumping only before the first pull, say - are not checked here, exactly as
    /// [`is_replayable()`](Self::is_replayable()) documents for itself. A game breaking one of
    /// them can be a solution.
    ///
    /// That is deliberate: this crate describes saved games faithfully, including ones written by
    /// tools that allow what it would not, and a file has to round trip unchanged. The consequence
    /// is worth knowing, though, because it looks like an inconsistency and is not: a game can
    /// be a solution here and still be rejected by
    /// [`converted_to_forward()`](Self::converted_to_forward()), which is the one place in the
    /// crate that notices the jump rule. Its docs explain why, and
    /// `doc/dev-notes/converting-reverse-solutions.md` covers the whole argument.
    ///
    /// Nothing here is an error. `false` is the answer for a game that isn't a solution, for a game
    /// that can't even be [`replayed`](Self::is_replayable()) on `to`, and for a `to` that is
    /// not a playable puzzle in the first place - see
    /// [`GameBoardUtilities::is_playable()`](crate::GameBoardUtilities::is_playable()) and, with
    /// `Sokoban+` rules,
    /// [`SokobanPlus::validate_for()`](sokoban_elements::SokobanPlus::validate_for()). Without
    /// that requirement a board with no boxes would report itself solved by any game at all.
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
    ///
    /// assert!(SavedGameUtilities::is_solution(
    ///     &SavedGame::parsed("R", Tessellation::Sokoban)?,
    ///     &board,
    ///     None
    /// ));
    /// assert!(!SavedGameUtilities::is_solution(
    ///     &SavedGame::parsed("r", Tessellation::Sokoban)?,
    ///     &board,
    ///     None
    /// ));
    ///
    /// // The same puzzle solved backwards: the box starts on the goal and is pulled back.
    /// assert!(SavedGameUtilities::is_solution(
    ///     &SavedGame::parsed("[]rL", Tessellation::Sokoban)?,
    ///     &board,
    ///     None
    /// ));
    /// #     Ok(())
    /// # }
    /// ```
    pub fn is_solution(
        saved_game: &SavedGame, to: &GameBoard, sokoban_plus: Option<&SokobanPlus>,
    ) -> bool {
        replay::is_solution(saved_game, to, sokoban_plus)
    }

    /// Tests how much of `self` can be replayed on `on`.
    ///
    /// Returns the number of steps that could be played, and whether that was all of them. The last
    /// step that replayed is therefore at index `count - 1`, and a count of `0` means the very
    /// first step already failed - or that there are no steps.
    ///
    /// A step fails when it can't be played on `on`: it would leave the board, walk into a wall, a
    /// box or another pusher, or push nothing at all. Two things to know about the count:
    ///
    /// - Jump and pusher selection sections replay as a whole, since a jump is only complete once
    ///   the pusher lands and a `{...}` path is only meaningful at its end. A section that fails
    ///   part way therefore contributes **no** steps, and the count is the one from before it.
    /// - This is about geometry and occupancy only.
    ///   [`SolvingMode::Reverse`](sokoban_elements::SolvingMode::Reverse) rules that no part of
    ///   this crate enforces - jumping only before the first pull, say - are not checked here
    ///   either, so a game breaking one of them can still be replayable, and can still be a
    ///   [solution](Self::is_solution()). The one method that does notice such a rule is
    ///   [`converted_to_forward()`](Self::converted_to_forward()), because inverting a game is what
    ///   the rule exists to make possible; it reports the violation rather than enforcing it here.
    ///   See `doc/dev-notes/converting-reverse-solutions.md`.
    ///
    /// A board of another [`Tessellation`](sokoban_elements::Tessellation) replays nothing:
    /// `(false, 0)`. So does a board with more boxes than [`BoxID`](sokoban_elements::BoxID) can
    /// number, or more goals than [`GoalID`](sokoban_elements::GoalID) can. In both cases this is
    /// also the answer for a game with no steps.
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
    ///     "#######",
    ///     "#     #",
    ///     "#     #",
    ///     "# $$  #",
    ///     "# @   #",
    ///     "#######",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    ///
    /// let saved_game = SavedGame::parsed("UUddrU", Tessellation::Sokoban)?;
    /// assert_eq!(SavedGameUtilities::is_replayable(&saved_game, &board), (true, 6));
    ///
    /// // A third push would drive the box into the wall, so two steps replay.
    /// let saved_game = SavedGame::parsed("UUU", Tessellation::Sokoban)?;
    /// assert_eq!(SavedGameUtilities::is_replayable(&saved_game, &board), (false, 2));
    /// #     Ok(())
    /// # }
    /// ```
    pub fn is_replayable(saved_game: &SavedGame, on: &GameBoard) -> (bool, usize) {
        match replay::replayed_steps(saved_game, on) {
            Some(replayed) => (replayed == saved_game.len(), replayed),
            // Not `unwrap_or(0)`: a game with no steps replays all zero of them, but not on a board
            // where the replay can't even start.
            None => (false, 0),
        }
    }

    /// This solution of `board`, expressed as a
    /// [`SolvingMode::Forward`](sokoban_elements::SolvingMode::Forward) game.
    ///
    /// A [`SolvingMode::Reverse`](sokoban_elements::SolvingMode::Reverse) game is played backwards:
    /// every pull becomes a push in the opposite direction, every move a move in the opposite
    /// direction, and the sequence runs the other way. A game that already is `Forward` is
    /// returned unchanged, so this is idempotent.
    ///
    /// `sokoban_plus` is passed straight through to [`is_solution()`](Self::is_solution()), both
    /// to check the input and to check the result.
    ///
    /// # `self` has to be a solution
    ///
    /// Not a stylistic requirement: a reverse game's *final* box placement is the forward game's
    /// *starting* one, so only a solution ends where `board` says a forward game begins. A partial
    /// reverse game has no forward expression at all, and comes back as
    /// [`NotASolution`](SavedGameConversionErrorKind::NotASolution).
    ///
    /// # What is preserved, and what is not
    ///
    /// [`pushes_count`](SavedGameMetrics::pushes_count), [`box_lines`](SavedGameMetrics::box_lines)
    /// and [`box_changes`](SavedGameMetrics::box_changes) come out unchanged - the pushes are
    /// the same ones in the same order, and both box metrics count changes between neighboring
    /// pushes, which mirroring the sequence leaves alone.
    ///
    /// [`moves_count`](SavedGameMetrics::moves_count) and
    /// [`pusher_lines`](SavedGameMetrics::pusher_lines) are
    /// **not** preserved, and the converted game is not move-optimal. Steps that move no box
    /// are dropped from both ends of the sequence and replaced by a shortest walk from
    /// `board`'s own pusher cell, because a forward game has to start there while the reverse
    /// game ended wherever it ended.
    ///
    /// `title`, `solved_by` and `notes` are carried over. `current_move_idx` is reset to `0`, since
    /// it indexed steps that no longer exist.
    ///
    /// # Errors
    ///
    /// Beyond [`NotASolution`](SavedGameConversionErrorKind::NotASolution), three limits are worth
    /// knowing before reaching for this:
    ///
    /// - [`MultiplePushers`](SavedGameConversionErrorKind::MultiplePushers) - implemented for
    ///   boards with a single pusher only.
    /// - [`JumpInsideSolution`](SavedGameConversionErrorKind::JumpInsideSolution) - a jump has no
    ///   forward counterpart. [`SolvingMode::Reverse`](sokoban_elements::SolvingMode::Reverse)
    ///   allows jumping only before the first pull, and such games convert fine, so this only
    ///   rejects a game that broke that rule. See below.
    /// - [`PusherCannotReach`](SavedGameConversionErrorKind::PusherCannotReach) - reverse solving
    ///   lets the pusher begin anywhere by jumping to it, so not every reverse solution has a
    ///   forward counterpart to be found.
    ///
    /// # A solution this cannot convert
    ///
    /// [`is_solution()`](Self::is_solution()) can answer `true` for a game this method rejects
    /// with [`JumpInsideSolution`](SavedGameConversionErrorKind::JumpInsideSolution). That is not
    /// an inconsistency between the two, it is the difference between what each of them asks.
    ///
    /// `is_solution()` asks about geometry and occupancy: replay the steps, and see whether every
    /// box ends up home. It does not adjudicate the rules of the solving mode, and neither does
    /// [`is_replayable()`](Self::is_replayable()) - the crate parses and describes saved games
    /// faithfully, including ones that break a rule, because that is what makes a file round trip
    /// unchanged.
    ///
    /// Jumping only before the first pull is such a rule, and it happens to be the one that makes
    /// reverse solving *sound*: a jump mid-play would need a teleport in the forward game, and a
    /// player may not teleport. So a game that jumps after its first pull is still a solution - it
    /// really does bring every box home - but it has no forward expression for this method to
    /// derive. This is the only place in the crate that notices that rule, and it reports
    /// rather than enforces.
    ///
    /// `doc/dev-notes/converting-reverse-solutions.md` has the full reasoning, including why
    /// repairing such a jump is not simply a matter of effort.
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
    ///     "#######",
    ///     "#     #",
    ///     "# $ . #",
    ///     "#  @  #",
    ///     "#######",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    ///
    /// // Reverse: the box starts on the goal at (4, 2), and a jump puts the pusher beside it so it
    /// // can be pulled back to (2, 2), where the puzzle's own box stands.
    /// let reverse = SavedGame::parsed("[u]LL", Tessellation::Sokoban)?;
    /// assert!(SavedGameUtilities::is_solution(&reverse, &board, None));
    ///
    /// let forward = SavedGameUtilities::converted_to_forward(&reverse, &board, None)?;
    ///
    /// assert_eq!(forward.solving_mode(), SolvingMode::Forward);
    /// assert!(SavedGameUtilities::is_solution(&forward, &board, None));
    ///
    /// // The two pulls become two pushes the other way. The jump is gone: a forward game starts
    /// // where `board` puts the pusher, so it walks from there to where the pushing begins.
    /// assert_eq!(forward.printed_steps(), "lluRR");
    ///
    /// // Pushes are the same ones in the same order; the walking is not.
    /// assert_eq!(
    ///     SavedGameUtilities::metrics(&forward, None).pushes_count,
    ///     SavedGameUtilities::metrics(&reverse, None).pushes_count
    /// );
    ///
    /// // Already forward, so nothing to do.
    /// assert_eq!(
    ///     SavedGameUtilities::converted_to_forward(&forward, &board, None)?,
    ///     forward
    /// );
    /// #     Ok(())
    /// # }
    /// ```
    pub fn converted_to_forward(
        saved_game: &SavedGame, board: &GameBoard, sokoban_plus: Option<&SokobanPlus>,
    ) -> Result<SavedGame, SavedGameConversionError> {
        convert::to_forward(saved_game, board, sokoban_plus)
    }

    /// Groups consecutive steps into pusher lines.
    ///
    /// Steps that move the pusher one cell key on their direction, so a run of them shares a key.
    /// Jumps and pusher changes key on `None`, which both keeps them out of the count and stops a
    /// line from continuing across them.
    fn pusher_line_key(step: Step) -> Option<Direction> {
        match step {
            Step::Move(direction) | Step::PushOrPull(direction) => Some(direction),
            Step::Jump(_) | Step::PusherChange(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use sokoban_elements::{SavedGameSyntaxError, Tessellation};

    use super::*;

    #[test]
    fn it_counts_runs_of_jump_steps_rather_than_jump_steps() -> Result<(), SavedGameSyntaxError> {
        let jumps = |moves| -> Result<usize, SavedGameSyntaxError> {
            let saved_game = SavedGame::parsed(moves, Tessellation::Sokoban)?;

            Ok(SavedGameUtilities::metrics(&saved_game, None).jumps_count)
        };

        // One run of four jump steps is one jump.
        assert_eq!(jumps("[lurd]")?, 1);

        // The leading `[]` reverse marker carries no step, so it starts no run.
        assert_eq!(jumps("[][lurd]")?, 1);

        // Two adjacent sections are one uninterrupted run of jump steps.
        assert_eq!(jumps("[lurd][lurd]")?, 1);

        // A move between them ends the first run.
        assert_eq!(jumps("[lurd]l[lurd]")?, 2);

        Ok(())
    }

    #[test]
    fn it_counts_pushing_sessions_and_pusher_lines_without_a_board()
    -> Result<(), SavedGameSyntaxError> {
        let metrics =
            SavedGameUtilities::metrics(&SavedGame::parsed("UUddrU", Tessellation::Sokoban)?, None);

        assert_eq!(metrics.pushing_sessions, 2);
        assert_eq!(metrics.pusher_lines, 4);
        assert_eq!(metrics.box_lines, None);
        assert_eq!(metrics.box_changes, None);

        // Pushes of two different boxes with no walking in between are a single pushing session,
        // and one pusher line per direction.
        let metrics =
            SavedGameUtilities::metrics(&SavedGame::parsed("RU", Tessellation::Sokoban)?, None);

        assert_eq!(metrics.pushing_sessions, 1);
        assert_eq!(metrics.pusher_lines, 2);

        Ok(())
    }

    #[test]
    fn jumps_and_pusher_changes_are_not_pusher_lines() -> Result<(), SavedGameSyntaxError> {
        // Two pusher lines, not one: the jump in between breaks the line, and is none itself.
        let metrics =
            SavedGameUtilities::metrics(&SavedGame::parsed("u[ll]u", Tessellation::Sokoban)?, None);

        assert_eq!(metrics.pusher_lines, 2);
        assert_eq!(metrics.pushing_sessions, 0);

        let metrics =
            SavedGameUtilities::metrics(&SavedGame::parsed("{rr}lD", Tessellation::Sokoban)?, None);

        assert_eq!(metrics.pusher_lines, 2);
        assert_eq!(metrics.pushing_sessions, 1);

        Ok(())
    }

    #[test]
    fn it_computes_box_metrics_from_a_board() -> Result<(), Box<dyn std::error::Error>> {
        let board = GameBoard::parsed(
            "#######|#     #|#  $  #|# @$  #|#     #|#######",
            Tessellation::Sokoban,
        )?;
        let metrics = SavedGameUtilities::metrics(
            &SavedGame::parsed("RU", Tessellation::Sokoban)?,
            Some(&board),
        );

        assert_eq!(metrics.moves_count, 0);
        assert_eq!(metrics.pushes_count, 2);
        assert_eq!(metrics.jumps_count, 0);
        assert_eq!(metrics.box_lines, Some(2));
        assert_eq!(metrics.box_changes, Some(1));
        assert_eq!(metrics.pushing_sessions, 1);
        assert_eq!(metrics.pusher_lines, 2);

        Ok(())
    }

    #[test]
    fn when_the_board_does_not_fit_box_metrics_are_none() -> Result<(), Box<dyn std::error::Error>>
    {
        let saved_game = SavedGame::parsed("UUddrU", Tessellation::Sokoban)?;

        // Same size, wrong puzzle: nothing to push where the first step pushes.
        let board = GameBoard::parsed(
            "#######|#     #|#     #|#   $$#|# @   #|#######",
            Tessellation::Sokoban,
        )?;
        let metrics = SavedGameUtilities::metrics(&saved_game, Some(&board));

        assert_eq!(metrics.box_lines, None);
        assert_eq!(metrics.box_changes, None);

        // A board of another tessellation.
        let board = GameBoard::new(5, 5, Tessellation::Hexoban);
        let metrics = SavedGameUtilities::metrics(&saved_game, Some(&board));

        assert_eq!(metrics.box_lines, None);
        assert_eq!(metrics.box_changes, None);

        // The other four metrics never depend on the board.
        assert_eq!(metrics.moves_count, 3);
        assert_eq!(metrics.pushes_count, 3);
        assert_eq!(metrics.pushing_sessions, 2);
        assert_eq!(metrics.pusher_lines, 4);

        Ok(())
    }

    #[test]
    fn box_metrics_stay_within_their_bounds() -> Result<(), Box<dyn std::error::Error>> {
        let board = GameBoard::parsed(
            "#######|#     #|#     #|# $$  #|# @   #|#######",
            Tessellation::Sokoban,
        )?;

        for steps in ["UU", "UduU", "UUddrU"] {
            let metrics = SavedGameUtilities::metrics(
                &SavedGame::parsed(steps, Tessellation::Sokoban)?,
                Some(&board),
            );

            let box_lines = metrics.box_lines.ok_or("board should fit")?;
            let box_changes = metrics.box_changes.ok_or("board should fit")?;

            assert!(metrics.pushing_sessions <= metrics.pushes_count);
            assert!(box_lines <= metrics.pushes_count);
            // Every switch to another box also starts a box line, and so does the first push.
            assert!(box_lines > box_changes);
        }

        Ok(())
    }

    #[test]
    fn it_reports_how_many_steps_replay() -> Result<(), Box<dyn std::error::Error>> {
        let board = GameBoard::parsed(
            "#######|#     #|#     #|# $$  #|# @   #|#######",
            Tessellation::Sokoban,
        )?;

        let saved_game = SavedGame::parsed("UUddrU", Tessellation::Sokoban)?;
        assert_eq!(SavedGameUtilities::is_replayable(&saved_game, &board), (true, 6));

        // A third push would drive the box into the wall, so the first two steps are all that
        // replay.
        let saved_game = SavedGame::parsed("UUU", Tessellation::Sokoban)?;
        assert_eq!(SavedGameUtilities::is_replayable(&saved_game, &board), (false, 2));

        // Nothing to push to the right, so not even the first step replays.
        let saved_game = SavedGame::parsed("R", Tessellation::Sokoban)?;
        assert_eq!(SavedGameUtilities::is_replayable(&saved_game, &board), (false, 0));

        // A game with no steps replays all zero of them.
        let saved_game = SavedGame::from_steps(&[], Tessellation::Sokoban, None)?;
        assert_eq!(SavedGameUtilities::is_replayable(&saved_game, &board), (true, 0));

        Ok(())
    }

    #[test]
    fn a_failing_jump_section_replays_none_of_its_steps() -> Result<(), Box<dyn std::error::Error>>
    {
        let board = GameBoard::parsed(
            "#######|#     #|#     #|# $$  #|# @   #|#######",
            Tessellation::Sokoban,
        )?;
        let saved_game = SavedGame::parsed("[]l[uuuuuu]", Tessellation::Sokoban)?;

        // The `l` replays. The jump then walks off the top of the board, and since a jump is only
        // complete once the pusher lands, none of its six steps count.
        assert_eq!(SavedGameUtilities::is_replayable(&saved_game, &board), (false, 1));

        Ok(())
    }

    #[test]
    fn a_board_of_another_tessellation_replays_nothing() -> Result<(), Box<dyn std::error::Error>> {
        let board = GameBoard::new(6, 6, Tessellation::Hexoban);

        let saved_game = SavedGame::parsed("UUddrU", Tessellation::Sokoban)?;
        assert_eq!(SavedGameUtilities::is_replayable(&saved_game, &board), (false, 0));

        // Not `(true, 0)`: a game with no steps still has nothing to do with this board.
        let saved_game = SavedGame::from_steps(&[], Tessellation::Sokoban, None)?;
        assert_eq!(SavedGameUtilities::is_replayable(&saved_game, &board), (false, 0));

        Ok(())
    }
}
