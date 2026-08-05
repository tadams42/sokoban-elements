mod convert;
mod errors;
mod hexoban;
mod octoban;
mod parser;
mod replay;
mod sokoban;
mod solving_mode;
mod step;
mod trioban;

#[allow(clippy::all)]
mod grammar;

use std::ops::Index;

pub use errors::{
    SavedGameConversionError, SavedGameConversionErrorKind, SavedGameEditError,
    SavedGameSyntaxError, SavedGameSyntaxErrorKind,
};
use itertools::Itertools;
use parser::Parser;
pub use solving_mode::SolvingMode;
pub use step::Step;

use crate::{Direction, GameBoard, SokobanPlus, Tessellation};

/// Sequence of pusher steps with accompanying metadata (ie. title, author, etc..).
///
/// Besides movement direction, `SavedGame` also manages:
///
/// - forward or reverse [SolvingMode]
/// - pusher jumps (in reverse solving mode)
/// - pusher selection steps on boards with multiple pushers (`Multiban`)
///
/// A saved game is tied to the physical board it was recorded against. Mirroring, rotating,
/// resizing, or trimming that board can invalidate movement directions and piece positions; the
/// mismatch is not detected automatically. Finish editing the board before recording saved games.
/// See [GameBoard editing](crate::GameBoard#editing-game-boards).
///
/// # Usage
///
/// ```rust
/// # use sokoban_elements::*;
/// #
/// # fn main() -> Result<(), SavedGameSyntaxError> {
/// let saved_game = SavedGame::parsed("llRRddsssSSSnNN", Tessellation::Hexoban)?;
/// let saved_game = SavedGame::parsed("nlLNrr", Tessellation::Trioban)?;
///
/// assert_eq!(saved_game[3].direction(), Direction::NorthEast);
/// assert_eq!(saved_game[3], Step::PushOrPull(Direction::NorthEast));
/// # Ok(())
/// # }
/// ```
///
/// # Editing
///
/// `SavedGame` is not editable in a sense where `Step`s can be added, removed, inserted
/// or modified. This is by design. This struct is meant for archival purposes, as an
/// input of Sokoban data writers and as output of Sokoban data readers. Game engines
/// and solvers will need to use their own structures to track movement history. At the
/// end of solving session, they may use `SavedGame` to record progress of that session.
///
/// # Solution metrics
///
/// [metrics()](crate::SavedGame::metrics()) computes the whole standard set: moves, pushes and
/// jumps, plus the four "minor" metrics - box lines, box changes, pushing sessions and pusher
/// (player) lines.
///
/// Pushing sessions and pusher lines follow from the step sequence alone. Box lines and box changes
/// do not: both need to know *which* box each push moved, and no saved game text format encodes box
/// identity. They are computed by replaying the steps against a [GameBoard], which is why
/// [metrics()](crate::SavedGame::metrics()) takes one, and why those two are
/// [Option](std::option::Option) - a game and a board that don't fit together yield
/// [None](std::option::Option::None) rather than an error.
///
/// That replay is a private one, and stays that way. It is not a game engine: nothing here plays,
/// validates or edits a game. Game engines and solvers will keep their own board state, and are
/// expected to compute these metrics as they go rather than replay a [SavedGame] to get them.
///
/// # Solutions
///
/// The same replay answers two more questions about a [SavedGame] paired with a [GameBoard]:
/// [is_solution()](crate::SavedGame::is_solution()) - optionally under `Sokoban+` rules - and
/// [is_replayable()](crate::SavedGame::is_replayable()), which reports how far the steps get.
/// Neither reports an error: a game and a board that have nothing to do with each other are simply
/// not a solution, and replay nothing.
///
/// It also answers one question with a game rather than a fact:
/// [converted_to_forward()](crate::SavedGame::converted_to_forward()) turns a
/// [SolvingMode::Reverse] solution into the [SolvingMode::Forward] one it mirrors. That one *is*
/// fallible, and is the only method here that takes note of a rule of the solving mode rather than
/// of geometry alone - see its docs, and
/// `doc/dev-notes/converting-reverse-solutions.md` for why the limits are where they are.
///
/// # Serde
///
/// With the `serde` feature, `SavedGame` is a map whose steps are the same text a `.sok` file would
/// carry:
///
/// ```json
/// {
///   "tessellation": "Sokoban",
///   "moves": "[]LuR",
///   "title": "",
///   "solved_by": "",
///   "notes": "",
///   "current_move_idx": 0
/// }
/// ```
///
/// There is deliberately no `solving_mode` field. [SolvingMode::Reverse] is always encoded in the
/// text itself as a leading jump section (`[]` when the game does not open with a jump), so the
/// moves are the single source of truth and no document can declare a mode contradicting its own
/// steps. A `solving_mode` key is rejected rather than silently ignored, as are all other unknown
/// fields.
///
/// Everything except `tessellation` and `moves` may be omitted. `current_move_idx` is special: the
/// parser reads it from a `*` marker inside the moves text, so omitting the field keeps whatever
/// the text says, while providing it overrides that. An empty `moves` string is the empty
/// [SolvingMode::Forward] game (an empty reverse game prints as `"[]"`).
///
/// ```rust
/// use sokoban_elements::*;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # #[cfg(feature = "serde")] {
/// let saved_game = SavedGame::parsed("lurd", Tessellation::Sokoban)?;
///
/// let json = serde_json::to_string(&saved_game)?;
/// assert_eq!(serde_json::from_str::<SavedGame>(&json)?, saved_game);
/// # }
/// #     Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct SavedGame {
    solving_mode: SolvingMode,
    steps:        Vec<Step>,
    tessellation: Tessellation,

    pub title:     String,
    pub solved_by: String,
    pub notes:     String,

    /// Index of currently played move from [steps()](Self::steps()).
    ///
    /// This can be found in some sokoban file formats so [SavedGame] has a place for it. On the
    /// other hand, [SavedGame] doesn't use it in any way, so it doesn't validate it against
    /// [steps()](SavedGame::steps()) either. [SavedGame] clients are advised to maintain and
    /// validate this value themselves.
    pub current_move_idx: usize,
}

/// Tests if `input` contains only characters that are valid in saved game strings.
///
/// This method doesn't test if `input` is a valid saved game. The only way to do that is
/// to actually [parse](SavedGame::parsed()) it.
pub(crate) fn is_saved_game_line(line: &str) -> bool {
    !line
        .chars()
        .all(|c| c.is_whitespace() || c.is_ascii_digit())
        && line.chars().all(|c| {
            c.is_ascii_digit()
                || c.is_whitespace()
                || Parser::is_move_char(c)
                || Parser::is_push_char(c)
                || Parser::is_saved_game_marker(c)
                || (c == Parser::RLE_EOL)
                || (c == Parser::RLE_GROUP_START)
                || (c == Parser::RLE_GROUP_END)
        })
}

/// Metrics for [SavedGame].
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct SavedGameMetrics {
    /// Total number of [Step::Move] steps in this [SavedGame].
    pub moves_count:  usize,
    /// Total number of [Step::PushOrPull] steps in this [SavedGame].
    pub pushes_count: usize,
    /// Total number of [Step::Jump] sequences.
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
    /// [None] when [metrics()](SavedGame::metrics()) was given no board, or a board this
    /// [SavedGame] can't be played on.
    pub box_lines: Option<usize>,

    /// Number of times pushing switched from one box to another.
    ///
    /// The first push is not a switch. Coming back to a box that was pushed before counts, since
    /// pushing switched away from it in between.
    ///
    /// [None] when [metrics()](SavedGame::metrics()) was given no board, or a board this
    /// [SavedGame] can't be played on.
    pub box_changes: Option<usize>,

    /// Number of runs of consecutive [Step::PushOrPull] steps.
    ///
    /// Any other kind of step ends a pushing session.
    pub pushing_sessions: usize,

    /// Number of runs of [Step::Move] and [Step::PushOrPull] steps sharing a single direction.
    ///
    /// A change of direction ends a pusher line, and so does a [Step::Jump] or a
    /// [Step::PusherChange] - neither of which is a pusher line of its own.
    pub pusher_lines: usize,
}

impl SavedGame {
    /// Constructs SavedGame from parsed string of moves in context of
    /// [Tessellation](crate::Tessellation).
    ///
    /// # Examples
    ///
    /// ```
    /// # use sokoban_elements::*;
    /// #
    /// # fn main() -> Result<(), SavedGameSyntaxError> {
    /// let saved_game: SavedGame = SavedGame::parsed("lurdLurd", Tessellation::Sokoban)?;
    /// #     Ok(())
    /// # }
    /// ```
    ///
    /// # Grammar
    ///
    /// Save game strings use following characters:
    ///
    /// |                     | char                                   |
    /// | ------------------- | -------------------------------------- |
    /// | Move pusher         | 'l', 'u', 'r', 'd', 'w', 'e', 'n', 's' |
    /// | Push/pull box       | 'L', 'U', 'R', 'D', 'W', 'E', 'N', 'S' |
    /// | Begin jump          | '['                                    |
    /// | End jump            | ']'                                    |
    /// | Begin pusher change | '{'                                    |
    /// | End pusher change   | '{'                                    |
    /// | Current position    | '*'                                    |
    ///
    /// Mapping between characters and movement direction depends on
    /// [Tessellation](crate::Tessellation) context and is not the same in every
    /// [Tessellation](crate::Tessellation). Also, not all [Tessellation](crate::Tessellation)s use
    /// all movement characters, so this method may return error if it finds legal movement
    /// character but in wrong game tessellation context. Ie.
    /// [Sokoban](crate::Tessellation::Sokoban) will return error for character `'W'`.
    ///
    /// Savegame strings mostly follow [SokobanYASC](https://sourceforge.net/projects/sokobanyasc/)
    /// specification:
    ///
    /// ```sok_file_format
    /// ::::::::::::::::::::::::::: Moves ::::::::::::::::::::::::::
    /// ::                                                        ::
    /// :: Remarks:                                               ::
    /// ::                                                        ::
    /// ::   Moves may be run-length encoded, e.g., "3r4U" means  ::
    /// ::   "rrrUUUU", and "2(3(dr)R)" means "drdrdrRdrdrdrR".   ::
    /// ::   Each line must, however, have at least one proper    ::
    /// ::   non-digit character. Spaces between moves are        ::
    /// ::   allowed.                                             ::
    /// ::                                                        ::
    /// ::   Jumps and pulls: Only in reverse mode saved games    ::
    /// ::   and solutions.                                       ::
    /// ::                                                        ::
    /// ::   Reverse mode saved games and solutions must begin    ::
    /// ::   with a jump, even if it is empty. An example:        ::
    /// ::   "[]U[rr]d".                                          ::
    /// ::                                                        ::
    /// ::   Pusher changes: Only in puzzles with multiple        ::
    /// ::   pushers, e.g., Multiban. Moves inside the braces     ::
    /// ::   depict the relative movement to get from the         ::
    /// ::   currently active pusher to the next active pusher.   ::
    /// ::   At game start, a "{...}" sequence activates the      ::
    /// ::   pusher relative to the top-left pusher. An example:  ::
    /// ::   "{rddd}Urr{uul}uLU". If the top-left pusher is the   ::
    /// ::   first active pusher, then the empty "{}" can be      ::
    /// ::   omitted.                                             ::
    /// ::                                                        ::
    /// ::   The current position is optional and defaults to the ::
    /// ::   position after the last move.                        ::
    /// ::                                                        ::
    /// ::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
    /// ```
    ///
    /// - [Moves grammar](../static.files/sokoban-elements/img/saved_game_text_grammar.svg)
    /// - [RLE grammar](../static.files/sokoban-elements/img/rle_grammar.svg)
    pub fn parsed(data: &str, tessellation: Tessellation) -> Result<Self, SavedGameSyntaxError> {
        let (steps, is_reverse, current_idx) = Parser::parse(data, tessellation)?;

        Ok(Self {
            steps,
            tessellation,
            solving_mode: if is_reverse {
                SolvingMode::Reverse
            } else {
                SolvingMode::Forward
            },
            current_move_idx: current_idx,
            title: String::new(),
            solved_by: String::new(),
            notes: String::new(),
        })
    }

    /// Constructs new [SavedGame] from sequence of [Step], validating each of them in context of
    /// given game tessellation.
    ///
    /// - if `data` contains [Step::Jump], marks created [SavedGame] as [SolvingMode::Reverse]
    /// - if `data` doesn't contain [Step::Jump] uses value of `solving_mode` argument
    ///
    /// # Examples
    ///
    /// ```
    /// use sokoban_elements::*;
    /// # use std::vec;
    ///
    /// # fn main() -> Result<(), SavedGameEditError> {
    /// let moves = vec![
    ///     Step::Move(Direction::Down),
    ///     Step::PushOrPull(Direction::Down),
    ///     Step::PushOrPull(Direction::Down),
    ///     Step::Jump(Direction::Down),
    ///     Step::Jump(Direction::Down),
    ///     Step::Move(Direction::Down),
    /// ];
    ///
    /// let saved_game: SavedGame =
    ///     SavedGame::from_steps(&moves, Tessellation::Sokoban, Some(SolvingMode::Forward))?;
    ///
    /// assert_eq!(saved_game.solving_mode(), SolvingMode::Reverse);
    /// #     Ok(())
    /// # }
    /// ```
    pub fn from_steps(
        data: &[Step], tessellation: Tessellation, solving_mode: Option<SolvingMode>,
    ) -> Result<Self, SavedGameEditError> {
        let mut is_reverse = false;

        for (idx, step) in data.iter().enumerate() {
            if matches!(step, Step::Jump(_)) {
                is_reverse = true;
            }

            if !tessellation.known_directions().contains(&step.direction()) {
                return Err(SavedGameEditError::InvalidStepDirection {
                    input: *step,
                    tessellation,
                    position: idx,
                });
            }
        }

        Ok(Self {
            steps: data.to_vec(),
            tessellation,
            solving_mode: if is_reverse {
                SolvingMode::Reverse
            } else {
                solving_mode.unwrap_or_default()
            },
            current_move_idx: 0,
            title: String::new(),
            solved_by: String::new(),
            notes: String::new(),
        })
    }

    /// Serializes [steps()](SavedGame::steps()) into saved game string.
    pub fn printed_steps(&self) -> String {
        Parser::print(&self.steps, self.tessellation, self.solving_mode)
    }

    pub fn solving_mode(&self) -> SolvingMode { self.solving_mode }

    pub fn tessellation(&self) -> Tessellation { self.tessellation }

    pub fn steps(&self) -> &[Step] { &self.steps }

    /// Total number of steps in this [SavedGame].
    pub fn len(&self) -> usize { self.steps.len() }

    pub fn is_empty(&self) -> bool { self.steps.is_empty() }

    /// Solution metrics for this [SavedGame].
    ///
    /// `board` is the board this game was played on, and is needed only for
    /// [box_lines](SavedGameMetrics::box_lines) and [box_changes](SavedGameMetrics::box_changes):
    /// which box a push moved follows from the board, not from the steps. Pass [None] when those
    /// two are not wanted - the other four metrics are unaffected.
    ///
    /// A board this game can't be played on is not an error: the two box metrics come back as
    /// [None]. That covers a board of another [Tessellation], a board whose boxes and pushers stand
    /// somewhere else, and a board from a different puzzle entirely.
    ///
    /// A [SolvingMode::Reverse] game is replayed from the solved position, with box and goal
    /// positions switched, so `board` is the puzzle's board in both solving modes.
    ///
    /// # Examples
    ///
    /// ```rust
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
    /// let metrics = saved_game.metrics(Some(&board));
    ///
    /// assert_eq!(metrics.moves_count, 3);
    /// assert_eq!(metrics.pushes_count, 3);
    /// assert_eq!(metrics.box_lines, Some(2));
    /// assert_eq!(metrics.box_changes, Some(1));
    /// assert_eq!(metrics.pushing_sessions, 2);
    /// assert_eq!(metrics.pusher_lines, 4);
    ///
    /// // Without a board, the two box metrics are unknown.
    /// assert_eq!(saved_game.metrics(None).box_lines, None);
    /// #     Ok(())
    /// # }
    /// ```
    pub fn metrics(&self, board: Option<&GameBoard>) -> SavedGameMetrics {
        let (box_lines, box_changes) =
            match board.and_then(|board| replay::box_metrics(self, board)) {
                Some((box_lines, box_changes)) => (Some(box_lines), Some(box_changes)),
                None => (None, None),
            };

        SavedGameMetrics {
            moves_count: self
                .steps
                .iter()
                .filter(|s| matches!(s, Step::Move(_)))
                .count(),
            pushes_count: self
                .steps
                .iter()
                .filter(|s| matches!(s, Step::PushOrPull(_)))
                .count(),
            jumps_count: self
                .steps
                .iter()
                .chunk_by(|step| matches!(**step, Step::Jump(_)))
                .into_iter()
                .filter(|(key, _group)| *key)
                .count(),

            box_lines,
            box_changes,

            pushing_sessions: self
                .steps
                .iter()
                .chunk_by(|step| matches!(**step, Step::PushOrPull(_)))
                .into_iter()
                .filter(|(key, _group)| *key)
                .count(),
            pusher_lines: self
                .steps
                .iter()
                .chunk_by(|step| Self::pusher_line_key(**step))
                .into_iter()
                .filter(|(key, _group)| key.is_some())
                .count(),
        }
    }

    /// Tests if replaying `self` on `to` ends in a solved position.
    ///
    /// `to` is the puzzle's board, in either [SolvingMode] - a [SolvingMode::Reverse] game is
    /// replayed from the solved position, with box and goal positions switched, and is solved when
    /// every box is back where the puzzle's boxes started.
    ///
    /// `sokoban_plus` enables `Sokoban+` rules, under which a box may only be paired with a goal
    /// carrying the same [PlusID](crate::PlusID) - and a box without one only with a goal without
    /// one. Pass [None] for classic rules. For a whole [Puzzle](crate::Puzzle) that is
    /// `puzzle.sokoban_plus.as_ref()`.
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
    /// [SokobanPlus](crate::SokobanPlus), re-derives every ID from the new scan order - which is
    /// exactly it.
    ///
    /// # This asks about boxes, not about the rules of the mode
    ///
    /// The question is geometry and occupancy only: replay the steps, and see whether every box
    /// ends on a target cell. Rules of [SolvingMode::Reverse] that no part of this crate
    /// enforces - jumping only before the first pull, say - are not checked here, exactly as
    /// [is_replayable()](SavedGame::is_replayable()) documents for itself. A game breaking one of
    /// them can be a solution.
    ///
    /// That is deliberate: this crate describes saved games faithfully, including ones written by
    /// tools that allow what it would not, and a file has to round trip unchanged. The consequence
    /// is worth knowing, though, because it looks like an inconsistency and is not: a game can
    /// be a solution here and still be rejected by
    /// [converted_to_forward()](SavedGame::converted_to_forward()), which is the one place in the
    /// crate that notices the jump rule. Its docs explain why, and
    /// `doc/dev-notes/converting-reverse-solutions.md` covers the whole argument.
    ///
    /// Nothing here is an error. `false` is the answer for a game that isn't a solution, for a game
    /// that can't even be [replayed](SavedGame::is_replayable()) on `to`, and for a `to` that is
    /// not a playable puzzle in the first place - see
    /// [GameBoard::is_playable()](crate::GameBoard::is_playable()) and, with `Sokoban+` rules,
    /// [SokobanPlus::is_playable()](crate::SokobanPlus::is_playable()). Without that requirement a
    /// board with no boxes would report itself solved by any game at all.
    ///
    /// # Examples
    ///
    /// ```rust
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
    /// assert!(SavedGame::parsed("R", Tessellation::Sokoban)?.is_solution(&board, None));
    /// assert!(!SavedGame::parsed("r", Tessellation::Sokoban)?.is_solution(&board, None));
    ///
    /// // The same puzzle solved backwards: the box starts on the goal and is pulled back.
    /// assert!(SavedGame::parsed("[]rL", Tessellation::Sokoban)?.is_solution(&board, None));
    /// #     Ok(())
    /// # }
    /// ```
    pub fn is_solution(&self, to: &GameBoard, sokoban_plus: Option<&SokobanPlus>) -> bool {
        replay::is_solution(self, to, sokoban_plus)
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
    /// - This is about geometry and occupancy only. [SolvingMode::Reverse] rules that no part of
    ///   this crate enforces - jumping only before the first pull, say - are not checked here
    ///   either, so a game breaking one of them can still be replayable, and can still be a
    ///   [solution](SavedGame::is_solution()). The one method that does notice such a rule is
    ///   [converted_to_forward()](SavedGame::converted_to_forward()), because inverting a game is
    ///   what the rule exists to make possible; it reports the violation rather than enforcing it
    ///   here. See `doc/dev-notes/converting-reverse-solutions.md`.
    ///
    /// A board of another [Tessellation] replays nothing: `(false, 0)`.
    ///
    /// # Examples
    ///
    /// ```rust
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
    /// assert_eq!(saved_game.is_replayable(&board), (true, 6));
    ///
    /// // A third push would drive the box into the wall, so two steps replay.
    /// let saved_game = SavedGame::parsed("UUU", Tessellation::Sokoban)?;
    /// assert_eq!(saved_game.is_replayable(&board), (false, 2));
    /// #     Ok(())
    /// # }
    /// ```
    pub fn is_replayable(&self, on: &GameBoard) -> (bool, usize) {
        match replay::replayed_steps(self, on) {
            Some(replayed) => (replayed == self.steps.len(), replayed),
            // Not `unwrap_or(0)`: a game with no steps replays all zero of them, but not on a board
            // it has nothing to do with.
            None => (false, 0),
        }
    }

    /// This solution of `board`, expressed as a [SolvingMode::Forward] game.
    ///
    /// A [SolvingMode::Reverse] game is played backwards: every pull becomes a push in the opposite
    /// direction, every move a move in the opposite direction, and the sequence runs the other way.
    /// A game that already is `Forward` is returned unchanged, so this is idempotent.
    ///
    /// `sokoban_plus` is passed straight through to [is_solution()](SavedGame::is_solution()), both
    /// to check the input and to check the result.
    ///
    /// # `self` has to be a solution
    ///
    /// Not a stylistic requirement: a reverse game's *final* box placement is the forward game's
    /// *starting* one, so only a solution ends where `board` says a forward game begins. A partial
    /// reverse game has no forward expression at all, and comes back as
    /// [NotASolution](SavedGameConversionErrorKind::NotASolution).
    ///
    /// # What is preserved, and what is not
    ///
    /// [pushes_count](SavedGameMetrics::pushes_count), [box_lines](SavedGameMetrics::box_lines) and
    /// [box_changes](SavedGameMetrics::box_changes) come out unchanged - the pushes are the same
    /// ones in the same order, and both box metrics count changes between neighboring pushes, which
    /// mirroring the sequence leaves alone.
    ///
    /// [moves_count](SavedGameMetrics::moves_count) and
    /// [pusher_lines](SavedGameMetrics::pusher_lines) are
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
    /// Beyond [NotASolution](SavedGameConversionErrorKind::NotASolution), three limits are worth
    /// knowing before reaching for this:
    ///
    /// - [MultiplePushers](SavedGameConversionErrorKind::MultiplePushers) - implemented for boards
    ///   with a single pusher only.
    /// - [JumpInsideSolution](SavedGameConversionErrorKind::JumpInsideSolution) - a jump has no
    ///   forward counterpart. [SolvingMode::Reverse] allows jumping only before the first pull, and
    ///   such games convert fine, so this only rejects a game that broke that rule. See below.
    /// - [PusherCannotReach](SavedGameConversionErrorKind::PusherCannotReach) - reverse solving
    ///   lets the pusher begin anywhere by jumping to it, so not every reverse solution has a
    ///   forward counterpart to be found.
    ///
    /// # A solution this cannot convert
    ///
    /// [is_solution()](SavedGame::is_solution()) can answer `true` for a game this method rejects
    /// with [JumpInsideSolution](SavedGameConversionErrorKind::JumpInsideSolution). That is not an
    /// inconsistency between the two, it is the difference between what each of them asks.
    ///
    /// `is_solution()` asks about geometry and occupancy: replay the steps, and see whether every
    /// box ends up home. It does not adjudicate the rules of the solving mode, and neither does
    /// [is_replayable()](SavedGame::is_replayable()) - the crate parses and describes saved games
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
    /// assert!(reverse.is_solution(&board, None));
    ///
    /// let forward = reverse.converted_to_forward(&board, None)?;
    ///
    /// assert_eq!(forward.solving_mode(), SolvingMode::Forward);
    /// assert!(forward.is_solution(&board, None));
    ///
    /// // The two pulls become two pushes the other way. The jump is gone: a forward game starts
    /// // where `board` puts the pusher, so it walks from there to where the pushing begins.
    /// assert_eq!(forward.printed_steps(), "lluRR");
    ///
    /// // Pushes are the same ones in the same order; the walking is not.
    /// assert_eq!(forward.metrics(None).pushes_count, reverse.metrics(None).pushes_count);
    ///
    /// // Already forward, so nothing to do.
    /// assert_eq!(forward.converted_to_forward(&board, None)?, forward);
    /// #     Ok(())
    /// # }
    /// ```
    pub fn converted_to_forward(
        &self, board: &GameBoard, sokoban_plus: Option<&SokobanPlus>,
    ) -> Result<SavedGame, SavedGameConversionError> {
        convert::to_forward(self, board, sokoban_plus)
    }

    /// Groups consecutive steps into pusher lines.
    ///
    /// Steps that move the pusher one cell key on their direction, so a run of them shares a key.
    /// Jumps and pusher changes key on [None], which both keeps them out of the count and stops a
    /// line from continuing across them.
    fn pusher_line_key(step: Step) -> Option<Direction> {
        match step {
            Step::Move(direction) | Step::PushOrPull(direction) => Some(direction),
            Step::Jump(_) | Step::PusherChange(_) => None,
        }
    }
}

impl Index<usize> for SavedGame {
    type Output = Step;

    fn index(&self, index: usize) -> &Self::Output { &self.steps[index] }
}

#[cfg(feature = "serde")]
mod serde_impl {
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{SavedGame, SolvingMode};
    use crate::Tessellation;

    /// Wire format of [SavedGame]: the printed steps plus the metadata that text can't carry.
    #[derive(Serialize, Deserialize)]
    #[serde(rename = "SavedGame", deny_unknown_fields)]
    struct SavedGameRepr {
        tessellation: Tessellation,
        moves:        String,

        #[serde(default)]
        title: String,

        #[serde(default)]
        solved_by: String,

        #[serde(default)]
        notes: String,

        /// `Option` so that an absent field leaves the index the moves text declared with `*`
        /// intact. Serializing always writes `Some`.
        #[serde(default)]
        current_move_idx: Option<usize>,
    }

    impl Serialize for SavedGame {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            SavedGameRepr {
                tessellation:     self.tessellation,
                moves:            self.printed_steps(),
                title:            self.title.clone(),
                solved_by:        self.solved_by.clone(),
                notes:            self.notes.clone(),
                current_move_idx: Some(self.current_move_idx),
            }
            .serialize(serializer)
        }
    }

    impl<'de> Deserialize<'de> for SavedGame {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let repr = SavedGameRepr::deserialize(deserializer)?;

            let mut retv = if repr.moves.trim().is_empty() {
                // The printer emits "" only for a forward game with no steps, and the saved game
                // grammar requires at least one section, so `parsed("")` would fail. An empty
                // reverse game prints as "[]" and parses normally, so the two stay distinct.
                SavedGame::from_steps(&[], repr.tessellation, Some(SolvingMode::Forward))
                    .map_err(D::Error::custom)?
            } else {
                // Parsing validates every step against the tessellation and recovers the solving
                // mode from the leading jump section.
                SavedGame::parsed(&repr.moves, repr.tessellation).map_err(D::Error::custom)?
            };

            retv.title = repr.title;
            retv.solved_by = repr.solved_by;
            retv.notes = repr.notes;
            if let Some(current_move_idx) = repr.current_move_idx {
                retv.current_move_idx = current_move_idx;
            }

            Ok(retv)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction, Tessellation};

    #[test]
    fn it_can_be_constructed_from_char_data() -> Result<(), SavedGameSyntaxError> {
        let saved_game: SavedGame = SavedGame::parsed("lurdLURD", Tessellation::Sokoban)?;
        assert_eq!(saved_game.len(), 8);

        let metrics = saved_game.metrics(None);

        assert_eq!(metrics.moves_count, 4);
        assert_eq!(metrics.pushes_count, 4);
        assert_eq!(metrics.jumps_count, 0);

        Ok(())
    }

    #[test]
    fn it_correctly_recognizes_reverse_mode_saved_games_in_char_data()
    -> Result<(), SavedGameSyntaxError> {
        let saved_game: SavedGame = SavedGame::parsed("lurdLURD", Tessellation::Sokoban)?;
        assert_eq!(saved_game.solving_mode(), SolvingMode::Forward);

        let saved_game: SavedGame = SavedGame::parsed("[]", Tessellation::Sokoban)?;
        assert_eq!(saved_game.solving_mode(), SolvingMode::Reverse);
        assert_eq!(saved_game.metrics(None).jumps_count, 0);

        let saved_game: SavedGame = SavedGame::parsed("lurd[]", Tessellation::Sokoban)?;
        assert_eq!(saved_game.solving_mode(), SolvingMode::Reverse);
        assert_eq!(saved_game.metrics(None).jumps_count, 0);

        let saved_game: SavedGame = SavedGame::parsed("l[u]rd[]", Tessellation::Sokoban)?;
        assert_eq!(saved_game.solving_mode(), SolvingMode::Reverse);
        assert_eq!(saved_game.metrics(None).jumps_count, 1);

        Ok(())
    }

    #[test]
    fn it_correctly_counts_jumps() -> Result<(), SavedGameSyntaxError> {
        let saved_game: SavedGame = SavedGame::parsed("[lurd]", Tessellation::Sokoban)?;
        assert_eq!(saved_game.metrics(None).jumps_count, 1);

        let saved_game: SavedGame = SavedGame::parsed("[][lurd]", Tessellation::Sokoban)?;
        assert_eq!(saved_game.metrics(None).jumps_count, 1);

        let saved_game: SavedGame = SavedGame::parsed("[lurd][lurd]", Tessellation::Sokoban)?;
        assert_eq!(saved_game.metrics(None).jumps_count, 1);

        let saved_game: SavedGame = SavedGame::parsed("[lurd]l[lurd]", Tessellation::Sokoban)?;
        assert_eq!(saved_game.metrics(None).jumps_count, 2);

        Ok(())
    }

    #[test]
    fn it_can_be_constructed_from_steps() -> Result<(), SavedGameEditError> {
        let moves = vec![
            Step::PushOrPull(Direction::Left),
            Step::Move(Direction::Up),
            Step::PushOrPull(Direction::Right),
            Step::Jump(Direction::Down),
        ];

        let saved_game: SavedGame = SavedGame::from_steps(&moves, Tessellation::Sokoban, None)?;
        let metrics = saved_game.metrics(None);

        assert_eq!(metrics.moves_count, 1);
        assert_eq!(metrics.pushes_count, 2);
        assert_eq!(metrics.jumps_count, 1);

        Ok(())
    }

    #[test]
    fn when_constructed_from_steps_may_use_default_solving_mode() -> Result<(), SavedGameEditError>
    {
        let moves = vec![
            Step::PushOrPull(Direction::Left),
            Step::Move(Direction::Up),
            Step::PushOrPull(Direction::Right),
        ];

        let saved_game: SavedGame = SavedGame::from_steps(&moves, Tessellation::Sokoban, None)?;
        assert_eq!(saved_game.solving_mode, SolvingMode::Forward);

        Ok(())
    }

    #[test]
    fn when_constructed_from_steps_may_use_solving_mode_argument() -> Result<(), SavedGameEditError>
    {
        let moves = vec![
            Step::PushOrPull(Direction::Left),
            Step::Move(Direction::Up),
            Step::PushOrPull(Direction::Right),
        ];

        let saved_game: SavedGame =
            SavedGame::from_steps(&moves, Tessellation::Sokoban, Some(SolvingMode::Reverse))?;
        assert_eq!(saved_game.solving_mode, SolvingMode::Reverse);

        Ok(())
    }

    #[test]
    fn when_constructed_from_steps_may_ignore_solving_mode_argument()
    -> Result<(), SavedGameEditError> {
        let moves = vec![
            Step::PushOrPull(Direction::Left),
            Step::Move(Direction::Up),
            Step::PushOrPull(Direction::Right),
            Step::Jump(Direction::Right),
        ];

        let saved_game: SavedGame =
            SavedGame::from_steps(&moves, Tessellation::Sokoban, Some(SolvingMode::Forward))?;
        assert_eq!(saved_game.solving_mode, SolvingMode::Reverse);

        Ok(())
    }

    #[test]
    fn it_can_convert_steps_to_string() -> Result<(), SavedGameSyntaxError> {
        let saved_game: SavedGame = SavedGame::parsed("lurdllurd", Tessellation::Sokoban)?;
        let converted = saved_game.printed_steps();
        assert_eq!(converted, "lurdllurd");

        let saved_game: SavedGame = SavedGame::parsed("lur{dllu}rd", Tessellation::Sokoban)?;
        let converted = saved_game.printed_steps();
        assert_eq!(converted, "lur{dllu}rd");

        let saved_game: SavedGame = SavedGame::parsed("lur[dllu]rd", Tessellation::Sokoban)?;
        let converted = saved_game.printed_steps();
        assert_eq!(converted, "[]lur[dllu]rd");

        Ok(())
    }

    #[test]
    fn when_converting_steps_to_string_ensures_start_jump_for_reverse_mode_saved_games()
    -> Result<(), SavedGameEditError> {
        let moves = vec![
            Step::PushOrPull(Direction::Left),
            Step::Move(Direction::Up),
            Step::PushOrPull(Direction::Right),
        ];
        let saved_game: SavedGame =
            SavedGame::from_steps(&moves, Tessellation::Sokoban, Some(SolvingMode::Reverse))?;
        let converted = saved_game.printed_steps();
        assert_eq!(converted, "[]LuR");

        let moves = vec![
            Step::Jump(Direction::Left),
            Step::PushOrPull(Direction::Left),
            Step::Move(Direction::Up),
            Step::PushOrPull(Direction::Right),
        ];
        let saved_game: SavedGame =
            SavedGame::from_steps(&moves, Tessellation::Sokoban, Some(SolvingMode::Reverse))?;
        let converted = saved_game.printed_steps();
        assert_eq!(converted, "[l]LuR");

        Ok(())
    }

    #[test]
    fn it_counts_pushing_sessions_and_pusher_lines_without_a_board()
    -> Result<(), SavedGameSyntaxError> {
        let metrics = SavedGame::parsed("UUddrU", Tessellation::Sokoban)?.metrics(None);

        assert_eq!(metrics.pushing_sessions, 2);
        assert_eq!(metrics.pusher_lines, 4);
        assert_eq!(metrics.box_lines, None);
        assert_eq!(metrics.box_changes, None);

        // Pushes of two different boxes with no walking in between are a single pushing session,
        // and one pusher line per direction.
        let metrics = SavedGame::parsed("RU", Tessellation::Sokoban)?.metrics(None);

        assert_eq!(metrics.pushing_sessions, 1);
        assert_eq!(metrics.pusher_lines, 2);

        Ok(())
    }

    #[test]
    fn jumps_and_pusher_changes_are_not_pusher_lines() -> Result<(), SavedGameSyntaxError> {
        // Two pusher lines, not one: the jump in between breaks the line, and is none itself.
        let metrics = SavedGame::parsed("u[ll]u", Tessellation::Sokoban)?.metrics(None);

        assert_eq!(metrics.pusher_lines, 2);
        assert_eq!(metrics.pushing_sessions, 0);

        let metrics = SavedGame::parsed("{rr}lD", Tessellation::Sokoban)?.metrics(None);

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
        let metrics = SavedGame::parsed("RU", Tessellation::Sokoban)?.metrics(Some(&board));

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
        let metrics = saved_game.metrics(Some(&board));

        assert_eq!(metrics.box_lines, None);
        assert_eq!(metrics.box_changes, None);

        // A board of another tessellation.
        let board = GameBoard::new(5, 5, Tessellation::Hexoban);
        let metrics = saved_game.metrics(Some(&board));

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
            let metrics = SavedGame::parsed(steps, Tessellation::Sokoban)?.metrics(Some(&board));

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
        assert_eq!(saved_game.is_replayable(&board), (true, 6));

        // A third push would drive the box into the wall, so the first two steps are all that
        // replay.
        let saved_game = SavedGame::parsed("UUU", Tessellation::Sokoban)?;
        assert_eq!(saved_game.is_replayable(&board), (false, 2));

        // Nothing to push to the right, so not even the first step replays.
        let saved_game = SavedGame::parsed("R", Tessellation::Sokoban)?;
        assert_eq!(saved_game.is_replayable(&board), (false, 0));

        // A game with no steps replays all zero of them.
        let saved_game = SavedGame::from_steps(&[], Tessellation::Sokoban, None)?;
        assert_eq!(saved_game.is_replayable(&board), (true, 0));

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
        assert_eq!(saved_game.is_replayable(&board), (false, 1));

        Ok(())
    }

    #[test]
    fn a_board_of_another_tessellation_replays_nothing() -> Result<(), Box<dyn std::error::Error>> {
        let board = GameBoard::new(6, 6, Tessellation::Hexoban);

        let saved_game = SavedGame::parsed("UUddrU", Tessellation::Sokoban)?;
        assert_eq!(saved_game.is_replayable(&board), (false, 0));

        // Not `(true, 0)`: a game with no steps still has nothing to do with this board.
        let saved_game = SavedGame::from_steps(&[], Tessellation::Sokoban, None)?;
        assert_eq!(saved_game.is_replayable(&board), (false, 0));

        Ok(())
    }

    #[cfg(feature = "serde")]
    mod serde {
        use std::error::Error;

        use super::*;

        fn round_tripped(saved_game: &SavedGame) -> Result<SavedGame, Box<dyn Error>> {
            let json = serde_json::to_string(saved_game)?;

            Ok(serde_json::from_str::<SavedGame>(&json)?)
        }

        #[test]
        fn it_round_trips_through_json() -> Result<(), Box<dyn Error>> {
            let cases = [
                (Tessellation::Sokoban, "lurdLURD"),
                (Tessellation::Hexoban, "llRRddsssSSSnNN"),
                (Tessellation::Trioban, "nlLNrr"),
                (Tessellation::Octoban, "lurdLURD"),
            ];

            for (tessellation, moves) in cases {
                let saved_game = SavedGame::parsed(moves, tessellation)?;

                assert_eq!(round_tripped(&saved_game)?, saved_game, "{:?}", tessellation);
            }

            Ok(())
        }

        /// Pusher selection steps are printed as `{..}` sections and must survive the text form.
        #[test]
        fn it_round_trips_pusher_changes() -> Result<(), Box<dyn Error>> {
            let saved_game = SavedGame::parsed("lur{dllu}rd", Tessellation::Sokoban)?;

            let parsed = round_tripped(&saved_game)?;
            assert_eq!(parsed, saved_game);
            assert_eq!(parsed.printed_steps(), "lur{dllu}rd");

            Ok(())
        }

        #[test]
        fn it_round_trips_reverse_mode_games() -> Result<(), Box<dyn Error>> {
            let saved_game = SavedGame::parsed("[l]LuR", Tessellation::Sokoban)?;
            assert_eq!(saved_game.solving_mode(), SolvingMode::Reverse);

            let parsed = round_tripped(&saved_game)?;
            assert_eq!(parsed, saved_game);
            assert_eq!(parsed.solving_mode(), SolvingMode::Reverse);

            Ok(())
        }

        /// An empty forward game prints as `""` and an empty reverse game as `"[]"`, so the two
        /// stay distinguishable even though the parser rejects the empty string.
        #[test]
        fn when_game_has_no_steps_solving_mode_still_round_trips() -> Result<(), Box<dyn Error>> {
            for solving_mode in [SolvingMode::Forward, SolvingMode::Reverse] {
                let saved_game =
                    SavedGame::from_steps(&[], Tessellation::Sokoban, Some(solving_mode))?;

                let parsed = round_tripped(&saved_game)?;
                assert_eq!(parsed, saved_game);
                assert!(parsed.is_empty());
                assert_eq!(parsed.solving_mode(), solving_mode);
            }

            Ok(())
        }

        #[test]
        fn it_round_trips_metadata() -> Result<(), Box<dyn Error>> {
            let mut saved_game = SavedGame::parsed("lurd", Tessellation::Sokoban)?;
            saved_game.title = "Best attempt".to_string();
            saved_game.solved_by = "Tomislav".to_string();
            saved_game.notes = "Not really solved".to_string();
            saved_game.current_move_idx = 3;

            let parsed = round_tripped(&saved_game)?;

            assert_eq!(parsed.title, "Best attempt");
            assert_eq!(parsed.solved_by, "Tomislav");
            assert_eq!(parsed.notes, "Not really solved");
            assert_eq!(parsed.current_move_idx, 3);

            Ok(())
        }

        #[test]
        fn when_only_moves_are_given_the_rest_defaults() -> Result<(), Box<dyn Error>> {
            let saved_game: SavedGame =
                serde_json::from_str(r#"{"tessellation": "Sokoban", "moves": "lurd"}"#)?;

            assert_eq!(saved_game, SavedGame::parsed("lurd", Tessellation::Sokoban)?);

            Ok(())
        }

        /// `current_move_idx` is also encoded inside the moves text as `*`, so an absent field must
        /// not overwrite what the text says.
        #[test]
        fn when_current_move_idx_is_absent_the_moves_marker_wins() -> Result<(), Box<dyn Error>> {
            let saved_game: SavedGame =
                serde_json::from_str(r#"{"tessellation": "Sokoban", "moves": "lu*rd"}"#)?;

            assert_eq!(saved_game.current_move_idx, 2);
            assert_eq!(saved_game.len(), 4);

            Ok(())
        }

        #[test]
        fn when_current_move_idx_is_given_it_wins() -> Result<(), Box<dyn Error>> {
            let saved_game: SavedGame = serde_json::from_str(
                r#"{"tessellation": "Sokoban", "moves": "lu*rd", "current_move_idx": 0}"#,
            )?;

            assert_eq!(saved_game.current_move_idx, 0);

            Ok(())
        }

        /// Solving mode is derived from the moves text alone, so a document that also declares it
        /// must be rejected rather than silently ignored.
        #[test]
        fn it_rejects_a_solving_mode_field() {
            let result = serde_json::from_str::<SavedGame>(
                r#"{"tessellation": "Sokoban", "moves": "lurd", "solving_mode": "Reverse"}"#,
            );

            assert!(result.is_err());
        }

        #[test]
        fn it_rejects_steps_illegal_for_the_tessellation() {
            let result = serde_json::from_str::<SavedGame>(
                r#"{"tessellation": "Sokoban", "moves": "lurdnw"}"#,
            );

            assert!(result.is_err());
        }
    }
}
