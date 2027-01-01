use std::error::Error;
use std::fmt::{Display, Formatter};

use sokoban_elements::Point2D;

/// Variants of [`SavedGameConversionError`].
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum SavedGameConversionErrorKind {
    /// The game does not solve the board it was converted against.
    ///
    /// A reverse game's final box placement is the forward game's starting one, so only a solution
    /// ends where the board says a forward game begins. This also covers a game of another
    /// [`Tessellation`](sokoban_elements::Tessellation), one that can't be fully replayed, and a
    /// board that is not a playable puzzle.
    NotASolution,

    /// The board carries more than one pusher.
    ///
    /// A converted game would have to start every pusher where the reverse game left it, while the
    /// board starts them where it says. Repairing that is a routing problem, and unimplemented.
    MultiplePushers { pushers_count: usize },

    /// A [`Step::Jump`](sokoban_elements::Step::Jump) sits between the first and the last box move,
    /// at this step index.
    ///
    /// Jumps have no forward counterpart. [`SolvingMode`](sokoban_elements::SolvingMode)`::Reverse`
    /// allows them only before the first pull, and those are converted fine - this is a game
    /// that broke that rule.
    JumpInsideSolution { position: usize },

    /// The board's pusher cannot walk to the cell the converted game has to start from.
    ///
    /// Reverse solving lets the pusher begin anywhere by jumping, so not every reverse solution has
    /// a forward counterpart.
    PusherCannotReach { from: Point2D, to: Point2D },

    /// The board could not be analyzed. See `Error::source`.
    BoardNotAnalyzable,

    /// The conversion produced a game that does not solve the board.
    ///
    /// Either the inverted steps were rejected outright, in which case
    /// `Error::source` says why, or replaying them did not end in a
    /// solved position. Both mean a bug in the conversion or a broken assumption about the
    /// tessellation's geometry, not a problem with the game handed in.
    ResultIsNotASolution,
}

#[derive(Debug)]
struct ConversionErrorPayload {
    kind:   SavedGameConversionErrorKind,
    source: Option<Box<dyn Error + Send + Sync>>,
}

/// [`std::Error`](std::error::Error) when converting a [`SavedGame`](sokoban_elements::SavedGame)
/// from one [`SolvingMode`](sokoban_elements::SolvingMode) to another.
#[derive(Debug)]
pub struct SavedGameConversionError(Box<ConversionErrorPayload>);

impl SavedGameConversionError {
    /// Tells what went wrong.
    pub fn kind(&self) -> &SavedGameConversionErrorKind { &self.0.kind }

    /// Constructs an error without a source.
    pub fn new(kind: SavedGameConversionErrorKind) -> Self {
        Self(Box::new(ConversionErrorPayload { kind, source: None }))
    }

    /// Same as [`new()`](Self::new()), with the error that caused this one.
    pub fn new_with_source<E>(kind: SavedGameConversionErrorKind, source: E) -> Self
    where
        E: Into<Box<dyn Error + Send + Sync>>,
    {
        Self(Box::new(ConversionErrorPayload {
            kind,
            source: Some(source.into()),
        }))
    }
}

impl Display for SavedGameConversionError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match &self.0.kind {
            SavedGameConversionErrorKind::NotASolution => {
                write!(f, "SavedGame is not a solution of this game board")
            }

            SavedGameConversionErrorKind::MultiplePushers { pushers_count } => {
                write!(
                    f,
                    "converting a reverse game is implemented for boards with a single pusher, this one has {pushers_count}"
                )
            }

            SavedGameConversionErrorKind::JumpInsideSolution { position } => {
                write!(
                    f,
                    "jump at step {position} comes after the first pull, and has no forward counterpart"
                )
            }

            SavedGameConversionErrorKind::PusherCannotReach { from, to } => {
                write!(
                    f,
                    "pusher standing on {from} cannot walk to {to}, where the converted game has to start"
                )
            }

            SavedGameConversionErrorKind::BoardNotAnalyzable => {
                write!(f, "failed to analyze game board")
            }

            SavedGameConversionErrorKind::ResultIsNotASolution => {
                write!(
                    f,
                    "converting produced a SavedGame that does not solve this game board"
                )
            }
        }
    }
}

impl Error for SavedGameConversionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.0.source {
            Some(ref_box_dyn) => Some(ref_box_dyn.as_ref()),
            None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without this, callers can't send an error to another thread or convert it to
    /// `Box<dyn Error + Send + Sync>`.
    #[test]
    fn errors_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}

        assert_send_sync::<SavedGameConversionError>();
    }
}
