use crate::{GameBoard, SavedGame, SokobanPlus};

/// Sokoban puzzle that consists of [GameBoard] and accompanying metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct Puzzle {
    pub board:        GameBoard,
    pub title:        String,
    pub author:       String,
    pub notes:        String,
    pub saved_games:  Vec<SavedGame>,
    pub sokoban_plus: Option<SokobanPlus>,
}

/// Collection of Sokoban puzzles and accompanying metadata.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Collection {
    pub title:      String,
    pub author:     String,
    pub created_at: String,
    pub updated_at: String,
    pub email:      String,
    pub url:        String,
    pub notes:      String,
    pub puzzles:    Vec<Puzzle>,
}

impl Collection {
    pub fn new() -> Self {
        Self {
            title:      String::new(),
            author:     String::new(),
            created_at: String::new(),
            updated_at: String::new(),
            email:      String::new(),
            url:        String::new(),
            notes:      String::new(),
            puzzles:    Vec::new(),
        }
    }
}
