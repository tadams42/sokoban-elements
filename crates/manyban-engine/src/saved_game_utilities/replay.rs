//! Replay of [`SavedGame`] steps against a [`GameBoard`].
//!
//! This answers the four questions about a saved game that its steps alone can't:
//!
//! - which box each push moved, for the [`box_lines`](crate::SavedGameMetrics::box_lines) and
//!   [`box_changes`](crate::SavedGameMetrics::box_changes) metrics
//! - how far the steps get on a board, for
//!   [`SavedGameUtilities::is_replayable()`](crate::SavedGameUtilities::is_replayable())
//! - whether they end in a solved position, for
//!   [`SavedGameUtilities::is_solution()`](crate::SavedGameUtilities::is_solution())
//! - where the last box move left the pusher, for
//!   [`SavedGameUtilities::converted_to_forward()`](crate::SavedGameUtilities::converted_to_forward())
//!
//! **It answers those four questions and nothing else** - there is no undo, no public state type
//! and no legality API. That restraint predates this crate: the note used to read "deliberately not
//! a game engine", written when it lived in `sokoban-elements`. The crate around it *is* the engine
//! now, so the boundary has moved, but this module is still not where playable state belongs. A
//! mutable board, move legality and undo/redo want a type of their own, built beside this rather
//! than by widening it.
//!
//! Any illegality ends the replay, and the caller reports that rather than numbers computed from a
//! board the saved game never belonged to.

use std::collections::HashMap;

use sokoban_elements::{
    BoardArea, Direction, GameBoard, PlusID, Point2D, SavedGame, Size2D, SokobanPlus, SolvingMode,
    Step, Tessellation,
};

use crate::GameBoardUtilities;

/// Identity of a box within a single replay.
///
/// Assigned in row-major order of starting positions. Values are meaningless outside the replay
/// that assigned them - all the metrics need is to tell two boxes apart.
type BoxId = usize;

/// `Sokoban+ IDs` of a set of board cells, keyed by position.
type PlusIDs = HashMap<Point2D, Option<PlusID>>;

/// Replays `saved_game` on `board`, returning `(box_lines, box_changes)`.
///
/// Returns `None` if the two don't fit together: different tessellations, or any step that can't be
/// played on `board`.
pub(super) fn box_metrics(saved_game: &SavedGame, board: &GameBoard) -> Option<(usize, usize)> {
    let (replay, replayed) = played(saved_game, board)?;

    if replayed != saved_game.steps().len() {
        return None;
    }

    Some((replay.box_lines, replay.box_changes))
}

/// Replays `saved_game` on `board`, returning how many steps could be played.
///
/// Returns `None` only when the two are of different tessellations, which keeps that apart from a
/// game with no steps at all - both replay zero steps, but only one of them fits the board.
pub(super) fn replayed_steps(saved_game: &SavedGame, board: &GameBoard) -> Option<usize> {
    played(saved_game, board).map(|(_replay, replayed)| replayed)
}

/// Tests if replaying `saved_game` on `board` ends in a solved position.
///
/// See [`SavedGameUtilities::is_solution()`](crate::SavedGameUtilities::is_solution()) for what is
/// required, and why none of it is an error.
pub(super) fn is_solution(
    saved_game: &SavedGame, board: &GameBoard, sokoban_plus: Option<&SokobanPlus>,
) -> bool {
    if !is_playable(board, sokoban_plus) {
        return false;
    }

    let Some((replay, replayed)) = played(saved_game, board) else {
        return false;
    };

    if replayed != saved_game.steps().len() {
        return false;
    }

    // A box may only end on a target tagged with its own `Sokoban+ ID`, and a box without one only
    // on a target without one. Both sides of that comparison are keyed by position, because
    // `BoxID` and `GoalID` are assigned by separate scans over different tiles and don't line up:
    // `has_goal()` matches `BoxOnGoal` and `PusherOnGoal` too, so the n-th box and the n-th goal
    // are not a pair.
    let Some((starts, targets)) = plus_ids(board, sokoban_plus, replay.is_reverse) else {
        return false;
    };

    replay.boxes.iter().all(|(position, id)| {
        let start = replay.starts.get(*id);

        match (start.and_then(|start| starts.get(start)), targets.get(position)) {
            (Some(box_plus_id), Some(target_plus_id)) => box_plus_id == target_plus_id,
            // No target here, so this box is not home - or `board` grew a piece the replay never
            // saw, which is the same answer.
            _ => false,
        }
    })
}

/// Tests if `board` is a puzzle that can be solved at all, under the rules `sokoban_plus` enables.
///
/// A board with no boxes would otherwise report itself solved by every game there is.
fn is_playable(board: &GameBoard, sokoban_plus: Option<&SokobanPlus>) -> bool {
    bool::from(GameBoardUtilities::is_playable(board))
        && sokoban_plus.is_none_or(|plus| bool::from(plus.validate_for(board)))
}

/// `Sokoban+ IDs` of the cells boxes start on and of the cells they must end on, keyed by position.
///
/// A reverse game starts from the solved position and ends where a forward game would begin, so the
/// two sets of cells trade places - but the pairing they must satisfy is the same one.
fn plus_ids(
    board: &GameBoard, sokoban_plus: Option<&SokobanPlus>, is_reverse: bool,
) -> Option<(PlusIDs, PlusIDs)> {
    let boxes: PlusIDs = board
        .boxes(sokoban_plus)
        .ok()?
        .iter()
        .map(|boxbox| (Point2D::new(boxbox.x, boxbox.y), boxbox.plus_id))
        .collect();
    let goals: PlusIDs = board
        .goals(sokoban_plus)
        .ok()?
        .iter()
        .map(|goal| (Point2D::new(goal.x, goal.y), goal.plus_id))
        .collect();

    if is_reverse {
        Some((goals, boxes))
    } else {
        Some((boxes, goals))
    }
}

/// Replays `saved_game` on `board`, returning the state it ended in and how many steps it played.
///
/// Returns `None` when the two are of different tessellations - the one mismatch that makes the
/// replay meaningless rather than merely short.
fn played(saved_game: &SavedGame, board: &GameBoard) -> Option<(Replay, usize)> {
    played_steps(saved_game, board, saved_game.steps())
}

/// Replays `steps` of `saved_game` on `board`, returning the state it ended in and how many played.
///
/// `steps` is a prefix of `saved_game`'s own steps, which is what lets a caller stop short of the
/// end. It still takes `saved_game`, because the solving mode decides the starting position.
fn played_steps(
    saved_game: &SavedGame, board: &GameBoard, steps: &[Step],
) -> Option<(Replay, usize)> {
    if saved_game.tessellation() != board.tessellation() {
        return None;
    }

    let mut replay = Replay::new(board, saved_game.solving_mode());
    let replayed = replay.run(steps);

    Some((replay, replayed))
}

/// Cell the active pusher stands on immediately after the last [`Step::PushOrPull`] of
/// `saved_game`.
///
/// This is where a game inverted into the other [`SolvingMode`] has to begin, since a box moves
/// nowhere after that step. Returns `None` when `saved_game` has no such step, when it doesn't
/// replay that far on `board`, or when the two are of different tessellations.
pub(super) fn pusher_after_last_push_or_pull(
    saved_game: &SavedGame, board: &GameBoard,
) -> Option<Point2D> {
    let steps = saved_game.steps();
    let last = steps
        .iter()
        .rposition(|step| matches!(step, Step::PushOrPull(_)))?;

    // Safe to cut the sequence here: [Step::PushOrPull] is always a single step, never part of a
    // run that has to replay as a whole, so this can't truncate a `[...]` or `{...}` section.
    let until_last = steps.get(..=last)?;
    let (replay, replayed) = played_steps(saved_game, board, until_last)?;

    if replayed != until_last.len() {
        return None;
    }

    replay.active()
}

/// Board state as it changes while stepping through a saved game.
///
/// Walls, boxes and pushers are tracked separately instead of as tiles, because a pusher and a box
/// can share a cell: in reverse solving mode the pusher may start out standing on top of one.
struct Replay {
    tessellation: Tessellation,
    size:         Size2D,
    is_reverse:   bool,

    walls:      BoardArea,
    boxes:      HashMap<Point2D, BoxId>,
    pushers:    Vec<Point2D>,
    active_idx: usize,

    /// Cell each box started on, indexed by [`BoxId`].
    ///
    /// A box carries its `Sokoban+ ID` from where it started, so the solved check needs to look
    /// back there once a box has moved.
    starts: Vec<Point2D>,

    box_lines:   usize,
    box_changes: usize,

    /// Box and direction of the last push, which is what a box line is a run of.
    ///
    /// Deliberately not cleared by moves, jumps or pusher changes: walking the pusher away and
    /// back does not end a box line.
    last_push: Option<(BoxId, Direction)>,
}

impl Replay {
    fn new(board: &GameBoard, solving_mode: SolvingMode) -> Self {
        let size = Size2D::new(board.width(), board.height());
        let is_reverse = solving_mode == SolvingMode::Reverse;

        let mut walls = BoardArea::new(size);
        let mut boxes = HashMap::new();
        let mut starts = Vec::new();
        let mut pushers = Vec::new();

        for ((x, y), tile) in board {
            let position = Point2D::new(x, y);

            if tile.is_wall() {
                walls.add_point(position);
            }

            // A reverse game starts from the solved position, with box and goal positions
            // switched, so there the goals are where the boxes begin.
            let starts_with_box = if is_reverse {
                tile.has_goal()
            } else {
                tile.has_box()
            };

            if starts_with_box {
                boxes.insert(position, starts.len());
                starts.push(position);
            }

            if tile.has_pusher() {
                pushers.push(position);
            }
        }

        Self {
            tessellation: board.tessellation(),
            size,
            is_reverse,
            walls,
            boxes,
            // `board.iter()` is row-major, so the top-left pusher is the first one - which is the
            // one a game starts with, and the one a leading `{...}` section is relative to.
            pushers,
            active_idx: 0,
            starts,
            box_lines: 0,
            box_changes: 0,
            last_push: None,
        }
    }

    /// Applies `steps` until one of them can't be played, returning how many were applied.
    ///
    /// Every `apply_*` leaves `self` untouched when it fails, so the state this stops in is the one
    /// the last applied step produced.
    fn run(&mut self, steps: &[Step]) -> usize {
        let mut idx: usize = 0;

        while idx < steps.len() {
            let Some(next_idx) = self.apply(steps, idx) else {
                break;
            };

            idx = next_idx;
        }

        idx
    }

    /// Applies the step at `idx`, returning the index of the first step after it.
    fn apply(&mut self, steps: &[Step], idx: usize) -> Option<usize> {
        match *steps.get(idx)? {
            Step::Move(direction) => {
                self.apply_move(direction)?;
                Some(idx + 1)
            }
            Step::PushOrPull(direction) => {
                self.apply_push_or_pull(direction)?;
                Some(idx + 1)
            }
            // Both of these are runs rather than single steps: a jump is only complete once the
            // pusher lands, and a pusher change is a path to the next pusher. A run that fails part
            // way applies none of its steps.
            Step::Jump(_) => self.apply_jump(steps, idx),
            Step::PusherChange(_) => self.apply_pusher_change(steps, idx),
        }
    }

    fn apply_move(&mut self, direction: Direction) -> Option<()> {
        let source = self.active()?;
        let target = self.neighbor(source, direction)?;

        if !self.is_free(target) {
            return None;
        }

        self.move_active_to(target)
    }

    fn apply_push_or_pull(&mut self, direction: Direction) -> Option<()> {
        let moved = if self.is_reverse {
            self.apply_pull(direction)?
        } else {
            self.apply_push(direction)?
        };

        if self.last_push != Some((moved, direction)) {
            self.box_lines += 1;
        }

        if matches!(self.last_push, Some((previous, _)) if previous != moved) {
            self.box_changes += 1;
        }

        self.last_push = Some((moved, direction));

        Some(())
    }

    fn apply_push(&mut self, direction: Direction) -> Option<BoxId> {
        let pusher = self.active()?;
        let box_source = self.neighbor(pusher, direction)?;
        let box_target = self.neighbor(box_source, direction)?;

        let box_id = *self.boxes.get(&box_source)?;

        if !self.is_free(box_target) {
            return None;
        }

        self.boxes.remove(&box_source);
        self.boxes.insert(box_target, box_id);

        self.move_active_to(box_source)?;

        Some(box_id)
    }

    fn apply_pull(&mut self, direction: Direction) -> Option<BoxId> {
        let pusher = self.active()?;
        let pusher_target = self.neighbor(pusher, direction)?;

        if !self.is_free(pusher_target) {
            return None;
        }

        // The pulled box lands on the cell the pusher is vacating, so a box already standing there
        // makes the pull illegal - it would put two boxes on one cell, and `self.boxes` is keyed by
        // position, so the one underneath would be replaced rather than rejected. A reverse game
        // can start with pusher and box sharing a cell (a `PusherOnGoal` seeds a box under
        // the pusher) and a jump can land on one, so this is reachable;
        // `SolvingMode::Reverse` requires the pusher to step off the box before pulling.
        if self.boxes.contains_key(&pusher) {
            return None;
        }

        // The pulled box is the one that lands on the cell the pusher is vacating. Identifying it
        // by that invariant, instead of by stepping back with [Direction::opposite], means no
        // tessellation has to guarantee that stepping back lands where the pusher came from.
        let box_source = self
            .boxes
            .keys()
            .copied()
            .find(|position| self.neighbor(*position, direction) == Some(pusher))?;
        let box_id = self.boxes.remove(&box_source)?;

        self.boxes.insert(pusher, box_id);
        self.move_active_to(pusher_target)?;

        Some(box_id)
    }

    /// Applies the whole run of [`Step::Jump`] starting at `from_idx`, returning the index of the
    /// first step after it.
    fn apply_jump(&mut self, steps: &[Step], from_idx: usize) -> Option<usize> {
        let mut idx = from_idx;
        let mut landing = self.active()?;

        // A jump passes over boxes, walls and other pushers, so nothing along the way is checked
        // beyond staying on the board.
        while let Some(Step::Jump(direction)) = steps.get(idx) {
            landing = self.neighbor(landing, *direction)?;
            idx += 1;
        }

        // Landing on a box is allowed - that is the same overlap a reverse game can start with -
        // but landing inside a wall or on another pusher is not.
        if self.walls.contains(landing) || self.has_other_pusher(landing) {
            return None;
        }

        self.move_active_to(landing)?;

        Some(idx)
    }

    /// Applies the whole run of [`Step::PusherChange`] starting at `from_idx`, returning the index
    /// of the first step after it.
    fn apply_pusher_change(&mut self, steps: &[Step], from_idx: usize) -> Option<usize> {
        let mut idx = from_idx;
        let mut selected = self.active()?;

        // The steps spell out the relative path from the active pusher to the next one. Nothing
        // says that path is walkable, so only its end is checked - and no pusher moves.
        while let Some(Step::PusherChange(direction)) = steps.get(idx) {
            selected = self.neighbor(selected, *direction)?;
            idx += 1;
        }

        self.active_idx = self
            .pushers
            .iter()
            .position(|position| *position == selected)?;

        Some(idx)
    }

    fn active(&self) -> Option<Point2D> { self.pushers.get(self.active_idx).copied() }

    fn move_active_to(&mut self, target: Point2D) -> Option<()> {
        *self.pushers.get_mut(self.active_idx)? = target;

        Some(())
    }

    fn neighbor(&self, from: Point2D, to: Direction) -> Option<Point2D> {
        from.neighbor(self.tessellation, to, self.size)
    }

    /// Returns `true` if a pusher, a box or a wall occupies `position`.
    ///
    /// The active pusher can't be the one found: no direction leads from a cell to itself.
    fn is_free(&self, position: Point2D) -> bool {
        !self.walls.contains(position)
            && !self.boxes.contains_key(&position)
            && !self.pushers.contains(&position)
    }

    fn has_other_pusher(&self, position: Point2D) -> bool {
        self.pushers
            .iter()
            .enumerate()
            .any(|(idx, pusher)| (idx != self.active_idx) && (*pusher == position))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use const_format::concatcp;
    use sokoban_elements::TileKind;

    use super::*;

    fn metrics(board: &str, steps: &str, tessellation: Tessellation) -> Option<(usize, usize)> {
        let board = GameBoard::parsed(board, tessellation).ok()?;
        let saved_game = SavedGame::parsed(steps, tessellation).ok()?;

        box_metrics(&saved_game, &board)
    }

    /// Returns `Result` rather than a bare `bool` so a fixture that fails to parse can't pass for
    /// an expected `false`.
    fn solves(
        board: &str, steps: &str, sokoban_plus: Option<&SokobanPlus>,
    ) -> Result<bool, Box<dyn Error>> {
        let board = GameBoard::parsed(board, Tessellation::Sokoban)?;
        let saved_game = SavedGame::parsed(steps, Tessellation::Sokoban)?;

        Ok(is_solution(&saved_game, &board, sokoban_plus))
    }

    #[test]
    fn it_counts_a_run_of_pushes_of_the_same_box_as_a_single_box_line() {
        #[rustfmt::skip]
        let board = [
            "#######",
            "#     #",
            "#     #",
            "# $$  #",
            "# @   #",
            "#######",
        ].join("\n");

        assert_eq!(metrics(&board, "UU", Tessellation::Sokoban), Some((1, 0)));
    }

    #[test]
    fn a_box_line_survives_repositioning_of_the_pusher() {
        #[rustfmt::skip]
        let board = [
            "#######",
            "#     #",
            "#     #",
            "# $$  #",
            "# @   #",
            "#######",
        ].join("\n");

        // The pusher steps down and back up between two pushes of the same box in the same
        // direction. That is one box line, even though it is two pushing sessions.
        assert_eq!(metrics(&board, "UduU", Tessellation::Sokoban), Some((1, 0)));
    }

    #[test]
    fn a_different_box_starts_a_new_box_line_and_counts_as_a_box_change() {
        #[rustfmt::skip]
        let board = [
            "#######",
            "#     #",
            "#     #",
            "# $$  #",
            "# @   #",
            "#######",
        ].join("\n");

        assert_eq!(metrics(&board, "UUddrU", Tessellation::Sokoban), Some((2, 1)));
    }

    #[test]
    fn a_box_change_needs_no_pause_in_pushing() {
        #[rustfmt::skip]
        let board = [
            "#######",
            "#     #",
            "#  $  #",
            "# @$  #",
            "#     #",
            "#######",
        ].join("\n");

        // Two boxes pushed back to back, within a single pushing session.
        assert_eq!(metrics(&board, "RU", Tessellation::Sokoban), Some((2, 1)));
    }

    #[test]
    fn a_direction_change_starts_a_new_box_line() {
        #[rustfmt::skip]
        let board = [
            "#######",
            "#     #",
            "#     #",
            "#  $  #",
            "#  @  #",
            "#######",
        ].join("\n");

        // Push up, walk around the box and push it left: same box, two lines, no box change.
        assert_eq!(metrics(&board, "UdrruulL", Tessellation::Sokoban), Some((2, 0)));
    }

    #[test]
    fn a_reverse_game_is_replayed_from_the_solved_position() {
        #[rustfmt::skip]
        let board = [
            "#######",
            "#     #",
            "#     #",
            "# $.  #",
            "#     #",
            "# @   #",
            "#######",
        ].join("\n");

        // The box starts where the goal is, so the pull finds a box above the pusher. Without the
        // switch there is nothing to pull and the replay fails.
        assert_eq!(metrics(&board, "[]urD", Tessellation::Sokoban), Some((1, 0)));
        assert_eq!(metrics(&board, "urD", Tessellation::Sokoban), None);
    }

    #[test]
    fn a_pusher_change_selects_the_pusher_its_path_ends_on() {
        #[rustfmt::skip]
        let board = [
            "#######",
            "# @ @ #",
            "#  $  #",
            "#     #",
            "#######"
        ].join("\n");

        assert_eq!(metrics(&board, "{rr}lD", Tessellation::Sokoban), Some((1, 0)));

        // A path ending on a cell without a pusher names no pusher at all.
        assert_eq!(metrics(&board, "{r}lD", Tessellation::Sokoban), None);
    }

    #[test]
    fn a_pusher_change_leaves_both_pushers_where_they_are() {
        #[rustfmt::skip]
        let board = [
            "#######",
            "# @ @ #",
            "#  $  #",
            "#     #",
            "#######"
        ].join("\n");

        // Selecting the right pusher and pushing the box down works only if the left pusher is
        // still standing where it was: the `l` move would otherwise be legal from anywhere.
        assert_eq!(metrics(&board, "{rr}lD", Tessellation::Sokoban), Some((1, 0)));
        assert_eq!(metrics(&board, "{rr}llD", Tessellation::Sokoban), None);
    }

    #[test]
    fn a_jump_passes_through_walls_and_may_land_on_a_box() {
        #[rustfmt::skip]
        let board = [
            "#####",
            "#@#.#",
            "#####",
            "# $ #",
            "#####"
        ].join("\n");

        // Reverse game, so the box starts on the goal at (3, 1) - behind the wall at (2, 1), and on
        // the only cell the pusher can reach. Walking there is not allowed, jumping is.
        assert_eq!(metrics(&board, "[rr]", Tessellation::Sokoban), Some((0, 0)));
        assert_eq!(metrics(&board, "[]rr", Tessellation::Sokoban), None);
    }

    /// A board whose pusher starts a reverse game standing on a box: the `+` is a goal, so a box is
    /// seeded under it. Pulling from there would land the pulled box on the cell the pusher is
    /// vacating, which is the cell that other box is standing on.
    #[rustfmt::skip]
    fn stacking_board() -> String {
        [
            "######",
            "# . $#",
            "# +  #",
            "# $  #",
            "#    #",
            "######",
        ].join("\n")
    }

    #[test]
    fn a_pull_cannot_put_a_box_on_a_cell_that_already_holds_one() -> Result<(), Box<dyn Error>> {
        let board = stacking_board();

        assert_eq!(metrics(&board, "[]DD", Tessellation::Sokoban), None);

        let parsed = GameBoard::parsed(&board, Tessellation::Sokoban)?;
        let saved_game = SavedGame::parsed("[]DD", Tessellation::Sokoban)?;
        assert_eq!(replayed_steps(&saved_game, &parsed), Some(0));

        Ok(())
    }

    #[test]
    fn when_a_pull_would_stack_boxes_the_game_is_not_a_solution() -> Result<(), Box<dyn Error>> {
        // Without the check the pull's `HashMap::insert` silently replaces the box underneath, and
        // `is_solution` only ever asks whether the boxes it can still see are home - so this game
        // reported itself solved while board box cell (4, 1) was never filled.
        assert!(!solves(&stacking_board(), "[]DD", None)?);

        Ok(())
    }

    #[test]
    fn a_pusher_standing_on_a_box_may_still_walk_away() {
        let board = stacking_board();

        // Only pulls are refused, and only from a cell that holds a box. Walking off the box is
        // legal - `apply_move` looks at the target, not at what is left behind - and the pull that
        // follows is legal too, because the pusher no longer shares a cell with a box.
        assert_eq!(metrics(&board, "[]d", Tessellation::Sokoban), Some((0, 0)));
        assert_eq!(metrics(&board, "[]dD", Tessellation::Sokoban), Some((1, 0)));
    }

    #[test]
    fn steps_that_do_not_play_on_the_board_report_nothing() {
        #[rustfmt::skip]
        let board = [
            "#######",
            "#     #",
            "#     #",
            "# $$  #",
            "# @   #",
            "#######",
        ].join("\n");

        // Pushing nothing.
        assert_eq!(metrics(&board, "R", Tessellation::Sokoban), None);
        // Walking into a wall.
        assert_eq!(metrics(&board, "dd", Tessellation::Sokoban), None);
        // Walking into a box.
        assert_eq!(metrics(&board, "ur", Tessellation::Sokoban), None);
        // Pushing a box into a box.
        assert_eq!(metrics(&board, "luR", Tessellation::Sokoban), None);
    }

    #[test]
    fn an_empty_step_sequence_plays_on_any_matching_board() -> Result<(), Box<dyn Error>> {
        #[rustfmt::skip]
        let board = GameBoard::parsed(&[
            "#####",
            "#@$.#",
            "#####"
        ].join("\n"), Tessellation::Sokoban)?;
        let saved_game = SavedGame::from_steps(&[], Tessellation::Sokoban, None)?;

        assert_eq!(box_metrics(&saved_game, &board), Some((0, 0)));

        Ok(())
    }

    #[test]
    fn a_board_of_another_tessellation_reports_nothing() -> Result<(), Box<dyn Error>> {
        #[rustfmt::skip]
        let board = GameBoard::parsed(&[
            "#####",
            "#@$.#",
            "#####"
        ].join("\n"), Tessellation::Sokoban)?;
        let saved_game = SavedGame::parsed("R", Tessellation::Hexoban)?;

        assert_eq!(box_metrics(&saved_game, &board), None);

        Ok(())
    }

    #[test]
    fn a_solution_is_a_game_that_puts_every_box_on_a_goal() -> Result<(), Box<dyn Error>> {
        #[rustfmt::skip]
        assert!(solves(&[
            "#####",
            "#@$.#",
            "#####"
        ].join("\n"), "R", None)?);

        // Replays, but leaves the box one cell short of the goal.
        #[rustfmt::skip]
        assert!(!solves(&[
            "#######",
            "#@$ . #",
            "#######"
        ].join("\n"), "R", None)?);

        // Doesn't replay at all - the pusher walks into a wall.
        #[rustfmt::skip]
        assert!(!solves(&[
            "#####",
            "#@$.#",
            "#####"
        ].join("\n"), "l", None)?);

        Ok(())
    }

    #[test]
    fn a_reverse_game_is_solved_where_the_puzzle_starts() -> Result<(), Box<dyn Error>> {
        #[rustfmt::skip]
        let board = [
            "#####",
            "#@$.#",
            "#####"
        ].join("\n");

        // The box starts on the goal at (3, 1), so it is solved by ending on (2, 1) - the cell the
        // puzzle's own box starts on.
        assert!(solves(&board, "[]rL", None)?);

        // Replays, but leaves the box where the reverse game started it.
        assert!(!solves(&board, "[]r", None)?);

        Ok(())
    }

    #[test]
    fn an_already_solved_board_needs_no_steps() -> Result<(), Box<dyn Error>> {
        #[rustfmt::skip]
        let board = GameBoard::parsed(&[
            "####",
            "#@*#",
            "####"
        ].join("\n"), Tessellation::Sokoban)?;
        let saved_game = SavedGame::from_steps(&[], Tessellation::Sokoban, None)?;

        assert!(is_solution(&saved_game, &board, None));

        Ok(())
    }

    #[test]
    fn a_board_that_is_not_a_playable_puzzle_is_never_solved() -> Result<(), Box<dyn Error>> {
        // A game with no steps always replays, so the playability check is the only thing that can
        // be rejecting these.
        let saved_game = SavedGame::from_steps(&[], Tessellation::Sokoban, None)?;

        #[rustfmt::skip]
        let boards = [
            [ // no boxes, so nothing to solve
                "####",
                "#@ #",
                "####"
            ].join("\n"),
            [ // a box and no goal for it
                "####",
                "#@$#",
                "####"
            ].join("\n"),
            [ // solved position, but nobody to play it
                "####",
                "# *#",
                "####"
            ].join("\n"),
        ];

        for board in boards {
            let board = GameBoard::parsed(&board, Tessellation::Sokoban)?;

            assert!(!is_solution(&saved_game, &board, None));
        }

        Ok(())
    }

    #[test]
    fn a_board_of_another_tessellation_is_never_solved() -> Result<(), Box<dyn Error>> {
        // Playable, and `R` is a legal direction in both tessellations, so without the tessellation
        // check this board would report itself solved.
        let mut board = GameBoard::new(4, 3, Tessellation::Hexoban);
        board[(1, 1)] = TileKind::Pusher;
        board[(2, 1)] = TileKind::Box;
        board[(3, 1)] = TileKind::Goal;

        let saved_game = SavedGame::parsed("R", Tessellation::Sokoban)?;

        assert!(!is_solution(&saved_game, &board, None));

        Ok(())
    }

    // Board with two boxes and two goals, solved by pushing the top box to its goal and then
    // walking around to push the bottom one to the other.
    //
    // `BoxID(0)` at `(2, 1)` ends on `GoalID(0)` at `(5, 1)`, and `BoxID(1)` at `(2, 3)` on
    // `GoalID(1)` at `(5, 3)`, so `Sokoban+` tags have to pair up in that order.
    #[rustfmt::skip]
    const TWO_BOX_BOARD: &str = concatcp!(
        "#######\n",
        "#@$  .#\n",
        "#     #\n",
        "# $  .#\n",
        "#######"
    );
    const TWO_BOX_SOLUTION: &str = "RRRdllldRRR";

    #[test]
    fn sokoban_plus_pairs_a_box_with_a_goal_carrying_the_same_tag() -> Result<(), Box<dyn Error>> {
        // Pin the replay on its own first: a fixture that stopped early would fail every assertion
        // below as "not solved", which reads like a bug in the tag matching.
        let board = GameBoard::parsed(TWO_BOX_BOARD, Tessellation::Sokoban)?;
        let saved_game = SavedGame::parsed(TWO_BOX_SOLUTION, Tessellation::Sokoban)?;
        assert_eq!(replayed_steps(&saved_game, &board), Some(11));

        assert!(solves(TWO_BOX_BOARD, TWO_BOX_SOLUTION, None)?);

        let expectations = [
            // Tags pair up in the order the boxes arrive.
            ("1 2", "1 2", true),
            // Only the first box and goal are tagged; the other two pair up by both having no tag.
            ("1", "1", true),
            // Playable - both sides use the same tags - but the pairing is crossed.
            ("1 2", "2 1", false),
            // Tagged box with no goal to match, so there is nothing to solve.
            ("1 1", "1 2", false),
        ];

        for (boxorder, goalorder, expected) in expectations {
            let sokoban_plus = SokobanPlus::parsed(boxorder, goalorder)?;

            assert_eq!(
                solves(TWO_BOX_BOARD, TWO_BOX_SOLUTION, Some(&sokoban_plus))?,
                expected,
                "boxorder {boxorder:?}, goalorder {goalorder:?}"
            );
        }

        Ok(())
    }

    /// [`TWO_BOX_SOLUTION`] played backwards: reversed step order, every direction flipped, and a
    /// leading jump putting the pusher where the forward game left it.
    ///
    /// A reverse game of a `Sokoban+` puzzle must be judged by the same tags as the forward game
    /// it undoes - that is the whole reason box and goal tags stay with the cells rather than
    /// being re-derived from the switched positions.
    const TWO_BOX_REVERSE_SOLUTION: &str = "[rrrdd]LLLurrruLLL";

    #[test]
    fn a_reverse_game_is_judged_by_the_same_tags_as_the_forward_one() -> Result<(), Box<dyn Error>>
    {
        assert!(solves(TWO_BOX_BOARD, TWO_BOX_REVERSE_SOLUTION, None)?);

        for (boxorder, goalorder, expected) in [("1 2", "1 2", true), ("1 2", "2 1", false)] {
            let sokoban_plus = SokobanPlus::parsed(boxorder, goalorder)?;

            assert_eq!(
                solves(TWO_BOX_BOARD, TWO_BOX_REVERSE_SOLUTION, Some(&sokoban_plus))?,
                solves(TWO_BOX_BOARD, TWO_BOX_SOLUTION, Some(&sokoban_plus))?,
                "boxorder {boxorder:?}, goalorder {goalorder:?}"
            );
            assert_eq!(
                solves(TWO_BOX_BOARD, TWO_BOX_REVERSE_SOLUTION, Some(&sokoban_plus))?,
                expected,
                "boxorder {boxorder:?}, goalorder {goalorder:?}"
            );
        }

        Ok(())
    }

    // Three boxes whose solution permutes them cyclically: `BoxID(0)` at `(2, 2)` ends on
    // `GoalID(1)` at `(6, 4)`, `BoxID(1)` at `(2, 4)` on `GoalID(2)` at `(6, 6)`, and `BoxID(2)`
    // at `(2, 6)` on `GoalID(0)` at `(6, 2)`.
    //
    // Two boxes can't do this: with two of anything, a pairing and its inverse are the same
    // pairing, so `TWO_BOX_BOARD` cannot tell the two readings of reverse mode apart no matter
    // which tags it is given. Three can, and this is the smallest kind of arrangement that does -
    // the room has to be open enough for the boxes to cross each other's routes.
    #[rustfmt::skip]
    const CYCLE_BOARD: &str = concatcp!(
        "#########\n",
        "#       #\n",
        "# $   . #\n",
        "#       #\n",
        "# $   . #\n",
        "#       #\n",
        "# $   . #\n",
        "#@      #\n",
        "#########"
    );
    const CYCLE_SOLUTION: &str = "uRRRRdrUUUUllllldRRRRurDDllllluuuurDDldRRRR";
    const CYCLE_REVERSE_SOLUTION: &str = "[rrrruuu]LLLLurUUlddddrrrrrUUldLLLLurrrrrDDDDluLLLLd";

    #[test]
    fn sokoban_plus_ids_of_a_reverse_game_stay_with_the_cells() -> Result<(), Box<dyn Error>> {
        // Pin both replays first: a fixture that stops early fails every assertion below as "not
        // solved", which reads like a bug in the tag matching.
        let board = GameBoard::parsed(CYCLE_BOARD, Tessellation::Sokoban)?;
        for steps in [CYCLE_SOLUTION, CYCLE_REVERSE_SOLUTION] {
            let saved_game = SavedGame::parsed(steps, Tessellation::Sokoban)?;

            assert_eq!(replayed_steps(&saved_game, &board), Some(saved_game.steps().len()));
            assert!(is_solution(&saved_game, &board, None));
        }

        // Tags chosen so the forward game's cyclic pairing is the one `Sokoban+` demands.
        let sokoban_plus = SokobanPlus::parsed("1 2 3", "3 1 2")?;
        assert!(bool::from(sokoban_plus.validate_for(&board)));

        assert!(solves(CYCLE_BOARD, CYCLE_SOLUTION, Some(&sokoban_plus))?);

        // The discriminating assertion. Tags travel with the cells, so undoing that forward game
        // satisfies the same pairing and this is a solution. Assign the tags by re-scanning the
        // switched positions instead and the pairing comes out transposed, which this placement
        // does not satisfy - so that reading fails here while leaving the forward case above and
        // every two-box case untouched.
        assert!(solves(CYCLE_BOARD, CYCLE_REVERSE_SOLUTION, Some(&sokoban_plus))?);

        Ok(())
    }

    /// Box and goal without `Sokoban+ ID` match, so only validation can reject this one.
    #[test]
    fn when_sokoban_plus_ids_are_of_missing_pieces_it_is_not_a_solution()
    -> Result<(), Box<dyn Error>> {
        let sokoban_plus = SokobanPlus::parsed("0 0 0 1", "0 0 0 1")?;

        assert!(solves("#@$.#", "R", None)?);
        assert!(!solves("#@$.#", "R", Some(&sokoban_plus))?);

        Ok(())
    }

    mod test_pusher_after_last_push_or_pull {
        use super::*;

        fn after_last(steps: &str, tessellation: Tessellation) -> Option<Point2D> {
            let board = GameBoard::parsed(TWO_BOX_BOARD, Tessellation::Sokoban).ok()?;
            let saved_game = SavedGame::parsed(steps, tessellation).ok()?;

            pusher_after_last_push_or_pull(&saved_game, &board)
        }

        #[test]
        fn it_is_where_the_last_pull_left_the_pusher() {
            assert_eq!(
                after_last(TWO_BOX_REVERSE_SOLUTION, Tessellation::Sokoban),
                Some(Point2D::new(1, 1))
            );
        }

        #[test]
        fn steps_after_the_last_pull_do_not_move_it() {
            // Same game with the pusher walked away afterwards. Everything past the last pull is
            // irrelevant, which is the whole point of asking this instead of for the final state.
            let with_tail = concatcp!(TWO_BOX_REVERSE_SOLUTION, "dd");

            assert_eq!(
                after_last(with_tail, Tessellation::Sokoban),
                after_last(TWO_BOX_REVERSE_SOLUTION, Tessellation::Sokoban)
            );
        }

        #[test]
        fn a_game_that_moves_no_box_has_no_such_cell() {
            assert_eq!(after_last("[]", Tessellation::Sokoban), None);
            assert_eq!(after_last("dd", Tessellation::Sokoban), None);
        }

        #[test]
        fn a_game_that_does_not_replay_that_far_has_no_such_cell() {
            // Two pulls too many: the fourth walks the pusher into the left wall, so the fifth -
            // the last `PushOrPull`, and the one being asked about - is never reached.
            assert_eq!(after_last("[rrrdd]LLLLL", Tessellation::Sokoban), None);
        }

        #[test]
        fn a_game_of_another_tessellation_has_no_such_cell() {
            assert_eq!(after_last("[]LL", Tessellation::Hexoban), None);
        }
    }

    /// [`plus_ids()`] and [`GameBoard::starting_boxes_and_goals()`] implement the same rule twice,
    /// so they are pinned to each other here - neither can drift on its own.
    #[test]
    fn reverse_plus_ids_agree_with_the_boards_reversed_boxes_and_goals()
    -> Result<(), Box<dyn Error>> {
        // The second board has a `PusherOnGoal`, so `has_goal()` and `has_box()` scan different
        // numbers of cells - which is where an off-by-one in either scan would hide.
        let boards = [CYCLE_BOARD, "######\n#+ $ #\n# .$.#\n######"];
        let sokoban_plus = SokobanPlus::parsed("1 2 3", "3 1 2")?;

        for board_text in boards {
            let board = GameBoard::parsed(board_text, Tessellation::Sokoban)?;

            for plus in [None, Some(&sokoban_plus)] {
                let (starts, targets) = plus_ids(&board, plus, true).ok_or("no plus ids")?;
                let (boxes, goals) = GameBoardUtilities::starting_boxes_and_goals(
                    &board,
                    SolvingMode::Reverse,
                    plus,
                )?;

                let expected_starts: PlusIDs = boxes
                    .iter()
                    .map(|b| (Point2D::new(b.x, b.y), b.plus_id))
                    .collect();
                let expected_targets: PlusIDs = goals
                    .iter()
                    .map(|g| (Point2D::new(g.x, g.y), g.plus_id))
                    .collect();

                assert_eq!(starts, expected_starts, "{board_text}");
                assert_eq!(targets, expected_targets, "{board_text}");
            }
        }

        Ok(())
    }

    #[test]
    fn every_box_must_be_home_for_a_solution() -> Result<(), Box<dyn Error>> {
        // The top box reaches its goal, the bottom one never moves.
        let tagged = SokobanPlus::parsed("1 2", "1 2")?;

        for sokoban_plus in [None, Some(&tagged)] {
            assert!(!solves(TWO_BOX_BOARD, "RRR", sokoban_plus)?);
        }

        Ok(())
    }

    /// Two pushes of one box, in one direction, in each tessellation.
    ///
    /// The boards are built rather than parsed, because what is being tested is that the replay
    /// walks the same coordinate space the neighbor calculation does - and for `Hexoban` that is
    /// the dense internal form, not the text.
    #[test]
    fn it_replays_boards_of_every_tessellation() -> Result<(), Box<dyn Error>> {
        // Direction chars are per tessellation: `N` is `NorthEast` in all three of these, `L` is
        // `Left`.
        let expectations = [
            (Tessellation::Hexoban, "NN", Point2D::new(2, 4), Point2D::new(2, 3)),
            (Tessellation::Trioban, "LL", Point2D::new(3, 2), Point2D::new(2, 2)),
            (Tessellation::Octoban, "NN", Point2D::new(2, 4), Point2D::new(3, 3)),
        ];

        for (tessellation, steps, pusher, boxbox) in expectations {
            let mut board = GameBoard::new(6, 6, tessellation);
            board[(pusher.x, pusher.y)] = TileKind::Pusher;
            board[(boxbox.x, boxbox.y)] = TileKind::Box;

            let saved_game = SavedGame::parsed(steps, tessellation)?;

            assert_eq!(box_metrics(&saved_game, &board), Some((1, 0)));
        }

        Ok(())
    }
}
