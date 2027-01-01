//! [`Octoban`](crate::Tessellation::Octoban) board text: parsing and printing.
//!
//! A stub by design, and it should stay one. Every method body comes from the `BoardParser` and
//! `BoardPrinter` defaults in `parser.rs`. Shared behavior therefore belongs in a trait default
//! rather than here.

use super::parser::{BoardParser, BoardPrinter};

pub struct OctobanBoardParser {}

impl BoardParser for OctobanBoardParser {}

impl BoardPrinter for OctobanBoardParser {}
