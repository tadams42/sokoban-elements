//! [Octoban](crate::Tessellation::Octoban) move characters: `direction_to_char()` and
//! `char_to_direction()`.
//!
//! No trait is involved here - `parser.rs` picks the implementor with an explicit
//! `match tessellation`, unlike `src/game_board/`, which dispatches through trait defaults.
//!
//! One of three modules named `octoban.rs`. The other two are `src/tessellation/octoban.rs`
//! (geometry) and `src/game_board/octoban.rs` (board text).

use super::parser::Parser;
use crate::Direction;

pub struct OctobanMovesParser {}

impl OctobanMovesParser {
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

            (Direction::NorthWest, true) => Some(Parser::UPPER_W),
            (Direction::NorthWest, false) => Some(Parser::LOWER_W),

            (Direction::SouthEast, true) => Some(Parser::UPPER_E),
            (Direction::SouthEast, false) => Some(Parser::LOWER_E),

            (Direction::NorthEast, true) => Some(Parser::UPPER_N),
            (Direction::NorthEast, false) => Some(Parser::LOWER_N),

            (Direction::SouthWest, true) => Some(Parser::UPPER_S),
            (Direction::SouthWest, false) => Some(Parser::LOWER_S),
        }
    }

    pub fn char_to_direction(move_char: char) -> Option<Direction> {
        match move_char {
            Parser::LOWER_L => Some(Direction::Left),
            Parser::UPPER_L => Some(Direction::Left),

            Parser::LOWER_U => Some(Direction::Up),
            Parser::UPPER_U => Some(Direction::Up),

            Parser::LOWER_R => Some(Direction::Right),
            Parser::UPPER_R => Some(Direction::Right),

            Parser::LOWER_D => Some(Direction::Down),
            Parser::UPPER_D => Some(Direction::Down),

            Parser::LOWER_W => Some(Direction::NorthWest),
            Parser::UPPER_W => Some(Direction::NorthWest),

            Parser::LOWER_E => Some(Direction::SouthEast),
            Parser::UPPER_E => Some(Direction::SouthEast),

            Parser::LOWER_N => Some(Direction::NorthEast),
            Parser::UPPER_N => Some(Direction::NorthEast),

            Parser::LOWER_S => Some(Direction::SouthWest),
            Parser::UPPER_S => Some(Direction::SouthWest),

            _ => None,
        }
    }
}
