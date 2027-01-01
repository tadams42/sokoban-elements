use std::error::Error;
use std::fmt::{Display, Formatter};

/// Variants of [`PieceIdError`].
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum PieceIdErrorKind {
    /// Value is negative or larger than [`BoxID::MAX`](crate::BoxID::MAX).
    InvalidBoxID,

    /// Value is negative or larger than [`GoalID::MAX`](crate::GoalID::MAX).
    InvalidGoalID,

    /// Value is negative or larger than [`PusherID::MAX`](crate::PusherID::MAX).
    InvalidPusherID,

    /// Value is zero, negative or larger than [`PlusID::MAX`](crate::PlusID::MAX).
    InvalidPlusID,
}

/// Errors when working with [`BoxID`](crate::BoxID), [`GoalID`](crate::GoalID),
/// [`PusherID`](crate::PusherID) and [`PlusID`](crate::PlusID).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PieceIdError {
    pub kind:  PieceIdErrorKind,
    pub value: String,
}

impl PieceIdError {
    /// Tells what went wrong.
    pub fn kind(&self) -> PieceIdErrorKind { self.kind }
}

impl Error for PieceIdError {}

impl Display for PieceIdError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match &self.kind {
            PieceIdErrorKind::InvalidBoxID => {
                write!(
                    f,
                    "invalid value {} for BoxID, must be in range 0 .. BoxID::MAX",
                    self.value
                )
            }

            PieceIdErrorKind::InvalidGoalID => {
                write!(
                    f,
                    "invalid value {} for GoalID, must be in range 0 .. GoalID::MAX",
                    self.value
                )
            }

            PieceIdErrorKind::InvalidPusherID => {
                write!(
                    f,
                    "invalid value {} for PusherID, must be in range 0 .. PusherID::MAX",
                    self.value
                )
            }

            PieceIdErrorKind::InvalidPlusID => {
                write!(
                    f,
                    "invalid value {} for PlusID, must be in range 1 .. PlusID::MAX",
                    self.value
                )
            }
        }
    }
}
