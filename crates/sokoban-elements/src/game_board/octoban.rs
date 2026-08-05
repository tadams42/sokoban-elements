use super::parser::{BoardParser, BoardPrinter, BoardResizer};
use crate::Tessellation;

pub struct OctobanBoardParser {}

impl BoardParser for OctobanBoardParser {}

impl BoardPrinter for OctobanBoardParser {}

impl BoardResizer for OctobanBoardParser {
    const TESSELLATION: Tessellation = Tessellation::Octoban;
}
