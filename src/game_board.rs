mod edges;
mod errors;
mod parser;
mod parsing_hexoban;
mod parsing_octoban;
mod parsing_sokoban;
mod parsing_trioban;
mod zobrist_hasher;

use std::fmt::{Display, Formatter};
use std::iter::FusedIterator;
use std::ops::{Index, IndexMut};

pub use edges::{HorizontalEdge, VerticalEdge};
pub use errors::{BoardSyntaxError, BoardSyntaxErrorKind};
pub(crate) use parser::is_board_line;
use parser::{BoardParser, BoardPrinter, BoardResizer, ParsedBoard, normalize_dimensions};
use parsing_hexoban::HexobanBoardParser;
use parsing_octoban::OctobanBoardParser;
use parsing_sokoban::SokobanBoardParser;
use parsing_trioban::TriobanBoardParser;
pub use zobrist_hasher::ZobristHasher;

use crate::utilities::{checked_index_1d, index_x, index_y};
use crate::{
    BoxID, GoalID, PlusID, Point2D, PusherID, Size2D, SokobanPlus, StaticBoardAnalysis,
    Tessellation, TileKind,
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
/// use sokoban_files::*;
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
/// use sokoban_files::*;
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
/// use sokoban_files::*;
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
    /// use sokoban_files::*;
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
    /// use sokoban_files::*;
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
    /// - [RLE grammar](../static.files/sokoban-files/img/rle_grammar.svg)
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
            .all(|row| row.iter().all(|tile| *tile == TileKind::Floor))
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
    /// use sokoban_files::*;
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
    /// use sokoban_files::*;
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
    /// use sokoban_files::*;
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
    /// use sokoban_files::*;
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
    /// use sokoban_files::*;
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

    /// Row major iterator over `((x, y), tile)` pairs of this board.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_files::*;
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

    pub fn reverse_rows(&mut self) {
        match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::reverse_rows(&mut self.data),
            Tessellation::Trioban => TriobanBoardParser::reverse_rows(&mut self.data),
            Tessellation::Hexoban => HexobanBoardParser::reverse_rows(&mut self.data),
            Tessellation::Octoban => OctobanBoardParser::reverse_rows(&mut self.data),
        }
        self.normalize_dimensions();
    }

    pub fn reverse_columns(&mut self) {
        match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::reverse_columns(&mut self.data),
            Tessellation::Trioban => TriobanBoardParser::reverse_columns(&mut self.data),
            Tessellation::Hexoban => HexobanBoardParser::reverse_columns(&mut self.data),
            Tessellation::Octoban => OctobanBoardParser::reverse_columns(&mut self.data),
        }
        self.normalize_dimensions();
    }

    /// Adds `count` rows of [TileKind::Floor](crate::TileKind::Floor) to given board edge.
    ///
    /// Does nothing to the empty board: a board with no columns can only grow rows of zero length,
    /// and a board with no columns is the empty board. Construct a board of wanted size with
    /// [new()](GameBoard::new()) instead.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_files::*;
    ///
    /// let mut board = GameBoard::new(3, 2, Tessellation::Sokoban);
    ///
    /// board.add_rows(HorizontalEdge::Top, 2);
    ///
    /// assert_eq!(board.width(), 3);
    /// assert_eq!(board.height(), 4);
    /// ```
    pub fn add_rows(&mut self, edge: HorizontalEdge, count: usize) {
        match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::add_rows(&mut self.data, edge, count),
            Tessellation::Trioban => TriobanBoardParser::add_rows(&mut self.data, edge, count),
            Tessellation::Hexoban => HexobanBoardParser::add_rows(&mut self.data, edge, count),
            Tessellation::Octoban => OctobanBoardParser::add_rows(&mut self.data, edge, count),
        }
        self.normalize_dimensions();
    }

    /// Removes `count` rows from given board edge.
    ///
    /// Removing more rows than board has empties it.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_files::*;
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
    pub fn remove_rows(&mut self, edge: HorizontalEdge, count: usize) {
        match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::remove_rows(&mut self.data, edge, count),
            Tessellation::Trioban => TriobanBoardParser::remove_rows(&mut self.data, edge, count),
            Tessellation::Hexoban => HexobanBoardParser::remove_rows(&mut self.data, edge, count),
            Tessellation::Octoban => OctobanBoardParser::remove_rows(&mut self.data, edge, count),
        }
        self.normalize_dimensions();
    }

    /// Adds `count` columns of [TileKind::Floor](crate::TileKind::Floor) to given board edge.
    ///
    /// Does nothing to the empty board, which has no rows to add columns to. Construct a board of
    /// wanted size with [new()](GameBoard::new()) instead.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_files::*;
    ///
    /// let mut board = GameBoard::new(3, 2, Tessellation::Sokoban);
    ///
    /// board.add_columns(VerticalEdge::Right, 4);
    ///
    /// assert_eq!(board.width(), 7);
    /// assert_eq!(board.height(), 2);
    /// ```
    pub fn add_columns(&mut self, edge: VerticalEdge, count: usize) {
        match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::add_columns(&mut self.data, edge, count),
            Tessellation::Trioban => TriobanBoardParser::add_columns(&mut self.data, edge, count),
            Tessellation::Hexoban => HexobanBoardParser::add_columns(&mut self.data, edge, count),
            Tessellation::Octoban => OctobanBoardParser::add_columns(&mut self.data, edge, count),
        }
        self.normalize_dimensions();
    }

    /// Removes `count` columns from given board edge.
    ///
    /// Removing all columns empties the board: rows are removed with them, because a board with no
    /// columns is the empty board.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use sokoban_files::*;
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
    pub fn remove_columns(&mut self, edge: VerticalEdge, count: usize) {
        match self.tessellation {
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
        }
        self.normalize_dimensions();
    }

    /// Removes all "outer" rows and columns that are floor-only.
    pub fn trim(&mut self) {
        match self.tessellation {
            Tessellation::Sokoban => SokobanBoardParser::trim(&mut self.data),
            Tessellation::Trioban => TriobanBoardParser::trim(&mut self.data),
            Tessellation::Hexoban => HexobanBoardParser::trim(&mut self.data),
            Tessellation::Octoban => OctobanBoardParser::trim(&mut self.data),
        }
        self.normalize_dimensions();
    }

    /// All non-playable tiles are replaced by floors and missing walls around play area are
    /// reconstructed.
    ///
    /// ![](../static.files/sokoban-files/img/playable_area2.png)
    ///
    /// becomes
    ///
    /// ![](../static.files/sokoban-files/img/normalized_board.png)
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
        let playable_area = analysis.playable_area();
        let significant_walls = analysis.significant_walls();

        // Replace all non-playable tiles with floor
        let tmp: Vec<Point2D> = self
            .iter()
            .filter_map(|((x, y), _)| {
                let pos = Point2D::new(x, y);
                if !playable_area.contains(pos) && !significant_walls.contains(pos) {
                    Some(pos)
                } else {
                    None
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

        let size = self.size();
        let cols_left = significant_walls.min_x().unwrap_or(0);
        let cols_right = size
            .width
            .saturating_sub(1)
            .saturating_sub(significant_walls.max_x().unwrap_or(0));
        let rows_top = significant_walls.min_y().unwrap_or(0);
        let rows_bottom = size
            .height
            .saturating_sub(1)
            .saturating_sub(significant_walls.max_y().unwrap_or(0));

        self.remove_columns(VerticalEdge::Left, cols_left);
        self.remove_columns(VerticalEdge::Right, cols_right);
        self.remove_rows(HorizontalEdge::Top, rows_top);
        self.remove_rows(HorizontalEdge::Bottom, rows_bottom);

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

        board.reverse_columns();
        board.reverse_rows();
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

        board.reverse_rows();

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

        board.reverse_columns();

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
    /// This is the trade for editing one edge at a time. Build a board of wanted size with
    /// [GameBoard::new()] instead.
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
    fn when_board_has_no_border_elements_trim_empties_it() -> Result<(), BoardSyntaxError> {
        let mut board = GameBoard::parsed("---", Tessellation::Sokoban)?;
        board.trim();
        assert_empty(&board);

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

            board.reverse_rows();
            assert_empty(&board);

            board.reverse_columns();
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
