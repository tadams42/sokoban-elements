use crate::{GameVariant, TileKind};

mod errors;
mod parser;
mod parsing_hexoban;
mod parsing_octoban;
mod parsing_sokoban;
mod parsing_trioban;

pub use errors::{BoardSyntaxError, BoardSyntaxErrorKind};
pub use parser::ParsedBoard;
use parser::{BoardParser, BoardPrinter, BoardResizer};
pub(crate) use parser::{index_1d, index_x, index_y, is_board_line};
use parsing_hexoban::HexobanBoardParser;
use parsing_octoban::OctobanBoardParser;
use parsing_sokoban::SokobanBoardParser;
use parsing_trioban::TriobanBoardParser;

/// Parsed game board for some [GameVariant](crate::GameVariant).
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
/// `GameBoard` against concrete engine or solver requirement.
///
/// Board data is always width-normalized: all rows have exactly [width()](GameBoard::width())
/// tiles. Rows shorter than board width are padded with [TileKind::Floor](crate::TileKind::Floor)
/// when parsing.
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
/// let mut board = GameBoard::parsed(&board_text, GameVariant::Sokoban)?;
///
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameBoard {
    data:         ParsedBoard,
    game_variant: GameVariant,
}

impl GameBoard {
    pub fn new(width: usize, height: usize, variant: GameVariant) -> Self {
        let row = vec![TileKind::Floor; width];
        Self {
            data:         std::iter::repeat_n(row, height).collect(),
            game_variant: variant,
        }
    }

    /// Parses board string in context of given [GameVariant].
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
    /// let board = GameBoard::parsed(&board_text, GameVariant::Sokoban)?;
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
    /// - [RLE grammar](../static.files/sokoban_files/img/rle_grammar.svg)
    pub fn parsed(printed_board: &str, variant: GameVariant) -> Result<Self, BoardSyntaxError> {
        Ok(Self {
            data:         match variant {
                GameVariant::Sokoban => SokobanBoardParser::parse(printed_board),
                GameVariant::Hexoban => HexobanBoardParser::parse(printed_board),
                GameVariant::Trioban => TriobanBoardParser::parse(printed_board),
                GameVariant::Octoban => OctobanBoardParser::parse(printed_board),
            }?,
            game_variant: variant,
        })
    }

    pub fn parsed_from_tiles(
        data: &[TileKind], width: usize, height: usize, variant: GameVariant,
    ) -> Result<Self, BoardSyntaxError> {
        if data.len() != width * height {
            return Err(BoardSyntaxError::new(
                BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize {
                    input:           data.len(),
                    declared_width:  width,
                    declared_height: height,
                },
            ));
        }

        let mut body: ParsedBoard = Vec::with_capacity(height);

        for y in 0..height {
            body.push(Vec::with_capacity(width));
            for x in 0..width {
                body[y].push(data[index_1d(x, y, width).unwrap()]);
            }
        }

        Ok(Self {
            data:         body,
            game_variant: variant,
        })
    }

    pub fn printed(&self, visible_floor: bool) -> String {
        match self.game_variant {
            GameVariant::Sokoban => SokobanBoardParser::print(&self.data, visible_floor),
            GameVariant::Trioban => TriobanBoardParser::print(&self.data, visible_floor),
            GameVariant::Hexoban => HexobanBoardParser::print(&self.data, visible_floor),
            GameVariant::Octoban => OctobanBoardParser::print(&self.data, visible_floor),
        }
    }

    /// Number of board columns.
    ///
    /// Returns `0` for empty board.
    pub fn width(&self) -> usize {
        if self.data.is_empty() {
            0
        } else {
            self.data[0].len()
        }
    }

    /// Number of board rows.
    ///
    /// Returns `0` for empty board.
    pub fn height(&self) -> usize { self.data.len() }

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

    pub fn reverse_rows(&mut self) {
        match self.game_variant {
            GameVariant::Sokoban => SokobanBoardParser::reverse_rows(&mut self.data),
            GameVariant::Trioban => TriobanBoardParser::reverse_rows(&mut self.data),
            GameVariant::Hexoban => HexobanBoardParser::reverse_rows(&mut self.data),
            GameVariant::Octoban => OctobanBoardParser::reverse_rows(&mut self.data),
        }
    }

    pub fn reverse_columns(&mut self) {
        match self.game_variant {
            GameVariant::Sokoban => SokobanBoardParser::reverse_columns(&mut self.data),
            GameVariant::Trioban => TriobanBoardParser::reverse_columns(&mut self.data),
            GameVariant::Hexoban => HexobanBoardParser::reverse_columns(&mut self.data),
            GameVariant::Octoban => OctobanBoardParser::reverse_columns(&mut self.data),
        }
    }

    /// Resizes the game board by adding / removing outer rows and columns.
    ///
    /// - If any of parameters is greater than zero, then this many rows/columns are added to game
    ///   board.
    /// - If any of parameters is less than zero, then this many rows/columns are removed from game
    ///   board.
    /// - If any of parameters is equal to zero, then neither rows nor columns are added or removed.
    pub fn resize(&mut self, cols_left: i8, cols_right: i8, rows_top: i8, rows_bottom: i8) {
        if cols_left == 0 && cols_right == 0 && rows_top == 0 && rows_bottom == 0 {
            return;
        }

        match self.game_variant {
            GameVariant::Sokoban => {
                SokobanBoardParser::resize(
                    &mut self.data,
                    cols_left,
                    cols_right,
                    rows_top,
                    rows_bottom,
                )
            }
            GameVariant::Trioban => {
                TriobanBoardParser::resize(
                    &mut self.data,
                    cols_left,
                    cols_right,
                    rows_top,
                    rows_bottom,
                )
            }
            GameVariant::Hexoban => {
                HexobanBoardParser::resize(
                    &mut self.data,
                    cols_left,
                    cols_right,
                    rows_top,
                    rows_bottom,
                )
            }
            GameVariant::Octoban => {
                OctobanBoardParser::resize(
                    &mut self.data,
                    cols_left,
                    cols_right,
                    rows_top,
                    rows_bottom,
                )
            }
        }
    }

    /// Removes all "outer" rows and columns that are floor-only.
    pub fn trim(&mut self) {
        match self.game_variant {
            GameVariant::Sokoban => SokobanBoardParser::trim(&mut self.data),
            GameVariant::Trioban => TriobanBoardParser::trim(&mut self.data),
            GameVariant::Hexoban => HexobanBoardParser::trim(&mut self.data),
            GameVariant::Octoban => OctobanBoardParser::trim(&mut self.data),
        }
    }
}

#[cfg(test)]
mod tests {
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
        GameBoard::parsed(&board_text(), GameVariant::Sokoban)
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
        let board = GameBoard::parsed(&["###", "#@#####", "###"].join("\n"), GameVariant::Sokoban)?;

        assert_eq!(board.width(), 7);
        assert_eq!(board.height(), 3);
        assert!(board.data.iter().all(|row| row.len() == board.width()));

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
            GameBoard::parsed(&printed, GameVariant::Sokoban)?,
            board,
            "printing with visible floor must round trip"
        );

        Ok(())
    }

    #[test]
    fn when_board_is_resized_rows_stay_width_normalized() -> Result<(), BoardSyntaxError> {
        let mut board = board()?;

        board.resize(1, -1, 1, -1);
        assert!(board.data.iter().all(|row| row.len() == board.width()));

        board.trim();
        assert!(board.data.iter().all(|row| row.len() == board.width()));

        board.reverse_columns();
        board.reverse_rows();
        assert!(board.data.iter().all(|row| row.len() == board.width()));

        Ok(())
    }
}
