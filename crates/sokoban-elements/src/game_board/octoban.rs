//! [Octoban](crate::Tessellation::Octoban) board text: parsing, printing and resizing.
//!
//! A stub by design, and it should stay one. Every method body comes from the `BoardParser` /
//! `BoardPrinter` / `BoardResizer` defaults in `parser.rs`; all this module declares is which
//! tessellation's padding rule those defaults apply. Shared behavior therefore belongs in a trait
//! default rather than here, and `game_board/hexoban.rs` is the only implementor that overrides
//! anything.
//!
//! One of three modules named `octoban.rs`. The other two are `src/tessellation/octoban.rs`
//! (geometry) and `src/saved_game/octoban.rs` (move characters).

use super::parser::{BoardParser, BoardPrinter, BoardResizer};
use crate::Tessellation;

pub struct OctobanBoardParser {}

impl BoardParser for OctobanBoardParser {}

impl BoardPrinter for OctobanBoardParser {}

impl BoardResizer for OctobanBoardParser {
    const TESSELLATION: Tessellation = Tessellation::Octoban;
}
