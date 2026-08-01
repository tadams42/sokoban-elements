use super::parser::{BoardParser, BoardPrinter, BoardResizer};
use crate::Tessellation;

pub struct SokobanBoardParser {}

impl BoardParser for SokobanBoardParser {}

impl BoardPrinter for SokobanBoardParser {}

impl BoardResizer for SokobanBoardParser {
    const TESSELLATION: Tessellation = Tessellation::Sokoban;
}
