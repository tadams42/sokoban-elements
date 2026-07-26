mod parser;
mod parsing_hexoban;
mod parsing_octoban;
mod parsing_sokoban;
mod parsing_trioban;
mod saved_game_errors;
mod solving_mode;
mod step;

#[allow(clippy::all)]
mod grammar;

use std::ops::Index;

use itertools::Itertools;
use parser::Parser;
pub use saved_game_errors::{SavedGameEditError, SavedGameSyntaxError, SavedGameSyntaxErrorKind};
pub use solving_mode::SolvingMode;
pub use step::Step;

use crate::GameVariant;

/// Sequence of pusher steps with accompanying metadata (ie. title, author, etc..).
///
/// Besides movement direction, `SavedGame` also manages:
///
/// - forward or reverse [SolvingMode]
/// - pusher jumps (in reverse solving mode)
/// - pusher selection steps on boards with multiple pushers (`Multiban`)
///
/// # Usage
///
/// ```rust
/// # use sokoban_files::*;
/// #
/// # fn main() -> Result<(), SavedGameSyntaxError> {
/// let saved_game: SavedGame = SavedGame::parsed("llRRddsssSSSnNN", GameVariant::Hexoban)?;
/// let saved_game: SavedGame = SavedGame::parsed("nlLNrr", GameVariant::Trioban)?;
///
/// assert_eq!(saved_game[3].direction(), Direction::NorthEast);
/// assert_eq!(saved_game[3], Step::PushOrPull(Direction::NorthEast));
/// # Ok(())
/// # }
/// ```
///
/// # Todo
///
/// - mutation: insert / append / extend / remove Steps
#[derive(Debug, Clone, PartialEq)]
pub struct SavedGame {
    solving_mode: SolvingMode,
    steps:        Vec<Step>,
    game_variant: GameVariant,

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

impl SavedGame {
    /// Constructs SavedGame from parsed string of moves in context of
    /// [GameVariant](crate::GameVariant).
    ///
    /// # Examples
    ///
    /// ```
    /// # use sokoban_files::*;
    /// #
    /// # fn main() -> Result<(), SavedGameSyntaxError> {
    /// let saved_game: SavedGame = SavedGame::parsed("lurdLurd", GameVariant::Sokoban)?;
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
    /// [GameVariant](crate::GameVariant) context and is not the same in every
    /// [GameVariant](crate::GameVariant). Also, not all [GameVariant](crate::GameVariant)s use all
    /// movement characters, so this method may return error if it finds legal movement character
    /// but in wrong game variant context. Ie. [Sokoban](crate::GameVariant::Sokoban) will return
    /// error for character `'W'`.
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
    /// - [Moves grammar](../static.files/sokoban-files/img/saved_game_text_grammar.svg)
    /// - [RLE grammar](../static.files/sokoban-files/img/rle_grammar.svg)
    pub fn parsed(data: &str, variant: GameVariant) -> Result<Self, SavedGameSyntaxError> {
        let (steps, is_reverse, current_idx) = Parser::parse(data, variant)?;

        Ok(Self {
            steps,
            game_variant: variant,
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
    /// given game variant.
    ///
    /// - if `data` contains [Step::Jump], marks created [SavedGame] as [SolvingMode::Reverse]
    /// - if `data` doesn't contain [Step::Jump] uses value of `solving_mode` argument
    ///
    /// # Examples
    ///
    /// ```
    /// use sokoban_files::*;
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
    ///     SavedGame::from_steps(&moves, GameVariant::Sokoban, Some(SolvingMode::Forward))?;
    ///
    /// assert_eq!(saved_game.solving_mode(), SolvingMode::Reverse);
    /// #     Ok(())
    /// # }
    /// ```
    pub fn from_steps(
        data: &[Step], variant: GameVariant, solving_mode: Option<SolvingMode>,
    ) -> Result<Self, SavedGameEditError> {
        let mut is_reverse = false;

        for (idx, step) in data.iter().enumerate() {
            let mut is_jump = false;
            let mut _box_moved = false;

            match step {
                Step::Jump(_) => is_jump = true,
                Step::PushOrPull(_) => _box_moved = true,
                _ => {}
            };

            if is_jump {
                is_reverse = true;
            }

            if !variant.known_directions().contains(&step.direction()) {
                return Err(SavedGameEditError::InvalidStepDirection {
                    input: *step,
                    variant,
                    position: idx,
                });
            }
        }

        Ok(Self {
            steps:            data.to_vec(),
            game_variant:     variant,
            solving_mode:     if is_reverse {
                SolvingMode::Reverse
            } else {
                solving_mode.unwrap_or_default()
            },
            current_move_idx: 0,
            title:            String::new(),
            solved_by:        String::new(),
            notes:            String::new(),
        })
    }

    /// Serializes [steps()](SavedGame::steps()) into saved game string.
    pub fn printed_steps(&self) -> String {
        Parser::print(&self.steps, self.game_variant, self.solving_mode)
    }

    pub fn solving_mode(&self) -> SolvingMode { self.solving_mode }

    pub fn game_variant(&self) -> GameVariant { self.game_variant }

    pub fn steps(&self) -> &[Step] { &self.steps }

    /// Total number of steps in this [SavedGame].
    pub fn len(&self) -> usize { self.steps.len() }

    pub fn is_empty(&self) -> bool { self.steps.is_empty() }

    /// Total number of [Step::Move] steps in this [SavedGame].
    pub fn moves_count(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, Step::Move(_)))
            .count()
    }

    /// Total number of [Step::PushOrPull] steps in this [SavedGame].
    pub fn pushes_count(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, Step::PushOrPull(_)))
            .count()
    }

    /// Total number of [Step::Jump] sequences.
    ///
    /// <div class="warning">
    ///
    /// This is not a total number of individual jump steps!
    ///
    /// </div>
    pub fn jumps_count(&self) -> usize {
        self.steps
            .iter()
            .chunk_by(|step| matches!(**step, Step::Jump(_)))
            .into_iter()
            .filter(|(key, _group)| *key)
            .count()
    }

    /// Straight line box pushes.
    pub fn box_lines(&self) -> usize { todo!() }

    /// Changing focus from one box to another
    pub fn box_changes(&self) -> usize { todo!() }

    /// Changing from moving the pusher to pushing the boxes
    pub fn pushing_sessions(&self) -> usize { todo!() }

    /// Straight line pusher moves
    pub fn pusher_lines(&self) -> usize { todo!() }
}

impl Index<usize> for SavedGame {
    type Output = Step;

    fn index(&self, index: usize) -> &Self::Output { &self.steps[index] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction, GameVariant};

    #[test]
    fn it_can_be_constructed_from_char_data() -> Result<(), SavedGameSyntaxError> {
        let saved_game: SavedGame = SavedGame::parsed("lurdLURD", GameVariant::Sokoban)?;
        assert_eq!(saved_game.len(), 8);
        assert_eq!(saved_game.moves_count(), 4);
        assert_eq!(saved_game.pushes_count(), 4);
        assert_eq!(saved_game.jumps_count(), 0);

        Ok(())
    }

    #[test]
    fn it_correctly_recognizes_reverse_mode_saved_games_in_char_data()
    -> Result<(), SavedGameSyntaxError> {
        let saved_game: SavedGame = SavedGame::parsed("lurdLURD", GameVariant::Sokoban)?;
        assert_eq!(saved_game.solving_mode(), SolvingMode::Forward);

        let saved_game: SavedGame = SavedGame::parsed("[]", GameVariant::Sokoban)?;
        assert_eq!(saved_game.solving_mode(), SolvingMode::Reverse);
        assert_eq!(saved_game.jumps_count(), 0);

        let saved_game: SavedGame = SavedGame::parsed("lurd[]", GameVariant::Sokoban)?;
        assert_eq!(saved_game.solving_mode(), SolvingMode::Reverse);
        assert_eq!(saved_game.jumps_count(), 0);

        let saved_game: SavedGame = SavedGame::parsed("l[u]rd[]", GameVariant::Sokoban)?;
        assert_eq!(saved_game.solving_mode(), SolvingMode::Reverse);
        assert_eq!(saved_game.jumps_count(), 1);

        Ok(())
    }

    #[test]
    fn it_correctly_counts_jumps() -> Result<(), SavedGameSyntaxError> {
        let saved_game: SavedGame = SavedGame::parsed("[lurd]", GameVariant::Sokoban)?;
        assert_eq!(saved_game.jumps_count(), 1);

        let saved_game: SavedGame = SavedGame::parsed("[][lurd]", GameVariant::Sokoban)?;
        assert_eq!(saved_game.jumps_count(), 1);

        let saved_game: SavedGame = SavedGame::parsed("[lurd][lurd]", GameVariant::Sokoban)?;
        assert_eq!(saved_game.jumps_count(), 1);

        let saved_game: SavedGame = SavedGame::parsed("[lurd]l[lurd]", GameVariant::Sokoban)?;
        assert_eq!(saved_game.jumps_count(), 2);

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

        let saved_game: SavedGame = SavedGame::from_steps(&moves, GameVariant::Sokoban, None)?;

        assert_eq!(saved_game.moves_count(), 1);
        assert_eq!(saved_game.pushes_count(), 2);
        assert_eq!(saved_game.jumps_count(), 1);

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

        let saved_game: SavedGame = SavedGame::from_steps(&moves, GameVariant::Sokoban, None)?;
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
            SavedGame::from_steps(&moves, GameVariant::Sokoban, Some(SolvingMode::Reverse))?;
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
            SavedGame::from_steps(&moves, GameVariant::Sokoban, Some(SolvingMode::Forward))?;
        assert_eq!(saved_game.solving_mode, SolvingMode::Reverse);

        Ok(())
    }

    #[test]
    fn it_can_convert_steps_to_string() -> Result<(), SavedGameSyntaxError> {
        let saved_game: SavedGame = SavedGame::parsed("lurdllurd", GameVariant::Sokoban)?;
        let converted = saved_game.printed_steps();
        assert_eq!(converted, "lurdllurd");

        let saved_game: SavedGame = SavedGame::parsed("lur{dllu}rd", GameVariant::Sokoban)?;
        let converted = saved_game.printed_steps();
        assert_eq!(converted, "lur{dllu}rd");

        let saved_game: SavedGame = SavedGame::parsed("lur[dllu]rd", GameVariant::Sokoban)?;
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
            SavedGame::from_steps(&moves, GameVariant::Sokoban, Some(SolvingMode::Reverse))?;
        let converted = saved_game.printed_steps();
        assert_eq!(converted, "[]LuR");

        let moves = vec![
            Step::Jump(Direction::Left),
            Step::PushOrPull(Direction::Left),
            Step::Move(Direction::Up),
            Step::PushOrPull(Direction::Right),
        ];
        let saved_game: SavedGame =
            SavedGame::from_steps(&moves, GameVariant::Sokoban, Some(SolvingMode::Reverse))?;
        let converted = saved_game.printed_steps();
        assert_eq!(converted, "[l]LuR");

        Ok(())
    }
}
