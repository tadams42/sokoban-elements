mod edges;
mod errors;
mod hexoban_board;
mod index;
mod iterator;
mod octoban_board;
mod parser;
mod reindexing;
mod resizing;
mod sokoban_board;
mod tile_grid;
mod transform;
mod trioban_board;

use std::num::NonZeroU16;

pub use edges::{HorizontalEdge, VerticalEdge};
pub use errors::{BoardSyntaxError, BoardSyntaxErrorKind};
use hexoban_board::HexobanBoardParser;
pub use iterator::GameBoardIter;
use octoban_board::OctobanBoardParser;
use parser::{BoardParser, BoardPrinter};
pub(crate) use parser::{
    MIN_BOARD_WIDTH, is_board_block, is_board_line, is_board_row, is_floor_line, is_readable_board,
};
use reindexing::BoardRect;
use sokoban_board::SokobanBoardParser;
use tile_grid::TileGrid;
pub(crate) use transform::BoardTransform;
pub use transform::{MirrorAxis, Rotation};
use trioban_board::TriobanBoardParser;

use crate::{
    Boxbox, Goal, Point2D, Pusher, Size2D, SokobanPlus, StaticBoardAnalysis, Tessellation, TileKind,
};

/// Parsed game board for some [`Tessellation`].
///
/// Encapsulates game board as 2D matrix of [`TileKind`].
///
/// Board coordinates are in screen coordinate system:
///   - coordinate system origin `(0, 0)` is at the top left of board
///   - `X` axis points from left to right
///   - `Y` axis points from top to down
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
/// [`BoxID`](crate::BoxID), [`GoalID`](crate::GoalID), [`PusherID`](crate::PusherID) and
/// [`PlusID`](crate::PlusID) ** do restrict** numeric IDs that they can represent. Having
/// `GameBoard` with more pushers, boxes or goals than these can represent is possible, but you will
/// not be able to represent ids of it's pieces. Again and by design, there is no mechanism in
/// `GameBoard` to prevent this situation.
///
/// `GameBoard` supports `Index` and `IndexMut` for `(x, y)`, `Point2D` and linear `usize`.
///
/// `GameBoard` supports `iter()` yielding row-major `((x, y), TileKind)` pairs.
///
/// Depending on [`Tessellation`], a board position has related [`TileShape`](crate::TileShape) that
/// can be calculated via
/// [`Tessellation::tile_shape_from_pos(x,y)`](Tessellation::tile_shape_from_pos) or via
/// [`Point2D::tile_shape(tessellation)`](Point2D::tile_shape)
///
/// # Examples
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
/// # Board size
///
/// Board data is always width-normalized: all rows have exactly [`width()`](Self::width) tiles.
/// Rows shorter than board width are padded with [`TileKind::Floor`]. A board with no columns and
/// or no rows is empty: [`width()`](Self::width) is zero if and only if [`height()`](Self::height)
/// is zero.
///
/// Parsing, resizing, rotation and mirroring ensure that board is padded properly. Constructing or
/// editing a board in a way that would leave it with rows of zero length silently produces the
/// empty board instead. There is no error for this.
///
/// These rules is what makes indexing board position well defined. `Index<(usize, usize)>` and
/// `Index<Point2D>` would've panicked for perfectly valid board coordinates, if the rows were
/// ragged. `Index<usize>` wouldn't even panic. In case of ragged rows it would silently return
/// wrong board tile.
///
/// Resizing edits one edge at a time, so callers control operation order. Additions to a non-empty
/// board apply `count` exactly, and methods return how many lines were applied.
///
/// **Removals saturate.** `remove_rows(Top, 42)` on a 11-row board removes 11, it is not an error.
/// In that case we'd removed all the rows from the board, so there are no columns left either.
///
/// The result of chaining board edge edits depends on order of calls. Any individual step may
/// collapse the board to size zero (because removals saturate).
///
/// Once edge editing empties a board, the one-edge-at-a-time methods cannot grow it back: there are
/// no rows to add columns to, and rows added to a board with no columns are of zero length, which
/// is the empty board again. Use [`grow()`](Self::grow) for that.
///
/// [`HorizontalEdge::Top`] and [`VerticalEdge::Left`] resizing shifts existing content. To
/// compensate what would otherwise be a break in tile geometry, `GameBoard` adds or removes one
/// padding line in perpendicular axis. This means that [`HorizontalEdge::Top`] and
/// [`VerticalEdge::Left`] resizing may have side effect of changing **both** board dimensions. This
/// depends on concrete [`tessellation()`](Self::tessellation):
///
/// - [`add_rows(Top, 1)`](Self::add_rows) on a [`Trioban`](Tessellation::Trioban) or
///   [`Octoban`](Tessellation::Octoban) board also adds a left column;
/// - [`add_columns(Left,1)`](Self::add_columns) also adds a top row.
/// - [`Hexoban`](Tessellation::Hexoban) needs it on odd [`HorizontalEdge::Top`] counts when the
///   retained board spans both row parities. Even counts need nothing
///
/// [`HorizontalEdge::Bottom`] and [`VerticalEdge::Right`] resizing never adds perpendicular
/// padding.
///
/// Each resizing count is one batched shift. Adding two [`HorizontalEdge::Top`] rows to
/// [`Trioban`](Tessellation::Trioban) adds no padding, while two separate one-row calls each add a
/// column.
///
/// If you need to tighten the resulting board after this padding, call [`trim()`](Self::trim)
/// explicitly.
///
/// # Transformations
///
/// [`rotate()`](Self::rotate) applies one tessellation-specific step; see
/// [`Tessellation::rotation_step_degrees()`]. A transform may add one row or column because its
/// result must be re-anchored with a rigid motion of the tiling; integer translation periods are
/// exposed by [`Tessellation::translation_period()`]. A full turn likewise takes four steps for
/// [`Sokoban`](Tessellation::Sokoban) and [`Octoban`](Tessellation::Octoban), and six for
/// [`Hexoban`](Tessellation::Hexoban) and [`Trioban`](Tessellation::Trioban). Rotation keeps its
/// complete bounding box; call [`trim()`](Self::trim) separately when a tight board is wanted.
///
/// Mirroring twice restores the original content, but may retain padding added by re-anchoring.
///
/// # Normalization and enclosing
///
/// [`grow()`](Self::grow) and [`enclose()`](Self::enclose) are the two resizing methods that are
/// not per-edge, because neither takes an edge to work on: [`grow()`](Self::grow) is told a size,
/// and [`enclose()`](Self::enclose) derives the edges it must grow from where the play area
/// reaches.
///
/// [`enclose()`](Self::enclose) walls the play area in, so it is the operation that makes a board
/// "closed".
///
/// [`normalize()`](Self::normalize) encloses the board first, so its result is closed too. It then
/// removes everything that is not needed for playing and crops the board.
///
/// # Edits invalidate emergent types and properties
///
/// Editing, resizing, mirroring and rotation invalidates everything keyed to position:
///
/// - [`BoxID`](crate::BoxID), [`GoalID`](crate::GoalID), and [`PusherID`](crate::PusherID) are
///   reassigned by scanning the edited board in row-major order
/// - [`SokobanPlus`] is keyed to those IDs and is silently invalidated.
///   [`SokobanPlus::validate_for()`] can't detect this.
/// - [`SavedGame`](crate::SavedGame) moves are directional and no longer describe the transformed
///   board. In particular, [`Trioban`](Tessellation::Trioban) direction changes depend on each
///   triangle's orientation and cannot be repaired by substituting direction characters.
/// - Zobrist hashes of boards (game engine feature) are position-keyed and do not survive editing.
///
/// Invalidation is natural consequences of how all of above types are defined: they need a stable
/// board configuration to make any sense. Important thing to have in mind when editing the board:
/// finish the design before assigning ie. [`Sokoban+`](SokobanPlus) to it.
///
/// # Serde
///
/// `GameBoard` serializes as a two field map of the printed board and the
/// [`Tessellation`] needed to parse it back:
///
/// ```json
/// { "tessellation": "Sokoban", "board": "#####\n#@$.#\n#####" }
/// ```
///
/// Deserialization goes through [`parsed()`](Self::parsed), so a document can never produce a board
/// that violates the width-normalization invariant. Unknown fields are rejected. The board text is
/// accepted in any form [`parsed()`](Self::parsed) accepts, run-length encoding included, but is
/// always written out with visible floors.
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
///
/// let json = serde_json::to_string(&board)?;
/// assert_eq!(serde_json::from_str::<GameBoard>(&json)?, board);
/// #     Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameBoard {
    data:         TileGrid,
    tessellation: Tessellation,
}

impl GameBoard {
    /// Constructs blank board of given size, all of it's tiles being [`TileKind::Floor`].
    ///
    /// A board with no columns is the empty board: if either `width` or `height` is zero, both
    /// [`width()`](Self::width) and [`height()`](Self::height) of constructed board are zero.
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
        Self {
            data: TileGrid::new(width, height),
            tessellation,
        }
    }

    /// [`Tessellation`] of this board.
    pub fn tessellation(&self) -> Tessellation { self.tessellation }

    /// Parses board string in context of given [`Tessellation`].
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
    /// ::   The first and last non-empty square in each row must ::
    /// ::   be a wall or a box on a goal. An empty interior row  ::
    /// ::   must be written with at least one "-" or "_".        ::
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
    /// - [RLE grammar](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/rle_grammar.svg)
    pub fn parsed(
        printed_board: &str, tessellation: Tessellation,
    ) -> Result<Self, BoardSyntaxError> {
        let data = match tessellation {
            Tessellation::Sokoban => SokobanBoardParser::parse(printed_board),
            Tessellation::Hexoban => HexobanBoardParser::parse(printed_board),
            Tessellation::Trioban => TriobanBoardParser::parse(printed_board),
            Tessellation::Octoban => OctobanBoardParser::parse(printed_board),
        }?;

        Ok(Self { data, tessellation })
    }

    /// Constructs board from row major slice of [`TileKind`].
    ///
    /// A board with no columns is the empty board: if either `width` or `height` is zero, `data`
    /// must be empty and constructed board is the empty board.
    ///
    /// # Errors
    ///
    /// [`BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize`] when length of `data` is not
    /// exactly `width * height`. Sizes too large to be represented are reported the same way.
    pub fn parsed_from_tiles(
        data: &[TileKind], width: usize, height: usize, tessellation: Tessellation,
    ) -> Result<Self, BoardSyntaxError> {
        TileGrid::from_tiles(data, width, height)
            .map(|data| Self { data, tessellation })
            .ok_or_else(|| {
                BoardSyntaxError::new(BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize {
                    input:           data.len(),
                    declared_width:  width,
                    declared_height: height,
                })
            })
    }

    /// Board text, one line per row, in the form [`parsed()`](Self::parsed) reads back.
    ///
    /// With `visible_floor` every floor is printed as `-`, and parsing the text gives back an equal
    /// board.
    ///
    /// Without it floors are printed as spaces and trailing floors are left out of each row. A row
    /// that has nothing but floors is printed as a single `-`, because text formats end a board at
    /// the first blank line. All rows are kept, but floor-only columns on the right edge are lost.
    ///
    /// Hexoban boards ignore `visible_floor` and are always printed with visible floors.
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
    /// Returns `0` for empty board. Board width and [`height()`](Self::height) are either both zero
    /// or both greater than zero.
    pub fn width(&self) -> usize { self.data.width() }

    /// Number of board rows.
    ///
    /// Returns `0` for empty board. Board height and [`width()`](Self::width) are either both zero
    /// or both greater than zero.
    pub fn height(&self) -> usize { self.data.height() }

    /// Board [`width()`](Self::width) and [`height()`](Self::height).
    pub fn size(&self) -> Size2D {
        Size2D {
            width:  self.width(),
            height: self.height(),
        }
    }

    /// Number of pushers, including the ones that stand on a goal.
    pub fn pushers_count(&self) -> usize {
        self.data
            .tiles()
            .iter()
            .filter(|&&x| x.has_pusher())
            .count()
    }

    /// Number of boxes, including the ones that are on a goal.
    pub fn boxes_count(&self) -> usize {
        self.data.tiles().iter().filter(|&&x| x.has_box()).count()
    }

    /// Number of goals, including the ones under a box or a pusher.
    pub fn goals_count(&self) -> usize {
        self.data.tiles().iter().filter(|&&x| x.has_goal()).count()
    }

    /// Returns `true` if all tiles are floors. This is also `true` for a board without tiles.
    pub fn is_blank(&self) -> bool { self.data.tiles().iter().all(TileKind::is_empty_floor) }

    /// All [`Pusher`] pieces on this board, in row major order.
    ///
    /// [`PusherID`](crate::PusherID) of each piece is assigned by scanning board top to bottom and
    /// each row left to right, starting from `0`.
    ///
    /// Tile with pusher standing on goal ([`TileKind::PusherOnGoal`]) yields both a [`Pusher`] here
    /// and a [`Goal`] in [`goals()`](Self::goals).
    ///
    /// # Errors
    ///
    /// [`BoardSyntaxErrorKind::TooManyPushers`] when board has more pushers than
    /// [`PusherID`](crate::PusherID) can represent.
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
            .map(|(idx, ((x, y), _))| Pusher::new(idx, x, y))
            .collect()
    }

    /// All [`Boxbox`] pieces on this board, in row major order.
    ///
    /// [`BoxID`](crate::BoxID) of each piece is assigned by scanning board top to bottom and each
    /// row left to right, starting from `0`.
    ///
    /// Tile with box standing on goal ([`TileKind::BoxOnGoal`]) yields both a [`Boxbox`] here and a
    /// [`Goal`] in [`goals()`](Self::goals).
    ///
    /// [`Sokoban+ ID`](SokobanPlus) of each piece is looked up in `sokoban_plus` by assigned
    /// [`BoxID`](crate::BoxID). Without `sokoban_plus`, no box gets [`Sokoban+ ID`](SokobanPlus).
    ///
    /// # Errors
    ///
    /// [`BoardSyntaxErrorKind::TooManyBoxes`] when board has more boxes than
    /// [`BoxID`](crate::BoxID) can represent.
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
            .map(|(idx, ((x, y), _))| Boxbox::new(idx, x, y, sokoban_plus))
            .collect()
    }

    /// All [`Goal`] pieces on this board, in row major order.
    ///
    /// [`GoalID`](crate::GoalID) of each piece is assigned by scanning board top to bottom and each
    /// row left to right, starting from `0`.
    ///
    /// Tiles with box or pusher standing on goal ([`TileKind::BoxOnGoal`],
    /// [`TileKind::PusherOnGoal`]) yield a [`Goal`] here in addition to the piece standing on it.
    ///
    /// `Sokoban+ ID` of each piece is looked up in `sokoban_plus` by assigned
    /// [`GoalID`](crate::GoalID). Without `sokoban_plus`, no goal gets `Sokoban+ ID`. See
    /// [`SokobanPlus`].
    ///
    /// # Errors
    ///
    /// [`BoardSyntaxErrorKind::TooManyGoals`] when board has more goals than
    /// [`GoalID`](crate::GoalID) can represent.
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
            .map(|(idx, ((x, y), _))| Goal::new(idx, x, y, sokoban_plus))
            .collect()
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

    fn crop(&mut self, source: BoardRect) {
        resizing::crop(&mut self.data, self.tessellation, source);
    }

    /// Mirrors the board across `axis` as a rigid motion of its
    /// [`tessellation()`](Self::tessellation).
    ///
    /// [`MirrorAxis::Horizontal`] exchanges the top and bottom edges; [`MirrorAxis::Vertical`]
    /// exchanges the left and right edges.
    ///
    /// Re-anchoring may add one row or column to keep tile geometry intact.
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
    }

    /// Rotates the board by one natural step of its [`tessellation()`](Self::tessellation).
    ///
    /// The step is 90 degrees for [`Sokoban`](`Tessellation::Sokoban`) and
    /// [`Octoban`](`Tessellation::Octoban`), and 60 degrees for
    /// [`Hexoban`](`Tessellation::Hexoban`) and [`Trioban`](`Tessellation::Trioban`); see
    /// [`Tessellation::rotation_step_degrees()`].
    ///
    /// Rotation keeps the complete rotated bounding box and does not trim floor-only edges.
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
    }

    /// Grows the board to at least `width` columns and `height` rows, filling with
    /// [`TileKind::Floor`].
    ///
    /// Each axis is grown independently to the larger of its current and its wanted size, so a
    /// board is never shrunk: an axis already at or past its wanted size is left alone, and a call
    /// asking for no growth on either axis is a no-op.
    ///
    /// Growth is added to the [`HorizontalEdge::Bottom`] and [`VerticalEdge::Right`] edges only.
    /// Existing tiles therefore keep their `(x, y)`, and no perpendicular padding line is ever
    /// added, whatever the [`tessellation()`](Self::tessellation).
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

        self.data = resizing::resized(&self.data, target_width, target_height);
    }

    /// Adds `count` rows of [`TileKind::Floor`] to given board edge.
    ///
    /// Returns `count` when the board is non-empty. A [`HorizontalEdge::Top`] addition may also add
    /// one left padding column to preserve tile geometry.
    ///
    /// Does nothing to the empty board: a board with no columns can only grow rows of zero length,
    /// and a board with no columns is the empty board. Grow the empty board with
    /// [`grow()`](Self::grow) instead.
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
        resizing::add_rows(&mut self.data, self.tessellation, edge, count)
    }

    /// Removes up to `count` rows from given board edge and returns the number removed.
    ///
    /// Removal saturates at the board height. A [`HorizontalEdge::Top`] removal that retains rows
    /// may also add one left padding column to preserve tile geometry.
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
        resizing::remove_rows(&mut self.data, self.tessellation, edge, count)
    }

    /// Adds `count` columns of [`TileKind::Floor`] to given board edge.
    ///
    /// Returns `count` when the board is non-empty. An odd [`VerticalEdge::Left`] addition on
    /// [`Trioban`](Tessellation::Trioban) or [`Octoban`](Tessellation::Octoban) also adds one top
    /// padding row to preserve tile geometry.
    ///
    /// Does nothing to the empty board, which has no rows to add columns to. Grow the empty board
    /// with [`grow()`](Self::grow) instead.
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
        resizing::add_columns(&mut self.data, self.tessellation, edge, count)
    }

    /// Removes up to `count` columns from given board edge and returns the number removed.
    ///
    /// Removal saturates at the board width. An odd [`VerticalEdge::Left`] removal that retains
    /// columns on [`Trioban`](Tessellation::Trioban) or [`Octoban`](Tessellation::Octoban) also
    /// adds one top padding row to preserve tile geometry. Removing all columns also removes the
    /// rows, because a board with no columns is the empty board.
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
        resizing::remove_columns(&mut self.data, self.tessellation, edge, count)
    }

    /// Removes "outer" floor-only rows and columns in one geometry-preserving crop.
    ///
    /// A tile is retained when it is not [empty floor](TileKind::is_empty_floor()). Walls, boxes,
    /// goals and pushers all count, so a goal-only or pusher-only edge line survives trimming.
    ///
    /// The result is the smallest rigidly anchored rectangle. It may retain one padding row or
    /// column when the tight rectangle would change tile geometry.
    ///
    /// Trimming leaves the [empty board](Self::new) exactly when there is nothing to retain, which
    /// is what [`is_blank()`](Self::is_blank) reports.
    pub fn trim(&mut self) { resizing::trim(&mut self.data, self.tessellation); }

    /// Surrounds the play area with walls, growing the board where there is no room for them.
    ///
    /// [`StaticBoardAnalysis::flood_fill()`] stops at walls and at the board edge, so the play area
    /// is *always* confined by the two together. A board is "closed" exactly when the edge is not
    /// doing any of that work, which is what [`StaticBoardAnalysis::is_playable_area_confined()`]
    /// reports and what this method establishes. There is no need to reconstruct anything inward:
    /// every on-board position next to the play area and not in it is already a wall, because that
    /// is why the flood stopped there.
    ///
    /// One row or column is added to each edge the play area reaches, and every tile added this way
    /// is a [`TileKind::Wall`]. Every [empty floor](TileKind::is_empty_floor()) tile on the
    /// resulting outer edge becomes a wall too. Edges are grown [`HorizontalEdge::Bottom`],
    /// [`VerticalEdge::Right`], [`HorizontalEdge::Top`], [`VerticalEdge::Left`], because only
    /// [`HorizontalEdge::Top`] and [`VerticalEdge::Left`] shift content and may add a perpendicular
    /// padding line. When both are grown, a padding line can end up next to the outer edge instead
    /// of on it, so walling only the outer edge would leave it walkable.
    ///
    /// Nothing is overwritten but floor, so no piece, goal or wall is ever lost. Two consequences:
    ///
    /// - Dead floor on an edge that was *not* grown becomes wall as well. It lies outside the play
    ///   area, so the puzzle is unchanged, and it only happens on a board that was leaking
    ///   somewhere - an already closed board is left exactly as it is, which makes this method
    ///   idempotent.
    /// - The result is not tightened. Follow with [`trim()`](Self::trim) or
    ///   [`normalize()`](Self::normalize) when a tight board is wanted.
    ///
    /// A board with no [`Pusher`] has no play area to enclose and is left untouched, as is the
    /// empty board.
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
        let analysis = StaticBoardAnalysis::new(self, None)?;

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

        let grow_edges = |board: &mut Self| {
            if touches_bottom {
                board.add_rows(HorizontalEdge::Bottom, 1);
            }
            if touches_right {
                board.add_columns(VerticalEdge::Right, 1);
            }
            if touches_top {
                board.add_rows(HorizontalEdge::Top, 1);
            }
            if touches_left {
                board.add_columns(VerticalEdge::Left, 1);
            }
        };

        // Where tiles end up depends only on their positions, so a board that has only walls grows
        // in the same way, and floors in it are then exactly the added tiles.
        let mut added = self.clone();
        added.data.tiles_mut().fill(TileKind::Wall);

        grow_edges(self);
        grow_edges(&mut added);

        let (width, height) = (self.width(), self.height());
        for y in 0..height {
            for x in 0..width {
                let is_outer_edge = x == 0
                    || y == 0
                    || x.saturating_add(1) == width
                    || y.saturating_add(1) == height;
                let is_added = added[(x, y)].is_empty_floor();
                if (is_outer_edge || is_added) && self[(x, y)].is_empty_floor() {
                    self[(x, y)] = TileKind::Wall;
                }
            }
        }

        Ok(())
    }

    /// All non-playable tiles are replaced by floors and missing walls around play area are
    /// reconstructed.
    ///
    /// The board is [enclosed](Self::enclose) first, so the result is always closed. A board whose
    /// play area reaches the board edge grows to make room for the walls, and can end up larger
    /// than it was.
    ///
    /// The reconstructed board is cropped once using the same smallest rigid anchor as
    /// [`trim()`](Self::trim). The crop is the bounding box of everything this method keeps: the
    /// play area plus the walls confining it.
    ///
    /// A board with no [`Pusher`] has no play area to normalize around, and is left untouched.
    ///
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/playable_area2.png)
    ///
    /// becomes
    ///
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/normalized_board.png)
    ///
    /// # Todo
    ///
    /// Following is the stuff that `SokobanYASC` does, see what we can implement too
    ///
    /// - fill jagged (i.e., "stair-case" like) wall edges
    /// - remove redundant walls and floors,
    /// - remove unused boxes and goals
    /// - change immovable boxes on non goal squares to walls
    /// - change immovable boxes on goal squares to walls
    /// - fill unnecessary illegal box squares
    pub fn normalize(&mut self) -> Result<(), BoardSyntaxError> {
        // This has to be first. Cropping may add a padding line of floors, and only walls keep
        // pushers from walking on it.
        self.enclose()?;

        let analysis = StaticBoardAnalysis::new(self, None)?;
        let significant_walls = analysis.significant_walls();

        // Everything this method keeps: the play area itself plus the walls confining it. The crop
        // below is anchored on this same set.
        let mut retained = significant_walls.clone();
        for pos in analysis.playable_area() {
            retained.add_point(pos);
        }

        // No pusher means no play area, and therefore no significant walls either: there is nothing
        // to normalize around, so leave the board alone rather than floor every tile of it.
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
        for pos in &significant_walls {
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

mod serde_impl {
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::GameBoard;
    use crate::Tessellation;

    /// Wire format of [`GameBoard`]: the printed board plus the [`Tessellation`] needed to parse it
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
            // trailing `TileKind::Floor` from every row, so board width is lost. Hexoban ignores
            // the flag and always prints visible floors.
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
    use std::assert_matches;
    use std::error::Error;

    use indoc::indoc;

    use super::*;
    use crate::{BoxID, GoalID, PlusID, PusherID};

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

    /// Board data invariant: all rows have exactly `width()` tiles and a board with no columns is
    /// the empty board.
    fn assert_invariant(board: &GameBoard) {
        assert!(
            board.data.rows().all(|row| row.len() == board.width()),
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
        assert!(board.data.tiles().is_empty());
        assert!(board.iter().next().is_none());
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
    fn it_reports_width_and_height_of_non_square_board() -> Result<(), BoardSyntaxError> {
        let board = board()?;

        assert_eq!(board.width(), 19);
        assert_eq!(board.height(), 11);

        Ok(())
    }

    #[test]
    fn when_board_is_constructed_with_zero_dimension_it_is_empty() {
        for tessellation in Tessellation::ALL {
            assert_empty(&GameBoard::new(0, 5, tessellation));
            assert_empty(&GameBoard::new(5, 0, tessellation));
            assert_empty(&GameBoard::new(0, 0, tessellation));
        }
    }

    #[test]
    fn when_board_is_empty_printing_round_trips() -> Result<(), BoardSyntaxError> {
        for tessellation in Tessellation::ALL {
            let board = GameBoard::new(0, 0, tessellation);

            assert_eq!(board.printed(true), "");
            assert_eq!(board.printed(false), "");
            assert_eq!(GameBoard::parsed(&board.printed(true), tessellation)?, board);
        }

        Ok(())
    }

    #[test]
    fn when_board_is_empty_editing_preserves_the_invariant() {
        for tessellation in Tessellation::ALL {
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
    fn every_transform_preserves_piece_counts() -> Result<(), BoardSyntaxError> {
        for tessellation in Tessellation::ALL {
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
                        board.rotate(Rotation::CounterClockwise);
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

    mod test_parsing {
        use super::*;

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

        /// Width-normalization pads short rows with floor tiles. Printing without visible floor
        /// trims them back, so it round trips to original board text. Printing with visible
        /// floor renders them, so all printed lines have equal length.
        #[test]
        fn when_rows_are_padded_only_visible_floor_printing_shows_it()
        -> Result<(), BoardSyntaxError> {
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
        fn when_board_text_has_no_columns_it_parses_to_empty_board() -> Result<(), BoardSyntaxError>
        {
            // None of these are blank, but all of them RLE-decode to whitespace only.
            for text in ["|", "|||", "3|", "2(|)", "3 ", "|  ", "  |  "] {
                for tessellation in Tessellation::ALL {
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
            for tessellation in Tessellation::ALL {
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
            assert_matches!(
                err.kind(),
                BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize { .. }
            );

            // Declared size too large to be represented is reported the same way, not panicked on.
            let err = GameBoard::parsed_from_tiles(
                &[TileKind::Wall],
                usize::MAX,
                2,
                Tessellation::Sokoban,
            )
            .err()
            .unwrap();
            assert_matches!(
                err.kind(),
                BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize { .. }
            );
        }
    }

    mod test_pieces_and_sokoban_plus {
        use super::*;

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
            assert!(positions.array_windows().all(|[l, r]| l < r));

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
            for tessellation in Tessellation::ALL {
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

            // '0' means "this piece has no Sokoban+ ID", and pieces past the end of the sequence
            // get none either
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
        fn when_board_has_more_boxes_or_goals_than_their_ids_can_represent_it_errors()
        -> Result<(), BoardSyntaxError> {
            let boxes = "$".repeat(usize::from(BoxID::MAX) + 2);
            let error = GameBoard::parsed(&boxes, Tessellation::Sokoban)?
                .boxes(None)
                .unwrap_err();
            assert_matches!(error.kind(), BoardSyntaxErrorKind::TooManyBoxes);
            assert!(error.to_string().contains("BoxID::MAX + 1"));

            let goals = ".".repeat(usize::from(GoalID::MAX) + 2);
            let error = GameBoard::parsed(&goals, Tessellation::Sokoban)?
                .goals(None)
                .unwrap_err();
            assert_matches!(error.kind(), BoardSyntaxErrorKind::TooManyGoals);
            assert!(error.to_string().contains("GoalID::MAX + 1"));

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
                assert_matches!(err.kind(), BoardSyntaxErrorKind::TooManyPushers);
                assert!(err.source().is_some(), "cause of TooManyPushers must be preserved");
                assert!(
                    err.to_string().contains("PusherID::MAX + 1"),
                    "error message must state the supported maximum count: {err}"
                );
            }

            Ok(())
        }
    }

    mod test_rotation {
        use super::*;

        #[test]
        fn mirror_and_rotation_round_trips_restore_content() -> Result<(), BoardSyntaxError> {
            for tessellation in Tessellation::ALL {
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
    }

    mod test_resizing {
        use super::*;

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
        /// grown by the next: there are no rows to add columns to, and rows added to a board with
        /// no columns are of zero length, which is the empty board again.
        ///
        /// This is the trade for editing one edge at a time. [`GameBoard::grow()`] is the way back,
        /// see `when_board_is_emptied_by_editing_grow_brings_it_back`.
        #[test]
        fn when_board_is_emptied_by_editing_it_cannot_be_grown_back() -> Result<(), BoardSyntaxError>
        {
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

        /// Growth goes to the Bottom and Right edges, which are dimension-local in every
        /// tessellation. Reimplementing it through Top or Left would pass every other test
        /// here while silently adding a perpendicular padding line and moving every tile.
        #[test]
        fn grow_adds_no_padding_and_moves_no_tile_in_any_tessellation() {
            for tessellation in Tessellation::ALL {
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
    }

    mod test_normalization {
        use super::*;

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
        fn normalize_encloses_open_boards() -> Result<(), BoardSyntaxError> {
            for (source, expected) in [
                ("-@-", ["#####", "#-@-#", "#####"]),
                ("@#", ["###", "#@#", "###"]),
                ("#@", ["###", "#@#", "###"]),
                ("@--#", ["#####", "#@--#", "#####"]),
                ("#--@", ["#####", "#--@#", "#####"]),
            ] {
                let mut board = GameBoard::parsed(source, Tessellation::Sokoban)?;
                board.normalize()?;
                assert_eq!(board.printed(true), expected.join("\n"), "{source}");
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

            for tessellation in Tessellation::ALL {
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
                    .filter(|(_, tile)| !tile.is_empty_floor() && *tile != TileKind::Wall)
                    .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                    .collect();

                board.normalize()?;

                let after: Vec<_> = board
                    .iter()
                    .filter(|(_, tile)| !tile.is_empty_floor() && *tile != TileKind::Wall)
                    .map(|((x, y), tile)| (tile, tessellation.tile_shape_from_pos(x, y)))
                    .collect();
                assert_eq!(after, before, "{tessellation:?}");
            }

            Ok(())
        }

        #[test]
        fn normalization_uses_one_rigid_crop_on_trioban_and_octoban() -> Result<(), BoardSyntaxError>
        {
            let source = indoc! {"---------
                              --#####--
                              --#@$.#--
                              --#####--
                              ---------"};

            for (tessellation, expected_size, first_wall) in [
                (Tessellation::Trioban, Size2D::new(7, 3), (1_usize, 0_usize)),
                (Tessellation::Octoban, Size2D::new(6, 3), (2, 0)),
            ] {
                let mut board = GameBoard::parsed(source, tessellation)?;
                board.normalize()?;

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
    }

    mod test_enclosing {
        use super::*;

        fn analysis_of(board: &GameBoard) -> Result<StaticBoardAnalysis, BoardSyntaxError> {
            StaticBoardAnalysis::new(board, None)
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
            for tessellation in Tessellation::ALL {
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

            for tessellation in Tessellation::ALL {
                let mut board = GameBoard::new(0, 0, tessellation);
                board.enclose()?;
                assert_empty(&board);
            }

            Ok(())
        }

        #[test]
        fn enclose_confines_every_tessellation_without_losing_content()
        -> Result<(), BoardSyntaxError> {
            for tessellation in Tessellation::ALL {
                // All floor except the pieces, so the play area covers the board and leaks
                // everywhere.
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

        /// Top and Left may each add a padding line, and the second one pushes the first away from
        /// the outer edge. All of them have to become walls.
        #[test]
        fn enclose_never_changes_the_playable_area() -> Result<(), BoardSyntaxError> {
            let (width, height): (usize, usize) = (3, 2);
            let others = [TileKind::Floor, TileKind::Wall, TileKind::Goal];

            for tessellation in Tessellation::ALL {
                // All boards of this size that have one pusher and no boxes
                for pusher in 0..width * height {
                    for layout in 0..3_usize.pow(5) {
                        let mut rest = layout;
                        let mut tiles = vec![TileKind::Pusher; width * height];
                        for (idx, tile) in tiles.iter_mut().enumerate() {
                            if idx != pusher {
                                *tile = others[rest % 3];
                                rest /= 3;
                            }
                        }

                        let source =
                            GameBoard::parsed_from_tiles(&tiles, width, height, tessellation)?;
                        let mut board = source.clone();
                        board.enclose()?;

                        let context = format!("{tessellation:?}\n{}", source.printed(true));
                        assert_eq!(
                            analysis_of(&board)?.playable_area().iter().count(),
                            analysis_of(&source)?.playable_area().iter().count(),
                            "{context}"
                        );
                        assert!(analysis_of(&board)?.is_playable_area_confined(), "{context}");

                        let once = board.clone();
                        board.enclose()?;
                        assert_eq!(board, once, "{context}");
                    }
                }
            }

            Ok(())
        }

        #[test]
        fn enclose_walls_padding_lines_inside_of_the_outer_edge() -> Result<(), BoardSyntaxError> {
            let source = indoc! {"-@-$.#
            ######"};
            let mut board = GameBoard::parsed(source, Tessellation::Trioban)?;
            board.enclose()?;

            assert_eq!(
                board.printed(true),
                indoc! {"########
                         ########
                         ##-@-$.#
                         ########"}
            );

            Ok(())
        }

        #[test]
        fn enclose_is_deterministic_when_two_edges_leak() -> Result<(), BoardSyntaxError> {
            // Walled on Bottom and Right, open on Top and Left - the two edges whose growth may add
            // a perpendicular padding line. The sizes below pin the Bottom, Right, Top,
            // Left order.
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
        fn normalize_gives_the_same_board_with_or_without_enclose() -> Result<(), BoardSyntaxError>
        {
            for tessellation in Tessellation::ALL {
                let mut board = GameBoard::new(3, 3, tessellation);
                board[(1, 1)] = TileKind::Pusher;
                board[(2, 1)] = TileKind::Box;

                let mut enclosed_first = board.clone();
                enclosed_first.enclose()?;
                enclosed_first.normalize()?;
                board.normalize()?;

                assert_eq!(board, enclosed_first, "{tessellation:?}");
            }

            Ok(())
        }
    }

    /// Examples picked by hand have missed bugs that depend on the shape of a board.
    mod test_every_small_board {
        use super::*;

        fn playable_area_of(board: &GameBoard) -> Result<(usize, bool), BoardSyntaxError> {
            let analysis = StaticBoardAnalysis::new(board, None)?;
            Ok((
                analysis.playable_area().iter().count(),
                analysis.is_playable_area_confined(),
            ))
        }

        /// Every board up to 3x3 that has one pusher, and walls or floors everywhere else.
        fn every_small_board() -> Result<Vec<GameBoard>, BoardSyntaxError> {
            let mut retv = Vec::new();

            for tessellation in Tessellation::ALL {
                for width in 1..=3_usize {
                    for height in 1..=3_usize {
                        let size = width * height;
                        for pusher in 0..size {
                            // Each bit is one tile. Skipping layouts that have a wall in place of
                            // the pusher leaves each board only once.
                            for walls in (0..1_usize << size).filter(|w| w >> pusher & 1 == 0) {
                                let tiles: Vec<_> = (0..size)
                                    .map(|idx| {
                                        if idx == pusher {
                                            TileKind::Pusher
                                        } else if walls >> idx & 1 == 1 {
                                            TileKind::Wall
                                        } else {
                                            TileKind::Floor
                                        }
                                    })
                                    .collect();
                                retv.push(GameBoard::parsed_from_tiles(
                                    &tiles,
                                    width,
                                    height,
                                    tessellation,
                                )?);
                            }
                        }
                    }
                }
            }

            assert_eq!(retv.len(), 11012);
            Ok(retv)
        }

        #[test]
        fn printed_board_is_parsed_back() -> Result<(), BoardSyntaxError> {
            for source in every_small_board()? {
                let printed = source.printed(true);
                let context = format!("{:?}\n{printed}", source.tessellation());

                let parsed = GameBoard::parsed(&printed, source.tessellation());
                assert_eq!(parsed.as_ref().ok(), Some(&source), "{context}\ngot: {parsed:?}");
            }

            Ok(())
        }

        #[test]
        fn enclose_and_normalize_close_the_board_and_keep_the_size_of_the_playable_area()
        -> Result<(), BoardSyntaxError> {
            for source in every_small_board()? {
                let context = format!("{:?}\n{}", source.tessellation(), source.printed(true));
                let (playable_count, _) = playable_area_of(&source)?;

                let mut enclosed = source.clone();
                enclosed.enclose()?;
                assert_eq!(
                    playable_area_of(&enclosed)?,
                    (playable_count, true),
                    "enclose() {context}"
                );

                let mut normalized = source.clone();
                normalized.normalize()?;
                assert_eq!(
                    playable_area_of(&normalized)?,
                    (playable_count, true),
                    "normalize() {context}"
                );
            }

            Ok(())
        }
    }

    mod test_serde {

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
            for tessellation in Tessellation::ALL {
                assert_round_trips(&GameBoard::new(6, 3, tessellation))?;
            }

            Ok(())
        }

        #[test]
        fn when_board_is_single_row_it_round_trips() -> Result<(), Box<dyn Error>> {
            for tessellation in Tessellation::ALL {
                let mut board = GameBoard::new(5, 1, tessellation);
                board[(0, 0)] = TileKind::Wall;
                board[(2, 0)] = TileKind::Pusher;

                assert_round_trips(&board)?;
            }

            Ok(())
        }

        #[test]
        fn when_board_is_empty_it_round_trips() -> Result<(), Box<dyn Error>> {
            for tessellation in Tessellation::ALL {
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
