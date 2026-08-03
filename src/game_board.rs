mod edges;
mod errors;
mod parser;
mod parsing_hexoban;
mod parsing_octoban;
mod parsing_sokoban;
mod parsing_trioban;
mod transform;
mod zobrist_hasher;

use std::fmt::{Display, Formatter};
use std::iter::FusedIterator;
use std::num::NonZeroU16;
use std::ops::{Index, IndexMut};

pub use edges::{HorizontalEdge, VerticalEdge};
pub use errors::{BoardSyntaxError, BoardSyntaxErrorKind};
pub(crate) use parser::is_board_line;
use parser::{
    BoardParser, BoardPrinter, BoardRect, BoardResizer, ParsedBoard, grown, normalize_dimensions,
};
use parsing_hexoban::HexobanBoardParser;
use parsing_octoban::OctobanBoardParser;
use parsing_sokoban::SokobanBoardParser;
use parsing_trioban::TriobanBoardParser;
pub(crate) use transform::BoardTransform;
pub use transform::{MirrorAxis, Rotation};
pub use zobrist_hasher::ZobristHasher;

use crate::utilities::{checked_index_1d, index_x, index_y};
use crate::{
    BoxID, GoalID, PlusID, Point2D, PusherID, Size2D, SokobanPlus, SolvingMode,
    StaticBoardAnalysis, Tessellation, TileKind,
};

/// Smallest board that can be played on.
///
/// A push needs three tiles in a line - the pusher, the box and the tile the box goes to - so
/// nothing smaller than that can ever be played, whichever shape those tiles are in.
const MIN_PLAYABLE_TILES: usize = 3;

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

/// Result of [validating](GameBoard::is_playable()) a [GameBoard].
///
/// Aggregates the ways a board can be unplayable into a single struct with a flag per cause.
/// Converting to `bool` yields the summary: `true` when no flag is set.
///
/// `Sokoban+` rules are out of scope here - see
/// [SokobanPlus::is_playable()](crate::SokobanPlus::is_playable()) for those.
///
/// # Examples
///
/// ```rust
/// use sokoban_elements::*;
///
/// # fn main() -> Result<(), BoardSyntaxError> {
/// #[rustfmt::skip]
/// let board_text = [
///     "#####",
///     "#@$$#",
///     "#####",
/// ]
/// .join("\n");
///
/// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
/// let is_playable = board.is_playable();
///
/// assert!(!bool::from(is_playable));
/// assert!(is_playable.has_no_goal);
/// assert!(is_playable.count_of_boxes_and_goals_is_not_equal);
/// assert!(!is_playable.has_no_pusher);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Hash)]
pub struct GameBoardIsPlayable {
    /// Board has no [Pusher], so there is nobody to play it.
    pub has_no_pusher: bool,

    /// Board has no [Boxbox], so there is nothing to push.
    pub has_no_box: bool,

    /// Board has no [Goal], so there is nowhere to push to.
    pub has_no_goal: bool,

    /// Board has boxes and goals, but not the same number of them, so it can never be solved.
    pub count_of_boxes_and_goals_is_not_equal: bool,

    /// Board is smaller than the smallest board a push fits on.
    pub size_is_too_small: bool,
}

impl From<GameBoardIsPlayable> for bool {
    /// `true` when no flag is set, ie. when the board is playable.
    fn from(value: GameBoardIsPlayable) -> Self {
        !value.has_no_pusher
            && !value.has_no_box
            && !value.has_no_goal
            && !value.count_of_boxes_and_goals_is_not_equal
            && !value.size_is_too_small
    }
}

impl Display for GameBoardIsPlayable {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let mut msgs: Vec<&str> = Vec::default();

        if self.size_is_too_small {
            msgs.push("board is too small to be played");
        }

        if self.has_no_pusher {
            msgs.push("board has no pusher");
        }

        if self.has_no_box {
            msgs.push("board has no box");
        }

        if self.has_no_goal {
            msgs.push("board has no goal");
        }

        if self.count_of_boxes_and_goals_is_not_equal {
            msgs.push("board doesn't have equal count of boxes and goals");
        }

        if msgs.is_empty() {
            msgs.push("playable");
        }

        write!(f, "{}", msgs.join("; "))
    }
}

/// Parsed game board for some [Tessellation](crate::Tessellation).
///
/// Encapsulates game board as 2D matrix of [TileKind](crate::TileKind).
///
/// - coordinate system origin `(0, 0)` is at the top left of board
/// - `X` axis points from left to right
/// - `Y` axis points from top to down
///
/// `GameBoard` is end result of parsing and editing game puzzles. As such it is not optimized data
/// structure playing the game, implementing game engines or game solvers. `GameBoard` is meant to
/// be used only as input for these uses and will have to be converted into more suitable data
/// structure.
///
/// `GameBoard` doesn't place any restrictions on it's width, height or on number of pushers, boxes
/// and goals. When implementing game engines or game solvers, you'll want to validate parsed
/// `GameBoard` against concrete engine or solver requirements.
///
/// Board data is always width-normalized: all rows have exactly [width()](GameBoard::width())
/// tiles. Rows shorter than board width are padded with [TileKind::Floor](crate::TileKind::Floor)
/// when parsing. This is what makes indexing by linear board position well defined.
///
/// A board with no columns is the empty board: [width()](GameBoard::width()) is zero if and only
/// if [height()](GameBoard::height()) is zero. Constructing or editing a board in a way that would
/// leave it with rows of zero length silently produces the empty board instead. There is no error
/// for this.
///
/// [BoxID](crate::BoxID), [GoalID](crate::GoalID), [PusherID](crate::PusherID) and
/// [PlusID](crate::PlusID) restrict numeric IDs that they can
/// represent. Having `GameBoard` with more pushers, boxes or goals than these can represent is
/// possible, but you will not be able to represent ids of it's pieces. Again and by design, there
/// is no mechanism in `GameBoard` to prevent this situation.
///
/// # Usage
///
/// ```rust
/// use sokoban_elements::*;
///
/// # fn main() -> Result<(), BoardSyntaxError> {
/// let board_text = [
///     "    #####",
///     "    #   #",
///     "    #$  #",
///     "  ###  $##",
///     "  #  $ $ #",
///     "### # ## #   ######",
///     "#   # ## #####  ..#",
///     "# $  $          ..#",
///     "##### ### #@##  ..#",
///     "    #     #########",
///     "    #######",
/// ]
/// .join("\n");
///
/// let mut board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
///
/// assert_eq!(board.width(), 19);
/// assert_eq!(board.height(), 11);
///
/// // tiles are read by (x, y)...
/// assert_eq!(board[(4, 0)], TileKind::Wall);
///
/// // ... or by linear board position: y * width + x
/// let position: usize = 4;
/// assert_eq!(board[position], TileKind::Wall);
///
/// // short rows are padded with floor tiles
/// assert_eq!(board[(18, 0)], TileKind::Floor);
///
/// // tiles are writable
/// board[(4, 0)] = TileKind::Floor;
/// assert_eq!(board[(4, 0)], TileKind::Floor);
///
/// // iteration is row major over ((x, y), tile) pairs
/// assert_eq!(board.iter().count(), board.width() * board.height());
/// assert_eq!(board.iter().next(), Some(((0, 0), TileKind::Floor)));
///
/// # Ok(())
/// # }
/// ```
///
/// # Editing game boards
///
/// Assume that editing invalidates everything keyed to position:
///
/// - [BoxID](crate::BoxID), [GoalID](crate::GoalID), and [PusherID](crate::PusherID) are reassigned
///   by scanning the edited board in row-major order.
/// - [SokobanPlus](crate::SokobanPlus) is keyed to those IDs and is silently invalidated.
/// - [SavedGame](crate::SavedGame) moves are directional and no longer describe the transformed
///   board. In particular, Trioban direction changes depend on each triangle's orientation and
///   cannot be repaired by substituting direction characters.
/// - [ZobristHasher](crate::ZobristHasher) values are position-keyed and do not survive editing.
///
/// Nothing in this crate detects or prevents these mismatches. Finish designing the physical
/// board first, then attach Sokoban+ data and saved games.
///
/// [rotate()](GameBoard::rotate()) applies one tessellation-specific step; see
/// [Tessellation::rotation_step_degrees()]. A transform may add one row or column because its
/// result must be re-anchored with a rigid motion of the tiling; integer translation periods are
/// exposed by [Tessellation::translation_period()]. Mirroring twice restores the original content,
/// but may retain padding added by re-anchoring. A full turn likewise takes four steps for Sokoban
/// and Octoban, and six for Hexoban and Trioban. Rotation keeps its complete bounding box; call
/// [trim()](GameBoard::trim()) separately when a tight board is wanted.
///
/// Resizing edits one edge at a time, so callers control operation order. Additions to a non-empty
/// board apply `count` exactly, removals saturate at the available size, and all four return how
/// many lines were applied. Top resizing may add one left padding column: for every odd Trioban or
/// Octoban count, and for an odd Hexoban count when the retained board spans both row parities. An
/// odd Left resize adds one top padding row on Trioban and Octoban. A removal that empties the
/// board adds no padding. Bottom and Right resizing never adds perpendicular padding.
///
/// Each count is one batched shift. Adding two Top rows to Trioban needs no padding, while two
/// separate one-row calls each add a column. Resize bounding boxes include floor cells and are not
/// tightened based on content; call [trim()](GameBoard::trim()) explicitly when wanted. Trimming
/// and normalization crop all four edges together and choose the smallest rigid anchor; if adding
/// a row or a column gives equal area, they add a column.
///
/// Once editing empties a board, the one-edge-at-a-time methods cannot grow it back: there are no
/// rows to add columns to, and rows added to a board with no columns are of zero length, which is
/// the empty board again. [grow()](GameBoard::grow()) is the way back. It grows each axis to the
/// larger of its current and its wanted size, on the Bottom and Right edges only, so it shrinks
/// nothing, moves no existing tile and adds no padding line.
///
/// [grow()](GameBoard::grow()) and [enclose()](GameBoard::enclose()) are the two resizing methods
/// that are not per-edge, because neither takes an edge to work on: `grow()` is told a size, and
/// `enclose()` derives the edges it must grow from where the play area reaches. `enclose()` walls
/// the play area in, so it is the operation that makes a board "closed";
/// [normalize()](GameBoard::normalize()) does not, and the two compose in that order.
///
/// # Serde
///
/// With the `serde` feature, `GameBoard` is a two field map of the printed board and the
/// [Tessellation] needed to parse it back:
///
/// ```json
/// { "tessellation": "Sokoban", "board": "#####\n#@$.#\n#####" }
/// ```
///
/// Deserialization goes through [parsed()](GameBoard::parsed()), so a document can never produce a
/// board that violates the width-normalization invariant. Unknown fields are rejected. The board
/// text is accepted in any form [parsed()](GameBoard::parsed()) accepts, run-length encoding
/// included, but is always written out uncompressed with visible floors.
///
/// ```rust
/// use sokoban_elements::*;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # #[cfg(feature = "serde")] {
/// #[rustfmt::skip]
/// let board_text = [
///     "#####",
///     "#@$.#",
///     "#####",
/// ]
/// .join("\n");
///
/// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
///
/// let json = serde_json::to_string(&board)?;
/// assert_eq!(serde_json::from_str::<GameBoard>(&json)?, board);
/// # }
/// #     Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameBoard {
    data:         ParsedBoard,
    tessellation: Tessellation,
}

impl GameBoard {
    /// Constructs blank board of given size, all of it's tiles being
    /// [TileKind::Floor](crate::TileKind::Floor).
    ///
    /// A board with no columns is the empty board: if either `width` or `height` is zero, both
    /// [width()](GameBoard::width()) and [height()](GameBoard::height()) of constructed board are
    /// zero.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// let board = GameBoard::new(0, 5, Tessellation::Sokoban);
    ///
    /// assert_eq!(board.width(), 0);
    /// assert_eq!(board.height(), 0);
    /// ```
    pub fn new(width: usize, height: usize, tessellation: Tessellation) -> Self {
        if width == 0 || height == 0 {
            return Self {
                data: ParsedBoard::new(),
                tessellation,
            };
        }

        let row = vec![TileKind::Floor; width];
        Self {
            data: std::iter::repeat_n(row, height).collect(),
            tessellation,
        }
    }

    pub fn tessellation(&self) -> Tessellation { self.tessellation }

    /// Parses board string in context of given [Tessellation].
    ///
    /// # Examples
    ///
    /// Constructing `GameBoard` from text:
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), BoardSyntaxError> {
    /// let board_text = [
    ///     "    #####",
    ///     "    #   #",
    ///     "    #$  #",
    ///     "  ###  $##",
    ///     "  #  $ $ #",
    ///     "### # ## #   ######",
    ///     "#   # ## #####  ..#",
    ///     "# $  $          ..#",
    ///     "##### ### #@##  ..#",
    ///     "    #     #########",
    ///     "    #######",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    /// #     Ok(())
    /// # }
    /// ```
    ///
    /// # Grammar
    ///
    /// Game board strings use following characters:
    ///
    /// | tile           | char          |
    /// | -------------- | ------------- |
    /// | Wall           | '#'           |
    /// | Pusher         | 'p', '@', 'm' |
    /// | Pusher on goal | 'P', '+', 'M' |
    /// | Box            | 'b', '$'      |
    /// | Goal           | '.' , 'o'     |
    /// | Floor          | ' ', '-', '_' |
    ///
    /// Game board strings mostly follow
    /// [SokobanYASC](https://sourceforge.net/projects/sokobanyasc/) specification:
    ///
    /// ```sok_file_format
    /// ::::::::::::::::::::::::::: Board ::::::::::::::::::::::::::
    /// ::                                                        ::
    /// :: Remarks:                                               ::
    /// ::                                                        ::
    /// ::   The first and the last non-empty square in each row  ::
    /// ::   must be a wall or a box on a goal. An empty interior ::
    /// ::   row is written with at least one "-" or "_".         ::
    /// ::                                                        ::
    /// ::   Boards may be run-length encoded (RLE), e.g.,        ::
    /// ::   "###----p.#" may be encoded as "3#4-p.#", and        ::
    /// ::   "#-#-#-##-#-#-#" may be encoded as "2(3(#-)#)".      ::
    /// ::   A row cannot be split over multiple lines.           ::
    /// ::                                                        ::
    /// ::   Rows may be combined on a single line by using "|"   ::
    /// ::   as a row separator, e.g., "--3#|3#-#|#pb.#|5#".      ::
    /// ::   A "|" at the end of a line is optional and may be    ::
    /// ::   omitted.                                             ::
    /// ```
    ///
    /// - [RLE grammar](../static.files/sokoban-elements/img/rle_grammar.svg)
    pub fn parsed(
        printed_board: &str, tessellation: Tessellation,
    ) -> Result<Self, BoardSyntaxError> {
        let mut data = match tessellation {
            Tessellation::Sokoban => SokobanBoardParser::parse(printed_board),
            Tessellation::Hexoban => HexobanBoardParser::parse(printed_board),
            Tessellation::Trioban => TriobanBoardParser::parse(printed_board),
            Tessellation::Octoban => OctobanBoardParser::parse(printed_board),
        }?;
        normalize_dimensions(&mut data);

        Ok(Self { data, tessellation })
    }

    /// Constructs board from row major slice of [TileKind](crate::TileKind).
    ///
    /// A board with no columns is the empty board: if either `width` or `height` is zero, `data`
    /// must be empty and constructed board is the empty board.
    ///
    /// # Errors
    ///
    /// [InputSizeNotMatchedByDeclaredSize](crate::BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize)
    /// when length of `data` is not exactly `width * height`. Sizes too large to be represented
    /// are reported the same way.
    pub fn parsed_from_tiles(
        data: &[TileKind], width: usize, height: usize, tessellation: Tessellation,
    ) -> Result<Self, BoardSyntaxError> {
        if width.checked_mul(height) != Some(data.len()) {
            return Err(BoardSyntaxError::new(
                BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize {
                    input:           data.len(),
                    declared_width:  width,
                    declared_height: height,
                },
            ));
        }

        // Size check above guarantees `data` is empty when either dimension is zero.
        let body: ParsedBoard = if width == 0 || height == 0 {
            ParsedBoard::new()
        } else {
            data.chunks_exact(width).map(|row| row.to_vec()).collect()
        };

        Ok(Self {
            data: body,
            tessellation,
        })
    }

    pub fn printed(&self, visible_floor: bool) -> String {
        match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::print(&self.data, visible_floor),
            Tessellation::Trioban => TriobanBoardParser::print(&self.data, visible_floor),
            Tessellation::Hexoban => HexobanBoardParser::print(&self.data, visible_floor),
            Tessellation::Octoban => OctobanBoardParser::print(&self.data, visible_floor),
        }
    }

    /// Number of board columns.
    ///
    /// Returns `0` for empty board. Board width and [height()](GameBoard::height()) are either
    /// both zero or both greater than zero.
    pub fn width(&self) -> usize {
        if self.data.is_empty() {
            0
        } else {
            self.data[0].len()
        }
    }

    /// Number of board rows.
    ///
    /// Returns `0` for empty board. Board height and [width()](GameBoard::width()) are either both
    /// zero or both greater than zero.
    pub fn height(&self) -> usize { self.data.len() }

    pub fn size(&self) -> Size2D {
        Size2D {
            width:  self.width(),
            height: self.height(),
        }
    }

    pub fn pushers_count(&self) -> usize {
        self.data
            .iter()
            .flatten()
            .filter(|&&x| x.has_pusher())
            .count()
    }

    pub fn boxes_count(&self) -> usize {
        self.data.iter().flatten().filter(|&&x| x.has_box()).count()
    }

    pub fn goals_count(&self) -> usize {
        self.data
            .iter()
            .flatten()
            .filter(|&&x| x.has_goal())
            .count()
    }

    pub fn is_blank(&self) -> bool {
        self.data
            .iter()
            .all(|row| row.iter().all(TileKind::is_empty_floor))
    }

    /// Validates that this board is a puzzle that can be played at all.
    ///
    /// `GameBoard` places no restrictions on itself - it is the end result of parsing and editing,
    /// and happily holds a board with nine pushers and no goals. Nothing in this crate calls
    /// this method on a caller's behalf either. It is here for game engines and solvers to
    /// check a board against the one requirement they all share, before doing anything with it.
    ///
    /// What it does *not* cover: whether a solution exists, whether every box can reach a goal, and
    /// `Sokoban+` rules - for those see
    /// [SokobanPlus::is_playable()](crate::SokobanPlus::is_playable()).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), BoardSyntaxError> {
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "#####",
    ///     "#@$.#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    /// assert!(bool::from(board.is_playable()));
    ///
    /// // Empty board of floor tiles: no pieces of any kind.
    /// let board = GameBoard::new(5, 5, Tessellation::Sokoban);
    /// let is_playable = board.is_playable();
    ///
    /// assert!(!bool::from(is_playable));
    /// assert_eq!(
    ///     is_playable.to_string(),
    ///     "board has no pusher; board has no box; board has no goal"
    /// );
    /// # Ok(())
    /// # }
    /// ```
    pub fn is_playable(&self) -> GameBoardIsPlayable {
        let boxes_count = self.boxes_count();
        let goals_count = self.goals_count();

        GameBoardIsPlayable {
            has_no_pusher:                         self.pushers_count() == 0,
            has_no_box:                            boxes_count == 0,
            has_no_goal:                           goals_count == 0,
            count_of_boxes_and_goals_is_not_equal: boxes_count != goals_count,
            // `Size2D::size()` saturates instead of overflowing.
            size_is_too_small:                     self.size().size() < MIN_PLAYABLE_TILES,
        }
    }

    /// All [Pusher] pieces on this board, in row major order.
    ///
    /// [PusherID](crate::PusherID) of each piece is assigned by scanning board top to bottom and
    /// each row left to right, starting from `0`. See [PusherID](crate::PusherID) docs.
    ///
    /// Tile with pusher standing on goal ([TileKind::PusherOnGoal](crate::TileKind::PusherOnGoal))
    /// yields both a `Pusher` here and a [Goal] in [goals()](GameBoard::goals()).
    ///
    /// # Errors
    ///
    /// [TooManyPushers](crate::BoardSyntaxErrorKind::TooManyPushers) when board has more pushers
    /// than [PusherID](crate::PusherID) can represent.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), BoardSyntaxError> {
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "#####",
    ///     "#@$.#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    ///
    /// let pushers = board.pushers()?;
    ///
    /// assert_eq!(pushers.len(), board.pushers_count());
    /// assert_eq!(pushers[0].id, PusherID::from(0_u8));
    /// assert_eq!((pushers[0].x, pushers[0].y), (1, 1));
    /// #     Ok(())
    /// # }
    /// ```
    pub fn pushers(&self) -> Result<Vec<Pusher>, BoardSyntaxError> {
        self.iter()
            .filter(|(_, tile)| tile.has_pusher())
            .enumerate()
            .map(|(idx, ((x, y), _))| {
                let p = StaticBoardAnalysis::build_pusher(idx, x, y)?;
                Ok(p)
            })
            .collect()
    }

    /// All [Boxbox] pieces on this board, in row major order.
    ///
    /// [BoxID](crate::BoxID) of each piece is assigned by scanning board top to bottom and each row
    /// left to right, starting from `0`. See [BoxID](crate::BoxID) docs.
    ///
    /// Tile with box standing on goal ([TileKind::BoxOnGoal](crate::TileKind::BoxOnGoal)) yields
    /// both a `Boxbox` here and a [Goal] in [goals()](GameBoard::goals()).
    ///
    /// `Sokoban+ ID` of each piece is looked up in `sokoban_plus` by assigned
    /// [BoxID](crate::BoxID). Without `sokoban_plus`, no box gets `Sokoban+ ID`. See
    /// [SokobanPlus](crate::SokobanPlus).
    ///
    /// # Errors
    ///
    /// [TooManyBoxes](crate::BoardSyntaxErrorKind::TooManyBoxes) when board has more boxes than
    /// [BoxID](crate::BoxID) can represent.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), BoardSyntaxError> {
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "#####",
    ///     "#@$*#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    ///
    /// let boxes = board.boxes(None)?;
    ///
    /// assert_eq!(boxes.len(), board.boxes_count());
    /// assert_eq!(boxes[0].id, BoxID::from(0_u8));
    /// assert_eq!((boxes[0].x, boxes[0].y), (2, 1));
    /// assert_eq!(boxes[0].plus_id, None);
    ///
    /// // box standing on goal is both a box and a goal
    /// assert_eq!((boxes[1].x, boxes[1].y), (3, 1));
    /// assert_eq!(board.goals(None)?.len(), 1);
    /// #     Ok(())
    /// # }
    /// ```
    ///
    /// Reading `Sokoban+ IDs`:
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "#####",
    ///     "#@$*#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    /// let sokoban_plus = SokobanPlus::parsed("0 42", "42 0")?;
    ///
    /// let boxes = board.boxes(Some(&sokoban_plus))?;
    ///
    /// assert_eq!(boxes[0].plus_id, None);
    /// assert_eq!(boxes[1].plus_id, Some(PlusID::new(42)?));
    /// #     Ok(())
    /// # }
    /// ```
    pub fn boxes(
        &self, sokoban_plus: Option<&SokobanPlus>,
    ) -> Result<Vec<Boxbox>, BoardSyntaxError> {
        self.iter()
            .filter(|(_, tile)| tile.has_box())
            .enumerate()
            .map(|(idx, ((x, y), _))| {
                let b = StaticBoardAnalysis::build_box(idx, x, y, sokoban_plus)?;
                Ok(b)
            })
            .collect()
    }

    /// All [Goal] pieces on this board, in row major order.
    ///
    /// [GoalID](crate::GoalID) of each piece is assigned by scanning board top to bottom and each
    /// row left to right, starting from `0`. See [GoalID](crate::GoalID) docs.
    ///
    /// Tiles with box or pusher standing on goal
    /// ([TileKind::BoxOnGoal](crate::TileKind::BoxOnGoal),
    /// [TileKind::PusherOnGoal](crate::TileKind::PusherOnGoal)) yield a `Goal` here in addition to
    /// the piece standing on it.
    ///
    /// `Sokoban+ ID` of each piece is looked up in `sokoban_plus` by assigned
    /// [GoalID](crate::GoalID). Without `sokoban_plus`, no goal gets `Sokoban+ ID`. See
    /// [SokobanPlus](crate::SokobanPlus).
    ///
    /// # Errors
    ///
    /// [TooManyGoals](crate::BoardSyntaxErrorKind::TooManyGoals) when board has more goals than
    /// [GoalID](crate::GoalID) can represent.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), BoardSyntaxError> {
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "#####",
    ///     "#+$.#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    ///
    /// let goals = board.goals(None)?;
    ///
    /// assert_eq!(goals.len(), board.goals_count());
    ///
    /// // pusher standing on goal is both a pusher and a goal
    /// assert_eq!(goals[0].id, GoalID::from(0_u8));
    /// assert_eq!((goals[0].x, goals[0].y), (1, 1));
    /// assert_eq!((goals[1].x, goals[1].y), (3, 1));
    /// #     Ok(())
    /// # }
    /// ```
    pub fn goals(&self, sokoban_plus: Option<&SokobanPlus>) -> Result<Vec<Goal>, BoardSyntaxError> {
        self.iter()
            .filter(|(_, tile)| tile.has_goal())
            .enumerate()
            .map(|(idx, ((x, y), _))| {
                let g = StaticBoardAnalysis::build_goal(idx, x, y, sokoban_plus)?;
                Ok(g)
            })
            .collect()
    }

    /// Boxes and goals of this board as `solving_mode` starts them.
    ///
    /// [SolvingMode::Forward](crate::SolvingMode::Forward) is just
    /// [boxes()](GameBoard::boxes()) and [goals()](GameBoard::goals()) taken together.
    /// [SolvingMode::Reverse](crate::SolvingMode::Reverse) starts from the solved position, so the
    /// two trade places: boxes stand on the cells that carry goals, and the cells the puzzle's own
    /// boxes started on are what they must return to.
    ///
    /// Pushers are not part of this. A switch to reverse solving mode does not move them, so
    /// [pushers()](GameBoard::pushers()) answers for either mode - and in reverse a pusher may
    /// share a cell with a box, which is why boxes, goals and pushers are separate collections
    /// rather than tiles of one board.
    ///
    /// # `Sokoban+ IDs`
    ///
    /// The `n`-th reversed [Boxbox] stands where the `n`-th [Goal] is and is tagged by
    /// `goalorder`, and the `n`-th reversed `Goal` stands where the `n`-th `Boxbox` is and is
    /// tagged by `boxorder`. That is [SokobanPlus::reversed()](crate::SokobanPlus::reversed()),
    /// and [SavedGame::is_solution()](crate::SavedGame::is_solution()) documents why the tags
    /// belong to the cells this way.
    ///
    /// This is deliberately *not* defined as "the pieces of a board with its `$` and `.` swapped".
    /// Such a board can't always be built - a pusher standing on a goal would have to become a
    /// pusher standing on a box, and there is no such [TileKind](crate::TileKind) - and building it
    /// would re-derive every `Sokoban+ ID` from the swapped scan order, which is a different and
    /// wrong pairing.
    ///
    /// # The returned IDs are re-derived
    ///
    /// [BoxID](crate::BoxID) and [GoalID](crate::GoalID) of reversed pieces number the *reversed*
    /// arrangement, so they are not interchangeable with the ones `boxes()` and `goals()` hand out.
    /// A board is free to carry unequal counts of boxes and goals, in which case the two even span
    /// different ranges. Reading a reversed `Boxbox`'s tag out of the original `SokobanPlus` by its
    /// `id` is therefore always wrong - the tag is already on the piece, and
    /// `SokobanPlus::reversed()` is what a lookup by `id` needs.
    ///
    /// # Errors
    ///
    /// [TooManyBoxes](crate::BoardSyntaxErrorKind::TooManyBoxes) or
    /// [TooManyGoals](crate::BoardSyntaxErrorKind::TooManyGoals) when a board has more pieces than
    /// the ID of the collection it lands in can represent. In
    /// [Reverse](crate::SolvingMode::Reverse) that is the goals counted against
    /// [BoxID](crate::BoxID) and the boxes against [GoalID](crate::GoalID).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "#####",
    ///     "#@$.#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    /// let sokoban_plus = SokobanPlus::parsed("42", "42")?;
    ///
    /// let (boxes, goals) = board.pieces(SolvingMode::Reverse, Some(&sokoban_plus))?;
    ///
    /// // The box starts on the goal at (3, 1), and is home on (2, 1) where the puzzle's box is.
    /// assert_eq!((boxes[0].x, boxes[0].y), (3, 1));
    /// assert_eq!((goals[0].x, goals[0].y), (2, 1));
    /// assert_eq!(boxes[0].plus_id, Some(PlusID::new(42)?));
    ///
    /// // The pusher is where it always was.
    /// let pushers = board.pushers()?;
    /// assert_eq!((pushers[0].x, pushers[0].y), (1, 1));
    /// # Ok(())
    /// # }
    /// ```
    pub fn pieces(
        &self, solving_mode: SolvingMode, sokoban_plus: Option<&SokobanPlus>,
    ) -> Result<(Vec<Boxbox>, Vec<Goal>), BoardSyntaxError> {
        match solving_mode {
            SolvingMode::Forward => Ok((self.boxes(sokoban_plus)?, self.goals(sokoban_plus)?)),
            SolvingMode::Reverse => {
                let reversed = sokoban_plus.map(SokobanPlus::reversed);
                let reversed = reversed.as_ref();

                let boxes = self
                    .iter()
                    .filter(|(_, tile)| tile.has_goal())
                    .enumerate()
                    .map(|(idx, ((x, y), _))| StaticBoardAnalysis::build_box(idx, x, y, reversed))
                    .collect::<Result<Vec<Boxbox>, _>>()?;
                let goals = self
                    .iter()
                    .filter(|(_, tile)| tile.has_box())
                    .enumerate()
                    .map(|(idx, ((x, y), _))| StaticBoardAnalysis::build_goal(idx, x, y, reversed))
                    .collect::<Result<Vec<Goal>, _>>()?;

                Ok((boxes, goals))
            }
        }
    }

    /// Row major iterator over `((x, y), tile)` pairs of this board.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// let board = GameBoard::new(3, 2, Tessellation::Sokoban);
    ///
    /// let positions: Vec<(usize, usize)> = board.iter().map(|(position, _)| position).collect();
    ///
    /// assert_eq!(positions, vec![(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)]);
    /// ```
    pub fn iter(&self) -> GameBoardIter<'_> { GameBoardIter::new(self) }

    /// Restores board data invariant after editing.
    ///
    /// Editing primitives are free to produce rows of zero length on their way to a final result;
    /// a board with no columns is the empty board. Every method editing `self.data` must call
    /// this. See `GameBoard` docs.
    fn normalize_dimensions(&mut self) { normalize_dimensions(&mut self.data); }

    fn crop(&mut self, source: BoardRect) {
        match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::crop(&mut self.data, source),
            Tessellation::Trioban => TriobanBoardParser::crop(&mut self.data, source),
            Tessellation::Hexoban => HexobanBoardParser::crop(&mut self.data, source),
            Tessellation::Octoban => OctobanBoardParser::crop(&mut self.data, source),
        }
        self.normalize_dimensions();
    }

    /// Mirrors the board across `axis` as a rigid motion of its tessellation.
    ///
    /// [MirrorAxis::Horizontal] exchanges the top and bottom edges;
    /// [MirrorAxis::Vertical] exchanges the left and right edges. Re-anchoring may add one row or
    /// column to keep tile geometry intact.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), BoardSyntaxError> {
    /// let mut board = GameBoard::parsed("@$.", Tessellation::Sokoban)?;
    /// board.mirror(MirrorAxis::Vertical);
    /// assert_eq!(board.printed(false), ".$@");
    /// # Ok(())
    /// # }
    /// ```
    pub fn mirror(&mut self, axis: MirrorAxis) {
        let transform = match axis {
            MirrorAxis::Horizontal => BoardTransform::MirrorHorizontal,
            MirrorAxis::Vertical => BoardTransform::MirrorVertical,
        };
        self.data = transform::transformed(&self.data, self.tessellation, transform);
        self.normalize_dimensions();
    }

    /// Rotates the board by one natural step of its tessellation.
    ///
    /// The step is 90 degrees for Sokoban and Octoban, and 60 degrees for Hexoban and Trioban;
    /// see [Tessellation::rotation_step_degrees()]. Rotation keeps the complete rotated bounding
    /// box and does not trim floor-only edges.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), BoardSyntaxError> {
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "@",
    ///     "$",
    ///     ".",
    /// ]
    /// .join("\n");
    /// let mut board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    /// board.rotate(Rotation::Clockwise);
    /// assert_eq!(board.printed(false), ".$@");
    /// # Ok(())
    /// # }
    /// ```
    pub fn rotate(&mut self, rotation: Rotation) {
        let transform = match rotation {
            Rotation::Clockwise => BoardTransform::RotateClockwise,
            Rotation::CounterClockwise => BoardTransform::RotateCounterClockwise,
        };
        self.data = transform::transformed(&self.data, self.tessellation, transform);
        self.normalize_dimensions();
    }

    /// Grows the board to at least `width` columns and `height` rows, filling with
    /// [TileKind::Floor](crate::TileKind::Floor).
    ///
    /// Each axis is grown independently to the larger of its current and its wanted size, so a
    /// board is never shrunk: an axis already at or past its wanted size is left alone, and a call
    /// asking for no growth on either axis is a no-op.
    ///
    /// Growth is added to the Bottom and Right edges only. Existing tiles therefore keep their
    /// `(x, y)`, and no perpendicular padding line is ever added, whatever the
    /// [Tessellation]. See [Editing game boards](GameBoard#editing-game-boards).
    ///
    /// This is also the way back from the empty board, which the one-edge-at-a-time methods cannot
    /// grow.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use std::num::NonZeroU16;
    ///
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), std::num::TryFromIntError> {
    /// let mut board = GameBoard::new(3, 2, Tessellation::Sokoban);
    ///
    /// board.grow(NonZeroU16::try_from(5)?, NonZeroU16::try_from(1)?);
    ///
    /// // width grew, height was already past the wanted one and stayed
    /// assert_eq!(board.width(), 5);
    /// assert_eq!(board.height(), 2);
    ///
    /// // editing can empty a board, and growing is the way back
    /// board.remove_columns(VerticalEdge::Left, 42);
    /// assert_eq!(board.size(), Size2D::new(0, 0));
    ///
    /// board.grow(NonZeroU16::try_from(4)?, NonZeroU16::try_from(3)?);
    /// assert_eq!(board.size(), Size2D::new(4, 3));
    /// # Ok(())
    /// # }
    /// ```
    pub fn grow(&mut self, width: NonZeroU16, height: NonZeroU16) {
        let target_width = self.width().max(usize::from(width.get()));
        let target_height = self.height().max(usize::from(height.get()));

        grown(&mut self.data, target_width, target_height);
        self.normalize_dimensions();
    }

    /// Adds `count` rows of [TileKind::Floor](crate::TileKind::Floor) to given board edge.
    ///
    /// Returns `count` when the board is non-empty. A Top addition may also add one left padding
    /// column to preserve tile geometry. See [Editing game boards](GameBoard#editing-game-boards).
    ///
    /// Does nothing to the empty board: a board with no columns can only grow rows of zero length,
    /// and a board with no columns is the empty board. Grow the empty board with
    /// [grow()](GameBoard::grow()) instead.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// let mut board = GameBoard::new(3, 2, Tessellation::Sokoban);
    ///
    /// board.add_rows(HorizontalEdge::Top, 2);
    ///
    /// assert_eq!(board.width(), 3);
    /// assert_eq!(board.height(), 4);
    /// ```
    pub fn add_rows(&mut self, edge: HorizontalEdge, count: usize) -> usize {
        let applied = match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::add_rows(&mut self.data, edge, count),
            Tessellation::Trioban => TriobanBoardParser::add_rows(&mut self.data, edge, count),
            Tessellation::Hexoban => HexobanBoardParser::add_rows(&mut self.data, edge, count),
            Tessellation::Octoban => OctobanBoardParser::add_rows(&mut self.data, edge, count),
        };
        self.normalize_dimensions();
        applied
    }

    /// Removes up to `count` rows from given board edge and returns the number removed.
    ///
    /// Removal saturates at the board height. A Top removal that retains rows may also add one left
    /// padding column to preserve tile geometry. See
    /// [Editing game boards](GameBoard#editing-game-boards).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// let mut board = GameBoard::new(3, 2, Tessellation::Sokoban);
    ///
    /// board.remove_rows(HorizontalEdge::Bottom, 1);
    /// assert_eq!(board.height(), 1);
    ///
    /// // removing more rows than there are empties the board
    /// board.remove_rows(HorizontalEdge::Bottom, 42);
    /// assert_eq!(board.width(), 0);
    /// assert_eq!(board.height(), 0);
    /// ```
    pub fn remove_rows(&mut self, edge: HorizontalEdge, count: usize) -> usize {
        let applied = match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::remove_rows(&mut self.data, edge, count),
            Tessellation::Trioban => TriobanBoardParser::remove_rows(&mut self.data, edge, count),
            Tessellation::Hexoban => HexobanBoardParser::remove_rows(&mut self.data, edge, count),
            Tessellation::Octoban => OctobanBoardParser::remove_rows(&mut self.data, edge, count),
        };
        self.normalize_dimensions();
        applied
    }

    /// Adds `count` columns of [TileKind::Floor](crate::TileKind::Floor) to given board edge.
    ///
    /// Returns `count` when the board is non-empty. An odd Left addition on Trioban or Octoban also
    /// adds one top padding row to preserve tile geometry. See
    /// [Editing game boards](GameBoard#editing-game-boards).
    ///
    /// Does nothing to the empty board, which has no rows to add columns to. Grow the empty board
    /// with [grow()](GameBoard::grow()) instead.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// let mut board = GameBoard::new(3, 2, Tessellation::Sokoban);
    ///
    /// board.add_columns(VerticalEdge::Right, 4);
    ///
    /// assert_eq!(board.width(), 7);
    /// assert_eq!(board.height(), 2);
    /// ```
    pub fn add_columns(&mut self, edge: VerticalEdge, count: usize) -> usize {
        let applied = match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::add_columns(&mut self.data, edge, count),
            Tessellation::Trioban => TriobanBoardParser::add_columns(&mut self.data, edge, count),
            Tessellation::Hexoban => HexobanBoardParser::add_columns(&mut self.data, edge, count),
            Tessellation::Octoban => OctobanBoardParser::add_columns(&mut self.data, edge, count),
        };
        self.normalize_dimensions();
        applied
    }

    /// Removes up to `count` columns from given board edge and returns the number removed.
    ///
    /// Removal saturates at the board width. An odd Left removal that retains columns on Trioban or
    /// Octoban also adds one top padding row to preserve tile geometry. Removing all columns also
    /// removes the rows, because a board with no columns is the empty board. See
    /// [Editing game boards](GameBoard#editing-game-boards).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// let mut board = GameBoard::new(3, 2, Tessellation::Sokoban);
    ///
    /// board.remove_columns(VerticalEdge::Left, 1);
    /// assert_eq!(board.width(), 2);
    ///
    /// board.remove_columns(VerticalEdge::Left, 2);
    /// assert_eq!(board.width(), 0);
    /// assert_eq!(board.height(), 0);
    /// ```
    pub fn remove_columns(&mut self, edge: VerticalEdge, count: usize) -> usize {
        let applied = match self.tessellation {
            Tessellation::Sokoban => {
                SokobanBoardParser::remove_columns(&mut self.data, edge, count)
            }
            Tessellation::Trioban => {
                TriobanBoardParser::remove_columns(&mut self.data, edge, count)
            }
            Tessellation::Hexoban => {
                HexobanBoardParser::remove_columns(&mut self.data, edge, count)
            }
            Tessellation::Octoban => {
                OctobanBoardParser::remove_columns(&mut self.data, edge, count)
            }
        };
        self.normalize_dimensions();
        applied
    }

    /// Removes "outer" floor-only rows and columns in one geometry-preserving crop.
    ///
    /// A tile is retained when it is not
    /// [empty floor](crate::TileKind::is_empty_floor()) - walls, boxes, goals and pushers all
    /// count, so a goal-only or pusher-only edge line survives trimming.
    ///
    /// The result is the smallest rigidly anchored rectangle. It may retain one padding row or
    /// column when the tight rectangle would change tile geometry. See
    /// [Editing game boards](GameBoard#editing-game-boards).
    ///
    /// Trimming leaves the [empty board](Self::new()) exactly when there is nothing to retain,
    /// which is what [is_blank()](Self::is_blank()) reports.
    pub fn trim(&mut self) {
        match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::trim(&mut self.data),
            Tessellation::Trioban => TriobanBoardParser::trim(&mut self.data),
            Tessellation::Hexoban => HexobanBoardParser::trim(&mut self.data),
            Tessellation::Octoban => OctobanBoardParser::trim(&mut self.data),
        }
        self.normalize_dimensions();
    }

    /// Surrounds the play area with walls, growing the board where there is no room for them.
    ///
    /// [StaticBoardAnalysis::flood_fill()](crate::StaticBoardAnalysis::flood_fill()) stops at walls
    /// and at the board edge, so the play area is *always* confined by the two together. A board is
    /// "closed" exactly when the edge is not doing any of that work, which is what
    /// [StaticBoardAnalysis::is_playable_area_confined()](crate::StaticBoardAnalysis::is_playable_area_confined())
    /// reports and what this method establishes. There is no need to reconstruct anything inward:
    /// every on-board position next to the play area and not in it is already a wall, because that
    /// is why the flood stopped there.
    ///
    /// One row or column is added to each edge the play area reaches, and then every
    /// [empty floor](crate::TileKind::is_empty_floor()) tile on the resulting outer edge becomes a
    /// [Wall](crate::TileKind::Wall). Edges are grown Bottom, Right, Top, Left, because only Top
    /// and Left shift content and may add a perpendicular padding line - see
    /// [Editing game boards](GameBoard#editing-game-boards). Those padding lines are floor too, so
    /// walling the outer edge afterwards seals them without tracking where they landed.
    ///
    /// Nothing is overwritten but floor, so no piece, goal or wall is ever lost. Two consequences:
    ///
    /// - Dead floor on an edge that was *not* grown becomes wall as well. It lies outside the play
    ///   area, so the puzzle is unchanged, and it only happens on a board that was leaking
    ///   somewhere - an already closed board is left exactly as it is, which makes this method
    ///   idempotent.
    /// - The result is not tightened. Follow with [trim()](Self::trim()) or
    ///   [normalize()](Self::normalize()) when a tight board is wanted.
    ///
    /// A board with no [Pusher] has no play area to enclose and is left untouched, as is the empty
    /// board.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), BoardSyntaxError> {
    /// // The pusher can walk off the top of this board, so the top is not a wall's job yet.
    /// #[rustfmt::skip]
    /// let board_text = [
    ///     "#-@-#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// let mut board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
    /// board.enclose()?;
    ///
    /// #[rustfmt::skip]
    /// let enclosed = [
    ///     "#####",
    ///     "#-@-#",
    ///     "#####",
    /// ]
    /// .join("\n");
    ///
    /// assert_eq!(board.printed(true), enclosed);
    ///
    /// // Enclosing an already closed board changes nothing.
    /// board.enclose()?;
    /// assert_eq!(board.printed(true), enclosed);
    /// #     Ok(())
    /// # }
    /// ```
    pub fn enclose(&mut self) -> Result<(), BoardSyntaxError> {
        let analysis = StaticBoardAnalysis::new(
            self.iter().map(|(_, t)| t),
            self.size(),
            self.tessellation,
            None,
        )?;

        // No play area means nothing to enclose: a board with no pusher, or the empty board.
        let Some((top_left, bottom_right)) = analysis.playable_area().bounds() else {
            return Ok(());
        };

        // The bounding box of the play area touches an edge exactly when some playable position
        // lies on it.
        let touches_top = top_left.y == 0;
        let touches_left = top_left.x == 0;
        let touches_bottom = bottom_right.y.saturating_add(1) >= self.height();
        let touches_right = bottom_right.x.saturating_add(1) >= self.width();

        if !(touches_top || touches_bottom || touches_left || touches_right) {
            return Ok(());
        }

        if touches_bottom {
            self.add_rows(HorizontalEdge::Bottom, 1);
        }
        if touches_right {
            self.add_columns(VerticalEdge::Right, 1);
        }
        if touches_top {
            self.add_rows(HorizontalEdge::Top, 1);
        }
        if touches_left {
            self.add_columns(VerticalEdge::Left, 1);
        }

        let (width, height) = (self.width(), self.height());
        for y in 0..height {
            for x in 0..width {
                let is_outer_edge = x == 0
                    || y == 0
                    || x.saturating_add(1) == width
                    || y.saturating_add(1) == height;
                if is_outer_edge && self[(x, y)].is_empty_floor() {
                    self[(x, y)] = TileKind::Wall;
                }
            }
        }

        self.normalize_dimensions();

        Ok(())
    }

    /// All non-playable tiles are replaced by floors and missing walls around play area are
    /// reconstructed.
    ///
    /// The reconstructed board is cropped once using the same smallest rigid anchor as
    /// [trim()](Self::trim). The crop is the bounding box of everything this method keeps: the play
    /// area plus the reconstructed walls confining it.
    ///
    /// This does **not** make a board closed. A play area that reaches the board edge is confined
    /// there by the edge itself rather than by a wall, and those edge tiles are kept as they are -
    /// no wall is invented around them. [enclose()](Self::enclose()) is the operation that makes
    /// room and walls them, and the two compose: `board.enclose()?; board.normalize()?;`.
    ///
    /// A board with no [Pusher] has no play area to normalize around, and is left untouched. Ask
    /// [is_playable()](Self::is_playable()) beforehand if that matters to the caller.
    ///
    /// ![](../static.files/sokoban-elements/img/playable_area2.png)
    ///
    /// becomes
    ///
    /// ![](../static.files/sokoban-elements/img/normalized_board.png)
    ///
    /// # Todo
    ///
    /// Following is the stuff that SokobanYASC does, see what we can implement too
    ///
    /// - fill jagged (i.e., "stair-case" like) wall edges
    /// - remove redundant walls and floors,
    /// - remove unused boxes and goals
    /// - change immovable boxes on non goal squares to walls
    /// - change immovable boxes on goal squares to walls
    /// - fill unnecessary illegal box squares
    pub fn normalize(&mut self) -> Result<(), BoardSyntaxError> {
        let analysis = StaticBoardAnalysis::new(
            self.iter().map(|(_, t)| t),
            self.size(),
            self.tessellation,
            None,
        )?;
        let significant_walls = analysis.significant_walls();

        // Everything this method keeps: the play area itself plus the walls confining it. The crop
        // below has to be anchored on this same set - anchoring it on the significant walls alone
        // discards playable tiles that reach the board edge, which have no off-board neighbor that
        // could become a significant wall.
        let mut retained = significant_walls.clone();
        for pos in analysis.playable_area().iter() {
            retained.add_point(pos);
        }

        // No pusher means no play area, and therefore no significant walls either: there is nothing
        // to normalize around, so leave the board alone rather than floor every tile of it. Nothing
        // is mutated on this path, so `normalize_dimensions()` has nothing to fix up.
        let Some((top_left, bottom_right)) = retained.bounds() else {
            return Ok(());
        };

        // Replace all non-playable tiles with floor
        let tmp: Vec<Point2D> = self
            .iter()
            .filter_map(|((x, y), _)| {
                let pos = Point2D::new(x, y);
                if retained.contains(pos) {
                    None
                } else {
                    Some(pos)
                }
            })
            .collect();
        for pos in tmp {
            self[(pos.x, pos.y)] = TileKind::Floor;
        }

        // reconstruct missing walls
        for pos in significant_walls.iter() {
            self[(pos.x, pos.y)] = TileKind::Wall;
        }

        self.crop(BoardRect {
            left:   top_left.x,
            top:    top_left.y,
            width:  bottom_right.x.saturating_sub(top_left.x).saturating_add(1),
            height: bottom_right.y.saturating_sub(top_left.y).saturating_add(1),
        });

        Ok(())
    }
}

// ----------------------------------------
// Index
// ----------------------------------------

impl Index<(usize, usize)> for GameBoard {
    type Output = TileKind;

    /// `index` is `(x, y)`
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside of board.
    #[allow(clippy::panic)]
    fn index(&self, index: (usize, usize)) -> &Self::Output {
        self.data
            .get(index.1)
            .and_then(|row| row.get(index.0))
            .unwrap_or_else(|| panic!("Invalid GameBoard index {index:?}!"))
    }
}

impl IndexMut<(usize, usize)> for GameBoard {
    /// `index` is `(x, y)`
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside of board.
    #[allow(clippy::panic)]
    fn index_mut(&mut self, index: (usize, usize)) -> &mut Self::Output {
        self.data
            .get_mut(index.1)
            .and_then(|row| row.get_mut(index.0))
            .unwrap_or_else(|| panic!("Invalid GameBoard index {index:?}!"))
    }
}

impl Index<usize> for GameBoard {
    type Output = TileKind;

    /// `index` is linear board position: `y * width + x`
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside of board.
    #[allow(clippy::panic)]
    fn index(&self, index: usize) -> &Self::Output {
        let width = self.width();
        if width == 0 {
            panic!("Invalid GameBoard index {index}!");
        }

        self.data
            .get(index_y(index, width))
            .and_then(|row| row.get(index_x(index, width)))
            .unwrap_or_else(|| panic!("Invalid GameBoard index {index}!"))
    }
}

impl IndexMut<usize> for GameBoard {
    /// `index` is linear board position: `y * width + x`
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside of board.
    #[allow(clippy::panic)]
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        let width = self.width();
        if width == 0 {
            panic!("Invalid GameBoard index {index}!");
        }

        self.data
            .get_mut(index_y(index, width))
            .and_then(|row| row.get_mut(index_x(index, width)))
            .unwrap_or_else(|| panic!("Invalid GameBoard index {index}!"))
    }
}

impl Index<Point2D> for GameBoard {
    type Output = TileKind;

    /// `index` is [Point2D](crate::Point2D) of the tile.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside of board.
    #[allow(clippy::panic)]
    fn index(&self, index: Point2D) -> &Self::Output {
        // Rows are indexed directly instead of through `Point2D::idx()`: that one saturates, so an
        // off board `x` would alias onto an on board tile instead of panicking.
        self.data
            .get(index.y)
            .and_then(|row| row.get(index.x))
            .unwrap_or_else(|| panic!("Invalid GameBoard index {index}!"))
    }
}

impl IndexMut<Point2D> for GameBoard {
    /// `index` is [Point2D](crate::Point2D) of the tile.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside of board.
    #[allow(clippy::panic)]
    fn index_mut(&mut self, index: Point2D) -> &mut Self::Output {
        self.data
            .get_mut(index.y)
            .and_then(|row| row.get_mut(index.x))
            .unwrap_or_else(|| panic!("Invalid GameBoard index {index}!"))
    }
}

// ----------------------------------------
// Iterator
// ----------------------------------------

/// Row major iterator over `((x, y), tile)` pairs of [GameBoard](crate::GameBoard).
#[derive(Debug, Clone, PartialEq)]
pub struct GameBoardIter<'a> {
    src:    &'a GameBoard,
    width:  usize,
    height: usize,
    x:      usize,
    y:      usize,
}

impl<'a> GameBoardIter<'a> {
    fn new(src: &'a GameBoard) -> Self {
        Self {
            src,
            width: src.width(),
            height: src.height(),
            x: 0,
            y: 0,
        }
    }
}

impl Iterator for GameBoardIter<'_> {
    type Item = ((usize, usize), TileKind);

    fn next(&mut self) -> Option<Self::Item> {
        if self.x >= self.width || self.y >= self.height {
            return None;
        }

        let position = (self.x, self.y);
        let tile = self.src[position];

        self.x += 1;
        if self.x == self.width {
            self.x = 0;
            self.y += 1;
        }

        Some((position, tile))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let total = self.width.saturating_mul(self.height);
        let consumed = checked_index_1d(self.x, self.y, self.width).unwrap_or(total);
        let remaining = total.saturating_sub(consumed);

        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for GameBoardIter<'_> {}

impl FusedIterator for GameBoardIter<'_> {}

impl<'a> IntoIterator for &'a GameBoard {
    type IntoIter = GameBoardIter<'a>;
    type Item = ((usize, usize), TileKind);

    fn into_iter(self) -> Self::IntoIter { self.iter() }
}

#[cfg(feature = "serde")]
mod serde_impl {
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::GameBoard;
    use crate::Tessellation;

    /// Wire format of [GameBoard]: the printed board plus the [Tessellation] needed to parse it
    /// back.
    #[derive(Serialize, Deserialize)]
    #[serde(rename = "GameBoard", deny_unknown_fields)]
    struct GameBoardRepr {
        tessellation: Tessellation,
        board:        String,
    }

    impl Serialize for GameBoard {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            // `printed(true)` is mandatory, not cosmetic: with `false`, the default printer trims
            // trailing `TileKind::Floor` from every row, so board width is lost. It also
            // guarantees no printed row is blank. Hexoban ignores the flag and always prints
            // visible floors.
            GameBoardRepr {
                tessellation: self.tessellation,
                board:        self.printed(true),
            }
            .serialize(serializer)
        }
    }

    impl<'de> Deserialize<'de> for GameBoard {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let repr = GameBoardRepr::deserialize(deserializer)?;

            // Parsing (rather than assembling `data` directly) is what keeps the
            // width-normalization invariant intact.
            GameBoard::parsed(&repr.board, repr.tessellation).map_err(D::Error::custom)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::error::Error;

    use indoc::indoc;

    use super::*;

    fn board_text() -> String {
        [
            "    #####",
            "    #   #",
            "    #$  #",
            "  ###  $##",
            "  #  $ $ #",
            "### # ## #   ######",
            "#   # ## #####  ..#",
            "# $  $          ..#",
            "##### ### #@##  ..#",
            "    #     #########",
            "    #######",
        ]
        .join("\n")
    }

    fn board() -> Result<GameBoard, BoardSyntaxError> {
        GameBoard::parsed(&board_text(), Tessellation::Sokoban)
    }

    const ALL_TESSELLATIONS: [Tessellation; 4] = [
        Tessellation::Sokoban,
        Tessellation::Hexoban,
        Tessellation::Trioban,
        Tessellation::Octoban,
    ];

    /// Board data invariant: all rows have exactly `width()` tiles and a board with no columns is
    /// the empty board.
    fn assert_invariant(board: &GameBoard) {
        assert!(
            board.data.iter().all(|row| row.len() == board.width()),
            "rows are not width-normalized: {:?}",
            board.data
        );
        assert_eq!(
            board.width() == 0,
            board.height() == 0,
            "board is {}x{}, but a board with no columns must have no rows",
            board.width(),
            board.height()
        );
        assert_eq!(board.iter().count(), board.width() * board.height());
    }

    fn assert_empty(board: &GameBoard) {
        assert_invariant(board);
        assert_eq!(board.width(), 0);
        assert_eq!(board.height(), 0);
        assert!(board.data.is_empty());
        assert!(board.iter().next().is_none());
    }

    #[test]
    fn it_reports_width_and_height_of_non_square_board() -> Result<(), BoardSyntaxError> {
        let board = board()?;

        assert_eq!(board.width(), 19);
        assert_eq!(board.height(), 11);

        Ok(())
    }

    #[test]
    fn it_pads_short_rows_to_board_width() -> Result<(), BoardSyntaxError> {
        let board =
            GameBoard::parsed(&["###", "#@#####", "###"].join("\n"), Tessellation::Sokoban)?;

        assert_eq!(board.width(), 7);
        assert_eq!(board.height(), 3);
        assert_eq!(board.iter().count(), 21);

        // row 0 is only 3 characters long in board text
        assert_eq!(board[(6, 0)], TileKind::Floor);

        Ok(())
    }

    #[test]
    fn it_reads_tiles_by_x_and_y() -> Result<(), BoardSyntaxError> {
        let board = board()?;

        assert_eq!(board[(0, 0)], TileKind::Floor);
        assert_eq!(board[(4, 0)], TileKind::Wall);
        assert_eq!(board[(5, 2)], TileKind::Box);
        assert_eq!(board[(16, 6)], TileKind::Goal);
        assert_eq!(board[(11, 8)], TileKind::Pusher);

        Ok(())
    }

    /// Width-normalization pads short rows with floor tiles. Printing without visible floor trims
    /// them back, so it round trips to original board text. Printing with visible floor renders
    /// them, so all printed lines have equal length.
    #[test]
    fn when_rows_are_padded_only_visible_floor_printing_shows_it() -> Result<(), BoardSyntaxError> {
        let board = board()?;

        assert_eq!(board.printed(false), board_text());

        let printed = board.printed(true);
        assert!(
            printed
                .split('\n')
                .all(|line| line.chars().count() == board.width())
        );
        assert_eq!(
            GameBoard::parsed(&printed, Tessellation::Sokoban)?,
            board,
            "printing with visible floor must round trip"
        );

        Ok(())
    }

    #[test]
    fn when_indexed_by_position_it_matches_indexing_by_x_and_y() -> Result<(), BoardSyntaxError> {
        let board = board()?;

        for y in 0..board.height() {
            for x in 0..board.width() {
                assert_eq!(board[(x, y)], board[y * board.width() + x]);
            }
        }

        Ok(())
    }

    #[test]
    fn it_writes_tiles_by_x_and_y() -> Result<(), BoardSyntaxError> {
        let mut board = board()?;
        let boxes_count = board.boxes_count();

        assert_eq!(board[(0, 0)], TileKind::Floor);

        board[(0, 0)] = TileKind::Box;

        assert_eq!(board[(0, 0)], TileKind::Box);
        assert_eq!(board.boxes_count(), boxes_count + 1);

        Ok(())
    }

    #[test]
    fn it_writes_tiles_by_linear_position() -> Result<(), BoardSyntaxError> {
        let mut board = board()?;
        let position: usize = 4;

        assert_eq!(board[position], TileKind::Wall);

        board[position] = TileKind::Goal;

        assert_eq!(board[position], TileKind::Goal);
        assert_eq!(board[(4, 0)], TileKind::Goal);

        Ok(())
    }

    #[test]
    fn it_reads_tiles_by_point() -> Result<(), BoardSyntaxError> {
        let board = board()?;

        assert_eq!(board[Point2D::new(0, 0)], TileKind::Floor);
        assert_eq!(board[Point2D::new(4, 0)], TileKind::Wall);
        assert_eq!(board[Point2D::new(5, 2)], TileKind::Box);
        assert_eq!(board[Point2D::new(16, 6)], TileKind::Goal);
        assert_eq!(board[Point2D::new(11, 8)], TileKind::Pusher);

        Ok(())
    }

    #[test]
    fn when_indexed_by_point_it_matches_indexing_by_x_and_y() -> Result<(), BoardSyntaxError> {
        let board = board()?;

        for y in 0..board.height() {
            for x in 0..board.width() {
                assert_eq!(board[Point2D::new(x, y)], board[(x, y)]);
                assert_eq!(board[Point2D::new(x, y)], board[y * board.width() + x]);
            }
        }

        Ok(())
    }

    #[test]
    fn it_writes_tiles_by_point() -> Result<(), BoardSyntaxError> {
        let mut board = board()?;
        let boxes_count = board.boxes_count();
        // Deliberately asymmetric, and holding a different tile than its transposition: writing to
        // `(5, 2)` must not touch `(2, 5)`, which is what catches a swapped `x` and `y`.
        let position = Point2D::new(5, 2);

        assert_eq!(board[position], TileKind::Box);
        assert_eq!(board[(2, 5)], TileKind::Wall);

        board[position] = TileKind::Goal;

        assert_eq!(board[position], TileKind::Goal);
        assert_eq!(board[(5, 2)], TileKind::Goal);
        assert_eq!(board[(2, 5)], TileKind::Wall, "x and y must not be swapped");
        assert_eq!(board.boxes_count(), boxes_count - 1);

        Ok(())
    }

    #[test]
    fn it_iterates_tiles_in_row_major_order() -> Result<(), BoardSyntaxError> {
        let small = GameBoard::new(3, 2, Tessellation::Sokoban);
        let positions: Vec<(usize, usize)> = small.iter().map(|(position, _)| position).collect();

        assert_eq!(positions, vec![(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)]);

        let board = board()?;

        assert_eq!(board.iter().next().map(|(position, _)| position), Some((0, 0)));
        assert_eq!(
            board.iter().last().map(|(position, _)| position),
            Some((board.width() - 1, board.height() - 1))
        );

        Ok(())
    }

    #[test]
    fn it_iterates_over_all_tiles() -> Result<(), BoardSyntaxError> {
        let board = board()?;
        let total = board.width() * board.height();

        assert_eq!(board.iter().count(), total);
        assert_eq!(board.iter().len(), total);
        assert_eq!(board.iter().size_hint(), (total, Some(total)));

        let mut it = board.iter();
        it.next();
        assert_eq!(it.size_hint(), (total - 1, Some(total - 1)));
        assert_eq!(it.len(), total - 1);

        let mut visited: usize = 0;
        for (position, tile) in &board {
            assert_eq!(board[position], tile);
            visited += 1;
        }
        assert_eq!(visited, total);

        Ok(())
    }

    #[test]
    fn when_board_is_empty_it_iterates_nothing() -> Result<(), BoardSyntaxError> {
        let board = GameBoard::parsed("", Tessellation::Sokoban)?;

        assert_eq!(board.width(), 0);
        assert_eq!(board.height(), 0);
        assert!(board.iter().next().is_none());
        assert_eq!(board.iter().len(), 0);

        Ok(())
    }

    #[test]
    fn it_collects_pieces_matching_the_counters() -> Result<(), BoardSyntaxError> {
        let board = board()?;

        assert_eq!(board.pushers()?.len(), board.pushers_count());
        assert_eq!(board.boxes(None)?.len(), board.boxes_count());
        assert_eq!(board.goals(None)?.len(), board.goals_count());

        Ok(())
    }

    #[test]
    fn it_assigns_piece_ids_in_row_major_order() -> Result<(), Box<dyn Error>> {
        let board = board()?;

        for (idx, pusher) in board.pushers()?.iter().enumerate() {
            assert_eq!(pusher.id, PusherID::try_from(idx)?);
            assert!(board[(pusher.x, pusher.y)].has_pusher());
        }

        let boxes = board.boxes(None)?;
        for (idx, boxbox) in boxes.iter().enumerate() {
            assert_eq!(boxbox.id, BoxID::try_from(idx)?);
            assert!(board[(boxbox.x, boxbox.y)].has_box());
            assert_eq!(boxbox.plus_id, None);
        }

        // row major means positions are non decreasing in linear board position
        let positions: Vec<usize> = boxes.iter().map(|b| b.y * board.width() + b.x).collect();
        assert!(positions.windows(2).all(|w| w[0] < w[1]));

        for (idx, goal) in board.goals(None)?.iter().enumerate() {
            assert_eq!(goal.id, GoalID::try_from(idx)?);
            assert!(board[(goal.x, goal.y)].has_goal());
            assert_eq!(goal.plus_id, None);
        }

        Ok(())
    }

    #[test]
    fn when_piece_is_on_goal_it_is_both_a_piece_and_a_goal() -> Result<(), BoardSyntaxError> {
        // '*' is box on goal, '+' is pusher on goal
        let board = GameBoard::parsed("#######|#-$.+-*#|#######", Tessellation::Sokoban)?;

        let boxes = board.boxes(None)?;
        let goals = board.goals(None)?;
        let pushers = board.pushers()?;

        assert_eq!(
            boxes
                .iter()
                .map(|piece| (piece.x, piece.y))
                .collect::<Vec<_>>(),
            vec![(2, 1), (6, 1)]
        );
        assert_eq!(
            goals
                .iter()
                .map(|piece| (piece.x, piece.y))
                .collect::<Vec<_>>(),
            vec![(3, 1), (4, 1), (6, 1)]
        );
        assert_eq!(
            pushers
                .iter()
                .map(|piece| (piece.x, piece.y))
                .collect::<Vec<_>>(),
            vec![(4, 1)]
        );

        Ok(())
    }

    #[test]
    fn when_board_is_empty_it_has_no_pieces() -> Result<(), BoardSyntaxError> {
        for tessellation in ALL_TESSELLATIONS {
            let board = GameBoard::new(0, 0, tessellation);

            assert!(board.pushers()?.is_empty());
            assert!(board.boxes(None)?.is_empty());
            assert!(board.goals(None)?.is_empty());
        }

        Ok(())
    }

    #[test]
    fn it_reads_plus_ids_from_sokoban_plus() -> Result<(), Box<dyn std::error::Error>> {
        let board = board()?;
        assert_eq!(board.boxes_count(), 6);
        assert_eq!(board.goals_count(), 6);

        // '0' means "this piece has no Sokoban+ ID", and pieces past the end of the sequence get
        // none either
        let sokoban_plus = SokobanPlus::parsed("1 0 2", "2 0 1")?;

        let boxes = board.boxes(Some(&sokoban_plus))?;
        let plus_id = |id: u16| PlusID::new(id).ok();

        assert_eq!(
            boxes.iter().map(|piece| piece.plus_id).collect::<Vec<_>>(),
            vec![plus_id(1), None, plus_id(2), None, None, None]
        );

        let goals = board.goals(Some(&sokoban_plus))?;
        assert_eq!(
            goals.iter().map(|piece| piece.plus_id).collect::<Vec<_>>(),
            vec![plus_id(2), None, plus_id(1), None, None, None]
        );

        Ok(())
    }

    #[test]
    fn when_board_has_more_pushers_than_pusher_id_can_represent_it_errors()
    -> Result<(), BoardSyntaxError> {
        let pushers_count = usize::from(PusherID::MAX) + 1;

        let just_enough = GameBoard::parsed(&"@".repeat(pushers_count), Tessellation::Sokoban)?;
        assert_eq!(just_enough.pushers()?.len(), pushers_count);

        let one_too_many =
            GameBoard::parsed(&"@".repeat(pushers_count + 1), Tessellation::Sokoban)?;
        let result = one_too_many.pushers();
        assert!(result.is_err(), "one pusher over PusherID::MAX must be an error");
        if let Err(err) = result {
            assert!(matches!(err.kind(), BoardSyntaxErrorKind::TooManyPushers));
            assert!(err.source().is_some(), "cause of TooManyPushers must be preserved");
            assert!(
                err.to_string().contains(&pushers_count.to_string()),
                "error message must state the supported maximum count: {err}"
            );
        }

        Ok(())
    }

    #[test]
    fn when_board_is_resized_rows_stay_width_normalized() -> Result<(), BoardSyntaxError> {
        let mut board = board()?;

        board.add_columns(VerticalEdge::Left, 1);
        board.remove_columns(VerticalEdge::Right, 1);
        board.add_rows(HorizontalEdge::Top, 1);
        board.remove_rows(HorizontalEdge::Bottom, 1);
        assert_invariant(&board);

        board.trim();
        assert_invariant(&board);

        board.mirror(MirrorAxis::Vertical);
        board.mirror(MirrorAxis::Horizontal);
        assert_invariant(&board);

        Ok(())
    }

    #[test]
    #[should_panic(expected = "Invalid GameBoard index")]
    fn it_panics_when_x_and_y_are_out_of_bounds() {
        let board = GameBoard::new(3, 3, Tessellation::Sokoban);
        let _ = board[(0, board.height())];
    }

    #[test]
    #[should_panic(expected = "Invalid GameBoard index")]
    fn it_panics_when_position_is_out_of_bounds() {
        let board = GameBoard::new(3, 3, Tessellation::Sokoban);
        let _ = board[board.width() * board.height()];
    }

    #[test]
    #[should_panic(expected = "Invalid GameBoard index")]
    fn when_board_is_empty_indexing_by_position_panics() {
        let board = GameBoard::new(0, 0, Tessellation::Sokoban);
        let position: usize = 0;
        let _ = board[position];
    }

    /// An off board `x` must panic even when `y * width + x` names an on board tile: `(3, 0)` on a
    /// 3 wide board computes the same linear index as `(0, 1)`. Indexing through [Point2D::idx],
    /// which saturates instead of failing, would return that other tile and not panic at all.
    #[test]
    #[should_panic(expected = "Invalid GameBoard index")]
    fn it_panics_when_point_x_is_out_of_bounds() {
        let board = GameBoard::new(3, 3, Tessellation::Sokoban);
        let _ = board[Point2D::new(board.width(), 0)];
    }

    #[test]
    #[should_panic(expected = "Invalid GameBoard index")]
    fn it_panics_when_point_y_is_out_of_bounds() {
        let board = GameBoard::new(3, 3, Tessellation::Sokoban);
        let _ = board[Point2D::new(0, board.height())];
    }

    #[test]
    #[should_panic(expected = "Invalid GameBoard index")]
    fn when_board_is_empty_indexing_by_point_panics() {
        let board = GameBoard::new(0, 0, Tessellation::Sokoban);
        let _ = board[Point2D::origin()];
    }

    #[test]
    fn it_carefully_preserves_original_newlines() -> Result<(), BoardSyntaxError> {
        let src: String = [
            " ##########\n    \n\n",
            " ## @ *   #\n\n",
            "##  $ ####\n\n",
            "# $.+ #\n\n",
            "#######\n\n",
        ]
        .join("");

        let result = indoc! {"-##########
                              -----------
                              -----------
                              -##-@-*---#
                              -----------
                              ##--$-####-
                              -----------
                              #-$.+-#----
                              -----------
                              #######----"};

        let board = GameBoard::parsed(&src, Tessellation::Sokoban)?;
        assert_eq!(board.width(), 11);
        assert_eq!(board.height(), 10);
        assert_eq!(board.printed(true), result);

        Ok(())
    }

    #[test]
    fn it_correctly_parses_board_with_internal_blank_rows() -> Result<(), BoardSyntaxError> {
        // ```
        // ::   The first and the last non-empty square in each row  ::
        // ::   must be a wall or a box on a goal. An empty interior ::
        // ::   row is written with at least one "-" or "_".         ::
        // ```
        //
        // Notice that our parser is correct even without that one "-" or "_"

        let src1: String = [
            " ##########\n    \n",
            " ## @ *   #\n",
            "##  $ ####\n",
            "# $.+ #\n",
            "#######\n",
        ]
        .join("");

        let src2: String = [
            " ##########\n  - \n",
            " ## @ *   #\n",
            "##  $ ####\n",
            "# $.+ #\n",
            "#######\n",
        ]
        .join("");

        let result = indoc! {"-##########
                              -----------
                              -##-@-*---#
                              ##--$-####-
                              #-$.+-#----
                              #######----"};

        for src in [src1, src2] {
            let board = GameBoard::parsed(&src, Tessellation::Sokoban)?;
            assert_eq!(board.width(), 11);
            assert_eq!(board.height(), 6);
            assert_eq!(board.printed(true), result);
        }

        Ok(())
    }

    #[test]
    fn it_parses_rle_encoded_board() -> Result<(), BoardSyntaxError> {
        // ```
        // ::   The first and the last non-empty square in each row  ::
        // ::   must be a wall or a box on a goal. An empty interior ::
        // ::   row is written with at least one "-" or "_".         ::
        // ```
        //
        // Notice that our parser can go even without that on "-" or "_"

        let src1: String = [
            " ##########   |",
            " ## @ *   #|",
            "##  $ ####|",
            "# $.+ #|||",
            "#######   |",
        ]
        .join("");

        let src2: String = [
            " ##########   |",
            " ## @ *   #|",
            "##  $ ####|",
            "# $.+ #|||",
            "#######   |",
        ]
        .join("");

        let result = indoc! {"-##########---
                              -##-@-*---#---
                              ##--$-####----
                              #-$.+-#-------
                              --------------
                              --------------
                              #######-------"};

        for src in [src1, src2] {
            let board = GameBoard::parsed(&src, Tessellation::Sokoban)?;
            assert_eq!(board.width(), 14);
            assert_eq!(board.height(), 7);
            assert_eq!(board.printed(true), result);
        }

        Ok(())
    }

    #[test]
    fn test_it_can_shrink_game_board() -> Result<(), BoardSyntaxError> {
        let src = indoc! {"------------------------
                           ------------------------
                           ------#####-------------
                           ------#---#-------------
                           ------#$--#-------------
                           ----###--$##------------
                           ----#--$-$-#------------
                           --###-#-##-#---######---
                           --#---#-##-#####--..#---
                           --#-$--$----------..#---
                           --#####-###-#@##--..#---
                           ------#-----#########---
                           ------#######-----------
                           ------------------------
                           ------------------------
                           ------------------------"};

        let result = indoc! {"    #####
                                  #   #
                                  #$  #
                                ###  $##
                                #  $ $ #
                              ### # ## #   ######
                              #   # ## #####  ..#
                              # $  $          ..#
                              ##### ### #@##  ..#
                                  #     #########
                                  #######"};

        let mut board = GameBoard::parsed(src, Tessellation::Sokoban)?;

        board.remove_columns(VerticalEdge::Left, 2);
        board.remove_columns(VerticalEdge::Right, 3);
        board.remove_rows(HorizontalEdge::Top, 2);
        board.remove_rows(HorizontalEdge::Bottom, 3);

        assert_eq!(board.width(), 19);
        assert_eq!(board.height(), 11);
        assert_eq!(board.printed(false), result);

        Ok(())
    }

    #[test]
    fn test_it_can_enlarge_game_board() -> Result<(), BoardSyntaxError> {
        let src = indoc! {"    #####
                               #   #
                               #$  #
                             ###  $##
                             #  $ $ #
                           ### # ## #   ######
                           #   # ## #####  ..#
                           # $  $          ..#
                           ##### ### #@##  ..#
                               #     #########
                               #######"};

        let result = indoc! {"------------------------
                              ------------------------
                              ------#####-------------
                              ------#---#-------------
                              ------#$--#-------------
                              ----###--$##------------
                              ----#--$-$-#------------
                              --###-#-##-#---######---
                              --#---#-##-#####--..#---
                              --#-$--$----------..#---
                              --#####-###-#@##--..#---
                              ------#-----#########---
                              ------#######-----------
                              ------------------------
                              ------------------------
                              ------------------------"};

        let mut board = GameBoard::parsed(src, Tessellation::Sokoban)?;

        board.add_columns(VerticalEdge::Left, 2);
        board.add_columns(VerticalEdge::Right, 3);
        board.add_rows(HorizontalEdge::Top, 2);
        board.add_rows(HorizontalEdge::Bottom, 3);

        assert_eq!(board.width(), 24);
        assert_eq!(board.height(), 16);
        assert_eq!(board.printed(true), result);

        Ok(())
    }

    #[test]
    fn it_trims_empty_outer_rows_and_columns() -> Result<(), BoardSyntaxError> {
        let src = indoc! {"------------------------
                           ------------------------
                           ------#####-------------
                           ------#---#-------------
                           ------#$--#-------------
                           ----###--$##------------
                           ----#--$-$-#------------
                           --###-#-##-#---######---
                           --#---#-##-#####--..#---
                           --#-$--$----------..#---
                           --#####-###-#@##--..#---
                           ------#-----#########---
                           ------#######-----------
                           ------------------------
                           ------------------------
                           ------------------------"};

        let result = indoc! {"----#####----------
                              ----#---#----------
                              ----#$--#----------
                              --###--$##---------
                              --#--$-$-#---------
                              ###-#-##-#---######
                              #---#-##-#####--..#
                              #-$--$----------..#
                              #####-###-#@##--..#
                              ----#-----#########
                              ----#######--------"};

        let mut board = GameBoard::parsed(src, Tessellation::Sokoban)?;

        board.trim();

        assert_eq!(board.printed(true), result);
        assert_eq!(board.width(), 19);
        assert_eq!(board.height(), 11);

        Ok(())
    }

    #[test]
    fn it_mirrors_board_up_down() -> Result<(), BoardSyntaxError> {
        let src = indoc! {"    #####
                               #   #
                               #$  #
                             ###  $##
                             #  $ $ #
                           ### # ## #   ######
                           #   # ## #####  ..#
                           # $  $          ..#
                           ##### ### #@##  ..#
                               #     #########
                               #######"};

        let result = indoc! {"----#######--------
                              ----#-----#########
                              #####-###-#@##--..#
                              #-$--$----------..#
                              #---#-##-#####--..#
                              ###-#-##-#---######
                              --#--$-$-#---------
                              --###--$##---------
                              ----#$--#----------
                              ----#---#----------
                              ----#####----------"};

        let mut board = GameBoard::parsed(src, Tessellation::Sokoban)?;

        board.mirror(MirrorAxis::Horizontal);

        assert_eq!(board.width(), 19);
        assert_eq!(board.height(), 11);
        assert_eq!(board.printed(true), result);

        Ok(())
    }

    #[test]
    fn it_mirrors_board_left_right() -> Result<(), BoardSyntaxError> {
        let src = indoc! {"    #####
                               #   #
                               #$  #
                             ###  $##
                             #  $ $ #
                           ### # ## #   ######
                           #   # ## #####  ..#
                           # $  $          ..#
                           ##### ### #@##  ..#
                               #     #########
                               #######"};

        let result = indoc! {"----------#####----
                              ----------#---#----
                              ----------#--$#----
                              ---------##$--###--
                              ---------#-$-$--#--
                              ######---#-##-#-###
                              #..--#####-##-#---#
                              #..----------$--$-#
                              #..--##@#-###-#####
                              #########-----#----
                              --------#######----"};

        let mut board = GameBoard::parsed(src, Tessellation::Sokoban)?;

        board.mirror(MirrorAxis::Vertical);

        assert_eq!(board.width(), 19);
        assert_eq!(board.height(), 11);
        assert_eq!(board.printed(true), result);

        Ok(())
    }

    #[test]
    fn when_board_is_constructed_with_zero_dimension_it_is_empty() {
        for tessellation in ALL_TESSELLATIONS {
            assert_empty(&GameBoard::new(0, 5, tessellation));
            assert_empty(&GameBoard::new(5, 0, tessellation));
            assert_empty(&GameBoard::new(0, 0, tessellation));
        }
    }

    #[test]
    fn when_board_text_has_no_columns_it_parses_to_empty_board() -> Result<(), BoardSyntaxError> {
        // None of these are blank, but all of them RLE-decode to whitespace only.
        for text in ["|", "|||", "3|", "2(|)", "3 ", "|  ", "  |  "] {
            for tessellation in ALL_TESSELLATIONS {
                let board = GameBoard::parsed(text, tessellation)?;
                assert_empty(&board);
            }
        }

        // Row separators still separate rows when there are tiles to separate.
        let board = GameBoard::parsed("-|-", Tessellation::Sokoban)?;
        assert_eq!(board.width(), 1);
        assert_eq!(board.height(), 2);
        assert_invariant(&board);

        Ok(())
    }

    #[test]
    fn when_tiles_slice_is_empty_it_constructs_empty_board() -> Result<(), BoardSyntaxError> {
        for tessellation in ALL_TESSELLATIONS {
            assert_empty(&GameBoard::parsed_from_tiles(&[], 0, 5, tessellation)?);
            assert_empty(&GameBoard::parsed_from_tiles(&[], 5, 0, tessellation)?);
            assert_empty(&GameBoard::parsed_from_tiles(&[], 0, 0, tessellation)?);
        }

        Ok(())
    }

    #[test]
    fn when_declared_size_does_not_match_tiles_slice_it_errors() {
        // Size is checked before any zero dimension is normalized away.
        let err = GameBoard::parsed_from_tiles(&[TileKind::Wall], 0, 5, Tessellation::Sokoban)
            .err()
            .unwrap();
        assert!(matches!(
            err.kind(),
            BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize { .. }
        ));

        // Declared size too large to be represented is reported the same way, not panicked on.
        let err =
            GameBoard::parsed_from_tiles(&[TileKind::Wall], usize::MAX, 2, Tessellation::Sokoban)
                .err()
                .unwrap();
        assert!(matches!(
            err.kind(),
            BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize { .. }
        ));
    }

    #[test]
    fn when_all_columns_are_removed_board_becomes_empty() -> Result<(), BoardSyntaxError> {
        // Asking to remove more columns than there are removes all of them, and a board with no
        // columns is the empty board, so it's rows go too.
        let mut removed_right = board()?;
        removed_right.remove_columns(VerticalEdge::Right, 20);
        assert_empty(&removed_right);

        let mut removed_left = board()?;
        removed_left.remove_columns(VerticalEdge::Left, 20);
        assert_empty(&removed_left);

        Ok(())
    }

    #[test]
    fn when_all_rows_are_removed_board_becomes_empty() -> Result<(), BoardSyntaxError> {
        let mut removed_bottom = board()?;
        removed_bottom.remove_rows(HorizontalEdge::Bottom, 11);
        assert_empty(&removed_bottom);

        // asking for more rows than there are is not an error either
        let mut removed_top = board()?;
        removed_top.remove_rows(HorizontalEdge::Top, 42);
        assert_empty(&removed_top);

        Ok(())
    }

    /// Each editing call leaves a valid board behind, so a board emptied by one call cannot be
    /// grown by the next: there are no rows to add columns to, and rows added to a board with no
    /// columns are of zero length, which is the empty board again.
    ///
    /// This is the trade for editing one edge at a time. [GameBoard::grow()] is the way back, see
    /// `when_board_is_emptied_by_editing_grow_brings_it_back`.
    #[test]
    fn when_board_is_emptied_by_editing_it_cannot_be_grown_back() -> Result<(), BoardSyntaxError> {
        let mut board = board()?;

        board.remove_columns(VerticalEdge::Right, 20);
        assert_empty(&board);

        board.add_columns(VerticalEdge::Left, 2);
        assert_empty(&board);

        board.add_rows(HorizontalEdge::Top, 3);
        assert_empty(&board);

        Ok(())
    }

    #[test]
    fn when_board_is_emptied_by_editing_grow_brings_it_back() -> Result<(), BoardSyntaxError> {
        let mut board = board()?;

        board.remove_columns(VerticalEdge::Right, 20);
        assert_empty(&board);

        board.grow(NonZeroU16::new(4).unwrap(), NonZeroU16::new(3).unwrap());

        assert_eq!(board.size(), Size2D::new(4, 3));
        assert_invariant(&board);
        assert!(board.iter().all(|(_, tile)| tile == TileKind::Floor));

        Ok(())
    }

    #[test]
    fn grow_never_shrinks_a_board() {
        let mut board = GameBoard::new(5, 4, Tessellation::Sokoban);

        // both axes are already past the wanted size, so nothing happens
        board.grow(NonZeroU16::new(2).unwrap(), NonZeroU16::new(1).unwrap());
        assert_eq!(board.size(), Size2D::new(5, 4));

        // each axis grows on its own; the one that is big enough is left alone
        board.grow(NonZeroU16::new(9).unwrap(), NonZeroU16::new(1).unwrap());
        assert_eq!(board.size(), Size2D::new(9, 4));

        board.grow(NonZeroU16::new(1).unwrap(), NonZeroU16::new(7).unwrap());
        assert_eq!(board.size(), Size2D::new(9, 7));

        assert_invariant(&board);
    }

    /// Growth goes to the Bottom and Right edges, which are dimension-local in every tessellation.
    /// Reimplementing it through Top or Left would pass every other test here while silently
    /// adding a perpendicular padding line and moving every tile.
    #[test]
    fn grow_adds_no_padding_and_moves_no_tile_in_any_tessellation() {
        for tessellation in ALL_TESSELLATIONS {
            let mut board = GameBoard::new(3, 3, tessellation);
            board[(0, 0)] = TileKind::Wall;
            board[(2, 1)] = TileKind::Box;
            board[(1, 2)] = TileKind::Pusher;

            let before: Vec<((usize, usize), TileKind)> = board.iter().collect();

            // odd growth on both axes: exactly what a Top or Left edit would have to compensate
            board.grow(NonZeroU16::new(6).unwrap(), NonZeroU16::new(4).unwrap());

            assert_eq!(
                board.size(),
                Size2D::new(6, 4),
                "{tessellation:?} did not grow to the wanted size"
            );
            for (position, tile) in before {
                assert_eq!(
                    board[position], tile,
                    "{tessellation:?} moved the tile at {position:?}"
                );
            }
            assert_invariant(&board);
        }
    }

    #[test]
    fn when_one_column_is_left_board_can_still_grow() -> Result<(), BoardSyntaxError> {
        // Stopping one column short of empty keeps the rows, so the board can still be grown.
        let mut board = board()?;

        board.remove_columns(VerticalEdge::Right, 18);
        assert_eq!(board.width(), 1);
        assert_eq!(board.height(), 11);

        board.add_columns(VerticalEdge::Left, 1);
        board.add_rows(HorizontalEdge::Top, 2);

        assert_eq!(board.width(), 2);
        assert_eq!(board.height(), 13);
        assert_invariant(&board);

        Ok(())
    }

    #[test]
    fn when_board_is_all_floor_trim_empties_it() -> Result<(), BoardSyntaxError> {
        let mut board = GameBoard::parsed("---", Tessellation::Sokoban)?;
        assert!(board.is_blank());

        board.trim();
        assert_empty(&board);

        Ok(())
    }

    #[test]
    fn trim_keeps_goal_only_and_pusher_only_edge_lines() -> Result<(), BoardSyntaxError> {
        // Every one of these is the whole board, so nothing may be cropped.
        for source in ["@--#", ".--#", "#--@", "#--.", "@", ".", "$", "*", "+"] {
            let mut board = GameBoard::parsed(source, Tessellation::Sokoban)?;
            board.trim();
            assert_eq!(board.printed(true), source, "{source}");
        }

        let source = indoc! {"--.--
                              -----
                              -###-
                              -----"};
        let result = indoc! {"-.-
                              ---
                              ###"};
        let mut board = GameBoard::parsed(source, Tessellation::Sokoban)?;
        board.trim();
        assert_eq!(board.printed(true), result);

        Ok(())
    }

    #[test]
    fn trim_empties_exactly_the_boards_that_are_blank() -> Result<(), BoardSyntaxError> {
        // The goal-only and pusher-only cases are the ones that used to be emptied despite not
        // being blank.
        for source in ["---", "-\n-\n-", "@", ".", "+", "@--#", ".--#", "-#-"] {
            let mut board = GameBoard::parsed(source, Tessellation::Sokoban)?;
            let was_blank = board.is_blank();

            board.trim();
            assert_eq!(board.width() == 0, was_blank, "{source}");
        }

        Ok(())
    }

    #[test]
    fn when_board_is_empty_printing_round_trips() -> Result<(), BoardSyntaxError> {
        for tessellation in ALL_TESSELLATIONS {
            let board = GameBoard::new(0, 0, tessellation);

            assert_eq!(board.printed(true), "");
            assert_eq!(board.printed(false), "");
            assert_eq!(GameBoard::parsed(&board.printed(true), tessellation)?, board);
        }

        Ok(())
    }

    #[test]
    fn when_board_is_empty_editing_preserves_the_invariant() {
        for tessellation in ALL_TESSELLATIONS {
            let mut board = GameBoard::new(0, 0, tessellation);

            board.trim();
            assert_empty(&board);

            board.mirror(MirrorAxis::Horizontal);
            assert_empty(&board);

            board.mirror(MirrorAxis::Vertical);
            assert_empty(&board);

            board.remove_rows(HorizontalEdge::Top, 1);
            board.remove_columns(VerticalEdge::Left, 1);
            assert_empty(&board);

            board.add_rows(HorizontalEdge::Top, 1);
            board.add_columns(VerticalEdge::Left, 1);
            assert_empty(&board);
        }
    }

    #[test]
    fn it_can_normalize_board() -> Result<(), BoardSyntaxError> {
        let src = indoc! {"     ########
                               ## *. #*#
                           #####  @# #*#
                            #  $.$######
                            #   #  $ .#
                           ###### $  .#
                                #######
                                #     #"};

        let mut board = GameBoard::parsed(src, Tessellation::Sokoban)?;
        board.normalize()?;

        let result = indoc! {"    ######
                                 ## *. #
                              ####  @# #
                              #  $.$#####
                              #   #  $ .#
                              ##### $  .#
                                  #######"};

        assert_eq!(board.printed(false), result);

        Ok(())
    }

    #[test]
    fn it_can_normalize_sokoban_board() -> Result<(), BoardSyntaxError> {
        let src = indoc! {"#####   ###########
                           #@  ######       ##
                           #$  #   # . * $   #
                           #. *#$  ##        #
                           #####  $###  ######
                            ##  $ $  #      ##
                           ### # ##   # ######
                           #   # ##  ##### ..#
                           # $  $          ..#
                           ##### ### #@    .+#
                           #  ##     #########
                           #   ####  ##  ### #
                           ########  #   ### #
                           #    ###  ####### #
                           # ##              #
                           ###################"};

        let mut board = GameBoard::parsed(src, Tessellation::Sokoban)?;
        board.normalize()?;

        let result = indoc! {"#####
                              #@  #####
                              #$  #   #
                              #. *#$  #
                              #####  $###
                                #  $ $  ##
                              ### # ##   #  #####
                              #   # ##  ##### ..#
                              # $  $          ..#
                              ##### ### #@    .+#
                                  #     #########
                                  ####  #     # #
                              ###### #  #     # #
                              #    ###  ####### #
                              # ##              #
                              ###################"};

        assert_eq!(board.printed(false), result);

        Ok(())
    }

    #[test]
    fn it_can_normalize_hexoban_board() -> Result<(), BoardSyntaxError> {
        let src = indoc! {"-----#-#-#-#-------------------
                           ----#-*-----#-#-#-#-#-#--------
                           ---#-----$-#---#-------#-------
                           --#-----.-#-----#-.-$---#------
                           ---#-+---#---$---#---*-#-------
                           ----#-#-#---------#-#-#-#-#-#--
                           ---#-@-----$-#-#-----------#---
                           --#-----$---#-#-#---*-*---#----
                           ---#-.-.-.---#-#-----------#---
                           --#-------------#---------#----
                           ---#-----------#-----#-----#---
                           ----#-#-#-#-#-#-#-#-#-#-#-#----"};

        let mut board = GameBoard::parsed(src, Tessellation::Hexoban)?;
        board.normalize()?;

        let result = indoc! {"-----#-#-#-#----------------
                              ----#-*-----#-#-------------
                              ---#-----$-#---#------------
                              --#-----.-#-----#-----------
                              ---#-+---#---$---#----------
                              ----#-#-#---------#-#-#-#-#-
                              ---#-@-----$-#-#-----------#
                              --#-----$---#---#---*-*---#-
                              ---#-.-.-.---#-#-----------#
                              --#-------------#---------#-
                              ---#-----------#-----#-----#
                              ----#-#-#-#-#-#-#-#-#-#-#-#-"};

        assert_eq!(board.printed(true), result);

        Ok(())
    }

    #[test]
    fn normalize_keeps_playable_tiles_on_the_board_edge() -> Result<(), BoardSyntaxError> {
        // A play area reaching the board edge is confined by the edge itself, so those tiles have
        // no off-board neighbor that could become a significant wall. They must survive anyway.
        for source in ["-@-", "@#", "#@", "@--#", "#--@"] {
            let mut board = GameBoard::parsed(source, Tessellation::Sokoban)?;
            board.normalize()?;
            assert_eq!(board.printed(true), source, "{source}");
        }

        Ok(())
    }

    #[test]
    fn when_board_has_no_pusher_normalize_leaves_it_alone() -> Result<(), BoardSyntaxError> {
        let source = indoc! {"#####
                              #-$.#
                              #####"};

        let mut board = GameBoard::parsed(source, Tessellation::Sokoban)?;
        board.normalize()?;
        assert_eq!(board.printed(true), source);

        // A pusher-less board with nothing but pieces is left alone too, not annihilated.
        let mut board = GameBoard::parsed("-$.-", Tessellation::Sokoban)?;
        board.normalize()?;
        assert_eq!(board.printed(true), "-$.-");

        for tessellation in ALL_TESSELLATIONS {
            let mut board = GameBoard::new(0, 0, tessellation);
            board.normalize()?;
            assert_empty(&board);
        }

        Ok(())
    }

    #[test]
    fn normalize_preserves_tile_shapes_of_edge_play_areas() -> Result<(), BoardSyntaxError> {
        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let mut board = GameBoard::parsed("-@-$-.-", tessellation)?;
            let before: Vec<_> = board
                .iter()
                .filter(|(_, tile)| !tile.is_empty_floor())
                .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                .collect();

            board.normalize()?;

            let after: Vec<_> = board
                .iter()
                .filter(|(_, tile)| !tile.is_empty_floor())
                .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                .collect();
            assert_eq!(after, before, "{tessellation:?}");
        }

        Ok(())
    }

    fn analysis_of(board: &GameBoard) -> Result<StaticBoardAnalysis, BoardSyntaxError> {
        StaticBoardAnalysis::new(
            board.iter().map(|(_, t)| t),
            board.size(),
            board.tessellation(),
            None,
        )
    }

    #[test]
    fn enclose_confines_the_playable_area() -> Result<(), BoardSyntaxError> {
        // No walls at all: the play area is the whole board and every edge leaks.
        let mut board = GameBoard::parsed("-@-", Tessellation::Sokoban)?;
        board.enclose()?;

        let expected = indoc! {"#####
                                #-@-#
                                #####"};
        assert_eq!(board.printed(true), expected);
        assert!(analysis_of(&board)?.is_playable_area_confined());

        // A single tile grows into the centre of a 3x3.
        let mut board = GameBoard::parsed("@", Tessellation::Sokoban)?;
        board.enclose()?;
        assert_eq!(
            board.printed(true),
            indoc! {"###
                                                 #@#
                                                 ###"}
        );

        Ok(())
    }

    #[test]
    fn enclose_is_a_no_op_on_a_closed_board() -> Result<(), BoardSyntaxError> {
        let source = indoc! {"#####
                              #@$.#
                              #####"};

        let mut board = GameBoard::parsed(source, Tessellation::Sokoban)?;
        assert!(analysis_of(&board)?.is_playable_area_confined());

        board.enclose()?;
        assert_eq!(board.printed(true), source);

        Ok(())
    }

    #[test]
    fn enclose_is_idempotent() -> Result<(), BoardSyntaxError> {
        for tessellation in ALL_TESSELLATIONS {
            let mut once = GameBoard::new(3, 3, tessellation);
            once[(1, 1)] = TileKind::Pusher;
            once[(2, 1)] = TileKind::Box;
            once.enclose()?;

            let mut twice = once.clone();
            twice.enclose()?;

            assert_eq!(twice, once, "{tessellation:?}");
        }

        Ok(())
    }

    #[test]
    fn when_board_has_no_pusher_enclose_leaves_it_alone() -> Result<(), BoardSyntaxError> {
        let mut board = GameBoard::parsed("-$.-", Tessellation::Sokoban)?;
        board.enclose()?;
        assert_eq!(board.printed(true), "-$.-");

        for tessellation in ALL_TESSELLATIONS {
            let mut board = GameBoard::new(0, 0, tessellation);
            board.enclose()?;
            assert_empty(&board);
        }

        Ok(())
    }

    #[test]
    fn enclose_confines_every_tessellation_without_losing_content() -> Result<(), BoardSyntaxError>
    {
        for tessellation in ALL_TESSELLATIONS {
            // All floor except the pieces, so the play area covers the board and leaks everywhere.
            let mut board = GameBoard::new(3, 3, tessellation);
            board[(1, 1)] = TileKind::Pusher;
            board[(2, 1)] = TileKind::Box;
            board[(1, 2)] = TileKind::Goal;

            assert!(!analysis_of(&board)?.is_playable_area_confined(), "{tessellation:?}");

            board.enclose()?;

            assert!(analysis_of(&board)?.is_playable_area_confined(), "{tessellation:?}");
            assert_eq!(board.pushers_count(), 1, "{tessellation:?}");
            assert_eq!(board.boxes_count(), 1, "{tessellation:?}");
            assert_eq!(board.goals_count(), 1, "{tessellation:?}");
            assert_invariant(&board);
        }

        Ok(())
    }

    #[test]
    fn enclose_is_deterministic_when_two_edges_leak() -> Result<(), BoardSyntaxError> {
        // Walled on Bottom and Right, open on Top and Left - the two edges whose growth may add a
        // perpendicular padding line. The sizes below pin the Bottom, Right, Top, Left order.
        let source = indoc! {"@-#
                              --#
                              ###"};

        for (tessellation, expected) in [
            (Tessellation::Sokoban, Size2D::new(4, 4)),
            (Tessellation::Trioban, Size2D::new(5, 5)),
            (Tessellation::Octoban, Size2D::new(5, 5)),
        ] {
            let mut board = GameBoard::parsed(source, tessellation)?;
            board.enclose()?;

            assert_eq!(board.size(), expected, "{tessellation:?}");
            assert!(analysis_of(&board)?.is_playable_area_confined(), "{tessellation:?}");
        }

        Ok(())
    }

    #[test]
    fn enclose_then_normalize_yields_a_closed_normalized_board() -> Result<(), BoardSyntaxError> {
        let mut board = GameBoard::parsed("-@-$-.-", Tessellation::Sokoban)?;

        board.enclose()?;
        board.normalize()?;

        assert!(analysis_of(&board)?.is_playable_area_confined());
        assert_eq!(
            board.printed(true),
            indoc! {"#########
                                                 #-@-$-.-#
                                                 #########"}
        );

        Ok(())
    }

    mod is_playable {
        use super::*;

        #[test]
        fn it_reports_a_playable_board() -> Result<(), Box<dyn Error>> {
            let board = GameBoard::parsed("#####|#@$.#|#####", Tessellation::Sokoban)?;

            assert_eq!(board.is_playable(), GameBoardIsPlayable::default());
            assert_eq!(board.is_playable().to_string(), "playable");

            // The crate's own bigger fixture, six boxes and six goals.
            assert_eq!(super::board()?.is_playable(), GameBoardIsPlayable::default());

            Ok(())
        }

        #[test]
        fn it_reports_missing_pieces() -> Result<(), Box<dyn Error>> {
            let expectations = [
                (
                    "#####|# $.#|#####",
                    GameBoardIsPlayable {
                        has_no_pusher: true,
                        ..GameBoardIsPlayable::default()
                    },
                ),
                (
                    "#####|#@ .#|#####",
                    GameBoardIsPlayable {
                        has_no_box: true,
                        count_of_boxes_and_goals_is_not_equal: true,
                        ..GameBoardIsPlayable::default()
                    },
                ),
                (
                    "#####|#@$ #|#####",
                    GameBoardIsPlayable {
                        has_no_goal: true,
                        count_of_boxes_and_goals_is_not_equal: true,
                        ..GameBoardIsPlayable::default()
                    },
                ),
                (
                    "######|#@$$.#|######",
                    GameBoardIsPlayable {
                        count_of_boxes_and_goals_is_not_equal: true,
                        ..GameBoardIsPlayable::default()
                    },
                ),
            ];

            for (printed_board, expected) in expectations {
                let board = GameBoard::parsed(printed_board, Tessellation::Sokoban)?;

                assert_eq!(board.is_playable(), expected, "board {printed_board:?}");
            }

            Ok(())
        }

        #[test]
        fn a_blank_board_is_missing_every_kind_of_piece() {
            let board = GameBoard::new(5, 5, Tessellation::Sokoban);

            assert_eq!(
                board.is_playable(),
                GameBoardIsPlayable {
                    has_no_pusher: true,
                    has_no_box: true,
                    has_no_goal: true,
                    ..GameBoardIsPlayable::default()
                }
            );
            assert_eq!(
                board.is_playable().to_string(),
                "board has no pusher; board has no box; board has no goal"
            );
        }

        #[test]
        fn a_board_smaller_than_a_single_push_is_too_small() {
            for (width, height) in [(0, 0), (1, 1), (2, 1), (1, 2)] {
                let board = GameBoard::new(width, height, Tessellation::Sokoban);

                assert!(board.is_playable().size_is_too_small, "{width}x{height}");
            }

            // A corridor is a real board, in either direction.
            for (width, height) in [(1, 3), (3, 1), (2, 2)] {
                let board = GameBoard::new(width, height, Tessellation::Sokoban);

                assert!(!board.is_playable().size_is_too_small, "{width}x{height}");
            }
        }

        /// Pins which way the conversion runs: playable is `true`, and it takes only one flag to
        /// make it `false`.
        #[test]
        fn it_converts_to_true_only_when_playable() -> Result<(), Box<dyn Error>> {
            let board = GameBoard::parsed("#####|#@$.#|#####", Tessellation::Sokoban)?;
            assert!(bool::from(board.is_playable()));

            let board = GameBoard::parsed("#####|# $.#|#####", Tessellation::Sokoban)?;
            assert!(!bool::from(board.is_playable()));

            Ok(())
        }
    }

    fn content_signature(board: &GameBoard) -> Vec<(usize, usize, TileKind)> {
        let non_floor: Vec<_> = board
            .iter()
            .filter(|(_, tile)| *tile != TileKind::Floor)
            .collect();
        let min_x = non_floor.iter().map(|((x, _), _)| *x).min().unwrap_or(0);
        let min_y = non_floor.iter().map(|((_, y), _)| *y).min().unwrap_or(0);
        non_floor
            .into_iter()
            .map(|((x, y), tile)| (x - min_x, y - min_y, tile))
            .collect()
    }

    fn adjacency_signature(
        board: &GameBoard, markers: &[TileKind],
    ) -> Vec<(TileKind, HashSet<TileKind>)> {
        markers
            .iter()
            .map(|marker| {
                let (position, _) = board.iter().find(|(_, tile)| *tile == *marker).unwrap();
                let neighbors = board
                    .tessellation()
                    .known_directions()
                    .iter()
                    .filter_map(|direction| {
                        board.tessellation().neighbor(
                            position.0,
                            position.1,
                            *direction,
                            board.width(),
                            board.height(),
                        )
                    })
                    .map(|neighbor| board[neighbor])
                    .filter(|tile| *tile != TileKind::Floor)
                    .collect();
                (*marker, neighbors)
            })
            .collect()
    }

    fn patterned_board(tessellation: Tessellation) -> Result<GameBoard, BoardSyntaxError> {
        let markers = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
            TileKind::BoxOnGoal,
            TileKind::PusherOnGoal,
        ];
        let tiles: Vec<_> = (0..12)
            .map(|index| markers[index % markers.len()])
            .collect();
        GameBoard::parsed_from_tiles(&tiles, 4, 3, tessellation)
    }

    #[test]
    fn mirror_and_rotation_round_trips_restore_content() -> Result<(), BoardSyntaxError> {
        for tessellation in ALL_TESSELLATIONS {
            let original = patterned_board(tessellation)?;
            let expected = content_signature(&original);

            for axis in [MirrorAxis::Horizontal, MirrorAxis::Vertical] {
                let mut board = original.clone();
                board.mirror(axis);
                board.mirror(axis);
                assert_eq!(content_signature(&board), expected, "{tessellation:?} {axis:?}");
            }

            let mut board = original.clone();
            board.rotate(Rotation::Clockwise);
            board.rotate(Rotation::CounterClockwise);
            assert_eq!(
                content_signature(&board),
                expected,
                "{tessellation:?} inverse rotations"
            );

            let mut board = original;
            let steps = 360 / usize::from(tessellation.rotation_step_degrees());
            for _ in 0..steps {
                board.rotate(Rotation::Clockwise);
            }
            assert_eq!(content_signature(&board), expected, "{tessellation:?} full turn");
        }

        Ok(())
    }

    #[test]
    fn every_transform_preserves_piece_counts() -> Result<(), BoardSyntaxError> {
        for tessellation in ALL_TESSELLATIONS {
            let original = patterned_board(tessellation)?;
            let expected = (
                original.boxes_count(),
                original.goals_count(),
                original.pushers_count(),
            );

            for transform in [
                BoardTransform::MirrorHorizontal,
                BoardTransform::MirrorVertical,
                BoardTransform::RotateClockwise,
                BoardTransform::RotateCounterClockwise,
            ] {
                let mut board = original.clone();
                match transform {
                    BoardTransform::MirrorHorizontal => board.mirror(MirrorAxis::Horizontal),
                    BoardTransform::MirrorVertical => board.mirror(MirrorAxis::Vertical),
                    BoardTransform::RotateClockwise => board.rotate(Rotation::Clockwise),
                    BoardTransform::RotateCounterClockwise => {
                        board.rotate(Rotation::CounterClockwise)
                    }
                }
                assert_eq!(
                    (board.boxes_count(), board.goals_count(), board.pushers_count()),
                    expected,
                    "{tessellation:?} {transform:?}"
                );
            }
        }

        Ok(())
    }

    // Three goals against two boxes, so reversed `BoxID`s and `GoalID`s span different ranges -
    // a board is allowed to be unplayable, and `pieces()` asks nothing of it.
    //
    // `PusherOnGoal` at `(1, 1)` is there on purpose: it is a goal, so a reverse game starts a box
    // on it, and it is the tile that makes a `$`/`.` swapped board impossible to build.
    #[rustfmt::skip]
    fn pieces_board() -> String {
        [
            "######",
            "#+ $ #",
            "# .$.#",
            "######",
        ]
        .join("\n")
    }

    #[test]
    fn forward_pieces_are_the_boxes_and_the_goals() -> Result<(), Box<dyn Error>> {
        let board = GameBoard::parsed(&pieces_board(), Tessellation::Sokoban)?;
        let sokoban_plus = SokobanPlus::parsed("1 2", "2 1")?;

        for plus in [None, Some(&sokoban_plus)] {
            let (boxes, goals) = board.pieces(SolvingMode::Forward, plus)?;

            assert_eq!(boxes, board.boxes(plus)?);
            assert_eq!(goals, board.goals(plus)?);
        }

        Ok(())
    }

    #[test]
    fn reverse_pieces_take_their_tags_from_the_cells_they_stand_on() -> Result<(), Box<dyn Error>> {
        let board = GameBoard::parsed(&pieces_board(), Tessellation::Sokoban)?;
        let sokoban_plus = SokobanPlus::parsed("1 2", "2 1")?;

        let (boxes, goals) = board.pieces(SolvingMode::Reverse, Some(&sokoban_plus))?;
        let (forward_boxes, forward_goals) =
            board.pieces(SolvingMode::Forward, Some(&sokoban_plus))?;

        // A reversed box stands on the n-th goal and is tagged like it; a reversed goal stands on
        // the n-th box and is tagged like it. That is what `SokobanPlus::reversed()` says.
        assert_eq!(
            boxes
                .iter()
                .map(|b| (b.x, b.y, b.plus_id))
                .collect::<Vec<_>>(),
            forward_goals
                .iter()
                .map(|g| (g.x, g.y, g.plus_id))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            goals
                .iter()
                .map(|g| (g.x, g.y, g.plus_id))
                .collect::<Vec<_>>(),
            forward_boxes
                .iter()
                .map(|b| (b.x, b.y, b.plus_id))
                .collect::<Vec<_>>()
        );

        // IDs number the reversed arrangement, not the forward one. This board has three goals
        // and two boxes, so the two collections don't even span the same range.
        assert_eq!(
            boxes.iter().map(|b| b.id).collect::<Vec<_>>(),
            (0..3).map(BoxID::from).collect::<Vec<_>>()
        );
        assert_eq!(
            goals.iter().map(|g| g.id).collect::<Vec<_>>(),
            (0..2).map(GoalID::from).collect::<Vec<_>>()
        );

        Ok(())
    }

    #[test]
    fn a_pusher_standing_on_a_goal_gets_a_reversed_box_and_stays_put() -> Result<(), Box<dyn Error>>
    {
        let board = GameBoard::parsed(&pieces_board(), Tessellation::Sokoban)?;

        let (boxes, _goals) = board.pieces(SolvingMode::Reverse, None)?;
        let pushers = board.pushers()?;

        // The reverse game starts with a box under the pusher at (1, 1). No `TileKind` can hold
        // that, which is why this is a piece collection and not a switched board.
        assert_eq!((pushers[0].x, pushers[0].y), (1, 1));
        assert!(boxes.iter().any(|b| (b.x, b.y) == (1, 1)));

        // Switching solving mode moves no pusher.
        assert_eq!(pushers, board.pushers()?);

        Ok(())
    }

    #[test]
    fn resizer_implementors_identify_their_tessellation() {
        assert_eq!(SokobanBoardParser::TESSELLATION, Tessellation::Sokoban);
        assert_eq!(HexobanBoardParser::TESSELLATION, Tessellation::Hexoban);
        assert_eq!(TriobanBoardParser::TESSELLATION, Tessellation::Trioban);
        assert_eq!(OctobanBoardParser::TESSELLATION, Tessellation::Octoban);
    }

    #[test]
    fn top_and_left_resizing_applies_the_exact_count() {
        for tessellation in ALL_TESSELLATIONS {
            let mut rows = GameBoard::new(5, 5, tessellation);
            assert_eq!(rows.remove_rows(HorizontalEdge::Top, 1), 1, "{tessellation:?}");

            let mut columns = GameBoard::new(5, 5, tessellation);
            assert_eq!(columns.add_columns(VerticalEdge::Left, 1), 1, "{tessellation:?}");
        }
    }

    #[test]
    fn odd_top_resizing_adds_one_left_column_on_trioban_and_octoban() -> Result<(), BoardSyntaxError>
    {
        let markers = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
        ];

        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let mut added = GameBoard::parsed_from_tiles(&markers, 2, 2, tessellation)?;
            assert_eq!(added.add_rows(HorizontalEdge::Top, 1), 1);
            assert_eq!(added.size(), Size2D::new(3, 3));
            for y in 0..2 {
                for x in 0..2 {
                    assert_eq!(added[(x + 1, y + 1)], markers[y * 2 + x]);
                }
            }

            let mut removed = GameBoard::new(2, 3, tessellation);
            for (index, marker) in markers.iter().enumerate() {
                removed[(index % 2, index / 2 + 1)] = *marker;
            }
            assert_eq!(removed.remove_rows(HorizontalEdge::Top, 1), 1);
            assert_eq!(removed.size(), Size2D::new(3, 2));
            for y in 0..2 {
                for x in 0..2 {
                    assert_eq!(removed[(x + 1, y)], markers[y * 2 + x]);
                }
            }
        }

        Ok(())
    }

    #[test]
    fn odd_left_resizing_adds_one_top_row_on_trioban_and_octoban() -> Result<(), BoardSyntaxError> {
        let markers = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
        ];

        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let mut added = GameBoard::parsed_from_tiles(&markers, 2, 2, tessellation)?;
            assert_eq!(added.add_columns(VerticalEdge::Left, 1), 1);
            assert_eq!(added.size(), Size2D::new(3, 3));
            for y in 0..2 {
                for x in 0..2 {
                    assert_eq!(added[(x + 1, y + 1)], markers[y * 2 + x]);
                }
            }

            let mut removed = GameBoard::new(3, 2, tessellation);
            for (index, marker) in markers.iter().enumerate() {
                removed[(index % 2 + 1, index / 2)] = *marker;
            }
            assert_eq!(removed.remove_columns(VerticalEdge::Left, 1), 1);
            assert_eq!(removed.size(), Size2D::new(2, 3));
            for y in 0..2 {
                for x in 0..2 {
                    assert_eq!(removed[(x, y + 1)], markers[y * 2 + x]);
                }
            }
        }

        Ok(())
    }

    #[test]
    fn even_top_and_left_resizing_needs_no_perpendicular_padding() {
        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let mut rows = GameBoard::new(3, 2, tessellation);
            assert_eq!(rows.add_rows(HorizontalEdge::Top, 2), 2);
            assert_eq!(rows.size(), Size2D::new(3, 4));

            let mut columns = GameBoard::new(3, 2, tessellation);
            assert_eq!(columns.add_columns(VerticalEdge::Left, 2), 2);
            assert_eq!(columns.size(), Size2D::new(5, 2));
        }
    }

    #[test]
    fn even_batch_differs_from_two_odd_resizes_on_trioban_and_octoban()
    -> Result<(), BoardSyntaxError> {
        let markers = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
        ];

        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let original = GameBoard::parsed_from_tiles(&markers, 2, 2, tessellation)?;
            let mut batched = original.clone();
            let mut sequential = original;

            batched.add_rows(HorizontalEdge::Top, 2);
            sequential.add_rows(HorizontalEdge::Top, 1);
            sequential.add_rows(HorizontalEdge::Top, 1);

            assert_eq!(batched.size(), Size2D::new(2, 4));
            assert_eq!(sequential.size(), Size2D::new(4, 4));
            assert_eq!(content_signature(&batched), content_signature(&sequential));

            let original = GameBoard::parsed_from_tiles(&markers, 2, 2, tessellation)?;
            let mut batched = original.clone();
            let mut sequential = original;
            batched.add_columns(VerticalEdge::Left, 2);
            sequential.add_columns(VerticalEdge::Left, 1);
            sequential.add_columns(VerticalEdge::Left, 1);

            assert_eq!(batched.size(), Size2D::new(4, 2));
            assert_eq!(sequential.size(), Size2D::new(4, 4));
            assert_eq!(content_signature(&batched), content_signature(&sequential));
        }

        Ok(())
    }

    #[test]
    fn hexoban_single_top_row_resize_preserves_adjacency() -> Result<(), BoardSyntaxError> {
        let markers = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
            TileKind::BoxOnGoal,
            TileKind::PusherOnGoal,
        ];
        let mut board = GameBoard::parsed_from_tiles(&markers, 3, 2, Tessellation::Hexoban)?;
        let expected_content = content_signature(&board);
        let expected_adjacency = adjacency_signature(&board, &markers);

        assert_eq!(board.add_rows(HorizontalEdge::Top, 1), 1);

        assert_eq!(board.size(), Size2D::new(4, 3));
        assert_eq!(adjacency_signature(&board, &markers), expected_adjacency);

        assert_eq!(board.remove_rows(HorizontalEdge::Top, 1), 1);
        assert_eq!(content_signature(&board), expected_content);

        Ok(())
    }

    #[test]
    fn hexoban_even_top_resize_is_one_batched_shift() -> Result<(), BoardSyntaxError> {
        let markers = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
            TileKind::BoxOnGoal,
            TileKind::PusherOnGoal,
        ];
        let original = GameBoard::parsed_from_tiles(&markers, 3, 2, Tessellation::Hexoban)?;
        let mut batched = original.clone();
        let mut sequential = original;

        assert_eq!(batched.add_rows(HorizontalEdge::Top, 2), 2);
        sequential.add_rows(HorizontalEdge::Top, 1);
        sequential.add_rows(HorizontalEdge::Top, 1);

        assert_eq!(batched.size(), Size2D::new(3, 4));
        assert_eq!(sequential.size(), Size2D::new(5, 4));
        assert_eq!(content_signature(&batched), content_signature(&sequential));
        for y in 0..2 {
            for x in 0..3 {
                assert_eq!(batched[(x, y + 2)], markers[y * 3 + x]);
            }
        }

        Ok(())
    }

    #[test]
    fn hexoban_odd_top_removal_preserves_retained_adjacency() -> Result<(), BoardSyntaxError> {
        let markers = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
            TileKind::BoxOnGoal,
            TileKind::PusherOnGoal,
        ];
        let mut board = GameBoard::new(3, 3, Tessellation::Hexoban);
        for (index, marker) in markers.iter().enumerate() {
            board[(index % 3, index / 3 + 1)] = *marker;
        }
        let expected_adjacency = adjacency_signature(&board, &markers);

        assert_eq!(board.remove_rows(HorizontalEdge::Top, 1), 1);

        assert_eq!(board.size(), Size2D::new(4, 2));
        assert_eq!(adjacency_signature(&board, &markers), expected_adjacency);
        assert_eq!(board[(0, 0)], TileKind::Floor);
        assert_eq!(board[(1, 0)], markers[0]);
        assert_eq!(board[(0, 1)], markers[3]);

        Ok(())
    }

    #[test]
    fn hexoban_even_top_removal_preserves_width() {
        let markers = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
            TileKind::BoxOnGoal,
            TileKind::PusherOnGoal,
        ];
        let mut board = GameBoard::new(3, 4, Tessellation::Hexoban);
        for (index, marker) in markers.iter().enumerate() {
            board[(index % 3, index / 3 + 2)] = *marker;
        }

        assert_eq!(board.remove_rows(HorizontalEdge::Top, 2), 2);

        assert_eq!(board.size(), Size2D::new(3, 2));
        assert_eq!(board.data.concat(), markers);
    }

    #[test]
    fn hexoban_single_source_parity_keeps_a_tight_width() -> Result<(), BoardSyntaxError> {
        let markers = [TileKind::Wall, TileKind::Pusher, TileKind::Box];
        let mut added = GameBoard::parsed_from_tiles(&markers, 3, 1, Tessellation::Hexoban)?;
        assert_eq!(added.add_rows(HorizontalEdge::Top, 1), 1);
        assert_eq!(added.size(), Size2D::new(3, 2));

        let mut removed = GameBoard::new(3, 2, Tessellation::Hexoban);
        for (x, marker) in markers.iter().enumerate() {
            removed[(x, 1)] = *marker;
        }
        assert_eq!(removed.remove_rows(HorizontalEdge::Top, 1), 1);
        assert_eq!(removed.size(), Size2D::new(3, 1));
        assert_eq!(removed.data[0], markers);

        Ok(())
    }

    #[test]
    fn hexoban_top_resize_does_not_normalize_by_content() {
        let mut odd = GameBoard::new(3, 2, Tessellation::Hexoban);
        let mut even = odd.clone();

        assert_eq!(odd.add_rows(HorizontalEdge::Top, 1), 1);
        assert_eq!(even.add_rows(HorizontalEdge::Top, 2), 2);

        assert_eq!(odd.size(), Size2D::new(4, 3));
        assert_eq!(even.size(), Size2D::new(3, 4));
        assert!(odd.is_blank());
        assert!(even.is_blank());
    }

    #[test]
    fn hexoban_bottom_removal_preserves_width() {
        let mut removed = GameBoard::new(4, 3, Tessellation::Hexoban);
        removed[(0, 0)] = TileKind::Wall;
        assert_eq!(removed.remove_rows(HorizontalEdge::Bottom, 1), 1);
        assert_eq!(removed.size(), Size2D::new(4, 2));
    }

    #[test]
    fn resized_hexoban_round_trips_through_text() -> Result<(), BoardSyntaxError> {
        let markers = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
            TileKind::BoxOnGoal,
            TileKind::PusherOnGoal,
        ];
        let mut board = GameBoard::parsed_from_tiles(&markers, 3, 2, Tessellation::Hexoban)?;
        board.add_rows(HorizontalEdge::Top, 1);
        board.remove_rows(HorizontalEdge::Top, 1);

        assert_eq!(GameBoard::parsed(&board.printed(true), Tessellation::Hexoban)?, board);

        Ok(())
    }

    #[test]
    fn bottom_and_right_resizing_applies_the_exact_available_count() {
        let mut board = GameBoard::new(5, 5, Tessellation::Octoban);
        assert_eq!(board.add_rows(HorizontalEdge::Bottom, 1), 1);
        assert_eq!(board.add_columns(VerticalEdge::Right, 3), 3);
        assert_eq!(board.remove_rows(HorizontalEdge::Bottom, 2), 2);
        assert_eq!(board.remove_columns(VerticalEdge::Right, 42), 8);
    }

    #[test]
    fn trim_preserves_tile_shapes_on_parity_sensitive_boards() {
        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let mut board = GameBoard::new(6, 6, tessellation);
            board[(2, 2)] = TileKind::Wall;
            board[(3, 2)] = TileKind::Box;
            board[(2, 3)] = TileKind::BoxOnGoal;
            board[(4, 3)] = TileKind::Goal;
            board[(3, 4)] = TileKind::Pusher;
            let before: Vec<_> = board
                .iter()
                .filter(|(_, tile)| !tile.is_empty_floor())
                .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                .collect();

            board.trim();

            let after: Vec<_> = board
                .iter()
                .filter(|(_, tile)| !tile.is_empty_floor())
                .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                .collect();
            assert_eq!(after, before, "{tessellation:?}");
        }
    }

    #[test]
    fn odd_batched_resizing_preserves_adjacency_and_tile_shapes() -> Result<(), BoardSyntaxError> {
        let markers = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
            TileKind::BoxOnGoal,
            TileKind::PusherOnGoal,
        ];

        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let original = GameBoard::parsed_from_tiles(&markers, 3, 2, tessellation)?;
            let expected_adjacency = adjacency_signature(&original, &markers);
            let expected_shapes: Vec<_> = original
                .iter()
                .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                .collect();

            for add_top in [true, false] {
                let mut resized = original.clone();
                let operation = if add_top {
                    resized.add_rows(HorizontalEdge::Top, 1);
                    "Top"
                } else {
                    resized.add_columns(VerticalEdge::Left, 1);
                    "Left"
                };

                let actual_shapes: Vec<_> = resized
                    .iter()
                    .filter(|(_, tile)| *tile != TileKind::Floor)
                    .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                    .collect();
                assert_eq!(actual_shapes, expected_shapes, "{tessellation:?} {operation}");
                assert_eq!(
                    adjacency_signature(&resized, &markers),
                    expected_adjacency,
                    "{tessellation:?} {operation}"
                );
            }
        }

        Ok(())
    }

    #[test]
    fn every_trioban_and_octoban_top_or_left_batch_is_rigid_and_injective() {
        #[derive(Debug, Copy, Clone)]
        enum Operation {
            AddTop,
            RemoveTop,
            AddLeft,
            RemoveLeft,
        }

        let sizes = [(1, 1), (1, 2), (2, 1), (3, 4), (4, 3)];
        let operations = [
            Operation::AddTop,
            Operation::RemoveTop,
            Operation::AddLeft,
            Operation::RemoveLeft,
        ];

        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            for (width, height) in sizes {
                for count in [1, 2] {
                    for operation in operations {
                        let mut board = GameBoard::new(width, height, tessellation);
                        let mut positions = HashMap::new();

                        for y in 0..height {
                            for x in 0..width {
                                let mapped = match operation {
                                    Operation::AddTop => Some((x + count % 2, y + count)),
                                    Operation::RemoveTop if y >= count.min(height) => {
                                        Some((x + count.min(height) % 2, y - count.min(height)))
                                    }
                                    Operation::AddLeft => Some((x + count, y + count % 2)),
                                    Operation::RemoveLeft if x >= count.min(width) => {
                                        Some((x - count.min(width), y + count.min(width) % 2))
                                    }
                                    Operation::RemoveTop | Operation::RemoveLeft => None,
                                };
                                if let Some(mapped) = mapped {
                                    positions.insert((x, y), mapped);
                                }
                            }
                        }

                        match operation {
                            Operation::AddTop => {
                                board.add_rows(HorizontalEdge::Top, count);
                            }
                            Operation::RemoveTop => {
                                board.remove_rows(HorizontalEdge::Top, count);
                            }
                            Operation::AddLeft => {
                                board.add_columns(VerticalEdge::Left, count);
                            }
                            Operation::RemoveLeft => {
                                board.remove_columns(VerticalEdge::Left, count);
                            }
                        }

                        let image: HashSet<_> = positions.values().copied().collect();
                        assert_eq!(image.len(), positions.len());
                        for (source, destination) in &positions {
                            assert_eq!(
                                tessellation.tile_shape_from_pos(source.0, source.1),
                                tessellation.tile_shape_from_pos(destination.0, destination.1),
                                "{tessellation:?} {width}x{height} {operation:?} {count}"
                            );

                            let mapped_neighbors: HashSet<_> = tessellation
                                .known_directions()
                                .iter()
                                .filter_map(|direction| {
                                    tessellation
                                        .neighbor(source.0, source.1, *direction, width, height)
                                })
                                .filter_map(|neighbor| positions.get(&neighbor).copied())
                                .collect();
                            let destination_neighbors: HashSet<_> = tessellation
                                .known_directions()
                                .iter()
                                .filter_map(|direction| {
                                    tessellation.neighbor(
                                        destination.0,
                                        destination.1,
                                        *direction,
                                        board.width(),
                                        board.height(),
                                    )
                                })
                                .filter(|neighbor| image.contains(neighbor))
                                .collect();
                            assert_eq!(
                                mapped_neighbors, destination_neighbors,
                                "{tessellation:?} {width}x{height} {operation:?} {count}: \
                                 {source:?} -> {destination:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn perpendicular_padding_depends_on_dimensions_not_content() {
        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let mut odd_rows = GameBoard::new(3, 2, tessellation);
            let mut even_rows = odd_rows.clone();
            let mut odd_columns = odd_rows.clone();

            odd_rows.add_rows(HorizontalEdge::Top, 1);
            even_rows.add_rows(HorizontalEdge::Top, 2);
            odd_columns.add_columns(VerticalEdge::Left, 1);

            assert_eq!(odd_rows.size(), Size2D::new(4, 3));
            assert_eq!(even_rows.size(), Size2D::new(3, 4));
            assert_eq!(odd_columns.size(), Size2D::new(4, 3));
            assert!(odd_rows.is_blank() && even_rows.is_blank() && odd_columns.is_blank());
        }
    }

    #[test]
    fn odd_resizing_still_compensates_when_one_source_dimension_is_one() {
        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let mut added_rows = GameBoard::new(3, 1, tessellation);
            added_rows.add_rows(HorizontalEdge::Top, 1);
            assert_eq!(added_rows.size(), Size2D::new(4, 2));

            let mut removed_rows = GameBoard::new(3, 2, tessellation);
            removed_rows.remove_rows(HorizontalEdge::Top, 1);
            assert_eq!(removed_rows.size(), Size2D::new(4, 1));

            let mut added_columns = GameBoard::new(1, 3, tessellation);
            added_columns.add_columns(VerticalEdge::Left, 1);
            assert_eq!(added_columns.size(), Size2D::new(2, 4));

            let mut removed_columns = GameBoard::new(2, 3, tessellation);
            removed_columns.remove_columns(VerticalEdge::Left, 1);
            assert_eq!(removed_columns.size(), Size2D::new(1, 4));
        }
    }

    #[test]
    fn saturated_removal_does_not_pad_an_empty_result() {
        for tessellation in ALL_TESSELLATIONS {
            let mut rows = GameBoard::new(3, 2, tessellation);
            assert_eq!(rows.remove_rows(HorizontalEdge::Top, 42), 2);
            assert_empty(&rows);

            let mut columns = GameBoard::new(3, 2, tessellation);
            assert_eq!(columns.remove_columns(VerticalEdge::Left, 42), 3);
            assert_empty(&columns);
        }
    }

    #[test]
    fn trim_chooses_the_smallest_parity_compensation() {
        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let mut wide = GameBoard::new(8, 4, tessellation);
            wide[(1, 0)] = TileKind::Wall;
            wide[(5, 1)] = TileKind::BoxOnGoal;
            let wide_shape = tessellation.tile_shape_from_pos(1, 0);
            wide.trim();
            assert_eq!(wide.size(), Size2D::new(6, 2));
            assert_eq!(wide[(1, 0)], TileKind::Wall);
            assert_eq!(tessellation.tile_shape_from_pos(1, 0), wide_shape);

            let mut tall = GameBoard::new(5, 8, tessellation);
            tall[(1, 0)] = TileKind::Wall;
            tall[(2, 4)] = TileKind::BoxOnGoal;
            let tall_shape = tessellation.tile_shape_from_pos(1, 0);
            tall.trim();
            assert_eq!(tall.size(), Size2D::new(2, 6));
            assert_eq!(tall[(0, 1)], TileKind::Wall);
            assert_eq!(tessellation.tile_shape_from_pos(0, 1), tall_shape);

            let mut tied = GameBoard::new(6, 5, tessellation);
            tied[(1, 0)] = TileKind::Wall;
            tied[(3, 2)] = TileKind::BoxOnGoal;
            tied.trim();
            assert_eq!(tied.size(), Size2D::new(4, 3));
            assert_eq!(tied[(1, 0)], TileKind::Wall);
        }
    }

    #[test]
    fn hexoban_trim_combines_horizontal_and_vertical_cropping() {
        let mut board = GameBoard::new(6, 5, Tessellation::Hexoban);
        board[(1, 1)] = TileKind::Wall;
        board[(3, 2)] = TileKind::BoxOnGoal;

        board.trim();

        assert_eq!(board.size(), Size2D::new(4, 2));
        assert_eq!(board[(1, 0)], TileKind::Wall);
        assert_eq!(board[(2, 1)], TileKind::BoxOnGoal);
    }

    #[test]
    fn hexoban_trim_anchors_on_goals_and_pushers_too() {
        // Same coordinates as `hexoban_trim_combines_horizontal_and_vertical_cropping`, with
        // tile kinds that are neither wall nor box. The crop is computed from positions and row
        // parity alone and never looks at tile kinds, so the geometry must come out identical.
        let mut board = GameBoard::new(6, 5, Tessellation::Hexoban);
        board[(1, 1)] = TileKind::Goal;
        board[(3, 2)] = TileKind::Pusher;

        board.trim();

        assert_eq!(board.size(), Size2D::new(4, 2));
        assert_eq!(board[(1, 0)], TileKind::Goal);
        assert_eq!(board[(2, 1)], TileKind::Pusher);
    }

    #[test]
    fn normalization_uses_one_rigid_crop_on_trioban_and_octoban() -> Result<(), BoardSyntaxError> {
        let source = indoc! {"---------
                              --#####--
                              --#@$.#--
                              --#####--
                              ---------"};

        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let mut board = GameBoard::parsed(source, tessellation)?;
            board.normalize()?;

            let (expected_size, first_wall) = match tessellation {
                Tessellation::Trioban => (Size2D::new(7, 3), (1, 0)),
                Tessellation::Octoban => (Size2D::new(6, 3), (2, 0)),
                _ => unreachable!(),
            };
            assert_eq!(
                board.size(),
                expected_size,
                "{tessellation:?}\n{}",
                board.printed(true)
            );
            assert_eq!(
                board[first_wall],
                TileKind::Wall,
                "{tessellation:?}\n{}",
                board.printed(true)
            );
        }

        Ok(())
    }

    #[test]
    fn resized_trioban_and_octoban_round_trip_through_text() -> Result<(), BoardSyntaxError> {
        let markers = [
            TileKind::Wall,
            TileKind::Pusher,
            TileKind::Box,
            TileKind::Goal,
            TileKind::BoxOnGoal,
            TileKind::PusherOnGoal,
        ];

        for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
            let mut board = GameBoard::parsed_from_tiles(&markers, 3, 2, tessellation)?;
            board.add_rows(HorizontalEdge::Top, 1);
            board.add_columns(VerticalEdge::Left, 1);

            assert_eq!(GameBoard::parsed(&board.printed(true), tessellation)?, board);
        }

        Ok(())
    }

    #[cfg(feature = "serde")]
    mod serde {
        use super::*;

        fn round_tripped(board: &GameBoard) -> Result<GameBoard, Box<dyn Error>> {
            let json = serde_json::to_string(board)?;

            Ok(serde_json::from_str::<GameBoard>(&json)?)
        }

        fn assert_round_trips(board: &GameBoard) -> Result<(), Box<dyn Error>> {
            let parsed = round_tripped(board)?;

            assert_eq!(parsed, *board);
            assert_eq!(parsed.width(), board.width());
            assert_eq!(parsed.height(), board.height());
            assert_invariant(&parsed);

            Ok(())
        }

        #[test]
        fn it_round_trips_through_json() -> Result<(), Box<dyn Error>> {
            for tessellation in [
                Tessellation::Sokoban,
                Tessellation::Trioban,
                Tessellation::Octoban,
            ] {
                let board = GameBoard::parsed(&board_text(), tessellation)?;
                assert_round_trips(&board)?;
            }

            Ok(())
        }

        #[test]
        fn it_round_trips_hexoban_boards() -> Result<(), Box<dyn Error>> {
            let scheme1_type1 = indoc! {"---#-#-#-#----------
                                         --#-------#---------
                                         -#-@-----#----------
                                         --#-$---$-#-#-#-#-#-
                                         -#---.---.---------#
                                         --#---------------#-
                                         -#-#-#-#-#-#-#-#-#--"};

            let scheme1_type2 = indoc! {"---#-#-#-#-----------
                                         --#-------#----------
                                         -#-@-----#-----------
                                         --#-$---$-#-#-#-#-#--
                                         -#---.---.---------#-
                                         --#-----------------#
                                         -#-#-#-#-#-#-#-#-#-#-"};

            for src in [scheme1_type1, scheme1_type2] {
                let board = GameBoard::parsed(src, Tessellation::Hexoban)?;
                assert_round_trips(&board)?;
            }

            Ok(())
        }

        #[test]
        fn it_round_trips_resized_hexoban_board() -> Result<(), Box<dyn Error>> {
            let markers = [
                TileKind::Wall,
                TileKind::Pusher,
                TileKind::Box,
                TileKind::Goal,
                TileKind::BoxOnGoal,
                TileKind::PusherOnGoal,
            ];
            let mut board = GameBoard::parsed_from_tiles(&markers, 3, 2, Tessellation::Hexoban)?;
            board.add_rows(HorizontalEdge::Top, 1);
            board.remove_rows(HorizontalEdge::Top, 1);

            assert_round_trips(&board)?;

            Ok(())
        }

        #[test]
        fn it_round_trips_resized_trioban_and_octoban_boards() -> Result<(), Box<dyn Error>> {
            let markers = [
                TileKind::Wall,
                TileKind::Pusher,
                TileKind::Box,
                TileKind::Goal,
                TileKind::BoxOnGoal,
                TileKind::PusherOnGoal,
            ];

            for tessellation in [Tessellation::Trioban, Tessellation::Octoban] {
                let mut board = GameBoard::parsed_from_tiles(&markers, 3, 2, tessellation)?;
                board.add_rows(HorizontalEdge::Top, 1);
                board.add_columns(VerticalEdge::Left, 1);

                assert_round_trips(&board)?;
            }

            Ok(())
        }

        /// Hexoban stores boards in a dense internal form whose external text depends on the
        /// parity of the first non floor tile, so which rows carry content is load bearing.
        #[test]
        fn when_hexoban_content_sits_in_rows_of_one_parity_only_it_round_trips()
        -> Result<(), Box<dyn Error>> {
            for row in [0, 1] {
                let mut board = GameBoard::new(5, 4, Tessellation::Hexoban);
                board[(0, row)] = TileKind::Wall;
                board[(2, row)] = TileKind::Wall;
                board[(4, row)] = TileKind::Box;

                assert_round_trips(&board)?;
            }

            Ok(())
        }

        #[test]
        fn when_board_is_all_floor_it_round_trips() -> Result<(), Box<dyn Error>> {
            for tessellation in ALL_TESSELLATIONS {
                assert_round_trips(&GameBoard::new(6, 3, tessellation))?;
            }

            Ok(())
        }

        #[test]
        fn when_board_is_single_row_it_round_trips() -> Result<(), Box<dyn Error>> {
            for tessellation in ALL_TESSELLATIONS {
                let mut board = GameBoard::new(5, 1, tessellation);
                board[(0, 0)] = TileKind::Wall;
                board[(2, 0)] = TileKind::Pusher;

                assert_round_trips(&board)?;
            }

            Ok(())
        }

        #[test]
        fn when_board_is_empty_it_round_trips() -> Result<(), Box<dyn Error>> {
            for tessellation in ALL_TESSELLATIONS {
                assert_round_trips(&GameBoard::new(0, 5, tessellation))?;
                assert_round_trips(&GameBoard::new(4, 0, tessellation))?;
            }

            Ok(())
        }

        /// Boards are printed with visible floors precisely so that trailing floor columns are not
        /// trimmed away.
        #[test]
        fn it_preserves_trailing_floor_columns() -> Result<(), Box<dyn Error>> {
            let board = GameBoard::parsed("#@$.#\n#----", Tessellation::Sokoban)?;
            assert_eq!(board.width(), 5);

            assert_round_trips(&board)?;

            Ok(())
        }

        #[test]
        fn it_deserializes_fields_in_any_order() -> Result<(), Box<dyn Error>> {
            let board: GameBoard =
                serde_json::from_str(r##"{"board": "#@$.#", "tessellation": "Sokoban"}"##)?;

            assert_eq!(board, GameBoard::parsed("#@$.#", Tessellation::Sokoban)?);

            Ok(())
        }

        #[test]
        fn it_rejects_unknown_fields() {
            let result = serde_json::from_str::<GameBoard>(
                r##"{"tessellation": "Sokoban", "board": "#@$.#", "width": 5}"##,
            );

            assert!(result.is_err());
        }

        #[test]
        fn it_rejects_board_text_that_does_not_parse() {
            let result = serde_json::from_str::<GameBoard>(
                r##"{"tessellation": "Hexoban", "board": "#-##-#"}"##,
            );

            assert!(result.is_err());
        }
    }
}
