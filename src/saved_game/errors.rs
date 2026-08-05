use std::error::Error;
use std::fmt::{Display, Formatter};

use peginator::ParseError;

use super::Step;
use crate::{Point2D, Tessellation};

/// [`std::Error`](std::error::Error) when editing [SavedGame](crate::SavedGame).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SavedGameEditError {
    InvalidStepDirection {
        input:        Step,
        tessellation: Tessellation,
        position:     usize,
    },
}

impl Display for SavedGameEditError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidStepDirection {
                input,
                tessellation,
                position,
            } => {
                write!(
                    f,
                    "pusher Step at {} with direction {:?} is invalid in context of {:?} game tessellation",
                    position,
                    input.direction(),
                    tessellation
                )
            }
        }
    }
}

impl Error for SavedGameEditError {}

/// Variants of [SavedGameConversionError].
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum SavedGameConversionErrorKind {
    /// The game does not solve the board it was converted against.
    ///
    /// A reverse game's final box placement is the forward game's starting one, so only a solution
    /// ends where the board says a forward game begins. This also covers a game of another
    /// [Tessellation], one that can't be fully replayed, and a board that is not a playable puzzle.
    NotASolution,

    /// The board carries more than one pusher.
    ///
    /// A converted game would have to start every pusher where the reverse game left it, while the
    /// board starts them where it says. Repairing that is a routing problem, and unimplemented.
    MultiplePushers { pushers_count: usize },

    /// A [Step::Jump] sits between the first and the last box move, at this step index.
    ///
    /// Jumps have no forward counterpart. [SolvingMode](crate::SolvingMode)`::Reverse` allows them
    /// only before the first pull, and those are converted fine - this is a game that broke that
    /// rule.
    JumpInsideSolution { position: usize },

    /// The board's pusher cannot walk to the cell the converted game has to start from.
    ///
    /// Reverse solving lets the pusher begin anywhere by jumping, so not every reverse solution has
    /// a forward counterpart.
    PusherCannotReach { from: Point2D, to: Point2D },

    /// The board could not be analyzed. See [Error::source](std::error::Error::source()).
    BoardNotAnalyzable,

    /// The conversion produced a game that does not solve the board.
    ///
    /// Either the inverted steps were rejected outright, in which case
    /// [Error::source](std::error::Error::source()) says why, or replaying them did not end in a
    /// solved position. Both mean a bug in the conversion or a broken assumption about the
    /// tessellation's geometry, not a problem with the game handed in.
    ResultIsNotASolution,
}

#[derive(Debug)]
struct ConversionErrorPayload {
    kind:   SavedGameConversionErrorKind,
    source: Option<Box<dyn Error>>,
}

/// [`std::Error`](std::error::Error) when converting a [SavedGame](crate::SavedGame) from one
/// [SolvingMode](crate::SolvingMode) to another.
#[derive(Debug)]
pub struct SavedGameConversionError(Box<ConversionErrorPayload>);

impl SavedGameConversionError {
    pub fn kind(&self) -> &SavedGameConversionErrorKind { &self.0.kind }

    pub fn new(kind: SavedGameConversionErrorKind) -> Self {
        Self(Box::new(ConversionErrorPayload { kind, source: None }))
    }

    /// The bound is `Into<Box<dyn Error>>`, not the `+ Send + Sync` of
    /// [SavedGameSyntaxError::new_with_source()]: the causes carried here are this crate's own error
    /// types, whose boxed payloads are neither.
    pub fn new_with_source<E>(kind: SavedGameConversionErrorKind, source: E) -> Self
    where
        E: Into<Box<dyn Error>>,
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
                    "converting a reverse game is implemented for boards with a single pusher, this one has {}",
                    pushers_count
                )
            }

            SavedGameConversionErrorKind::JumpInsideSolution { position } => {
                write!(
                    f,
                    "jump at step {} comes after the first pull, and has no forward counterpart",
                    position
                )
            }

            SavedGameConversionErrorKind::PusherCannotReach { from, to } => {
                write!(
                    f,
                    "pusher standing on {} cannot walk to {}, where the converted game has to start",
                    from, to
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

/// Variants of [SavedGameSyntaxError].
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum SavedGameSyntaxErrorKind {
    RleDecodingFailed,
    ParsingFailed,
    InvalidStepCharacter {
        input:        char,
        tessellation: Tessellation,
    },
}

#[derive(Debug)]
struct ErrorPayload {
    kind:         SavedGameSyntaxErrorKind,
    source:       Option<Box<dyn Error>>,
    parser_input: Option<String>,
}

/// [`std::Error`](std::error::Error) when parsing [SavedGame](crate::SavedGame).
#[derive(Debug)]
pub struct SavedGameSyntaxError(Box<ErrorPayload>);

impl SavedGameSyntaxError {
    pub fn kind(&self) -> &SavedGameSyntaxErrorKind { &self.0.kind }

    pub fn new(kind: SavedGameSyntaxErrorKind) -> Self {
        Self(Box::new(ErrorPayload {
            kind,
            source: None,
            parser_input: None,
        }))
    }

    pub fn new_with_source<E>(
        kind: SavedGameSyntaxErrorKind, source: Option<E>, input: Option<&str>,
    ) -> Self
    where
        E: Into<Box<dyn Error + Send + Sync>>,
    {
        Self(Box::new(ErrorPayload {
            kind,
            source: match source {
                Some(e) => Some(e.into()),
                None => None,
            },
            parser_input: input.map(|s| s.into()),
        }))
    }
}

impl Display for SavedGameSyntaxError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match &self.0.kind {
            SavedGameSyntaxErrorKind::RleDecodingFailed => {
                write!(f, "failed to expand run length encoded SavedGame string")
            }

            SavedGameSyntaxErrorKind::ParsingFailed => {
                let at_str = match &self.0.source {
                    Some(ref_box_dyn) => {
                        match ref_box_dyn.downcast_ref::<ParseError>() {
                            Some(e) => format!("at {}", e.position),
                            None => String::new(),
                        }
                    }
                    None => String::new(),
                };

                let input_str = match &self.0.parser_input {
                    Some(s) => format!("\"{}\"", s),
                    None => String::new(),
                };

                write!(
                    f,
                    "{}",
                    ["failed parsing SavedGame string", &input_str, &at_str].join(" ")
                )
            }

            SavedGameSyntaxErrorKind::InvalidStepCharacter {
                input,
                tessellation,
            } => {
                write!(
                    f,
                    "{:?} tessellation doesn't recognize '{}' as valid SavedGame step character",
                    tessellation, input
                )
            }
        }
    }
}

impl Error for SavedGameSyntaxError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.0.source {
            Some(ref_box_dyn) => Some(ref_box_dyn.as_ref()),
            None => None,
        }
    }
}
