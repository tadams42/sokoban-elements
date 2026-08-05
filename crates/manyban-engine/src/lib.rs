//! Game engine for `Sokoban`, `Hexoban`, `Trioban` and `Octoban`.
//!
//! Builds on the board, saved game and Sokoban+ types from
//! [`sokoban-elements`](https://github.com/tadams42/sokoban-elements): this crate is where move
//! legality, undo/redo and the rules of a solving mode live - the things `sokoban-elements`
//! deliberately refuses to grow into.
//!
//! Nothing is implemented yet.

// Same set as `sokoban-elements`' `src/lib.rs`: lint attributes are per-crate and do not propagate
// across a workspace, so this block is what keeps both crates under one discipline.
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
