#![doc = include_str!("../README.md")]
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

mod config;
mod direction;
mod game_variant;
mod piece_id;
mod plus_id;
mod rle;
mod saved_game;
mod sokoban_plus;
mod tile;

pub use config::{
    MAX_BOARD_HEIGHT, MAX_BOARD_SIZE, MAX_BOARD_WIDTH, MAX_BOXES_COUNT, MAX_PUSHERS_COUNT,
};
pub use direction::Direction;
pub use game_variant::GameVariant;
pub use piece_id::{BoxID, GoalID, PieceIdError, PieceIdErrorKind, PusherID};
pub use plus_id::PlusID;
pub use saved_game::{
    SavedGame, SavedGameEditError, SavedGameSyntaxError, SavedGameSyntaxErrorKind, SolvingMode,
    Step,
};
pub use sokoban_plus::{
    SokobanPlus, SokobanPlusNotPlayableError, SokobanPlusSyntaxError, SokobanPlusSyntaxErrorKind,
};
pub use tile::{Tile, TileKind, TileShape};
