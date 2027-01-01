use std::error::Error;
use std::fmt::{Display, Formatter};
use std::num::ParseIntError;

use crate::PieceIdError;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub(super) enum SokobanPlusInputKind {
    Boxorder,
    Goalorder,
}

/// Variants of input for [`SokobanPlusSyntaxError`]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum SokobanPlusSyntaxErrorKind {
    /// `Sokoban+ ID` is not a non-negative integer.
    ParseIntError,

    /// `Sokoban+ ID` is larger than [`PlusID::MAX`](crate::PlusID::MAX).
    InvalidPlusID,

    /// There are more `Sokoban+ IDs` than a board can have boxes or goals.
    TooManyPlusIDs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SokobanPlusSyntaxErrorSource {
    ParseInt(ParseIntError),
    PieceId(PieceIdError),
}

impl From<ParseIntError> for SokobanPlusSyntaxErrorSource {
    fn from(value: ParseIntError) -> Self { Self::ParseInt(value) }
}

impl From<PieceIdError> for SokobanPlusSyntaxErrorSource {
    fn from(value: PieceIdError) -> Self { Self::PieceId(value) }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ErrorPayload {
    pos:        usize,
    input_kind: SokobanPlusInputKind,
    kind:       SokobanPlusSyntaxErrorKind,
    source:     SokobanPlusSyntaxErrorSource,
}

/// [`std::Error`](std::error::Error) when parsing [`SokobanPlus`](crate::SokobanPlus).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SokobanPlusSyntaxError(Box<ErrorPayload>);

impl SokobanPlusSyntaxError {
    pub(super) fn new(
        pos: usize, input_kind: SokobanPlusInputKind, kind: SokobanPlusSyntaxErrorKind,
        source: impl Into<SokobanPlusSyntaxErrorSource>,
    ) -> Self {
        Self(Box::new(ErrorPayload {
            pos,
            input_kind,
            kind,
            source: source.into(),
        }))
    }

    /// Tells what went wrong.
    pub fn kind(&self) -> SokobanPlusSyntaxErrorKind { self.0.kind }

    /// `true` if the error is in `goalorder`, `false` if it is in `boxorder`.
    pub(crate) fn is_in_goalorder(&self) -> bool {
        self.0.input_kind == SokobanPlusInputKind::Goalorder
    }
}

impl Display for SokobanPlusSyntaxError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let input_kind_s = match self.0.input_kind {
            SokobanPlusInputKind::Boxorder => "boxorder",
            SokobanPlusInputKind::Goalorder => "goalorder",
        };

        match self.0.kind {
            SokobanPlusSyntaxErrorKind::ParseIntError => {
                write!(
                    f,
                    "failed parsing Sokoban+ IDs from {} at {}",
                    input_kind_s, self.0.pos
                )
            }

            SokobanPlusSyntaxErrorKind::InvalidPlusID => {
                write!(f, "Sokoban+ ID out of range in {} at {}", input_kind_s, self.0.pos)
            }

            SokobanPlusSyntaxErrorKind::TooManyPlusIDs => {
                let (pieces, max_count) = match self.0.input_kind {
                    SokobanPlusInputKind::Boxorder => ("boxes", "BoxID::MAX + 1"),
                    SokobanPlusInputKind::Goalorder => ("goals", "GoalID::MAX + 1"),
                };

                write!(
                    f,
                    "Sokoban+ {input_kind_s} can't assign more Sokoban+ IDs than maximum allowed \
                    number of {pieces} ({max_count})"
                )
            }
        }
    }
}

impl Error for SokobanPlusSyntaxError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.0.source {
            SokobanPlusSyntaxErrorSource::ParseInt(e) => Some(e),
            SokobanPlusSyntaxErrorSource::PieceId(e) => Some(e),
        }
    }
}
