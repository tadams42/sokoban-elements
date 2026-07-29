//! Replay of [SavedGame](crate::SavedGame) steps against a [GameBoard](crate::GameBoard).
//!
//! This exists for the sole purpose of computing the two
//! [metrics](crate::SavedGame::metrics()) that need to know *which* box each push moved:
//! `box_lines` and `box_changes`. It is deliberately not a game engine - there is no undo, no
//! public state type and no legality API. It only answers "does this step sequence play on this
//! board, and if so, which box moved when".
//!
//! Any illegality ends the replay: the caller reports `None` rather than numbers computed from a
//! board the saved game never belonged to.

use std::collections::HashMap;

use super::{SavedGame, SolvingMode, Step};
use crate::{BoardArea, Direction, GameBoard, Point2D, Size2D, Tessellation};

/// Identity of a box within a single replay.
///
/// Assigned in row-major order of starting positions. Values are meaningless outside the replay
/// that assigned them - all the metrics need is to tell two boxes apart.
type BoxId = usize;

/// Replays `saved_game` on `board`, returning `(box_lines, box_changes)`.
///
/// Returns `None` if the two don't fit together: different tessellations, or any step that can't be
/// played on `board`.
pub(super) fn box_metrics(saved_game: &SavedGame, board: &GameBoard) -> Option<(usize, usize)> {
    if saved_game.tessellation() != board.tessellation() {
        return None;
    }

    Replay::new(board, saved_game.solving_mode()).run(saved_game.steps())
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
        let mut pushers = Vec::new();
        let mut next_box_id: BoxId = 0;

        for ((x, y), tile) in board.iter() {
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
                boxes.insert(position, next_box_id);
                next_box_id += 1;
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
            box_lines: 0,
            box_changes: 0,
            last_push: None,
        }
    }

    fn run(mut self, steps: &[Step]) -> Option<(usize, usize)> {
        let mut idx: usize = 0;

        while let Some(step) = steps.get(idx) {
            match *step {
                Step::Move(direction) => {
                    self.apply_move(direction)?;
                    idx += 1;
                }
                Step::PushOrPull(direction) => {
                    self.apply_push_or_pull(direction)?;
                    idx += 1;
                }
                // Both of these are runs rather than single steps: a jump is only complete once
                // the pusher lands, and a pusher change is a path to the next pusher.
                Step::Jump(_) => idx = self.apply_jump(steps, idx)?,
                Step::PusherChange(_) => idx = self.apply_pusher_change(steps, idx)?,
            }
        }

        Some((self.box_lines, self.box_changes))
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

    /// Applies the whole run of [Step::Jump] starting at `from_idx`, returning the index of the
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

    /// Applies the whole run of [Step::PusherChange] starting at `from_idx`, returning the index of
    /// the first step after it.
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

    use super::*;
    use crate::TileKind;

    fn metrics(board: &str, steps: &str, tessellation: Tessellation) -> Option<(usize, usize)> {
        let board = GameBoard::parsed(board, tessellation).ok()?;
        let saved_game = SavedGame::parsed(steps, tessellation).ok()?;

        box_metrics(&saved_game, &board)
    }

    #[test]
    fn it_counts_a_run_of_pushes_of_the_same_box_as_a_single_box_line() {
        let board = "#######|#     #|#     #|# $$  #|# @   #|#######";

        assert_eq!(metrics(board, "UU", Tessellation::Sokoban), Some((1, 0)));
    }

    #[test]
    fn a_box_line_survives_repositioning_of_the_pusher() {
        let board = "#######|#     #|#     #|# $$  #|# @   #|#######";

        // The pusher steps down and back up between two pushes of the same box in the same
        // direction. That is one box line, even though it is two pushing sessions.
        assert_eq!(metrics(board, "UduU", Tessellation::Sokoban), Some((1, 0)));
    }

    #[test]
    fn a_different_box_starts_a_new_box_line_and_counts_as_a_box_change() {
        let board = "#######|#     #|#     #|# $$  #|# @   #|#######";

        assert_eq!(metrics(board, "UUddrU", Tessellation::Sokoban), Some((2, 1)));
    }

    #[test]
    fn a_box_change_needs_no_pause_in_pushing() {
        let board = "#######|#     #|#  $  #|# @$  #|#     #|#######";

        // Two boxes pushed back to back, within a single pushing session.
        assert_eq!(metrics(board, "RU", Tessellation::Sokoban), Some((2, 1)));
    }

    #[test]
    fn a_direction_change_starts_a_new_box_line() {
        let board = "#######|#     #|#     #|#  $  #|#  @  #|#######";

        // Push up, walk around the box and push it left: same box, two lines, no box change.
        assert_eq!(metrics(board, "UdrruulL", Tessellation::Sokoban), Some((2, 0)));
    }

    #[test]
    fn a_reverse_game_is_replayed_from_the_solved_position() {
        let board = "#######|#     #|#     #|# $.  #|#     #|# @   #|#######";

        // The box starts where the goal is, so the pull finds a box above the pusher. Without the
        // switch there is nothing to pull and the replay fails.
        assert_eq!(metrics(board, "[]urD", Tessellation::Sokoban), Some((1, 0)));
        assert_eq!(metrics(board, "urD", Tessellation::Sokoban), None);
    }

    #[test]
    fn a_pusher_change_selects_the_pusher_its_path_ends_on() {
        let board = "#######|# @ @ #|#  $  #|#     #|#######";

        assert_eq!(metrics(board, "{rr}lD", Tessellation::Sokoban), Some((1, 0)));

        // A path ending on a cell without a pusher names no pusher at all.
        assert_eq!(metrics(board, "{r}lD", Tessellation::Sokoban), None);
    }

    #[test]
    fn a_pusher_change_leaves_both_pushers_where_they_are() {
        let board = "#######|# @ @ #|#  $  #|#     #|#######";

        // Selecting the right pusher and pushing the box down works only if the left pusher is
        // still standing where it was: the `l` move would otherwise be legal from anywhere.
        assert_eq!(metrics(board, "{rr}lD", Tessellation::Sokoban), Some((1, 0)));
        assert_eq!(metrics(board, "{rr}llD", Tessellation::Sokoban), None);
    }

    #[test]
    fn a_jump_passes_through_walls_and_may_land_on_a_box() {
        let board = "#####|#@#.#|#####|# $ #|#####";

        // Reverse game, so the box starts on the goal at (3, 1) - behind the wall at (2, 1), and on
        // the only cell the pusher can reach. Walking there is not allowed, jumping is.
        assert_eq!(metrics(board, "[rr]", Tessellation::Sokoban), Some((0, 0)));
        assert_eq!(metrics(board, "[]rr", Tessellation::Sokoban), None);
    }

    #[test]
    fn steps_that_do_not_play_on_the_board_report_nothing() {
        let board = "#######|#     #|#     #|# $$  #|# @   #|#######";

        // Pushing nothing.
        assert_eq!(metrics(board, "R", Tessellation::Sokoban), None);
        // Walking into a wall.
        assert_eq!(metrics(board, "dd", Tessellation::Sokoban), None);
        // Walking into a box.
        assert_eq!(metrics(board, "ur", Tessellation::Sokoban), None);
        // Pushing a box into a box.
        assert_eq!(metrics(board, "luR", Tessellation::Sokoban), None);
    }

    #[test]
    fn an_empty_step_sequence_plays_on_any_matching_board() -> Result<(), Box<dyn Error>> {
        let board = GameBoard::parsed("#####|#@$.#|#####", Tessellation::Sokoban)?;
        let saved_game = SavedGame::from_steps(&[], Tessellation::Sokoban, None)?;

        assert_eq!(box_metrics(&saved_game, &board), Some((0, 0)));

        Ok(())
    }

    #[test]
    fn a_board_of_another_tessellation_reports_nothing() -> Result<(), Box<dyn Error>> {
        let board = GameBoard::parsed("#####|#@$.#|#####", Tessellation::Sokoban)?;
        let saved_game = SavedGame::parsed("R", Tessellation::Hexoban)?;

        assert_eq!(box_metrics(&saved_game, &board), None);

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
