use super::parser::{BoardParser, BoardPrinter, BoardResizer};
use crate::Tessellation;

pub struct TriobanBoardParser {}

impl BoardParser for TriobanBoardParser {}

impl BoardPrinter for TriobanBoardParser {}

impl BoardResizer for TriobanBoardParser {
    const TESSELLATION: Tessellation = Tessellation::Trioban;
}
