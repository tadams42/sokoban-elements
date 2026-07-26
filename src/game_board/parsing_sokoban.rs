use super::parser::{BoardParser, BoardPrinter, BoardResizer};

pub struct SokobanBoardParser {}

impl BoardParser for SokobanBoardParser {}

impl BoardPrinter for SokobanBoardParser {}

impl BoardResizer for SokobanBoardParser {}
