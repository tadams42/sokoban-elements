#![doc = include_str!("./lib.rs.md")]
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

mod board_area;
mod direction;
mod game_board;
mod io;
mod piece_id;
mod plus_id;
mod point2d;
mod puzzle;
mod rle;
mod saved_game;
mod size2d;
mod sokoban_plus;
mod static_board_analysis;
mod tessellation;
mod tile;
mod utilities;

pub use board_area::{BoardArea, BoardAreaIntoIter, BoardAreaIter};
pub use direction::{Direction, DirectionsSet, DirectionsSetIter};
pub use game_board::{
    BoardSyntaxError, BoardSyntaxErrorKind, Boxbox, GameBoard, GameBoardIsPlayable, GameBoardIter,
    Goal, HorizontalEdge, MirrorAxis, Pusher, Rotation, VerticalEdge, ZobristHasher,
};
pub use io::{
    FileFormat, IoReadError, IoReadErrorKind, IoWriteError, ReaderSettings, WriterSettings,
};
pub use piece_id::{BoxID, GoalID, PieceIdError, PieceIdErrorKind, PusherID};
pub use plus_id::PlusID;
pub use point2d::Point2D;
pub use puzzle::{Collection, Puzzle};
pub use saved_game::{
    SavedGame, SavedGameEditError, SavedGameMetrics, SavedGameSyntaxError,
    SavedGameSyntaxErrorKind, SolvingMode, Step,
};
pub use size2d::Size2D;
pub use sokoban_plus::{
    SokobanPlus, SokobanPlusIsPlayable, SokobanPlusSyntaxError, SokobanPlusSyntaxErrorKind,
};
pub use static_board_analysis::StaticBoardAnalysis;
pub use tessellation::Tessellation;
pub use tile::{TileKind, TileShape};
