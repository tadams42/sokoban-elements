use std::error::Error;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU16;

const MAX_BOXES_COUNT: u16 = 4096;
const MAX_PUSHERS_COUNT: u16 = 512;

/// Box identifier.
///
/// It can't be larger than `BoxID::MAX`.
///
/// # Assigning and managing identifiers for game board pieces
///
/// Each game piece is referred to by it's unique `ID`. These IDs are simple integers assigned in
/// consecutive order by scanning board top to bottom, and scanning each row from left to right.
///
/// | Assigning piece IDs |
/// | ------------------- |
/// | ![][assigning_ids]  |
///
/// [assigning_ids]: ../static.files/sokoban-elements/img/assigning_ids.png
///
/// When editing game boards, these IDs are necessarily transient: they change in the process as
/// pieces are being added or removed. During game solving session, these IDs are fixed - referring
/// to box with ID `1` will always refer to the exact same box. Position of that box may change, but
/// it's identifier remains constant and attached to it. Same reasoning applies to goals and
/// pushers.
///
/// Mirroring, rotating, resizing, or trimming a board can therefore invalidate IDs and every
/// [SokobanPlus](crate::SokobanPlus) or [SavedGame](crate::SavedGame) keyed to that board. See
/// [GameBoard editing](crate::GameBoard#editing-game-boards).
///
/// | Initial board                | Board was edited             | Box was moved during game play |
/// | ---------------------------- | ---------------------------- | ------------------------------ |
/// | ![][movement_vs_transfer_01] | ![][movement_vs_transfer_02] | ![][movement_vs_transfer_03]   |
///
/// [movement_vs_transfer_01]: ../static.files/sokoban-elements/img/movement_vs_transfer_01.png
/// [movement_vs_transfer_02]: ../static.files/sokoban-elements/img/movement_vs_transfer_02.png
/// [movement_vs_transfer_03]: ../static.files/sokoban-elements/img/movement_vs_transfer_03.png
///
/// # Serde
///
/// With the `serde` feature, this serializes as a bare integer and deserializes through
/// [TryFrom](std::convert::TryFrom), so the `BoxID::MAX` bound is enforced on the way in. The same
/// applies to [GoalID], [PusherID] and [PlusID](crate::PlusID).
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "u16", into = "u16")
)]
pub struct BoxID(u16);

/// Goal identifier.
///
/// See [BoxID] docs on how these identifiers are assigned and managed.
///
/// It can't be larger than `GoalID::MAX`.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "u16", into = "u16")
)]
pub struct GoalID(u16);

/// Pusher identifier.
///
/// See [BoxID] docs on how these identifiers are assigned and managed.
///
/// It can't be larger than `PusherID::MAX`.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "u16", into = "u16")
)]
pub struct PusherID(u16);

macro_rules! implement_piece_id_construct_from_int {
    ( $PieceIdTy:ident, $ErrKind:expr, u8 ) => {
        impl From<u8> for $PieceIdTy {
            fn from(id: u8) -> Self { Self(id.into()) }
        }
    };

    ( $PieceIdTy:ident, $ErrKind:expr, u16 ) => {
        impl TryFrom<u16> for $PieceIdTy {
            type Error = PieceIdError;
            fn try_from(value: u16) -> Result<Self, Self::Error> {
                if value > Self::MAX.into() {
                    Err(PieceIdError {
                        kind:  $ErrKind,
                        value: value.to_string(),
                    })
                } else {
                    Ok(Self(value))
                }
            }
        }
    };

    ( $PieceIdTy:ident, $ErrKind:expr, $IntTy:ty ) => {
        impl TryFrom<$IntTy> for $PieceIdTy {
            type Error = PieceIdError;
            fn try_from(value: $IntTy) -> Result<Self, Self::Error> {
                u16::try_from(value)
                    .map_err(|_| {
                        PieceIdError {
                            kind:  $ErrKind,
                            value: value.to_string(),
                        }
                    })?
                    .try_into()
            }
        }
    };
}

macro_rules! implement_piece_id {
    ( $PieceIdTy:ident, $MaxConst:ident, $ErrKind:expr ) => {
        impl $PieceIdTy {
            const FIRST: u16 = 0;
            pub const MAX: u16 = $MaxConst - 1;

            pub fn new(id: u16) -> Result<Self, PieceIdError> { id.try_into() }
        }

        impl Display for $PieceIdTy {
            fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result { write!(f, "{}", self.0) }
        }

        impl Default for $PieceIdTy {
            fn default() -> Self { Self($PieceIdTy::FIRST) }
        }

        // Convert into integer types

        impl From<$PieceIdTy> for u16 {
            fn from(value: $PieceIdTy) -> Self { return value.0; }
        }

        impl From<$PieceIdTy> for usize {
            fn from(value: $PieceIdTy) -> Self { return value.0.into(); }
        }

        implement_piece_id_construct_from_int!($PieceIdTy, $ErrKind, u8);
        implement_piece_id_construct_from_int!($PieceIdTy, $ErrKind, u16);
        implement_piece_id_construct_from_int!($PieceIdTy, $ErrKind, u32);
        implement_piece_id_construct_from_int!($PieceIdTy, $ErrKind, u64);
        implement_piece_id_construct_from_int!($PieceIdTy, $ErrKind, usize);

        implement_piece_id_construct_from_int!($PieceIdTy, $ErrKind, i8);
        implement_piece_id_construct_from_int!($PieceIdTy, $ErrKind, i16);
        implement_piece_id_construct_from_int!($PieceIdTy, $ErrKind, i32);
        implement_piece_id_construct_from_int!($PieceIdTy, $ErrKind, i64);
        implement_piece_id_construct_from_int!($PieceIdTy, $ErrKind, isize);

        // Compare to integer types, ie. `BoxID == u32`
        //
        // This should not be implemented: `u32 == BoxID`.
        //
        // https://doc.rust-lang.org/std/cmp/trait.PartialEq.html#cross-crate-considerations

        impl PartialEq<u8> for $PieceIdTy {
            fn eq(&self, other: &u8) -> bool { self.0 == u16::from(*other) }
        }

        impl PartialEq<u16> for $PieceIdTy {
            fn eq(&self, other: &u16) -> bool { self.0 == *other }
        }

        impl PartialEq<u32> for $PieceIdTy {
            fn eq(&self, other: &u32) -> bool { u32::from(self.0) == *other }
        }

        impl PartialEq<u64> for $PieceIdTy {
            fn eq(&self, other: &u64) -> bool { u64::from(self.0) == *other }
        }

        impl PartialEq<usize> for $PieceIdTy {
            fn eq(&self, other: &usize) -> bool { usize::from(self.0) == *other }
        }

        impl PartialEq<i8> for $PieceIdTy {
            fn eq(&self, other: &i8) -> bool { i32::from(self.0) == i32::from(*other) }
        }

        impl PartialEq<i16> for $PieceIdTy {
            fn eq(&self, other: &i16) -> bool { i32::from(self.0) == i32::from(*other) }
        }

        impl PartialEq<i32> for $PieceIdTy {
            fn eq(&self, other: &i32) -> bool { i32::from(self.0) == *other }
        }

        impl PartialEq<i64> for $PieceIdTy {
            fn eq(&self, other: &i64) -> bool { i64::from(self.0) == *other }
        }

        impl PartialEq<isize> for $PieceIdTy {
            fn eq(&self, other: &isize) -> bool {
                match isize::try_from(self.0) {
                    Ok(self_isize) => self_isize == *other,
                    Err(_) => false,
                }
            }
        }
    };
}

implement_piece_id!(BoxID, MAX_BOXES_COUNT, PieceIdErrorKind::InvalidBoxID);
implement_piece_id!(GoalID, MAX_BOXES_COUNT, PieceIdErrorKind::InvalidGoalID);
implement_piece_id!(PusherID, MAX_PUSHERS_COUNT, PieceIdErrorKind::InvalidPusherID);

impl PartialEq<GoalID> for BoxID {
    fn eq(&self, other: &GoalID) -> bool { self.0 == other.0 }
}

impl PartialEq<BoxID> for GoalID {
    fn eq(&self, other: &BoxID) -> bool { self.0 == other.0 }
}

/// Variants of [PieceIdError].
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum PieceIdErrorKind {
    InvalidBoxID,
    InvalidGoalID,
    InvalidPusherID,
    InvalidPlusID,
}

/// Errors when working with [BoxID], [GoalID] and [PusherID].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PieceIdError {
    pub kind:  PieceIdErrorKind,
    pub value: String,
}

impl PieceIdError {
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
                    "invalid value {} for PlusID, must be in range 1 .. u16::MAX",
                    self.value
                )
            }
        }
    }
}

/// `Sokoban+` identifier for box and goal.
///
/// See [BoxID](crate::BoxID), [GoalID](crate::GoalID) and
/// [SokobanPlus](crate::SokobanPlus) for more details.
///
/// # Serde
///
/// With the `serde` feature, this serializes as a bare integer and deserializes through
/// [TryFrom](std::convert::TryFrom), so `0` is rejected. See [BoxID](crate::BoxID).
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "u16", into = "u16")
)]
pub struct PlusID(NonZeroU16);

impl PlusID {
    pub fn new(id: u16) -> Result<Self, PieceIdError> { id.try_into() }
}

impl Display for PlusID {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result { write!(f, "{}", self.0) }
}

// Convert into integer types

impl From<PlusID> for u16 {
    fn from(value: PlusID) -> Self { value.0.get() }
}

impl From<PlusID> for usize {
    fn from(value: PlusID) -> Self { value.0.get().into() }
}

macro_rules! implement_plus_id_construct_from_int {
    ( u8 ) => {
        impl TryFrom<u8> for PlusID {
            type Error = PieceIdError;
            fn try_from(value: u8) -> Result<Self, Self::Error> {
                Ok(Self(NonZeroU16::try_from(u16::from(value)).map_err(|_| {
                    PieceIdError {
                        kind:  PieceIdErrorKind::InvalidPlusID,
                        value: value.to_string(),
                    }
                })?))
            }
        }
    };

    ( u16) => {
        impl TryFrom<u16> for PlusID {
            type Error = PieceIdError;
            fn try_from(value: u16) -> Result<Self, Self::Error> {
                Ok(Self(NonZeroU16::try_from(value).map_err(|_| {
                    PieceIdError {
                        kind:  PieceIdErrorKind::InvalidPlusID,
                        value: value.to_string(),
                    }
                })?))
            }
        }
    };

    ( $IntTy:ty ) => {
        impl TryFrom<$IntTy> for PlusID {
            type Error = PieceIdError;
            fn try_from(value: $IntTy) -> Result<Self, Self::Error> {
                Ok(Self(
                    NonZeroU16::try_from(u16::try_from(value).map_err(|_| {
                        PieceIdError {
                            kind:  PieceIdErrorKind::InvalidPlusID,
                            value: value.to_string(),
                        }
                    })?)
                    .map_err(|_| {
                        PieceIdError {
                            kind:  PieceIdErrorKind::InvalidPlusID,
                            value: value.to_string(),
                        }
                    })?,
                ))
            }
        }
    };
}

implement_plus_id_construct_from_int!(u8);
implement_plus_id_construct_from_int!(u16);
implement_plus_id_construct_from_int!(u32);
implement_plus_id_construct_from_int!(u64);
implement_plus_id_construct_from_int!(usize);
implement_plus_id_construct_from_int!(i8);
implement_plus_id_construct_from_int!(i16);
implement_plus_id_construct_from_int!(i32);
implement_plus_id_construct_from_int!(i64);
implement_plus_id_construct_from_int!(isize);

// Compare to integer types, ie. `BoxID == u32`
//
// This should not be implemented: `u32 == BoxID`.
//
// https://doc.rust-lang.org/std/cmp/trait.PartialEq.html#cross-crate-considerations

impl PartialEq<u8> for PlusID {
    fn eq(&self, other: &u8) -> bool { self.0.get() == u16::from(*other) }
}

impl PartialEq<u16> for PlusID {
    fn eq(&self, other: &u16) -> bool { self.0.get() == *other }
}

impl PartialEq<u32> for PlusID {
    fn eq(&self, other: &u32) -> bool { u32::from(self.0.get()) == *other }
}

impl PartialEq<u64> for PlusID {
    fn eq(&self, other: &u64) -> bool { u64::from(self.0.get()) == *other }
}

impl PartialEq<usize> for PlusID {
    fn eq(&self, other: &usize) -> bool { usize::from(self.0.get()) == *other }
}

impl PartialEq<i8> for PlusID {
    fn eq(&self, other: &i8) -> bool { i32::from(self.0.get()) == i32::from(*other) }
}

impl PartialEq<i16> for PlusID {
    fn eq(&self, other: &i16) -> bool { i32::from(self.0.get()) == i32::from(*other) }
}

impl PartialEq<i32> for PlusID {
    fn eq(&self, other: &i32) -> bool { i32::from(self.0.get()) == *other }
}

impl PartialEq<i64> for PlusID {
    fn eq(&self, other: &i64) -> bool { i64::from(self.0.get()) == *other }
}

impl PartialEq<isize> for PlusID {
    fn eq(&self, other: &isize) -> bool {
        match isize::try_from(self.0.get()) {
            Ok(self_isize) => self_isize == *other,
            Err(_) => false,
        }
    }
}

/// Pusher on game board.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Pusher {
    pub id: PusherID,
    pub x:  usize,
    pub y:  usize,
}

/// Box (crate, container) on game board.
///
/// Yes, Rust already has a `Box` type.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Boxbox {
    pub id:      BoxID,
    pub x:       usize,
    pub y:       usize,
    pub plus_id: Option<PlusID>,
}

/// Goal on game board.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Goal {
    pub id:      GoalID,
    pub x:       usize,
    pub y:       usize,
    pub plus_id: Option<PlusID>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_box_id_can_be_constructed_from_integers() -> Result<(), PieceIdError> {
        assert!(BoxID::new(42)? == 42_u8);

        assert!(BoxID::from(42_u8) == 42_u8);
        assert!(BoxID::try_from(42_u16)? == 42_u8);
        assert!(BoxID::try_from(42_u32)? == 42_u8);
        assert!(BoxID::try_from(42_u64)? == 42_u8);
        assert!(BoxID::try_from(42_usize)? == 42_u8);

        assert!(BoxID::try_from(42_i8)? == 42_u8);
        assert!(BoxID::try_from(42_i16)? == 42_u8);
        assert!(BoxID::try_from(42_i32)? == 42_u8);
        assert!(BoxID::try_from(42_i64)? == 42_u8);
        assert!(BoxID::try_from(42_isize)? == 42_u8);

        assert!(BoxID::try_from(-1_i32).is_err());

        Ok(())
    }

    #[test]
    fn test_box_id_is_value_constrained() -> Result<(), PieceIdError> {
        assert!(BoxID::try_from(BoxID::FIRST).is_ok());
        assert!(BoxID::try_from(BoxID::MAX).is_ok());
        assert!(BoxID::default() == BoxID::FIRST);
        assert!(BoxID::try_from(usize::from(BoxID::MAX) + 1).is_err());
        assert!(BoxID::try_from(MAX_BOXES_COUNT - 1).is_ok());
        assert!(BoxID::try_from(MAX_BOXES_COUNT).is_err());

        Ok(())
    }

    #[test]
    fn test_box_id_is_comparable() -> Result<(), PieceIdError> {
        assert!(BoxID::from(0) == BoxID::from(0));
        assert!(BoxID::from(0) == 0_u8);
        assert!(BoxID::from(0) == 0_u16);
        assert!(BoxID::from(0) == 0_u32);
        assert!(BoxID::from(0) == 0_u64);
        assert!(BoxID::from(0) == 0_usize);
        assert!(BoxID::from(0) == 0_i8);
        assert!(BoxID::from(0) == 0_i16);
        assert!(BoxID::from(0) == 0_i32);
        assert!(BoxID::from(0) == 0_i64);
        assert!(BoxID::from(0) == 0_isize);

        assert!(BoxID::from(0) != BoxID::from(1));
        assert!(BoxID::from(0) != 1_u8);
        assert!(BoxID::from(0) != 1_u16);
        assert!(BoxID::from(0) != 1_u32);
        assert!(BoxID::from(0) != 1_u64);
        assert!(BoxID::from(0) != 1_usize);
        assert!(BoxID::from(0) != 1_i8);
        assert!(BoxID::from(0) != 1_i16);
        assert!(BoxID::from(0) != 1_i32);
        assert!(BoxID::from(0) != 1_i64);
        assert!(BoxID::from(0) != 1_isize);

        assert!(BoxID::from(0) == GoalID::from(0));
        assert!(BoxID::from(0) != GoalID::from(1));

        Ok(())
    }

    #[test]
    fn test_goal_id_can_be_constructed_from_integers() -> Result<(), PieceIdError> {
        assert!(GoalID::new(42)? == 42_u8);

        assert!(GoalID::from(42_u8) == 42_u8);
        assert!(GoalID::try_from(42_u16)? == 42_u8);
        assert!(GoalID::try_from(42_u32)? == 42_u8);
        assert!(GoalID::try_from(42_u64)? == 42_u8);
        assert!(GoalID::try_from(42_usize)? == 42_u8);

        assert!(GoalID::try_from(42_i8)? == 42_u8);
        assert!(GoalID::try_from(42_i16)? == 42_u8);
        assert!(GoalID::try_from(42_i32)? == 42_u8);
        assert!(GoalID::try_from(42_i64)? == 42_u8);
        assert!(GoalID::try_from(42_isize)? == 42_u8);

        assert!(GoalID::try_from(-1_i32).is_err());

        Ok(())
    }

    #[test]
    fn test_goal_id_is_value_constrained() -> Result<(), PieceIdError> {
        assert!(GoalID::try_from(GoalID::FIRST).is_ok());
        assert!(GoalID::try_from(GoalID::MAX).is_ok());
        assert!(GoalID::default() == GoalID::FIRST);
        assert!(GoalID::try_from(usize::from(GoalID::MAX) + 1).is_err());
        assert!(GoalID::try_from(MAX_BOXES_COUNT - 1).is_ok());
        assert!(GoalID::try_from(MAX_BOXES_COUNT).is_err());

        Ok(())
    }

    #[test]
    fn test_goal_id_is_comparable() -> Result<(), PieceIdError> {
        assert!(GoalID::from(0) == GoalID::from(0));
        assert!(GoalID::from(0) == 0_u8);
        assert!(GoalID::from(0) == 0_u16);
        assert!(GoalID::from(0) == 0_u32);
        assert!(GoalID::from(0) == 0_u64);
        assert!(GoalID::from(0) == 0_usize);
        assert!(GoalID::from(0) == 0_i8);
        assert!(GoalID::from(0) == 0_i16);
        assert!(GoalID::from(0) == 0_i32);
        assert!(GoalID::from(0) == 0_i64);
        assert!(GoalID::from(0) == 0_isize);

        assert!(GoalID::from(0) != GoalID::from(1));
        assert!(GoalID::from(0) != 1_u8);
        assert!(GoalID::from(0) != 1_u16);
        assert!(GoalID::from(0) != 1_u32);
        assert!(GoalID::from(0) != 1_u64);
        assert!(GoalID::from(0) != 1_usize);
        assert!(GoalID::from(0) != 1_i8);
        assert!(GoalID::from(0) != 1_i16);
        assert!(GoalID::from(0) != 1_i32);
        assert!(GoalID::from(0) != 1_i64);
        assert!(GoalID::from(0) != 1_isize);

        assert!(GoalID::from(0) == BoxID::from(0));
        assert!(GoalID::from(0) != BoxID::from(1));

        Ok(())
    }

    #[test]
    fn test_pusher_id_can_be_constructed_from_integers() -> Result<(), PieceIdError> {
        assert!(PusherID::new(42)? == 42_u8);

        assert!(PusherID::from(42_u8) == 42_u8);
        assert!(PusherID::try_from(42_u16)? == 42_u8);
        assert!(PusherID::try_from(42_u32)? == 42_u8);
        assert!(PusherID::try_from(42_u64)? == 42_u8);
        assert!(PusherID::try_from(42_usize)? == 42_u8);

        assert!(PusherID::try_from(42_i8)? == 42_u8);
        assert!(PusherID::try_from(42_i16)? == 42_u8);
        assert!(PusherID::try_from(42_i32)? == 42_u8);
        assert!(PusherID::try_from(42_i64)? == 42_u8);
        assert!(PusherID::try_from(42_isize)? == 42_u8);

        assert!(PusherID::try_from(-1_i32).is_err());

        Ok(())
    }

    #[test]
    fn test_pusher_id_is_value_constrained() -> Result<(), PieceIdError> {
        assert!(PusherID::try_from(PusherID::FIRST).is_ok());
        assert!(PusherID::try_from(PusherID::MAX).is_ok());
        assert!(PusherID::default() == PusherID::FIRST);
        assert!(PusherID::try_from(usize::from(PusherID::MAX) + 1).is_err());
        assert!(PusherID::try_from(MAX_PUSHERS_COUNT - 1).is_ok());
        assert!(PusherID::try_from(MAX_PUSHERS_COUNT).is_err());

        Ok(())
    }

    #[test]
    fn test_pusher_id_is_comparable() -> Result<(), PieceIdError> {
        assert!(PusherID::from(0) == PusherID::from(0));
        assert!(PusherID::from(0) == 0_u8);
        assert!(PusherID::from(0) == 0_u16);
        assert!(PusherID::from(0) == 0_u32);
        assert!(PusherID::from(0) == 0_u64);
        assert!(PusherID::from(0) == 0_usize);
        assert!(PusherID::from(0) == 0_i8);
        assert!(PusherID::from(0) == 0_i16);
        assert!(PusherID::from(0) == 0_i32);
        assert!(PusherID::from(0) == 0_i64);
        assert!(PusherID::from(0) == 0_isize);

        assert!(PusherID::from(0) != PusherID::from(1));
        assert!(PusherID::from(0) != 1_u8);
        assert!(PusherID::from(0) != 1_u16);
        assert!(PusherID::from(0) != 1_u32);
        assert!(PusherID::from(0) != 1_u64);
        assert!(PusherID::from(0) != 1_usize);
        assert!(PusherID::from(0) != 1_i8);
        assert!(PusherID::from(0) != 1_i16);
        assert!(PusherID::from(0) != 1_i32);
        assert!(PusherID::from(0) != 1_i64);
        assert!(PusherID::from(0) != 1_isize);

        Ok(())
    }

    #[test]
    fn test_plus_id_can_be_constructed_from_integers() -> Result<(), PieceIdError> {
        assert!(PlusID::new(42)? == 42_u8);

        assert!(PlusID::try_from(42_u8)? == 42_u8);
        assert!(PlusID::try_from(42_u16)? == 42_u8);
        assert!(PlusID::try_from(42_u32)? == 42_u8);
        assert!(PlusID::try_from(42_u64)? == 42_u8);
        assert!(PlusID::try_from(42_usize)? == 42_u8);

        assert!(PlusID::try_from(42_i8)? == 42_u8);
        assert!(PlusID::try_from(42_i16)? == 42_u8);
        assert!(PlusID::try_from(42_i32)? == 42_u8);
        assert!(PlusID::try_from(42_i64)? == 42_u8);
        assert!(PlusID::try_from(42_isize)? == 42_u8);

        assert!(PlusID::try_from(-1_i32).is_err());

        Ok(())
    }

    #[test]
    fn test_plus_id_is_value_constrained() -> Result<(), PieceIdError> {
        assert!(PlusID::new(0).is_err());
        assert!(PlusID::try_from(0_u8).is_err());
        assert!(PlusID::try_from(usize::from(u16::MAX) + 1).is_err());

        Ok(())
    }

    #[test]
    fn test_plus_id_is_comparable_to_integers() -> Result<(), PieceIdError> {
        assert!(PlusID::try_from(1_u8)? == 1_u8);
        assert!(PlusID::try_from(1_u8)? == 1_u16);
        assert!(PlusID::try_from(1_u8)? == 1_u32);
        assert!(PlusID::try_from(1_u8)? == 1_u64);
        assert!(PlusID::try_from(1_u8)? == 1_usize);
        assert!(PlusID::try_from(1_u8)? == 1_i8);
        assert!(PlusID::try_from(1_u8)? == 1_i16);
        assert!(PlusID::try_from(1_u8)? == 1_i32);
        assert!(PlusID::try_from(1_u8)? == 1_i64);
        assert!(PlusID::try_from(1_u8)? == 1_isize);

        assert!(PlusID::try_from(1_u8)? != 2_u8);
        assert!(PlusID::try_from(1_u8)? != 2_u16);
        assert!(PlusID::try_from(1_u8)? != 2_u32);
        assert!(PlusID::try_from(1_u8)? != 2_u64);
        assert!(PlusID::try_from(1_u8)? != 2_usize);
        assert!(PlusID::try_from(1_u8)? != 2_i8);
        assert!(PlusID::try_from(1_u8)? != 2_i16);
        assert!(PlusID::try_from(1_u8)? != 2_i32);
        assert!(PlusID::try_from(1_u8)? != 2_i64);
        assert!(PlusID::try_from(1_u8)? != 2_isize);

        Ok(())
    }

    #[cfg(feature = "serde")]
    mod test_piece_id_serde {
        use std::error::Error;

        use super::*;

        #[test]
        fn it_serializes_as_a_bare_integer() -> Result<(), Box<dyn Error>> {
            assert_eq!(serde_json::to_string(&BoxID::from(42_u8))?, "42");
            assert_eq!(serde_json::to_string(&GoalID::from(42_u8))?, "42");
            assert_eq!(serde_json::to_string(&PusherID::from(42_u8))?, "42");

            assert_eq!(serde_json::from_str::<BoxID>("42")?, BoxID::from(42_u8));
            assert_eq!(serde_json::from_str::<GoalID>("42")?, GoalID::from(42_u8));
            assert_eq!(serde_json::from_str::<PusherID>("42")?, PusherID::from(42_u8));

            Ok(())
        }

        #[test]
        fn it_rejects_ids_out_of_range() {
            assert!(serde_json::from_str::<BoxID>(&MAX_BOXES_COUNT.to_string()).is_err());
            assert!(serde_json::from_str::<GoalID>(&MAX_BOXES_COUNT.to_string()).is_err());
            assert!(serde_json::from_str::<PusherID>(&MAX_PUSHERS_COUNT.to_string()).is_err());

            assert!(serde_json::from_str::<BoxID>("65536").is_err());
            assert!(serde_json::from_str::<BoxID>("-1").is_err());
        }

        #[test]
        fn it_accepts_the_largest_legal_id() -> Result<(), Box<dyn Error>> {
            assert_eq!(
                serde_json::from_str::<BoxID>(&BoxID::MAX.to_string())?,
                BoxID::try_from(BoxID::MAX)?
            );
            assert_eq!(
                serde_json::from_str::<PusherID>(&PusherID::MAX.to_string())?,
                PusherID::try_from(PusherID::MAX)?
            );

            Ok(())
        }
    }

    #[cfg(feature = "serde")]
    mod test_plus_id_serde {
        use std::error::Error;

        use super::*;

        #[test]
        fn it_serializes_as_a_bare_integer() -> Result<(), Box<dyn Error>> {
            assert_eq!(serde_json::to_string(&PlusID::new(42)?)?, "42");
            assert_eq!(serde_json::from_str::<PlusID>("42")?, PlusID::new(42)?);

            Ok(())
        }

        #[test]
        fn it_rejects_ids_out_of_range() {
            assert!(serde_json::from_str::<PlusID>("0").is_err());
            assert!(serde_json::from_str::<PlusID>("65536").is_err());
            assert!(serde_json::from_str::<PlusID>("-1").is_err());
        }
    }
}
