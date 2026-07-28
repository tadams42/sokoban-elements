//! [Hexoban](crate::Tessellation::Hexoban) board text and the schemes it is encoded in.
//!
//! Hexagonal boards are held as a dense 2D matrix ("internal" form) but written as text
//! ("external" form) in which only every other character is a board tile, and successive rows are
//! offset by one character so that hexes interlock:
//!
//! ```sok_file_format
//! -#-#-#-#-     <- even row, tiles in odd columns
//! --#-----#     <- odd row, tiles in even columns
//! -#-#-#-#-
//! ```
//!
//! Characters between the tiles are layout, not board content. They must be floor, and
//! `HexobanHelper::convert_to_internal` returns
//! [InvalidHexobanLayout](crate::BoardSyntaxErrorKind::InvalidHexobanLayout) when they are not.
//! That check is what rejects *mixed* encodings, where some rows disagree with the rest about
//! which columns hold tiles.
//!
//! # Which columns hold tiles is not fixed
//!
//! It is derived per board, from the position of the first non floor tile, in
//! `HexobanHelper::pre_process`. Only the *relationship* is fixed: within one board, even rows and
//! odd rows always use opposite column parities. Both of the following are therefore legal, and
//! describe the same board:
//!
//! ```sok_file_format
//! -#-#-#-#-#----------     #-#-#-#-#---------
//! --#-------#---------     -#-------#--------
//! -#-@-----#----------     #-@-----#---------
//! ```
//!
//! **A board tile may sit in column 0**, as in the right hand board above. Do not write code that
//! assumes the first column is always layout - `find_first_non_floor` used to skip position
//! `(0, 0)` and that made board acceptance depend on board content rather than on it's encoding.
//!
//! # Scheme names used by the tests
//!
//! The `it_parses_scheme_scheme<N>_type<T>` tests encode one and the same puzzle eight ways. The
//! two numbers are independent, and only `scheme<N>` is about the text:
//!
//! | scheme | even row tile columns | odd row tile columns |
//! | ------ | --------------------- | -------------------- |
//! | 1, 4   | 1, 3, 5, ...          | 0, 2, 4, ...         |
//! | 2, 3   | 0, 2, 4, ...          | 1, 3, 5, ...         |
//!
//! Within a parity pair the schemes differ only by how many all-layout columns pad the right edge
//! (`3` tightest, then `2` and `1`, then `4`). That padding is cosmetic - width normalization pads
//! short rows with floor anyway.
//!
//! `type<T>` is a property of the *board*, not of the text: type1 boards have their rightmost tile
//! in an even row, type2 boards in an odd row. `HexobanHelper::is_type1` tests exactly this, and
//! `convert_to_external` uses it to decide whether a trailing column has to be dropped.
//!
//! # Printing is normalizing
//!
//! `convert_to_external` emits one canonical form: tiles of even rows in odd columns, which is
//! scheme1. All four schemes of one board therefore print back as the same text - verified by the
//! four `scheme<N>_type1` tests, which encode a single board four ways and assert one shared
//! printed result. Parse-then-print is the identity on board *content*, not on board *text*.

use super::errors::{BoardSyntaxError, BoardSyntaxErrorKind};
use super::parser::{
    BoardParser, BoardPrinter, BoardResizer, ParsedBoard, assert_width_normalized,
};
use crate::TileKind;
use crate::rle::Rle;
use crate::utilities::{checked_index_1d, index_x, index_y, is_blank};

struct HexobanHelper {}

impl HexobanHelper {
    pub fn normalize_width(lines: &mut ParsedBoard, fill_chr: TileKind) {
        let max_width = lines.iter().map(|s| s.len()).max().unwrap_or(0);
        for line in lines {
            let len = line.len();
            if len < max_width {
                line.extend([fill_chr].repeat(max_width - len));
            }
        }
    }

    fn width_height(body: &ParsedBoard) -> (usize, usize) {
        (if !body.is_empty() { body[0].len() } else { 0 }, body.len())
    }

    pub fn convert_to_external(body: &ParsedBoard) -> ParsedBoard {
        let (width, height) = Self::width_height(body);

        let mut retv: ParsedBoard = Vec::with_capacity(height + 1);

        for (row_idx, row) in body.iter().enumerate() {
            let mut line: Vec<TileKind> = Vec::with_capacity(width * 2 + 1);

            if row_idx % 2 == 1 {
                // beginning half hex for odd rows
                line.push(TileKind::Floor);
            }

            for tile in row {
                line.push(TileKind::Floor);
                line.push(*tile);
            }

            retv.push(line)
        }

        Self::normalize_width(&mut retv, TileKind::Floor);

        if Self::is_type1(&retv) {
            Self::remove_column_right(&mut retv);
        }

        retv
    }

    #[allow(clippy::needless_range_loop)]
    pub fn convert_to_internal(parsed: ParsedBoard) -> Result<ParsedBoard, BoardSyntaxError> {
        let mut parsed = parsed.clone();

        // Converts textual Hexoban into 2D array and validates textual layout
        let (width, height, even_row_x_parity, odd_row_x_parity) = Self::pre_process(&mut parsed);

        // Handle empty board
        if width == 0 || height == 0 {
            return Ok(ParsedBoard::new());
        }

        if even_row_x_parity < 0 || odd_row_x_parity < 0 {
            return Ok(std::iter::repeat_n(
                std::iter::repeat_n(TileKind::Floor, width / 2).collect::<Vec<TileKind>>(),
                height,
            )
            .collect::<ParsedBoard>());
        }

        let mut layout_ok = true;
        let mut retv: ParsedBoard = Vec::with_capacity(height + 1);

        let mut err_x: usize = 0;
        let mut err_y: usize = 0;

        for y in 0..height {
            if !layout_ok {
                break;
            }
            let mut internal_line: Vec<TileKind> = Vec::with_capacity(width / 2 + 1);
            for x in 0..width {
                if !layout_ok {
                    err_x = x;
                    err_y = y;
                    break;
                }

                let should_copy_cell: bool;
                (layout_ok, should_copy_cell) = Self::analyze_cell_position(
                    parsed[y][x],
                    x,
                    y,
                    odd_row_x_parity,
                    even_row_x_parity,
                );

                if layout_ok && should_copy_cell {
                    internal_line.push(parsed[y][x]);
                }
            }
            if layout_ok {
                retv.push(internal_line);
            }
        }

        if layout_ok {
            Self::normalize_width(&mut retv, TileKind::Floor);
            Ok(retv)
        } else {
            Err(BoardSyntaxError::new(BoardSyntaxErrorKind::InvalidHexobanLayout {
                x: err_x,
                y: err_y,
            }))
        }
    }

    pub fn is_type1(body: &ParsedBoard) -> bool {
        assert_width_normalized(body);

        if let Some(pos) = Self::find_rightmost_non_floor(body) {
            if pos > 0 {
                let (width, _) = Self::width_height(body);
                if width > 0 {
                    let row = index_y(pos, width);
                    row.is_multiple_of(2)
                } else {
                    false
                }
            } else {
                true
            }
        } else {
            false
        }
    }

    pub fn add_column_left(body: &mut ParsedBoard) {
        assert_width_normalized(body);

        for row in body {
            row.insert(0, TileKind::Floor);
        }
    }

    pub fn add_column_right(body: &mut ParsedBoard) {
        assert_width_normalized(body);

        for row in body {
            row.push(TileKind::Floor);
        }
    }

    pub fn add_row_top(body: &mut ParsedBoard) {
        assert_width_normalized(body);

        let (width, _) = Self::width_height(body);
        if width != 0 {
            body.insert(0, std::iter::repeat_n(TileKind::Floor, width).collect());
        }
    }

    pub fn remove_column_right(body: &mut ParsedBoard) {
        assert_width_normalized(body);

        if !body.is_empty() && !body[0].is_empty() {
            for row in body {
                row.pop();
            }
        }
    }

    pub fn reverse_columns(body: &mut ParsedBoard) {
        assert_width_normalized(body);

        for row in body {
            row.reverse();
        }
    }

    pub fn remove_row_top(body: &mut ParsedBoard) {
        assert_width_normalized(body);

        if !body.is_empty() {
            body.remove(0);
        }
    }

    pub fn remove_row_bottom(body: &mut ParsedBoard) {
        assert_width_normalized(body);

        body.pop();
    }

    fn find_rightmost_non_floor(body: &ParsedBoard) -> Option<usize> {
        assert_width_normalized(body);

        let (width, height) = Self::width_height(body);

        if width == 0 || height == 0 {
            return None;
        }

        let rightmost_in_even_rows = Self::rightmost_finder(body, 0)?;
        let rightmost_in_odd_rows = Self::rightmost_finder(body, 1)?;

        let odd = rightmost_in_odd_rows;
        let even = rightmost_in_even_rows;

        if index_x(odd, width) > index_x(even, width) {
            Some(rightmost_in_odd_rows)
        } else if index_x(even, width) > index_x(odd, width) {
            Some(rightmost_in_even_rows)
        } else if index_y(odd, width) > index_y(even, width) {
            Some(rightmost_in_odd_rows)
        } else {
            Some(rightmost_in_even_rows)
        }
    }

    fn rightmost_finder(body: &ParsedBoard, row_parity: usize) -> Option<usize> {
        assert_width_normalized(body);

        let (width, height) = Self::width_height(body);
        let mut x: usize = 0;
        let mut y: usize = 0;
        let mut cell_found = false;

        for row in (row_parity % 2..height).step_by(2) {
            for (col, tile) in body[row].iter().enumerate() {
                if *tile != TileKind::Floor {
                    cell_found = true;
                    if col > x || (col >= x && row > y) {
                        x = col;
                        y = row;
                    }
                }
            }
        }

        if cell_found {
            checked_index_1d(x, y, width)
        } else {
            None
        }
    }

    /// Position of the first non floor tile in row major order, which is what row parities are
    /// derived from.
    ///
    /// Returns the scheme1 default for an all floor board - there is nothing to derive parities
    /// from, and every reading of such a board holds the same tiles anyway.
    ///
    /// Position `(0, 0)` counts like any other. Skipping it, as this used to, makes acceptance of
    /// scheme2 boards depend on their content: `"#-#-"` derives parities from the tile in column
    /// 2 and parses, while `"#-"` finds nothing, falls back to scheme1, and is then rejected for
    /// holding a tile where scheme1 wants layout. See module docs.
    #[allow(clippy::needless_range_loop)]
    fn find_first_non_floor(body: &ParsedBoard) -> Option<usize> {
        assert_width_normalized(body);

        let (width, height) = Self::width_height(body);

        if width == 0 || height == 0 {
            return None;
        }

        let mut x: usize = 0;
        let mut y: usize = 0;
        let mut non_floor_found = false;

        for row in 0..height {
            if non_floor_found {
                break;
            }

            for column in 0..width {
                if non_floor_found {
                    break;
                }

                if body[row][column] != TileKind::Floor {
                    x = column;
                    y = row;
                    non_floor_found = true;
                }
            }
        }

        if non_floor_found {
            checked_index_1d(x, y, width)
        } else {
            //  Empty board, assuming scheme1
            checked_index_1d(1, 0, width)
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::as_conversions)]
    fn analyze_cell_position(
        cell: TileKind, x: usize, y: usize, odd_row_x_parity: i8, even_row_x_parity: i8,
    ) -> (bool, bool) {
        let y_parity = (y % 2) as i8;
        let x_parity = (x % 2) as i8;

        let mut layout_ok = true;
        // Is current cell part of board or only part of textual layout?
        let is_cell_for_layout: bool;

        // Check if textual encoding (layout) is legal. Positions of all board elements
        // in textual layout depend on position of first non floor element. If
        // that element is (odd column, even row) than all other element in even
        // rows must be in odd columns. Other cells in even rows must be empty
        // cells and their purpose is to define board textual layout (they are
        // not board elements

        if y_parity == 0 {
            // even rows
            if x_parity == even_row_x_parity {
                is_cell_for_layout = false;
            } else {
                // Cell is part of layout, it must be empty
                layout_ok = cell == TileKind::Floor;
                is_cell_for_layout = true;
            }
        } else {
            // odd rows
            if x == 0 {
                // row start half hexes are always layout cells
                layout_ok = cell == TileKind::Floor;
                is_cell_for_layout = true;
            } else if x_parity == odd_row_x_parity {
                is_cell_for_layout = false;
            } else {
                layout_ok = cell == TileKind::Floor;
                is_cell_for_layout = true;
            }
        }

        let should_copy_cell = layout_ok && !is_cell_for_layout;

        (layout_ok, should_copy_cell)
    }

    #[allow(clippy::needless_range_loop)]
    fn pre_process(body: &mut ParsedBoard) -> (usize, usize, i8, i8) {
        let (mut width, height) = Self::width_height(body);

        let mut even_row_x_parity: i8 = -1;
        let mut odd_row_x_parity: i8 = -1;

        if height != 0 && width != 0 {
            // compensate for scheme2
            let mut has_non_floor_left_in_odd_row = false;

            for i in 0..height {
                if has_non_floor_left_in_odd_row {
                    break;
                }
                has_non_floor_left_in_odd_row =
                    has_non_floor_left_in_odd_row || ((i % 2 == 1) && body[i][0] != TileKind::Floor)
            }

            if has_non_floor_left_in_odd_row {
                Self::add_column_left(body);
                width += 1;
            }

            // Calculate parities
            #[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
            if let Some(first_cell) = Self::find_first_non_floor(body) {
                let x = index_x(first_cell, width);
                let y = index_y(first_cell, width);

                let first_cell_x_parity: i8 = (x % 2) as i8;
                let first_cell_y_parity: i8 = (y % 2) as i8;

                if first_cell_y_parity == 0 {
                    even_row_x_parity = first_cell_x_parity;
                } else {
                    even_row_x_parity = (first_cell_x_parity + 1) % 2;
                }

                odd_row_x_parity = (even_row_x_parity + 1) % 2;
            }
        }

        (width, height, even_row_x_parity, odd_row_x_parity)
    }
}

pub struct HexobanBoardParser {}

impl BoardResizer for HexobanBoardParser {
    fn reverse_columns(body: &mut ParsedBoard) {
        let mut as_printed = HexobanHelper::convert_to_external(body);

        if HexobanHelper::is_type1(&as_printed) {
            HexobanHelper::add_column_left(&mut as_printed)
        } else {
            HexobanHelper::add_column_right(&mut as_printed);
        }

        HexobanHelper::reverse_columns(&mut as_printed);
        HexobanHelper::remove_column_right(&mut as_printed);

        *body = match HexobanHelper::convert_to_internal(as_printed) {
            Ok(v) => v,
            Err(e) => unreachable!("{}", e),
        };
    }

    fn add_row_top(body: &mut ParsedBoard) {
        let mut as_printed = HexobanHelper::convert_to_external(body);

        HexobanHelper::add_row_top(&mut as_printed);

        *body = match HexobanHelper::convert_to_internal(as_printed) {
            Ok(v) => v,
            Err(e) => unreachable!("{}", e),
        };
    }

    fn remove_row_top(body: &mut ParsedBoard) {
        let mut as_printed = HexobanHelper::convert_to_external(body);

        HexobanHelper::remove_row_top(&mut as_printed);

        *body = match HexobanHelper::convert_to_internal(as_printed) {
            Ok(v) => v,
            Err(e) => unreachable!("{}", e),
        };
    }

    fn remove_row_bottom(body: &mut ParsedBoard) {
        let mut as_printed = HexobanHelper::convert_to_external(body);

        HexobanHelper::remove_row_bottom(&mut as_printed);

        *body = match HexobanHelper::convert_to_internal(as_printed) {
            Ok(v) => v,
            Err(e) => unreachable!("{}", e),
        };
    }
}

impl BoardParser for HexobanBoardParser {
    fn parse(board: &str) -> Result<ParsedBoard, BoardSyntaxError> {
        if is_blank(board) {
            return Ok(ParsedBoard::new());
        }

        let lines: Vec<String> = match Rle::decode(board, false) {
            Ok(v) => v,
            Err(e) => {
                return Err(BoardSyntaxError::new_with_source(
                    BoardSyntaxErrorKind::RleDecodingFailed,
                    Some(e),
                ));
            }
        }
        .trim_start_matches('\n')
        .trim_end()
        .split('\n')
        .map(|s| s.to_string())
        .collect();

        let max_width = lines.iter().map(|s| s.len()).max().unwrap_or(0);

        let mut body: ParsedBoard = Vec::with_capacity(lines.len());
        for (row_idx, line) in lines.iter().enumerate() {
            let mut tiles: Vec<TileKind> = Vec::with_capacity(max_width);
            for (col_idx, ch) in line.chars().enumerate() {
                tiles.push(Self::tile_kind_from_char(ch, row_idx, col_idx)?);
            }
            body.push(tiles);
        }

        HexobanHelper::normalize_width(&mut body, TileKind::Floor);

        HexobanHelper::convert_to_internal(body)
    }
}

impl BoardPrinter for HexobanBoardParser {
    fn print(parsed_board: &ParsedBoard, _use_visible_floor: bool) -> String {
        let parsed_board = HexobanHelper::convert_to_external(parsed_board);

        let retv: String = parsed_board
            .iter()
            .map(|tiles_vec| -> String {
                tiles_vec
                    .iter()
                    .map(|tile| Self::tile_kind_to_char(*tile, true))
                    .collect()
            })
            .collect::<Vec<String>>()
            .join("\n");

        retv
    }
}

#[cfg(test)]
mod tests {
    use indoc::indoc;

    use super::super::edges::{HorizontalEdge, VerticalEdge};
    use super::*;

    #[test]
    fn it_errors_on_illegal_scheme() -> Result<(), BoardSyntaxError> {
        let illegal_scheme1 = indoc! {"--#-##-#-----------
                                       -#-@-----#---------
                                       #-------#----------
                                       -#-------#-#-#-#-#-
                                       #-----$-.---------#
                                       -#---------------#-
                                       #-#-#-#-#-#-#-#-#--"};

        let illegal_scheme2 = indoc! {"#-#-#-#------------
                                       #-@-----#----------
                                       #-------#----------
                                       #-------#-#-#-#-#--
                                       #-----$-.-------#--
                                       #---------------#--
                                       #-#-#-#-#-#-#-#-#--"};

        let res = HexobanBoardParser::parse(illegal_scheme1);
        assert!(res.is_err());
        let err = res.err().unwrap();
        assert!(matches!(
            err.kind(),
            BoardSyntaxErrorKind::InvalidHexobanLayout { .. }
        ));

        let res = HexobanBoardParser::parse(illegal_scheme2);
        assert!(res.is_err());
        let err = res.err().unwrap();
        assert!(matches!(
            err.kind(),
            BoardSyntaxErrorKind::InvalidHexobanLayout { .. }
        ));

        Ok(())
    }

    #[test]
    fn test_resizes_board_to_bigger() -> Result<(), BoardSyntaxError> {
        let src = indoc! {"---#-#-#-#----------
                               --#-------#---------
                               -#-@-----#----------
                               --#-$---$-#-#-#-#-#-
                               -#---.---.---------#
                               --#---------------#-
                               -#-#-#-#-#-#-#-#-#--"};

        let mut puzzle = HexobanBoardParser::parse(src)?;

        let old_width = HexobanBoardParser::width(&puzzle);
        let old_height = HexobanBoardParser::height(&puzzle);

        HexobanBoardParser::add_columns(&mut puzzle, VerticalEdge::Right, 5);
        HexobanBoardParser::add_rows(&mut puzzle, HorizontalEdge::Bottom, 5);

        assert_eq!(HexobanBoardParser::width(&puzzle), old_width + 5);
        assert_eq!(HexobanBoardParser::height(&puzzle), old_height + 5);

        Ok(())
    }

    #[test]
    fn test_resizes_board_to_smaller() -> Result<(), BoardSyntaxError> {
        let src = indoc! {"---#-#-#-#----------
                               --#-------#---------
                               -#-@-----#----------
                               --#-$---$-#-#-#-#-#-
                               -#---.---.---------#
                               --#---------------#-
                               -#-#-#-#-#-#-#-#-#--"};

        let mut puzzle = HexobanBoardParser::parse(src)?;

        let old_height = HexobanBoardParser::height(&puzzle);

        HexobanBoardParser::remove_columns(&mut puzzle, VerticalEdge::Right, 3);
        HexobanBoardParser::remove_rows(&mut puzzle, HorizontalEdge::Bottom, 3);

        assert_eq!(HexobanBoardParser::width(&puzzle), 7);
        assert_eq!(HexobanBoardParser::height(&puzzle), old_height - 3);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_a() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'A'";

        let src = indoc! {"-------#-#-------
                           ------#-@-#------
                           -----#-.-$-#-----
                           ----#-$-#---#----
                           -#-#-.---.-$-#-#-
                           #-----#---#-----#
                           -#---#-#---#---#-
                           #---------------#
                           -#-#-#-#-#---#-#-
                           ----------#-#----"};

        let result = indoc! {"---------#-#-------
                              --------#-@-#------
                              -------#-.-$-#-----
                              ------#-$-#---#----
                              ---#-#-.---.-$-#-#-
                              --#-----#---#-----#
                              ---#---#-#---#---#-
                              --#---------------#
                              ---#-#-#-#-#---#-#-
                              ------------#-#----"};

        let parsed_width: usize = 9;
        let parsed_height: usize = 10;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_perfume() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'Perfume'";

        let src = indoc! {"------#-#------
                           ---#-#-@-#-----
                           --#-------#-#--
                           -#---#-$-$---#-
                           #-----*-.-#---#
                           -#---#-*-#---#-
                           --#-----.---#--
                           ---#-#-#-#-#---"};

        let result = indoc! {"-------#-#------
                              ----#-#-@-#-----
                              ---#-------#-#--
                              --#---#-$-$---#-
                              -#-----*-.-#---#
                              --#---#-*-#---#-
                              ---#-----.---#--
                              ----#-#-#-#-#---"};

        let parsed_width: usize = 8;
        let parsed_height: usize = 8;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_mud() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'Mud'";

        let src = indoc! {"-----#-#-----
                           --#-#-@-#-#--
                           -#---------#-
                           --#---#---#--
                           -#-$-$-$-$-#-
                           #---#---#---#
                           -#-.-.-.-.-#-
                           --#---#---#--
                           ---#-----#---
                           ----#-#-#----"};

        let result = indoc! {"-------#-#-----
                              ----#-#-@-#-#--
                              ---#---------#-
                              ----#---#---#--
                              ---#-$-$-$-$-#-
                              --#---#---#---#
                              ---#-.-.-.-.-#-
                              ----#---#---#--
                              -----#-----#---
                              ------#-#-#----"};

        let parsed_width: usize = 7;
        let parsed_height: usize = 10;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_x() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'X'";

        let src = indoc! {"-#-#-#-#-----
                           #-------#----
                           -#-$-$---#-#-
                           --#-+-#-----#
                           -#-*-*-.---#-
                           #-----------#
                           -#---#-#-#-#-
                           --#-#--------"};

        let result = indoc! {"---#-#-#-#-----
                              --#-------#----
                              ---#-$-$---#-#-
                              ----#-+-#-----#
                              ---#-*-*-.---#-
                              --#-----------#
                              ---#---#-#-#-#-
                              ----#-#--------"};

        let parsed_width: usize = 7;
        let parsed_height: usize = 8;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_wildmil() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'Wildmil'";

        let src = indoc! {"------#-#------
                           -----#-@-#-#---
                           ----#-$-----#--
                           -#-#-.-.-$-#---
                           #-----$-#---#--
                           -#---*-.-----#-
                           --#-#-#-#-----#
                           ---------#-#-#-"};

        let result = indoc! {"-------#-#------
                              ------#-@-#-#---
                              -----#-$-----#--
                              --#-#-.-.-$-#---
                              -#-----$-#---#--
                              --#---*-.-----#-
                              ---#-#-#-#-----#
                              ----------#-#-#-"};

        let parsed_width: usize = 8;
        let parsed_height: usize = 8;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_four() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'Four'";

        let src = indoc! {"------#-#------
                           ---#-#-@-#-----
                           --#-----$-#----
                           ---#---#---#-#-
                           --#---#---$---#
                           -#---.-.-.-.-#-
                           #---$---#-$---#
                           -#-#-#-----#-#-
                           ------#-#-#----"};

        let result = indoc! {"-------#-#------
                              ----#-#-@-#-----
                              ---#-----$-#----
                              ----#---#---#-#-
                              ---#---#---$---#
                              --#---.-.-.-.-#-
                              -#---$---#-$---#
                              --#-#-#-----#-#-
                              -------#-#-#----"};

        let parsed_width: usize = 8;
        let parsed_height: usize = 9;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_bird() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'Bird'";

        let src = indoc! {"--------#-#--
                           ---#-#-#---#-
                           --#---$-----#
                           -#---#-*---#-
                           --#---.---#--
                           -#-$-*---@-#-
                           #---.---#-#--
                           -#---#-#-----
                           --#-#--------"};

        let result = indoc! {"---------#-#--
                              ----#-#-#---#-
                              ---#---$-----#
                              --#---#-*---#-
                              ---#---.---#--
                              --#-$-*---@-#-
                              -#---.---#-#--
                              --#---#-#-----
                              ---#-#--------"};

        let parsed_width: usize = 7;
        let parsed_height: usize = 9;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_v() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'V'";

        let src = indoc! {"--#-#-#-#-#--
                           -#---------#-
                           #---#---*-#--
                           -#-$-+---*-#-
                           --#---*-#---#
                           -#---------#-
                           --#-#-#-#-#--"};

        let result = indoc! {"---#-#-#-#-#--
                              --#---------#-
                              -#---#---*-#--
                              --#-$-+---*-#-
                              ---#---*-#---#
                              --#---------#-
                              ---#-#-#-#-#--"};

        let parsed_width: usize = 7;
        let parsed_height: usize = 7;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_bridge() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'Bridge'";

        let src = indoc! {"--#-#-#-#-#-----
                           -#---------#----
                           --#-$-#-#---#---
                           -#-$-.-.-@-#----
                           #-----#-.---#---
                           -#-#-$-.-#---#--
                           ----#---$-----#-
                           -----#---#-#-#-#
                           ------#-#-------"};

        let result = indoc! {"---#-#-#-#-#-----
                              --#---------#----
                              ---#-$-#-#---#---
                              --#-$-.-.-@-#----
                              -#-----#-.---#---
                              --#-#-$-.-#---#--
                              -----#---$-----#-
                              ------#---#-#-#-#
                              -------#-#-------"};

        let parsed_width: usize = 8;
        let parsed_height: usize = 9;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_gun() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'Gun'";

        let src = indoc! {"---#-#-#-------
                           --#-----#-#-#--
                           ---#---+-----#-
                           --#-----#-#---#
                           -#---*---*---#-
                           #---#-#-$-#-#--
                           -#-------#-----
                           --#-#-#-#------"};

        let result = indoc! {"-----#-#-#-------
                              ----#-----#-#-#--
                              -----#---+-----#-
                              ----#-----#-#---#
                              ---#---*---*---#-
                              --#---#-#-$-#-#--
                              ---#-------#-----
                              ----#-#-#-#------"};

        let parsed_width: usize = 8;
        let parsed_height: usize = 8;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_kite() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'Kite'";

        let src = indoc! {"---#-#-#-#-----
                           --#-------#----
                           ---#---#-*-#-#-
                           --#---.-------#
                           -#-$-#-+-#-*-#-
                           #-------------#
                           -#-#-$---#-#-#-
                           ----#---#------
                           -----#-#-------"};

        let result = indoc! {"-----#-#-#-#-----
                              ----#-------#----
                              -----#---#-*-#-#-
                              ----#---.-------#
                              ---#-$-#-+-#-*-#-
                              --#-------------#
                              ---#-#-$---#-#-#-
                              ------#---#------
                              -------#-#-------"};

        let parsed_width: usize = 8;
        let parsed_height: usize = 9;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_fed() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'Fed'";

        let src = indoc! {"-----#-#-#-----
                           ----#-----#----
                           -#-#-$-+-$-#-#-
                           #-----*-*-----#
                           -#-$-.-#-.-$-#-
                           --#---.-.---#--
                           ---#-$-.-$-#---
                           ----#-----#----
                           ---#-------#---
                           ----#-#-#-#----"};

        let result = indoc! {"-------#-#-#-----
                              ------#-----#----
                              ---#-#-$-+-$-#-#-
                              --#-----*-*-----#
                              ---#-$-.-#-.-$-#-
                              ----#---.-.---#--
                              -----#-$-.-$-#---
                              ------#-----#----
                              -----#-------#---
                              ------#-#-#-#----"};

        let parsed_width: usize = 8;
        let parsed_height: usize = 10;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_beetle() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'Beetle'";

        let src = indoc! {"-----#-#-#-----
                           ----#-----#----
                           -#-#-$-+-$-#-#-
                           #-----*-*-----#
                           -#-$-.-#-.-$-#-
                           --#---.-.-----#
                           -#---$-.-$-#-#-
                           --#-#-----#----
                           -----#-#-#-----"};

        let result = indoc! {"-------#-#-#-----
                              ------#-----#----
                              ---#-#-$-+-$-#-#-
                              --#-----*-*-----#
                              ---#-$-.-#-.-$-#-
                              ----#---.-.-----#
                              ---#---$-.-$-#-#-
                              ----#-#-----#----
                              -------#-#-#-----"};

        let parsed_width: usize = 8;
        let parsed_height: usize = 9;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_littlerabbit() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'LittleRabbit'";

        let src = indoc! {"----#-#------
                           -#-#-@-#-----
                           #---*-$-#-#--
                           -#---.-*---#-
                           --#-----#---#
                           -#---------#-
                           --#-#-#-#-#--"};

        let result = indoc! {"-----#-#------
                              --#-#-@-#-----
                              -#---*-$-#-#--
                              --#---.-*---#-
                              ---#-----#---#
                              --#---------#-
                              ---#-#-#-#-#--"};

        let parsed_width: usize = 7;
        let parsed_height: usize = 7;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_hexocet_losange() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing Hexocet: 'Losange'";

        let src = indoc! {"---#-#----------
                           --#---#-#-#-#-#-
                           -#-------------#
                           #---.---*-#---#-
                           -#---#-$-#-----#
                           #-----*-@-*-#-#-
                           -#-#-#-#---#----
                           --------#-#-----"};

        let result = indoc! {"-----#-#----------
                              ----#---#-#-#-#-#-
                              ---#-------------#
                              --#---.---*-#---#-
                              ---#---#-$-#-----#
                              --#-----*-@-*-#-#-
                              ---#-#-#-#---#----
                              ----------#-#-----"};

        let parsed_width: usize = 9;
        let parsed_height: usize = 8;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    /// The eight `scheme<N>_type<T>` tests below are two boards, each written four ways. See
    /// module docs for what the numbers mean: `scheme<N>` is the text encoding, and schemes 2 and
    /// 3 put tiles in column 0, so **a board line starting with a tile is legal Hexoban**.
    /// `type<T>` is a property of the board itself, not of the text.
    ///
    /// All four schemes of one board print back as the same canonical text, which is why every
    /// `type1` test asserts the same `result`, as does every `type2` test.
    #[test]
    fn it_parses_scheme_scheme1_type1() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing scheme: 'scheme1_type1'";

        let src = indoc! {"---#-#-#-#----------
                           --#-------#---------
                           -#-@-----#----------
                           --#-$---$-#-#-#-#-#-
                           -#---.---.---------#
                           --#---------------#-
                           -#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"---#-#-#-#----------
                              --#-------#---------
                              -#-@-----#----------
                              --#-$---$-#-#-#-#-#-
                              -#---.---.---------#
                              --#---------------#-
                              -#-#-#-#-#-#-#-#-#--"};

        let parsed_width: usize = 10;
        let parsed_height: usize = 7;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_scheme_scheme2_type1() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing scheme: 'scheme2_type1'";

        let src = indoc! {"--#-#-#-#-----------
                           -#-------#----------
                           #-@-----#-----------
                           -#-$---$-#-#-#-#-#--
                           #---.---.---------#-
                           -#---------------#--
                           #-#-#-#-#-#-#-#-#---"};

        let result = indoc! {"---#-#-#-#----------
                              --#-------#---------
                              -#-@-----#----------
                              --#-$---$-#-#-#-#-#-
                              -#---.---.---------#
                              --#---------------#-
                              -#-#-#-#-#-#-#-#-#--"};

        let parsed_width: usize = 10;
        let parsed_height: usize = 7;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_scheme_scheme3_type1() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing scheme: 'scheme3_type1'";

        let src = indoc! {"--#-#-#-#----------
                           -#-------#---------
                           #-@-----#----------
                           -#-$---$-#-#-#-#-#-
                           #---.---.---------#
                           -#---------------#-
                           #-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"---#-#-#-#----------
                              --#-------#---------
                              -#-@-----#----------
                              --#-$---$-#-#-#-#-#-
                              -#---.---.---------#
                              --#---------------#-
                              -#-#-#-#-#-#-#-#-#--"};

        let parsed_width: usize = 10;
        let parsed_height: usize = 7;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_scheme_scheme4_type1() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing scheme: 'scheme4_type1'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#---------------#--
                           -#-#-#-#-#-#-#-#-#---"};

        let result = indoc! {"---#-#-#-#----------
                              --#-------#---------
                              -#-@-----#----------
                              --#-$---$-#-#-#-#-#-
                              -#---.---.---------#
                              --#---------------#-
                              -#-#-#-#-#-#-#-#-#--"};

        let parsed_width: usize = 10;
        let parsed_height: usize = 7;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_scheme_scheme1_type2() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing scheme: 'scheme1_type2'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#-----------------#
                           -#-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"---#-#-#-#-----------
                              --#-------#----------
                              -#-@-----#-----------
                              --#-$---$-#-#-#-#-#--
                              -#---.---.---------#-
                              --#-----------------#
                              -#-#-#-#-#-#-#-#-#-#-"};

        let parsed_width: usize = 10;
        let parsed_height: usize = 7;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_scheme_scheme2_type2() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing scheme: 'scheme2_type2'";

        let src = indoc! {"--#-#-#-#------------
                           -#-------#-----------
                           #-@-----#------------
                           -#-$---$-#-#-#-#-#---
                           #---.---.---------#--
                           -#-----------------#-
                           #-#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"---#-#-#-#-------------
                              --#-------#------------
                              -#-@-----#-------------
                              --#-$---$-#-#-#-#-#----
                              -#---.---.---------#---
                              --#-----------------#--
                              -#-#-#-#-#-#-#-#-#-#---"};

        let parsed_width: usize = 11;
        let parsed_height: usize = 7;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_scheme_scheme3_type2() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing scheme: 'scheme3_type2'";

        let src = indoc! {"--#-#-#-#-----------
                           -#-------#----------
                           #-@-----#-----------
                           -#-$---$-#-#-#-#-#--
                           #---.---.---------#-
                           -#-----------------#
                           #-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"---#-#-#-#-----------
                              --#-------#----------
                              -#-@-----#-----------
                              --#-$---$-#-#-#-#-#--
                              -#---.---.---------#-
                              --#-----------------#
                              -#-#-#-#-#-#-#-#-#-#-"};

        let parsed_width: usize = 10;
        let parsed_height: usize = 7;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_parses_scheme_scheme4_type2() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed parsing scheme: 'scheme4_type2'";

        let src = indoc! {"---#-#-#-#------------
                           --#-------#-----------
                           -#-@-----#------------
                           --#-$---$-#-#-#-#-#---
                           -#---.---.---------#--
                           --#-----------------#-
                           -#-#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"---#-#-#-#-------------
                              --#-------#------------
                              -#-@-----#-------------
                              --#-$---$-#-#-#-#-#----
                              -#---.---.---------#---
                              --#-----------------#--
                              -#-#-#-#-#-#-#-#-#-#---"};

        let parsed_width: usize = 11;
        let parsed_height: usize = 7;
        let puzzle = HexobanBoardParser::parse(src)?;

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), parsed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), parsed_height);

        Ok(())
    }

    #[test]
    fn it_resizes_row_added_type1_top() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'row_added_type1_top'";

        let src = indoc! {"---#-#-#-#----------
                           --#-------#---------
                           -#-@-----#----------
                           --#-$---$-#-#-#-#-#-
                           -#---.---.---------#
                           --#---------------#-
                           -#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"---------------------
                              ----#-#-#-#----------
                              ---#-------#---------
                              --#-@-----#----------
                              ---#-$---$-#-#-#-#-#-
                              --#---.---.---------#
                              ---#---------------#-
                              --#-#-#-#-#-#-#-#-#--"};

        let resized_width: usize = 10;
        let resized_height: usize = 8;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::add_row_top(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_row_added_type2_top() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'row_added_type2_top'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#-----------------#
                           -#-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"----------------------
                              ----#-#-#-#-----------
                              ---#-------#----------
                              --#-@-----#-----------
                              ---#-$---$-#-#-#-#-#--
                              --#---.---.---------#-
                              ---#-----------------#
                              --#-#-#-#-#-#-#-#-#-#-"};

        let resized_width: usize = 11;
        let resized_height: usize = 8;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::add_row_top(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_row_added_type1_bottom() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'row_added_type1_bottom'";

        let src = indoc! {"---#-#-#-#----------
                           --#-------#---------
                           -#-@-----#----------
                           --#-$---$-#-#-#-#-#-
                           -#---.---.---------#
                           --#---------------#-
                           -#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"---#-#-#-#----------
                              --#-------#---------
                              -#-@-----#----------
                              --#-$---$-#-#-#-#-#-
                              -#---.---.---------#
                              --#---------------#-
                              -#-#-#-#-#-#-#-#-#--
                              --------------------"};

        let resized_width: usize = 10;
        let resized_height: usize = 8;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::add_row_bottom(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_row_added_type2_bottom() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'row_added_type2_bottom'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#-----------------#
                           -#-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"---#-#-#-#-----------
                              --#-------#----------
                              -#-@-----#-----------
                              --#-$---$-#-#-#-#-#--
                              -#---.---.---------#-
                              --#-----------------#
                              -#-#-#-#-#-#-#-#-#-#-
                              ---------------------"};

        let resized_width: usize = 10;
        let resized_height: usize = 8;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::add_row_bottom(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_row_removed_type1_top() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'row_removed_type1_top'";

        let src = indoc! {"---#-#-#-#----------
                           --#-------#---------
                           -#-@-----#----------
                           --#-$---$-#-#-#-#-#-
                           -#---.---.---------#
                           --#---------------#-
                           -#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"---#-------#---------
                              --#-@-----#----------
                              ---#-$---$-#-#-#-#-#-
                              --#---.---.---------#
                              ---#---------------#-
                              --#-#-#-#-#-#-#-#-#--"};

        let resized_width: usize = 10;
        let resized_height: usize = 6;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::remove_row_top(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_row_removed_type2_top() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'row_removed_type2_top'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#-----------------#
                           -#-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"---#-------#----------
                              --#-@-----#-----------
                              ---#-$---$-#-#-#-#-#--
                              --#---.---.---------#-
                              ---#-----------------#
                              --#-#-#-#-#-#-#-#-#-#-"};

        let resized_width: usize = 11;
        let resized_height: usize = 6;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::remove_row_top(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_row_removed_type1_bottom() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'row_removed_type1_bottom'";

        let src = indoc! {"---#-#-#-#----------
                           --#-------#---------
                           -#-@-----#----------
                           --#-$---$-#-#-#-#-#-
                           -#---.---.---------#
                           --#---------------#-
                           -#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"---#-#-#-#----------
                              --#-------#---------
                              -#-@-----#----------
                              --#-$---$-#-#-#-#-#-
                              -#---.---.---------#
                              --#---------------#-"};

        let resized_width: usize = 10;
        let resized_height: usize = 6;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::remove_row_bottom(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_row_removed_type2_bottom() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'row_removed_type2_bottom'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#-----------------#
                           -#-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"---#-#-#-#-----------
                              --#-------#----------
                              -#-@-----#-----------
                              --#-$---$-#-#-#-#-#--
                              -#---.---.---------#-
                              --#-----------------#"};

        let resized_width: usize = 10;
        let resized_height: usize = 6;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::remove_row_bottom(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_column_added_type1_left() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'column_added_type1_left'";

        let src = indoc! {"---#-#-#-#----------
                           --#-------#---------
                           -#-@-----#----------
                           --#-$---$-#-#-#-#-#-
                           -#---.---.---------#
                           --#---------------#-
                           -#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"-----#-#-#-#----------
                              ----#-------#---------
                              ---#-@-----#----------
                              ----#-$---$-#-#-#-#-#-
                              ---#---.---.---------#
                              ----#---------------#-
                              ---#-#-#-#-#-#-#-#-#--"};

        let resized_width: usize = 11;
        let resized_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::add_column_left(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_column_added_type2_left() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'column_added_type2_left'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#-----------------#
                           -#-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"-----#-#-#-#-----------
                              ----#-------#----------
                              ---#-@-----#-----------
                              ----#-$---$-#-#-#-#-#--
                              ---#---.---.---------#-
                              ----#-----------------#
                              ---#-#-#-#-#-#-#-#-#-#-"};

        let resized_width: usize = 11;
        let resized_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::add_column_left(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_column_added_type1_right() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'column_added_type1_right'";

        let src = indoc! {"---#-#-#-#----------
                           --#-------#---------
                           -#-@-----#----------
                           --#-$---$-#-#-#-#-#-
                           -#---.---.---------#
                           --#---------------#-
                           -#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"---#-#-#-#------------
                              --#-------#-----------
                              -#-@-----#------------
                              --#-$---$-#-#-#-#-#---
                              -#---.---.---------#--
                              --#---------------#---
                              -#-#-#-#-#-#-#-#-#----"};

        let resized_width: usize = 11;
        let resized_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::add_column_right(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_column_added_type2_right() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'column_added_type2_right'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#-----------------#
                           -#-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"---#-#-#-#-------------
                              --#-------#------------
                              -#-@-----#-------------
                              --#-$---$-#-#-#-#-#----
                              -#---.---.---------#---
                              --#-----------------#--
                              -#-#-#-#-#-#-#-#-#-#---"};

        let resized_width: usize = 11;
        let resized_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::add_column_right(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_column_removed_type1_left() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'column_removed_type1_left'";

        let src = indoc! {"---#-#-#-#----------
                           --#-------#---------
                           -#-@-----#----------
                           --#-$---$-#-#-#-#-#-
                           -#---.---.---------#
                           --#---------------#-
                           -#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"-#-#-#-#----------
                              --------#---------
                              -@-----#----------
                              --$---$-#-#-#-#-#-
                              ---.---.---------#
                              ----------------#-
                              -#-#-#-#-#-#-#-#--"};

        let resized_width: usize = 9;
        let resized_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::remove_column_left(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_column_removed_type2_left() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'column_removed_type2_left'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#-----------------#
                           -#-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"-#-#-#-#-----------
                              --------#----------
                              -@-----#-----------
                              --$---$-#-#-#-#-#--
                              ---.---.---------#-
                              ------------------#
                              -#-#-#-#-#-#-#-#-#-"};

        let resized_width: usize = 9;
        let resized_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::remove_column_left(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_column_removed_type1_right() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'column_removed_type1_right'";

        let src = indoc! {"---#-#-#-#----------
                           --#-------#---------
                           -#-@-----#----------
                           --#-$---$-#-#-#-#-#-
                           -#---.---.---------#
                           --#---------------#-
                           -#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"---#-#-#-#---------
                              --#-------#--------
                              -#-@-----#---------
                              --#-$---$-#-#-#-#-#
                              -#---.---.---------
                              --#---------------#
                              -#-#-#-#-#-#-#-#-#-"};

        let resized_width: usize = 9;
        let resized_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::remove_column_right(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_resizes_column_removed_type2_right() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed resizing: 'column_removed_type2_right'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#-----------------#
                           -#-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"---#-#-#-#---------
                              --#-------#--------
                              -#-@-----#---------
                              --#-$---$-#-#-#-#-#
                              -#---.---.---------
                              --#----------------
                              -#-#-#-#-#-#-#-#-#-"};

        let resized_width: usize = 9;
        let resized_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::remove_column_right(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

        Ok(())
    }

    #[test]
    fn it_mirrors_type1_columns_reversed() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed reversing: 'type1_columns_reversed'";

        let src = indoc! {"---#-#-#-#----------
                           --#-------#---------
                           -#-@-----#----------
                           --#-$---$-#-#-#-#-#-
                           -#---.---.---------#
                           --#---------------#-
                           -#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"-----------#-#-#-#--
                              ----------#-------#-
                              -----------#-----@-#
                              --#-#-#-#-#-$---$-#-
                              -#---------.---.---#
                              --#---------------#-
                              ---#-#-#-#-#-#-#-#-#"};

        let reversed_width: usize = 10;
        let reversed_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::reverse_columns(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), reversed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), reversed_height);

        Ok(())
    }

    #[test]
    fn it_mirrors_type2_columns_reversed() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed reversing: 'type2_columns_reversed'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#-----------------#
                           -#-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"-------------#-#-#-#--
                              ------------#-------#-
                              -------------#-----@-#
                              ----#-#-#-#-#-$---$-#-
                              ---#---------.---.---#
                              --#-----------------#-
                              ---#-#-#-#-#-#-#-#-#-#"};

        let reversed_width: usize = 11;
        let reversed_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::reverse_columns(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), reversed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), reversed_height);

        Ok(())
    }

    #[test]
    fn it_mirrors_type1_rows_reversed() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed reversing: 'type1_rows_reversed'";

        let src = indoc! {"---#-#-#-#----------
                           --#-------#---------
                           -#-@-----#----------
                           --#-$---$-#-#-#-#-#-
                           -#---.---.---------#
                           --#---------------#-
                           -#-#-#-#-#-#-#-#-#--"};

        let result = indoc! {"-#-#-#-#-#-#-#-#-#--
                              --#---------------#-
                              -#---.---.---------#
                              --#-$---$-#-#-#-#-#-
                              -#-@-----#----------
                              --#-------#---------
                              ---#-#-#-#----------"};

        let reversed_width: usize = 10;
        let reversed_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::reverse_rows(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), reversed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), reversed_height);

        Ok(())
    }

    #[test]
    fn it_mirrors_type2_rows_reversed() -> Result<(), BoardSyntaxError> {
        let fail_msg = "Failed reversing: 'type2_rows_reversed'";

        let src = indoc! {"---#-#-#-#-----------
                           --#-------#----------
                           -#-@-----#-----------
                           --#-$---$-#-#-#-#-#--
                           -#---.---.---------#-
                           --#-----------------#
                           -#-#-#-#-#-#-#-#-#-#-"};

        let result = indoc! {"-#-#-#-#-#-#-#-#-#-#-
                              --#-----------------#
                              -#---.---.---------#-
                              --#-$---$-#-#-#-#-#--
                              -#-@-----#-----------
                              --#-------#----------
                              ---#-#-#-#-----------"};

        let reversed_width: usize = 10;
        let reversed_height: usize = 7;
        let mut puzzle = HexobanBoardParser::parse(src)?;

        HexobanBoardParser::reverse_rows(&mut puzzle);

        assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
        assert_eq!(HexobanBoardParser::width(&puzzle), reversed_width);
        assert_eq!(HexobanBoardParser::height(&puzzle), reversed_height);

        Ok(())
    }

    #[test]
    fn it_parses_board_that_is_wider_than_it_is_high() -> Result<(), BoardSyntaxError> {
        // `find_first_non_floor` used to iterate rows up to board *width*, indexing out of bounds
        // on any board having more columns than rows and no non floor tile to stop the search.
        let parsed = HexobanBoardParser::parse("---")?;

        assert_eq!(HexobanBoardParser::width(&parsed), 1);
        assert_eq!(HexobanBoardParser::height(&parsed), 1);
        assert_eq!(parsed[0][0], TileKind::Floor);

        Ok(())
    }

    #[test]
    fn it_finds_first_non_floor_below_row_index_width() -> Result<(), BoardSyntaxError> {
        // Board is taller than it is wide and everything above row 5 is floor, so searching for
        // the first non floor tile must not stop at row index == width.
        let src = [
            "-----", "-----", "-----", "-----", "-----", "--#--", "-----", "-----",
        ]
        .join("\n");

        let parsed = HexobanBoardParser::parse(&src)?;

        assert_eq!(HexobanBoardParser::width(&parsed), 2);
        assert_eq!(HexobanBoardParser::height(&parsed), 8);
        assert_eq!(parsed[5][0], TileKind::Wall);
        assert_eq!(HexobanBoardParser::print(&parsed, true), src);

        Ok(())
    }

    #[test]
    fn it_derives_row_parities_from_first_non_floor_in_odd_row() -> Result<(), BoardSyntaxError> {
        // Row parities are derived from the `x` parity of the first non floor tile. When that tile
        // was in an odd row they used to be derived from the still uninitialized parity value
        // instead, making every such board an illegal layout.
        let src = ["---", "--#"].join("\n");

        let parsed = HexobanBoardParser::parse(&src)?;

        assert_eq!(HexobanBoardParser::width(&parsed), 1);
        assert_eq!(HexobanBoardParser::height(&parsed), 2);
        assert_eq!(parsed[1][0], TileKind::Wall);
        assert_eq!(HexobanBoardParser::print(&parsed, true), src);

        Ok(())
    }

    #[test]
    fn it_round_trips_single_wall_boards_of_every_small_shape() {
        // Exhaustive guard for both of the above: every shape up to 4x9, with the single wall at
        // every position in turn. Shapes where the wall sits in an odd row, or below row index
        // `width`, are the ones that used to fail.
        for width in 1..5_usize {
            for height in 1..10_usize {
                for wall_y in 0..height {
                    for wall_x in 0..width {
                        let mut expected: ParsedBoard = std::iter::repeat_n(
                            std::iter::repeat_n(TileKind::Floor, width).collect::<Vec<TileKind>>(),
                            height,
                        )
                        .collect();
                        expected[wall_y][wall_x] = TileKind::Wall;

                        let printed = HexobanBoardParser::print(&expected, true);
                        let parsed = HexobanBoardParser::parse(&printed);

                        assert_eq!(
                            parsed.as_ref().ok(),
                            Some(&expected),
                            "{width}x{height} board with wall at ({wall_x}, {wall_y}) did not \
                             round trip through\n{printed}\ngot: {parsed:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn when_input_has_no_columns_parse_returns_empty_board() -> Result<(), BoardSyntaxError> {
        for text in ["|", "3|", "  |  "] {
            assert!(HexobanBoardParser::parse(text)?.is_empty());
        }

        Ok(())
    }

    /// Boards below are all scheme2: tiles of even rows sit in even columns, starting at column 0.
    /// Searching for the first non floor tile used to skip position `(0, 0)`, so whether such a
    /// board parsed depended on whether it happened to have a *second* tile in the row to derive
    /// row parities from. `"#-#-"` parsed, `"#-"` did not, even though both use the same scheme.
    #[test]
    fn it_parses_board_whose_first_tile_is_in_the_first_column() -> Result<(), BoardSyntaxError> {
        for (text, width, height) in [
            ("#-", 1, 1),
            ("#-#-", 2, 1),
            ("#-----", 3, 1),
            ("#---#-", 3, 1),
            ("#-\n--", 1, 2),
        ] {
            let parsed = HexobanBoardParser::parse(text)?;

            assert_eq!(HexobanBoardParser::width(&parsed), width, "parsing {text:?}");
            assert_eq!(HexobanBoardParser::height(&parsed), height, "parsing {text:?}");
            assert_eq!(parsed[0][0], TileKind::Wall, "parsing {text:?}");
        }

        Ok(())
    }

    #[test]
    fn when_board_is_empty_editing_does_not_panic() -> Result<(), BoardSyntaxError> {
        // Editing an empty board round trips it through external representation and back.
        let mut board = HexobanBoardParser::parse("")?;

        HexobanBoardParser::add_row_top(&mut board);
        HexobanBoardParser::remove_row_top(&mut board);
        HexobanBoardParser::remove_row_bottom(&mut board);
        HexobanBoardParser::reverse_columns(&mut board);
        HexobanBoardParser::reverse_rows(&mut board);
        HexobanBoardParser::trim(&mut board);
        HexobanBoardParser::add_rows(&mut board, HorizontalEdge::Top, 1);
        HexobanBoardParser::add_columns(&mut board, VerticalEdge::Left, 1);
        HexobanBoardParser::remove_rows(&mut board, HorizontalEdge::Bottom, 1);
        HexobanBoardParser::remove_columns(&mut board, VerticalEdge::Right, 1);

        Ok(())
    }
}
