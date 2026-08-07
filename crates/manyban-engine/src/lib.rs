//! Game engine for `Sokoban`, `Hexoban`, `Trioban` and `Octoban`.
//!
//! Builds on the board, saved game and Sokoban+ types from
//! [`sokoban-elements`](https://github.com/tadams42/sokoban-elements): this crate is where move
//! legality, undo/redo and the rules of a solving mode live - the things `sokoban-elements`
//! deliberately refuses to grow into.
//!
//! # What is here
//!
//! Everything below asks a question about *playing* a board rather than about what is written on
//! one, which is why it lives here and not in `sokoban-elements`:
//!
//! - [`SavedGameUtilities`] replays a [`SavedGame`](sokoban_elements::SavedGame): its solution
//!   [`metrics()`](SavedGameUtilities::metrics()), whether it [is a
//!   solution](SavedGameUtilities::is_solution()), how far it
//!   [replays](SavedGameUtilities::is_replayable()), and [inverting a reverse
//!   solution](SavedGameUtilities::converted_to_forward()) into a forward one.
//! - [`GameBoardUtilities`] reports whether a board [can be played at
//!   all](GameBoardUtilities::is_playable()) and builds the [pieces a game starts
//!   from](GameBoardUtilities::starting_boxes_and_goals()) in either solving mode.
//! - [`SokobanPlusUtilities`] applies `Sokoban+` rules: the [reverse-mode
//!   switch](SokobanPlusUtilities::reversed()) and [validity](SokobanPlusUtilities::is_playable())
//!   against a board's piece count.
//! - [`PathUtilities`] walks a pusher - where it [can get
//!   to](PathUtilities::pusher_reachable_area()) and [how](PathUtilities::pusher_path()).
//! - [`ZobristHasher`] hashes a game state incrementally, for solvers and transposition tables.
//!
//! Because the four `*Utilities` types operate on `sokoban-elements` types, they cannot be inherent
//! `impl` blocks. Each is a namespace holding associated functions that take the value they act on
//! as their first argument: `SavedGameUtilities::metrics(&saved_game, Some(&board))`.
//!
//! `doc/dev-notes/` carries the design discussion behind two of these -
//! `converting-reverse-solutions.md` and `zobrist-hash-canonical-pusher-position.md`.
//!
//! # Usage
//!
//! A reverse solution is a forward solution played backwards, so it converts into the forward
//! solution of the same puzzle. This needs the puzzle's board, because a forward game has to start
//! where the board puts its pusher:
//!
//! ```rust
//! use manyban_engine::*;
//! use sokoban_elements::*;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! #[rustfmt::skip]
//! let board_text = [
//!     "#######",
//!     "#     #",
//!     "# $ . #",
//!     "#  @  #",
//!     "#######",
//! ]
//! .join("\n");
//!
//! let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
//!
//! // Jump beside the box standing on the goal, then pull it back twice.
//! let reverse = SavedGame::parsed("[u]LL", Tessellation::Sokoban)?;
//! assert!(SavedGameUtilities::is_solution(&reverse, &board, None));
//!
//! let forward = SavedGameUtilities::converted_to_forward(&reverse, &board, None)?;
//!
//! assert_eq!(forward.printed_steps(), "lluRR");
//! assert!(SavedGameUtilities::is_solution(&forward, &board, None));
//! # Ok(())
//! # }
//! ```

// Initially same set as `sokoban-elements`' `src/lib.rs`: lint attributes are per-crate and do not
// propagate across a workspace. Also, this one is allowed to evolve on its own.
#![warn(
    // clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::as_underscore,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::default_numeric_fallback,
    clippy::expect_used,
    clippy::panic,
    clippy::redundant_type_annotations,
    clippy::unseparated_literal_suffix,
    clippy::unwrap_in_result,
    clippy::unwrap_used,
)]

// Same shape as `sokoban-elements`: every module is private and the public surface is this flat set
// of re-exports, so moving a type between modules is not a public API change.
mod game_board_utilities;
mod path_utilities;
mod saved_game_utilities;
mod sokoban_plus_utilities;
mod zobrist_hasher;

pub use game_board_utilities::{GameBoardIsPlayable, GameBoardUtilities};
pub use path_utilities::PathUtilities;
pub use saved_game_utilities::{
    SavedGameConversionError, SavedGameConversionErrorKind, SavedGameMetrics, SavedGameUtilities,
};
pub use sokoban_plus_utilities::{SokobanPlusIsPlayable, SokobanPlusUtilities};
pub use zobrist_hasher::ZobristHasher;
