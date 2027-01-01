mod errors;
mod plus_id;
mod validity;

use std::num::IntErrorKind;
use std::str::FromStr;

use ahash::AHashMap;
use errors::SokobanPlusInputKind;
pub use errors::{SokobanPlusSyntaxError, SokobanPlusSyntaxErrorKind};
use itertools::Itertools;
pub use plus_id::PlusID;
use regex::Regex;
pub use validity::SokobanPlusValidity;

use crate::{BoxID, GameBoard, GoalID, PieceIdError, PieceIdErrorKind};

/// Data for `Sokoban+` variant of game rules.
///
/// # `Sokoban+` rules
///
/// `Sokoban+` is slightly modified variant of game rules that changes game victory conditions.
///
/// In addition to [regular game piece identifiers](crate::BoxID), boxes and goals get additional
/// identifier, called `Sokoban+ ID`. This identifier can be a number, a color or any other kind a
/// of "tag".
///
/// Game objective then becomes the following: board is considered solved only when each box is
/// paired with goal and paired box and goal have the same `Sokoban+ ID`.
///
/// For example, any goal tagged with `Sokoban+ ID` of `9` must be paired with any box also tagged
/// as `9`.
///
/// Multiple boxes and goals may share same `Sokoban+ ID`, but the number of boxes with one
/// `Sokoban+ ID` must be equal to the number of goals with that same `Sokoban+ ID`.
///
/// Not all boxes and goals must have `Sokoban+ ID`. Box that doesn't have `Sokoban+ ID`, may be
/// paired with any goal that also doesn't have it.
///
/// For example:
///
/// | game piece ID | box Sokoban+ ID | goal Sokoban+ ID |
/// | ------------- | --------------- | ---------------- |
/// | 0             | Some(42)        | Some(42)         |
/// | 1             | None            | Some(24)         |
/// | 2             | None            | None             |
/// | 3             | Some(24)        | None             |
///
/// - box `0` must be paired with goal `0`
/// - box `1` must be paired with either goal `2` or goal `3`
/// - box `2` must be paired with either goal `2` or goal `3`
/// - box `3` must be paired with goal `1`
///
/// `Sokoban+` IDs for boxes and goals are defined by two sequences of integers called `boxorder`
/// and `goalorder`. `SokobanPlus` abstracts away working directly with `boxorder` and `goalorder`.
/// Instead, it provides API for
///
/// - [parsing Sokoban+ IDs](Self::parsed()) from strings
/// - editing [`PlusID`] of individual game pieces directly
/// - exporting `boxorder` and `goalorder` back into strings
/// - exporting `boxorder` and `goalorder` as sequences of `Option<PlusID>`
/// - [validating Sokoban+ IDs](Self::validate_for()) against a board
///
/// # Validation
///
/// `SokobanPlus` doesn't know which board it belongs to. Parsing, editing and reading it from a
/// file never check it against a board, not even when it is a part of [`Puzzle`](crate::Puzzle).
/// Therefore, it may assign IDs to boxes that don't exist, or assign an ID to a box and to no goal.
///
/// Such data is not an error, because the same puzzle can still be played without `Sokoban+` rules.
/// Before using `Sokoban+` rules, ie. in a game engine or a solver, check the data with
/// [`validate_for()`](Self::validate_for()).
///
/// # Editing the board invalidates `Sokoban+`
///
/// `Sokoban+ IDs` are assigned to [`BoxID`] and [`GoalID`], and these depend on positions of boxes
/// and goals. Mirroring, rotating or otherwise editing a board can renumber its pieces, and then
/// existing `SokobanPlus` assigns IDs to wrong ones.
///
/// **[`validate_for()`](Self::validate_for()) can't detect this.** For example, a mirrored board has
/// as many boxes and goals as before, so old `SokobanPlus` is still valid for it, although it now
/// describes a different puzzle. After editing a board, assign its `Sokoban+ IDs` again.
///
/// # Examples
///
/// `boxorder` and `goalorder` serialization / deserialization:
///
/// ```rust
/// use sokoban_elements::*;
///
/// # fn main() -> Result<(), SokobanPlusSyntaxError> {
/// let sokoban_plus = SokobanPlus::parsed("1 4 3 5", "5 3 4 1")?;
///
/// let boxorder = sokoban_plus.boxorder();
/// let goalorder = sokoban_plus.goalorder();
///
/// assert_eq!(boxorder, "1 4 3 5");
/// assert_eq!(goalorder, "5 3 4 1");
/// #     Ok(())
/// # }
/// ```
///
/// editing `Sokoban+ IDs`:
///
/// ```rust
/// use sokoban_elements::*;
///
/// # fn main() -> Result<(), PieceIdError> {
/// let mut sokoban_plus = SokobanPlus::new();
///
/// let box_id = BoxID::from(1_u8);
/// let plus_id = Some(PlusID::new(42)?);
///
/// sokoban_plus.set_box_plus_id(box_id, plus_id);
/// #     Ok(())
/// # }
/// ```
///
/// # Serde
///
/// `SokobanPlus` serializes as a pair of dense arrays with one slot per piece and
/// `null` where a piece has no `Sokoban+ ID`:
///
/// ```json
/// { "boxorder": [1, null, null, 2], "goalorder": [2, null, null, 1] }
/// ```
///
/// This deliberately does *not* reuse the textual [`boxorder()`](Self::boxorder()) /
/// [`goalorder()`](Self::goalorder()) forms, even though those round trip losslessly too. The text
/// encodes "no Sokoban+ ID" as the marker value `0`, and reading it back therefore depends on
/// which marker convention the reader picks - see [`parsed_legacy()`](Self::parsed_legacy()). The
/// array form has no marker at all: absence is `null` and every number is an ordinary ID, so the
/// wire format carries no parse mode decision.
///
/// That is what a consumer in another language gets for free. Deserializing the array yields
/// `Option<Sokoban+ ID>` per piece directly, while the text would leave every such client
/// reimplementing this crate's marker rules - which is fragile.
///
/// Both fields may be omitted, trailing `null`s are never written, and unknown fields are rejected.
/// Deserialization goes through [`set_box_plus_id()`](Self::set_box_plus_id()) /
/// [`set_goal_plus_id()`](Self::set_goal_plus_id()), so piece indexes are bound checked against
/// [`BoxID`](crate::BoxID) and [`GoalID`](crate::GoalID), also where the slot is `null`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SokobanPlus {
    boxorder:  AHashMap<u16, u16>,
    goalorder: AHashMap<u16, u16>,
}

impl SokobanPlus {
    const EXPLICIT_NO_PLUS_ID: u16 = 0;
    const LEGACY_EXPLICIT_NO_PLUS_ID: u16 = 99;

    /// Constructs "empty" `Sokoban+` instance where no boxes and no goals have `Sokoban+ ID`.
    pub fn new() -> Self {
        Self {
            boxorder:  AHashMap::default(),
            goalorder: AHashMap::default(),
        }
    }

    /// Parses serialized `Sokoban+` data.
    ///
    /// Each parsed [`PlusID`](crate::PlusID) must be integer in range `[0, PlusID::MAX]`, and
    /// neither sequence can be longer than the number of pieces that [`BoxID`] and [`GoalID`] can
    /// represent.
    ///
    /// Parser checks nothing else, because it doesn't know the board. It will successfully parse
    /// `boxorder` and `goalorder` that define more `Sokoban+ IDs` than there are boxes on the
    /// board, or more IDs for boxes than for goals. To check for that, use
    /// [`validate_for()`](Self::validate_for()).
    ///
    /// # Grammar
    ///
    /// `Sokoban+ IDs` for some puzzle are expressed as two sequences of integers called `boxorder`
    /// and `goalorder`.
    ///
    /// - if zero is present in either `boxorder` or `goalorder`, it marks a box/goal that has no
    ///   `Sokoban+ ID`
    /// - if `boxorder` or `goalorder` contains less `Sokoban+ IDs` than there are boxes/goals on
    ///   game board, then remaining game pieces get no `Sokoban+ ID` - as if they'd been marked
    ///   with `0`
    ///
    /// For example, `boxorder = "13 24 0 122 1"` maps `Sokoban+` IDs for game with 7 boxes as
    /// following:
    ///
    /// | box ID | Sokoban+ ID |
    /// | ------ | ----------- |
    /// | 0      | Some(13)    |
    /// | 1      | Some(24)    |
    /// | 2      | None        |
    /// | 3      | Some(122)   |
    /// | 4      | Some(1)     |
    /// | 5      | None        |
    /// | 6      | None        |
    ///
    /// `boxorder` and `goalorder` may explicitly state that some piece doesn't have `Sokoban+ ID`
    /// using value `0` or omitting `Sokoban+ ID` for trailing positions. For example, following
    /// sequences:
    ///
    /// - `boxorder = "42 0 0 24"`
    /// - `goalorder = "42 24"`
    ///
    /// assign `Sokoban+ IDs` like this:
    ///
    /// | box/goal ID | box Sokoban+ ID | goal Sokoban+ ID |
    /// | ----------- | --------------- | ---------------- |
    /// | 0           | Some(42)        | Some(42)         |
    /// | 1           | None            | Some(24)         |
    /// | 2           | None            | None             |
    /// | 3           | Some(24)        | None             |
    ///
    /// Note that [type implementing Sokoban+ ID](crate::PlusID) doesn't allow value `0`. Instead of
    /// using value `0`, `SokobanPlus` uses `None`.
    ///
    /// `99` is an ordinary `Sokoban+ ID` here. Some old puzzles used it as a second "no `Sokoban+
    /// ID`" marker; to read those, use [`parsed_legacy()`](Self::parsed_legacy()).
    pub fn parsed(boxorder: &str, goalorder: &str) -> Result<Self, SokobanPlusSyntaxError> {
        Self::parsed_impl(boxorder, goalorder, true)
    }

    /// Same as [`parsed()`](Self::parsed()), but with legacy behavior.
    ///
    /// For historical reasons, `Sokoban+` requires treating ID number `99` specially. In some old
    /// puzzles, `99` was used to represent `this piece doesn't have a Sokoban+ ID` value.
    ///
    /// For example, when parse by this method, these `Sokoban+` sequences:
    ///
    /// - `boxorder= 42 99 99 24`
    /// - `goalorder = 42 24`
    ///
    /// are interpreted as following:
    ///
    /// | box/goal ID | box Sokoban+ ID | goal Sokoban+ ID |
    /// | ----------- | --------------- | ---------------- |
    /// | 0           | Some(42)        | Some(42)         |
    /// | 1           | None            | Some(24)         |
    /// | 2           | None            | None             |
    /// | 3           | Some(24)        | None             |
    ///
    /// This optional legacy behavior may be selected only when parsing `boxorder` and `goalorder`.
    ///
    /// Editing `SokobanPlus` and exporting to `boxorder` and `goalorder` will not treat `99`
    /// specially:
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), PieceIdError> {
    /// let mut sokoban_plus = SokobanPlus::new();
    ///
    /// let box0 = BoxID::from(0_u8);
    /// let box1 = BoxID::from(1_u8);
    /// let plus_id = Some(PlusID::try_from(99_u16)?);
    ///
    /// sokoban_plus.set_box_plus_id(box0, None);
    /// sokoban_plus.set_box_plus_id(box1, plus_id);
    ///
    /// assert_eq!(sokoban_plus.get_box_plus_id(box0), None);
    /// assert_eq!(sokoban_plus.get_box_plus_id(box1), plus_id);
    ///
    /// let boxorder = sokoban_plus.boxorder();
    /// assert_eq!(boxorder, "0 99");
    /// #     Ok(())
    /// # }
    /// ```
    ///
    /// Therefore, to set [`PlusID`](crate::PlusID) of a piece to "doesn't have Sokoban+ ID" value,
    /// use `None`, not `99`. Setting it to `99` will designate `Sokoban+ ID` of 99 to given piece
    /// ID.
    pub fn parsed_legacy(boxorder: &str, goalorder: &str) -> Result<Self, SokobanPlusSyntaxError> {
        Self::parsed_impl(boxorder, goalorder, false)
    }

    fn parsed_impl(
        boxorder: &str, goalorder: &str, treat_99_as_plus_id: bool,
    ) -> Result<Self, SokobanPlusSyntaxError> {
        let boxorder =
            Self::parse_ids(boxorder, SokobanPlusInputKind::Boxorder, treat_99_as_plus_id)?;
        let goalorder =
            Self::parse_ids(goalorder, SokobanPlusInputKind::Goalorder, treat_99_as_plus_id)?;

        if boxorder.is_empty() && goalorder.is_empty() {
            return Ok(Self::new());
        }

        let mut retv = SokobanPlus::new();

        let mut process_ids = |data: Vec<Option<PlusID>>,
                               input_kind: SokobanPlusInputKind|
         -> Result<(), SokobanPlusSyntaxError> {
            for (idx, plus_id) in data.iter().enumerate() {
                if input_kind == SokobanPlusInputKind::Boxorder {
                    let box_id = BoxID::try_from(idx).map_err(|e| {
                        SokobanPlusSyntaxError::new(
                            0,
                            input_kind,
                            SokobanPlusSyntaxErrorKind::TooManyPlusIDs,
                            e,
                        )
                    })?;
                    retv.set_box_plus_id(box_id, *plus_id);
                } else {
                    let goal_id = GoalID::try_from(idx).map_err(|e| {
                        SokobanPlusSyntaxError::new(
                            0,
                            input_kind,
                            SokobanPlusSyntaxErrorKind::TooManyPlusIDs,
                            e,
                        )
                    })?;
                    retv.set_goal_plus_id(goal_id, *plus_id);
                }
            }

            Ok(())
        };

        process_ids(boxorder, SokobanPlusInputKind::Boxorder)?;
        process_ids(goalorder, SokobanPlusInputKind::Goalorder)?;

        Ok(retv)
    }

    /// Exports `Sokoban+ IDs` of boxes as the textual `boxorder` sequence.
    ///
    /// The sequence is dense: one position for each box from `0` up to the last box that has a
    /// `Sokoban+ ID`, with `0` in every position whose box has none. Boxes past that one are
    /// omitted entirely - per the [grammar](Self::parsed()), a missing trailing position
    /// already means "no `Sokoban+ ID`". [`SokobanPlus::new()`] exports as the empty string.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), SokobanPlusSyntaxError> {
    /// let sokoban_plus = SokobanPlus::parsed("1 0 0 2", "")?;
    ///
    /// assert_eq!(sokoban_plus.boxorder(), "1 0 0 2");
    /// assert_eq!(sokoban_plus.goalorder(), "");
    /// #     Ok(())
    /// # }
    /// ```
    ///
    /// # Round trip
    ///
    /// `SokobanPlus::parsed(&sokoban_plus.boxorder(), &sokoban_plus.goalorder())` reproduces
    /// `sokoban_plus`. The invariant is on the value, not on the string: because trailing
    /// positions are omitted, re-exporting may produce a shorter string than was parsed.
    ///
    /// Reading the exported text back with [`parsed_legacy()`](Self::parsed_legacy())
    /// instead is lossy for a [`PlusID`](crate::PlusID) of `99`, which that method reads as "no
    /// `Sokoban+ ID`".
    pub fn boxorder(&self) -> String { Self::print(&Self::plus_ids(&self.boxorder)) }

    /// Exports `Sokoban+ IDs` of goals as the textual `goalorder` sequence.
    ///
    /// See [`boxorder()`](Self::boxorder()), which is its counterpart for boxes and
    /// documents the shape of both sequences.
    pub fn goalorder(&self) -> String { Self::print(&Self::plus_ids(&self.goalorder)) }

    /// `true` if there are no `Sokoban+ IDs` assigned to any boxes or goals.
    pub fn is_empty(&self) -> bool { self.boxorder.is_empty() && self.goalorder.is_empty() }

    /// `Sokoban+ IDs` assigned to boxes, as one dense slot per box: [`None`] where a box has no ID.
    ///
    /// The typed counterpart of [`boxorder()`](Self::boxorder()), and the same expansion:
    /// interior gaps are padded, boxes past the last one that has an ID are omitted, and the result
    /// is independent of hash map iteration order. Where the textual form has to spell "no
    /// `Sokoban+ ID`" as a marker value, this one says [`None`] - so a reader needs to know nothing
    /// about the `0` / `99` conventions to decode it. That is why the serde wire format is built
    /// from this method rather than from the text.
    ///
    /// Position in the returned [`Vec`] is the box's [`BoxID`](crate::BoxID).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), SokobanPlusSyntaxError> {
    /// let sokoban_plus = SokobanPlus::parsed("1 0 0 2", "2 1")?;
    ///
    /// assert_eq!(
    ///     sokoban_plus.box_plus_ids(),
    ///     vec![PlusID::new(1).ok(), None, None, PlusID::new(2).ok()]
    /// );
    /// assert_eq!(
    ///     sokoban_plus.goal_plus_ids(),
    ///     vec![PlusID::new(2).ok(), PlusID::new(1).ok()]
    /// );
    /// # Ok(())
    /// # }
    /// ```
    pub fn box_plus_ids(&self) -> Vec<Option<PlusID>> { Self::plus_ids(&self.boxorder) }

    /// `Sokoban+ IDs` assigned to goals, as one dense slot per goal.
    ///
    /// See [`box_plus_ids()`](Self::box_plus_ids()), which is its counterpart for boxes and
    /// documents the shape of both.
    pub fn goal_plus_ids(&self) -> Vec<Option<PlusID>> { Self::plus_ids(&self.goalorder) }

    /// `Sokoban+ ID` assigned to a box, or [`None`] if it has none.
    pub fn get_box_plus_id(&self, box_id: BoxID) -> Option<PlusID> {
        self.boxorder
            .get(&box_id.into())
            .map(|val| PlusID::try_from(*val).ok())?
    }

    /// `Sokoban+ ID` assigned to a goal, or [`None`] if it has none.
    pub fn get_goal_plus_id(&self, goal_id: GoalID) -> Option<PlusID> {
        self.goalorder
            .get(&goal_id.into())
            .map(|val| PlusID::try_from(*val).ok())?
    }

    /// Sets `Sokoban+ ID` of a box, or clears it if [`None`] is given.
    pub fn set_box_plus_id(&mut self, box_id: BoxID, box_plus_id: Option<PlusID>) {
        if let Some(plus_id) = box_plus_id {
            self.boxorder.insert(box_id.into(), plus_id.into());
        } else {
            self.boxorder.remove(&box_id.into());
        }
    }

    /// Sets `Sokoban+ ID` of a goal, or clears it if [`None`] is given.
    pub fn set_goal_plus_id(&mut self, goal_id: GoalID, goal_plus_id: Option<PlusID>) {
        if let Some(plus_id) = goal_plus_id {
            self.goalorder.insert(goal_id.into(), plus_id.into());
        } else {
            self.goalorder.remove(&goal_id.into());
        }
    }

    /// Checks if `Sokoban+ IDs` are valid for `board`.
    ///
    /// The rules are:
    ///
    /// - every box and every goal that has `Sokoban+ ID` must exist on `board`. For example,
    ///   `boxorder = "0 0 1"` is invalid for a board with two boxes, because it assigns an ID to
    ///   the third one.
    /// - `boxorder` and `goalorder` must assign the same `Sokoban+ IDs`, each the same number of
    ///   times. For example, `boxorder = "1 1 3 3"` and `goalorder = "1 1 1 3"` are invalid.
    ///
    /// Pieces without `Sokoban+ ID` are ignored, so an [empty](Self::new()) `SokobanPlus` is valid
    /// for any board.
    ///
    /// Nothing in this crate calls this method for you. See
    /// [`Validation`](SokobanPlus#validation).
    ///
    /// # What it doesn't check
    ///
    /// - It can't detect IDs that became wrong because the board was edited. See [`Editing the
    ///   board invalidates Sokoban+`](SokobanPlus#editing-the-board-invalidates-sokoban).
    /// - It doesn't check `board` itself. A board that has no pusher, or has more boxes than goals,
    ///   can't be solved, but `Sokoban+ IDs` may still be valid for it.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "######",
    ///     "#@$$ #",
    ///     "# .. #",
    ///     "######",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    ///
    /// let sokoban_plus = SokobanPlus::parsed("1 2", "2 1")?;
    /// assert!(bool::from(sokoban_plus.validate_for(&board)));
    ///
    /// // Board doesn't have the third box.
    /// let sokoban_plus = SokobanPlus::parsed("0 0 1", "1")?;
    /// let validity = sokoban_plus.validate_for(&board);
    ///
    /// assert!(!bool::from(validity));
    /// assert!(validity.has_ids_of_missing_boxes);
    /// assert!(!validity.has_ids_of_missing_goals);
    /// # Ok(())
    /// # }
    /// ```
    pub fn validate_for(&self, board: &GameBoard) -> SokobanPlusValidity {
        // Dense sequences end with the last piece that has an ID, so their length is enough to tell
        // if that piece is on the board. Counting assigned IDs isn't: "0 0 1" has only one.
        let box_plus_ids = self.box_plus_ids();
        let goal_plus_ids = self.goal_plus_ids();

        SokobanPlusValidity {
            has_ids_of_missing_boxes:       box_plus_ids.len() > board.boxes_count(),
            has_ids_of_missing_goals:       goal_plus_ids.len() > board.goals_count(),
            has_different_box_and_goal_ids: !box_plus_ids
                .into_iter()
                .flatten()
                .sorted()
                .eq(goal_plus_ids.into_iter().flatten().sorted()),
        }
    }

    /// Writes the textual `boxorder` / `goalorder` form, with
    /// [`EXPLICIT_NO_PLUS_ID`](Self::EXPLICIT_NO_PLUS_ID) for every [`None`].
    ///
    /// There is no writer counterpart to [`parsed_legacy()`](Self::parsed_legacy()): "no `Sokoban+
    /// ID`" is always written as `0`, never as `99`, and `99` is written only for a real
    /// [`PlusID`](crate::PlusID) of `99`. This is by design. We want to allow intentional reading
    /// of legacy `Sokoban+` but never writing it.
    fn print(plus_ids: &[Option<PlusID>]) -> String {
        plus_ids
            .iter()
            .map(|plus_id| plus_id.map_or(Self::EXPLICIT_NO_PLUS_ID, u16::from))
            .join(" ")
    }

    /// Expands a sparse map of `Sokoban+ IDs` into a dense sequence, [`None`] for every piece that
    /// has no ID. Both the textual form and the serde wire format are made from it.
    ///
    /// Gaps must be padded, including interior ones: emitting only the values that are present
    /// would shift every later piece down and silently renumber it. Pieces past the last one that
    /// has an ID are omitted - per the [grammar](Self::parsed()), a missing trailing
    /// position already means "no `Sokoban+ ID`". The result doesn't depend on `AHashMap` iteration
    /// order.
    fn plus_ids(data: &AHashMap<u16, u16>) -> Vec<Option<PlusID>> {
        match data.keys().max() {
            None => Vec::new(),
            // `set_box_plus_id()` / `set_goal_plus_id()` and parsing are the only insertion points
            // and all of them go through a `PlusID`, so no stored value can be out of range and
            // `try_from` cannot fail here. `.ok()` is how `get_box_plus_id()` treats the same
            // value.
            Some(max_key) => {
                (0..=*max_key)
                    .map(|key| {
                        data.get(&key)
                            .and_then(|value| PlusID::try_from(*value).ok())
                    })
                    .collect()
            }
        }
    }

    /// Parses a textual sequence of `Sokoban+ IDs` into a dense vector, one slot per piece, with
    /// [`None`] where a piece has no ID.
    fn parse_ids(
        data: &str, kind: SokobanPlusInputKind, treat_99_as_plus_id: bool,
    ) -> Result<Vec<Option<PlusID>>, SokobanPlusSyntaxError> {
        let Ok(re) = Regex::new(r"[ \t,:;]+") else {
            unreachable!("internal bug, failed to create Regex instance from valid regex")
        };

        let mut retv: Vec<Option<PlusID>> = Vec::default();

        let mut last_end = 0;

        // Find all matches of the separator regex in the haystack
        for mat in re.find_iter(data) {
            let start = mat.start();
            let end = mat.end();

            // The text between the last match end and the current match start is a part of Sokoban+
            // ID
            if last_end != start {
                // println!("- Part: \"{}\" at position {}", part, last_end);
                retv.push(Self::parse_and_normalize_plus_id(
                    &data[last_end..start],
                    kind,
                    treat_99_as_plus_id,
                    last_end,
                )?);
            }

            // Update the last_end to the end of the current match (the separator)
            last_end = end;
        }

        // After the loop, the remaining text from the last_end to the end of the haystack is the
        // last part
        if last_end < data.len() {
            retv.push(Self::parse_and_normalize_plus_id(
                &data[last_end..],
                kind,
                treat_99_as_plus_id,
                last_end,
            )?);
        }

        Ok(retv)
    }

    /// Parses a single `Sokoban+ ID` from a string and normalizes it according to the rules of
    /// `Sokoban+` parsing.
    fn parse_and_normalize_plus_id(
        data: &str, input_kind: SokobanPlusInputKind, treat_99_as_plus_id: bool, pos: usize,
    ) -> Result<Option<PlusID>, SokobanPlusSyntaxError> {
        let invalid_plus_id = |e: PieceIdError| {
            SokobanPlusSyntaxError::new(
                pos,
                input_kind,
                SokobanPlusSyntaxErrorKind::InvalidPlusID,
                e,
            )
        };

        let raw_plus_id: u16 = u16::from_str(data).map_err(|e| {
            // A number too large for `u16` is also larger than `PlusID::MAX`. Reporting it from
            // here, instead of parsing into a wider type, covers numbers of any length.
            if *e.kind() == IntErrorKind::PosOverflow {
                invalid_plus_id(PieceIdError {
                    kind:  PieceIdErrorKind::InvalidPlusID,
                    value: data.to_string(),
                })
            } else {
                SokobanPlusSyntaxError::new(
                    pos,
                    input_kind,
                    SokobanPlusSyntaxErrorKind::ParseIntError,
                    e,
                )
            }
        })?;

        let normalized_raw_plus_id =
            if raw_plus_id == Self::LEGACY_EXPLICIT_NO_PLUS_ID && !treat_99_as_plus_id {
                Self::EXPLICIT_NO_PLUS_ID
            } else {
                raw_plus_id
            };

        if normalized_raw_plus_id == Self::EXPLICIT_NO_PLUS_ID {
            Ok(None)
        } else {
            PlusID::new(normalized_raw_plus_id)
                .map(Some)
                .map_err(invalid_plus_id)
        }
    }
}

mod serde_impl {
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::SokobanPlus;
    use crate::{BoxID, GoalID, PlusID};

    /// Wire format of [`SokobanPlus`]: one dense slot per piece, `null` where a piece has no
    /// `Sokoban+ ID`.
    #[derive(Serialize, Deserialize)]
    #[serde(rename = "SokobanPlus", deny_unknown_fields)]
    struct SokobanPlusRepr {
        #[serde(default)]
        boxorder: Vec<Option<PlusID>>,

        #[serde(default)]
        goalorder: Vec<Option<PlusID>>,
    }

    impl Serialize for SokobanPlus {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            // The wire format *is* the dense typed expansion, so this is the public accessor and
            // not a second copy of it.
            SokobanPlusRepr {
                boxorder:  self.box_plus_ids(),
                goalorder: self.goal_plus_ids(),
            }
            .serialize(serializer)
        }
    }

    impl<'de> Deserialize<'de> for SokobanPlus {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let repr = SokobanPlusRepr::deserialize(deserializer)?;

            let mut retv = SokobanPlus::new();

            // Going through the setters keeps piece indexes bound checked by `BoxID` / `GoalID`,
            // exactly like parsing the textual form does. That includes slots without an ID.
            for (position, plus_id) in repr.boxorder.into_iter().enumerate() {
                let box_id = BoxID::try_from(position).map_err(D::Error::custom)?;
                retv.set_box_plus_id(box_id, plus_id);
            }

            for (position, plus_id) in repr.goalorder.into_iter().enumerate() {
                let goal_id = GoalID::try_from(position).map_err(D::Error::custom)?;
                retv.set_goal_plus_id(goal_id, plus_id);
            }

            Ok(retv)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_can_be_constructed_from_boxorder_and_goalorder() -> Result<(), SokobanPlusSyntaxError> {
        let sokoban_plus = SokobanPlus::parsed("1 2 3 4 5 6", "6 5 4 3 2 1")?;

        assert_eq!(sokoban_plus.boxorder(), "1 2 3 4 5 6");
        assert_eq!(sokoban_plus.goalorder(), "6 5 4 3 2 1");

        Ok(())
    }

    #[test]
    fn it_correctly_persists_sokoban_plus_ids() -> Result<(), SokobanPlusSyntaxError> {
        let sokoban_plus = SokobanPlus::parsed("1 1 1 2 2 3", "0 3 2 2 1 1 1")?;

        assert_eq!(sokoban_plus.boxorder.get(&0), Some(&1));
        assert_eq!(sokoban_plus.boxorder.get(&1), Some(&1));
        assert_eq!(sokoban_plus.boxorder.get(&2), Some(&1));
        assert_eq!(sokoban_plus.boxorder.get(&3), Some(&2));
        assert_eq!(sokoban_plus.boxorder.get(&4), Some(&2));
        assert_eq!(sokoban_plus.boxorder.get(&5), Some(&3));
        assert_eq!(sokoban_plus.boxorder.get(&6), None);

        assert_eq!(sokoban_plus.goalorder.get(&0), None);
        assert_eq!(sokoban_plus.goalorder.get(&1), Some(&3));
        assert_eq!(sokoban_plus.goalorder.get(&2), Some(&2));
        assert_eq!(sokoban_plus.goalorder.get(&3), Some(&2));
        assert_eq!(sokoban_plus.goalorder.get(&4), Some(&1));
        assert_eq!(sokoban_plus.goalorder.get(&5), Some(&1));
        assert_eq!(sokoban_plus.goalorder.get(&6), Some(&1));

        Ok(())
    }

    /// Only [`parsed_legacy()`](SokobanPlus::parsed_legacy()) reads `99` as "no `Sokoban+ ID`";
    /// [`parsed()`](SokobanPlus::parsed()) treats it as an ordinary ID.
    #[test]
    fn it_can_handle_legacy_default_plus_id() -> Result<(), SokobanPlusSyntaxError> {
        let sokoban_plus = SokobanPlus::parsed_legacy("99 99 3", "99 3 99")?;
        assert_eq!(sokoban_plus.boxorder.get(&0), None);
        assert_eq!(sokoban_plus.boxorder.get(&1), None);
        assert_eq!(sokoban_plus.boxorder.get(&2), Some(&3));
        assert_eq!(sokoban_plus.boxorder.get(&3), None);

        assert_eq!(sokoban_plus.goalorder.get(&0), None);
        assert_eq!(sokoban_plus.goalorder.get(&1), Some(&3));
        assert_eq!(sokoban_plus.goalorder.get(&2), None);
        assert_eq!(sokoban_plus.goalorder.get(&3), None);

        let sokoban_plus = SokobanPlus::parsed("99 99 3", "99 3 99")?;
        assert_eq!(sokoban_plus.boxorder.get(&0), Some(&99));
        assert_eq!(sokoban_plus.boxorder.get(&1), Some(&99));
        assert_eq!(sokoban_plus.boxorder.get(&2), Some(&3));
        assert_eq!(sokoban_plus.boxorder.get(&3), None);

        assert_eq!(sokoban_plus.goalorder.get(&0), Some(&99));
        assert_eq!(sokoban_plus.goalorder.get(&1), Some(&3));
        assert_eq!(sokoban_plus.goalorder.get(&2), Some(&99));
        assert_eq!(sokoban_plus.goalorder.get(&3), None);

        Ok(())
    }

    /// `99` used to be lost by the default parser, making the text round trip lossy for it.
    #[test]
    fn when_a_plus_id_is_99_it_round_trips() -> Result<(), Box<dyn std::error::Error>> {
        let mut sokoban_plus = SokobanPlus::new();
        sokoban_plus.set_box_plus_id(BoxID::from(1_u8), Some(PlusID::try_from(99_u16)?));

        assert_eq!(sokoban_plus.boxorder(), "0 99");
        assert_eq!(SokobanPlus::parsed(&sokoban_plus.boxorder(), "")?, sokoban_plus);

        // Reading it as a legacy sequence is the one way to lose it, and that is now opt in.
        assert!(SokobanPlus::parsed_legacy(&sokoban_plus.boxorder(), "")?.is_empty());

        Ok(())
    }

    #[test]
    fn it_allows_being_created_from_blank_strings() -> Result<(), SokobanPlusSyntaxError> {
        let result = SokobanPlus::parsed("", "")?;
        assert!(result.is_empty());
        Ok(())
    }

    mod test_parsing_errors {
        use std::error::Error;

        use super::*;

        fn source_of(error: &SokobanPlusSyntaxError) -> Option<&PieceIdError> {
            error.source()?.downcast_ref()
        }

        #[test]
        fn when_a_plus_id_is_larger_than_max_it_errors_with_piece_id_error() {
            let too_large = (u32::from(PlusID::MAX) + 1).to_string();

            for value in [too_large.as_str(), "99999999999999999999999999"] {
                let order = format!("1 {value}");

                for result in [
                    SokobanPlus::parsed(&order, ""),
                    SokobanPlus::parsed("", &order),
                    SokobanPlus::parsed_legacy(&order, ""),
                ] {
                    let error = result.unwrap_err();

                    assert_eq!(error.kind(), SokobanPlusSyntaxErrorKind::InvalidPlusID);
                    assert_eq!(
                        source_of(&error),
                        Some(&PieceIdError {
                            kind:  PieceIdErrorKind::InvalidPlusID,
                            value: value.to_string(),
                        })
                    );
                }
            }
        }

        #[test]
        fn it_accepts_the_largest_plus_id() -> Result<(), SokobanPlusSyntaxError> {
            let sokoban_plus = SokobanPlus::parsed(&PlusID::MAX.to_string(), "")?;

            assert_eq!(sokoban_plus.box_plus_ids(), vec![PlusID::new(PlusID::MAX).ok()]);

            Ok(())
        }

        #[test]
        fn when_a_plus_id_is_not_a_number_it_errors_with_parse_int_error() {
            for value in ["x", "-1"] {
                let error = SokobanPlus::parsed(value, "").unwrap_err();

                assert_eq!(error.kind(), SokobanPlusSyntaxErrorKind::ParseIntError);
                assert!(
                    error
                        .source()
                        .is_some_and(<dyn Error>::is::<std::num::ParseIntError>)
                );
            }
        }

        #[test]
        fn when_there_are_too_many_plus_ids_it_errors_with_piece_id_error()
        -> Result<(), SokobanPlusSyntaxError> {
            let max_count = usize::from(BoxID::MAX) + 1;
            let largest_legal = "1 ".repeat(max_count);
            let too_long = "1 ".repeat(max_count + 1);

            SokobanPlus::parsed(&largest_legal, &largest_legal)?;

            for (result, kind, limit) in [
                (
                    SokobanPlus::parsed(&too_long, ""),
                    PieceIdErrorKind::InvalidBoxID,
                    "(BoxID::MAX + 1)",
                ),
                (
                    SokobanPlus::parsed("", &too_long),
                    PieceIdErrorKind::InvalidGoalID,
                    "(GoalID::MAX + 1)",
                ),
            ] {
                let error = result.unwrap_err();

                assert_eq!(error.kind(), SokobanPlusSyntaxErrorKind::TooManyPlusIDs);
                assert!(error.to_string().contains(limit));
                assert_eq!(source_of(&error).map(PieceIdError::kind), Some(kind));
            }

            Ok(())
        }
    }

    #[test]
    fn it_setter_doesnt_treat_99_specially() -> Result<(), PieceIdError> {
        let mut sokoban_plus = SokobanPlus::default();

        let piece_id = BoxID::from(2_u8);
        let plus_id = Some(PlusID::try_from(99_u16)?);

        sokoban_plus.set_box_plus_id(piece_id, plus_id);

        assert_eq!(sokoban_plus.boxorder.get(&2), Some(&99));

        Ok(())
    }

    #[test]
    fn it_prints_correct_boxorder_and_goalorder() -> Result<(), PieceIdError> {
        let mut sokoban_plus = SokobanPlus::new();

        let box_id = BoxID::from(1_u8);
        let other_box_id = BoxID::from(4_u8);
        let goal_id = GoalID::from(3_u8);
        let plus_id = Some(PlusID::try_from(42_u16)?);
        let other_plus_id = Some(PlusID::try_from(7_u16)?);

        sokoban_plus.set_box_plus_id(box_id, plus_id);
        sokoban_plus.set_box_plus_id(other_box_id, other_plus_id);
        sokoban_plus.set_goal_plus_id(goal_id, plus_id);

        let boxorder = sokoban_plus.boxorder();
        let goalorder = sokoban_plus.goalorder();

        // Leading and interior gaps are padded, pieces past the last `Sokoban+ ID` are omitted.
        assert_eq!(boxorder, "0 42 0 0 7");
        assert_eq!(goalorder, "0 0 0 42");

        Ok(())
    }

    /// An interior gap must be padded with the explicit "no `Sokoban+ ID`" marker. Emitting only
    /// the values that are present shifts every later piece down by the size of the gap, silently
    /// renumbering boxes.
    #[test]
    fn it_pads_interior_gaps_in_boxorder_and_goalorder() -> Result<(), SokobanPlusSyntaxError> {
        let sokoban_plus = SokobanPlus::parsed("1 0 0 2", "0 1 0 2 0")?;

        assert_eq!(sokoban_plus.boxorder(), "1 0 0 2");
        assert_eq!(sokoban_plus.goalorder(), "0 1 0 2");

        Ok(())
    }

    /// The round trip invariant is on the value, not on the string: trailing "no `Sokoban+ ID`"
    /// positions are omitted by design, so re-printed text may be shorter than what was parsed.
    #[test]
    fn it_round_trips_through_boxorder_and_goalorder() -> Result<(), SokobanPlusSyntaxError> {
        let cases = [
            ("1 2 3", "3 2 1"),       // no gaps
            ("0 0 1 2", "1 2"),       // leading gap
            ("1 0 0 2", "2 0 0 1"),   // interior gap
            ("1 2 0 0", "0 0 2 1"),   // trailing gap
            ("0 1 0 2 0", "0 2 0 1"), // leading, interior and trailing gap
            ("", "1 2"),              // one side empty
            ("", ""),                 // both sides empty
        ];

        for (boxorder, goalorder) in cases {
            let sokoban_plus = SokobanPlus::parsed(boxorder, goalorder)?;
            let reparsed =
                SokobanPlus::parsed(&sokoban_plus.boxorder(), &sokoban_plus.goalorder())?;

            assert_eq!(reparsed, sokoban_plus, "failed for {boxorder:?} / {goalorder:?}");
        }

        Ok(())
    }

    /// Clearing a `Sokoban+ ID` removes the piece from the map (see
    /// [`set_box_plus_id()`](SokobanPlus::set_box_plus_id())), so the printed sequence must keep a
    /// slot for it.
    #[test]
    fn when_a_plus_id_is_cleared_the_later_pieces_keep_their_positions() -> Result<(), PieceIdError>
    {
        let mut sokoban_plus = SokobanPlus::new();

        sokoban_plus.set_box_plus_id(BoxID::from(0_u8), Some(PlusID::try_from(1_u16)?));
        sokoban_plus.set_box_plus_id(BoxID::from(1_u8), Some(PlusID::try_from(2_u16)?));
        sokoban_plus.set_box_plus_id(BoxID::from(2_u8), Some(PlusID::try_from(3_u16)?));

        sokoban_plus.set_box_plus_id(BoxID::from(1_u8), None);

        assert_eq!(sokoban_plus.boxorder(), "1 0 3");
        assert_eq!(sokoban_plus.get_box_plus_id(BoxID::from(2_u8)), PlusID::new(3).ok());

        Ok(())
    }

    #[test]
    fn when_there_are_no_plus_ids_the_order_is_blank() -> Result<(), PieceIdError> {
        let mut sokoban_plus = SokobanPlus::new();

        assert_eq!(sokoban_plus.boxorder(), "");
        assert_eq!(sokoban_plus.goalorder(), "");

        sokoban_plus.set_box_plus_id(BoxID::from(0_u8), Some(PlusID::try_from(1_u16)?));

        assert_eq!(sokoban_plus.boxorder(), "1");
        assert_eq!(sokoban_plus.goalorder(), "");

        Ok(())
    }

    mod test_validate_for {
        use std::error::Error;

        use super::*;
        use crate::{MirrorAxis, Tessellation};

        /// Single row with given number of boxes and goals. Validation doesn't look at anything
        /// else.
        fn validity(
            boxorder: &str, goalorder: &str, boxes: usize, goals: usize,
        ) -> Result<SokobanPlusValidity, Box<dyn Error>> {
            let row = format!("#@{}{}#", "$".repeat(boxes), ".".repeat(goals));
            let board = GameBoard::parsed(&row, Tessellation::Sokoban)?;

            Ok(SokobanPlus::parsed(boxorder, goalorder)?.validate_for(&board))
        }

        #[test]
        fn it_accepts_same_ids_in_any_order() -> Result<(), Box<dyn Error>> {
            assert_eq!(validity("1 1 3 3", "3 1 3 1", 4, 4)?, SokobanPlusValidity::default());

            Ok(())
        }

        #[test]
        fn it_rejects_different_ids_of_boxes_and_goals() -> Result<(), Box<dyn Error>> {
            for (boxorder, goalorder) in [("1 1 3 3", "1 1 1 3"), ("1 2 3", "1 2 3 4"), ("1", "")] {
                assert_eq!(
                    validity(boxorder, goalorder, 4, 4)?,
                    SokobanPlusValidity {
                        has_different_box_and_goal_ids: true,
                        ..SokobanPlusValidity::default()
                    },
                    "failed for {boxorder:?} / {goalorder:?}"
                );
            }

            Ok(())
        }

        /// Comparing number of assigned IDs with number of pieces would accept all but the first.
        #[test]
        fn it_rejects_ids_of_pieces_that_are_not_on_board() -> Result<(), Box<dyn Error>> {
            for order in ["1 2 3", "0 0 1", "1 0 2"] {
                assert_eq!(
                    validity(order, order, 2, 2)?,
                    SokobanPlusValidity {
                        has_ids_of_missing_boxes: true,
                        has_ids_of_missing_goals: true,
                        ..SokobanPlusValidity::default()
                    },
                    "failed for {order:?}"
                );
                assert_eq!(validity(order, order, 3, 3)?, SokobanPlusValidity::default());
            }

            Ok(())
        }

        #[test]
        fn it_compares_boxes_and_goals_with_their_own_counts() -> Result<(), Box<dyn Error>> {
            assert_eq!(
                validity("0 1", "0 1", 2, 1)?,
                SokobanPlusValidity {
                    has_ids_of_missing_goals: true,
                    ..SokobanPlusValidity::default()
                }
            );
            assert_eq!(
                validity("0 1", "0 1", 1, 2)?,
                SokobanPlusValidity {
                    has_ids_of_missing_boxes: true,
                    ..SokobanPlusValidity::default()
                }
            );

            Ok(())
        }

        #[test]
        fn it_ignores_pieces_without_an_id() -> Result<(), Box<dyn Error>> {
            assert_eq!(validity("1 0 0 2", "2 1", 4, 4)?, SokobanPlusValidity::default());
            // Trailing zeros assign nothing, so there is no piece that could be missing.
            assert_eq!(validity("1 0 0", "1 0 0", 1, 1)?, SokobanPlusValidity::default());

            Ok(())
        }

        #[test]
        fn when_sokoban_plus_is_empty_it_is_valid_for_any_board() {
            for board in [
                GameBoard::new(0, 0, Tessellation::Sokoban),
                GameBoard::new(5, 5, Tessellation::Hexoban),
            ] {
                assert_eq!(
                    SokobanPlus::new().validate_for(&board),
                    SokobanPlusValidity::default()
                );
            }
        }

        /// Documented limit: IDs are on wrong pieces, but there is nothing to detect it by.
        #[test]
        fn it_does_not_detect_that_board_was_mirrored() -> Result<(), Box<dyn Error>> {
            let mut board = GameBoard::parsed("#@$*.#", Tessellation::Sokoban)?;
            let sokoban_plus = SokobanPlus::parsed("1 2", "2 1")?;
            let before = board.boxes(Some(&sokoban_plus))?;

            board.mirror(MirrorAxis::Vertical);

            let after = board.boxes(Some(&sokoban_plus))?;
            assert_eq!((before[0].x, before[0].plus_id), (2, PlusID::new(1).ok()));
            // The same box, now the second one in the row.
            assert_eq!((after[1].x, after[1].plus_id), (3, PlusID::new(2).ok()));
            assert!(bool::from(sokoban_plus.validate_for(&board)));

            Ok(())
        }

        #[test]
        fn it_describes_every_broken_rule() -> Result<(), Box<dyn Error>> {
            assert_eq!(validity("1", "1", 1, 1)?.to_string(), "valid");
            assert_eq!(
                validity("1 2", "1 3", 1, 1)?.to_string(),
                "boxorder and goalorder must assign the same Sokoban+ IDs, each the same number of \
                 times; boxorder assigns a Sokoban+ ID to a box that is not on the board; \
                 goalorder assigns a Sokoban+ ID to a goal that is not on the board"
            );

            Ok(())
        }

        #[test]
        fn it_converts_to_true_only_when_no_flag_is_set() {
            assert!(bool::from(SokobanPlusValidity::default()));

            for validity in [
                SokobanPlusValidity {
                    has_ids_of_missing_boxes: true,
                    ..SokobanPlusValidity::default()
                },
                SokobanPlusValidity {
                    has_ids_of_missing_goals: true,
                    ..SokobanPlusValidity::default()
                },
                SokobanPlusValidity {
                    has_different_box_and_goal_ids: true,
                    ..SokobanPlusValidity::default()
                },
            ] {
                assert!(!bool::from(validity));
            }
        }
    }

    mod serde {
        use std::error::Error;

        use super::*;

        fn round_tripped(sokoban_plus: &SokobanPlus) -> Result<SokobanPlus, Box<dyn Error>> {
            let json = serde_json::to_string(sokoban_plus)?;

            Ok(serde_json::from_str::<SokobanPlus>(&json)?)
        }

        #[test]
        fn it_round_trips_through_json() -> Result<(), Box<dyn Error>> {
            let sokoban_plus = SokobanPlus::parsed("1 4 3 5", "5 3 4 1")?;

            let parsed = round_tripped(&sokoban_plus)?;
            assert_eq!(parsed, sokoban_plus);
            assert_eq!(parsed.boxorder(), "1 4 3 5");
            assert_eq!(parsed.goalorder(), "5 3 4 1");

            Ok(())
        }

        #[test]
        fn it_serializes_as_dense_arrays() -> Result<(), Box<dyn Error>> {
            let mut sokoban_plus = SokobanPlus::new();
            sokoban_plus.set_box_plus_id(BoxID::from(0_u8), Some(PlusID::new(1)?));
            sokoban_plus.set_box_plus_id(BoxID::from(3_u8), Some(PlusID::new(2)?));

            assert_eq!(
                serde_json::to_string(&sokoban_plus)?,
                r#"{"boxorder":[1,null,null,2],"goalorder":[]}"#
            );

            Ok(())
        }

        /// A dropped interior gap shifts every later ID. The textual form pads them (see
        /// `it_pads_interior_gaps_in_boxorder_and_goalorder`), but nothing routes the array form
        /// through the textual one, so the array form needs a guard of its own.
        #[test]
        fn it_preserves_interior_gaps() -> Result<(), Box<dyn Error>> {
            let mut sokoban_plus = SokobanPlus::new();
            sokoban_plus.set_box_plus_id(BoxID::from(0_u8), Some(PlusID::new(1)?));
            sokoban_plus.set_box_plus_id(BoxID::from(3_u8), Some(PlusID::new(2)?));

            let parsed = round_tripped(&sokoban_plus)?;

            assert_eq!(parsed, sokoban_plus);
            assert_eq!(parsed.get_box_plus_id(BoxID::from(3_u8)), PlusID::new(2).ok());
            assert_eq!(parsed.get_box_plus_id(BoxID::from(1_u8)), None);

            Ok(())
        }

        /// `99` is a "no ID" marker only for readers that opt into it, via
        /// [`parsed_legacy()`](SokobanPlus::parsed_legacy()). The array form has no marker, so it
        /// always carries `99` as the ordinary [`PlusID`] it is.
        #[test]
        fn it_preserves_a_plus_id_of_99() -> Result<(), Box<dyn Error>> {
            let mut sokoban_plus = SokobanPlus::new();
            sokoban_plus.set_box_plus_id(BoxID::from(1_u8), Some(PlusID::new(99)?));

            let parsed = round_tripped(&sokoban_plus)?;

            assert_eq!(parsed, sokoban_plus);
            assert_eq!(parsed.get_box_plus_id(BoxID::from(1_u8)), PlusID::new(99).ok());

            Ok(())
        }

        #[test]
        fn when_sokoban_plus_is_empty_it_round_trips() -> Result<(), Box<dyn Error>> {
            let sokoban_plus = SokobanPlus::new();

            assert_eq!(
                serde_json::to_string(&sokoban_plus)?,
                r#"{"boxorder":[],"goalorder":[]}"#
            );
            assert!(round_tripped(&sokoban_plus)?.is_empty());

            Ok(())
        }

        #[test]
        fn when_orders_are_absent_they_default_to_empty() -> Result<(), Box<dyn Error>> {
            let sokoban_plus: SokobanPlus = serde_json::from_str("{}")?;

            assert!(sokoban_plus.is_empty());

            Ok(())
        }

        /// Output must not depend on `AHashMap` iteration order.
        #[test]
        fn it_serializes_deterministically() -> Result<(), Box<dyn Error>> {
            let sokoban_plus = SokobanPlus::parsed("1 4 3 5 0 2", "5 3 4 1 2 0")?;

            assert_eq!(
                serde_json::to_string(&sokoban_plus)?,
                serde_json::to_string(&sokoban_plus)?
            );

            Ok(())
        }

        #[test]
        fn it_rejects_a_plus_id_of_zero() {
            let result = serde_json::from_str::<SokobanPlus>(r#"{"boxorder": [1, 0]}"#);

            assert!(result.is_err());
        }

        /// Only the last slot holds an ID, so the piece index is the only thing that can be
        /// rejected here.
        #[test]
        fn it_rejects_piece_indexes_out_of_range() -> Result<(), Box<dyn Error>> {
            fn boxorder_of_len(len: usize) -> String {
                let mut slots = std::iter::repeat_n("null", len - 1).chain(std::iter::once("1"));

                format!(r#"{{"boxorder": [{}]}}"#, slots.join(","))
            }

            let largest_legal = usize::from(BoxID::MAX) + 1;

            let sokoban_plus: SokobanPlus = serde_json::from_str(&boxorder_of_len(largest_legal))?;
            assert_eq!(
                sokoban_plus.get_box_plus_id(BoxID::try_from(BoxID::MAX)?),
                PlusID::new(1).ok()
            );

            let result = serde_json::from_str::<SokobanPlus>(&boxorder_of_len(largest_legal + 1));
            let err = result.expect_err("index past BoxID::MAX must be rejected");
            assert!(
                err.to_string()
                    .contains(&(usize::from(BoxID::MAX) + 1).to_string())
            );

            Ok(())
        }

        /// Same as in the textual form, where an extra `0` is an error too.
        #[test]
        fn it_rejects_piece_indexes_out_of_range_even_when_they_have_no_plus_id()
        -> Result<(), Box<dyn Error>> {
            let largest_legal = usize::from(BoxID::MAX) + 1;

            for side in ["boxorder", "goalorder"] {
                let nulls = |len: usize| {
                    let slots = std::iter::repeat_n("null", len).join(",");

                    format!(r#"{{"{side}": [{slots}]}}"#)
                };

                let sokoban_plus: SokobanPlus = serde_json::from_str(&nulls(largest_legal))?;
                assert!(sokoban_plus.is_empty());

                let result = serde_json::from_str::<SokobanPlus>(&nulls(largest_legal + 1));
                assert!(result.is_err(), "{side} with too many slots must be rejected");
            }

            Ok(())
        }

        #[test]
        fn it_rejects_unknown_fields() {
            let result = serde_json::from_str::<SokobanPlus>(r#"{"boxes": [1, 2]}"#);

            assert!(result.is_err());
        }
    }
}
