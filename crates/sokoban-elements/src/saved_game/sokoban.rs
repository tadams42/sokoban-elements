//! [Sokoban](crate::Tessellation::Sokoban) move characters: `direction_to_char()` and
//! `char_to_direction()`.
//!
//! No trait is involved here - `parser.rs` picks the implementor with an explicit
//! `match tessellation`, unlike `src/game_board/`, which dispatches through trait defaults.
//!
//! One of three modules named `sokoban.rs`. The other two are `src/tessellation/sokoban.rs`
//! (geometry) and `src/game_board/sokoban.rs` (board text).

use super::parser::Parser;
use crate::Direction;

pub struct SokobanMovesParser {}

impl SokobanMovesParser {
    pub fn direction_to_char(direction: Direction, is_box_pushed: bool) -> Option<char> {
        match (direction, is_box_pushed) {
            (Direction::Left, true) => Some(Parser::UPPER_L),
            (Direction::Left, false) => Some(Parser::LOWER_L),

            (Direction::Up, true) => Some(Parser::UPPER_U),
            (Direction::Up, false) => Some(Parser::LOWER_U),

            (Direction::Right, true) => Some(Parser::UPPER_R),
            (Direction::Right, false) => Some(Parser::LOWER_R),

            (Direction::Down, true) => Some(Parser::UPPER_D),
            (Direction::Down, false) => Some(Parser::LOWER_D),

            _ => None,
        }
    }

    pub fn char_to_direction(move_char: char) -> Option<Direction> {
        match move_char {
            Parser::UPPER_L => Some(Direction::Left),
            Parser::LOWER_L => Some(Direction::Left),

            Parser::UPPER_U => Some(Direction::Up),
            Parser::LOWER_U => Some(Direction::Up),

            Parser::UPPER_R => Some(Direction::Right),
            Parser::LOWER_R => Some(Direction::Right),

            Parser::UPPER_D => Some(Direction::Down),
            Parser::LOWER_D => Some(Direction::Down),

            _ => None,
        }
    }
}
