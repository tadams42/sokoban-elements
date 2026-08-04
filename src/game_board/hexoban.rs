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
//!
//! # Editing stays internal
//!
//! These conversions are an I/O boundary, not a board-editing mechanism. Hexoban Top resizing
//! works directly on the dense odd-r coordinates. An odd batched row shift reindexes alternating
//! source rows horizontally and may retain one padding column; it never applies the canonical
//! printing rules above.

use super::errors::{BoardSyntaxError, BoardSyntaxErrorKind};
use super::parser::{
    BoardParser, BoardPrinter, BoardRect, BoardResizer, ParsedBoard, assert_width_normalized,
};
use crate::rle::Rle;
use crate::utilities::{checked_index_1d, index_x, index_y, is_blank};
use crate::{Tessellation, TileKind};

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

    pub fn remove_column_right(body: &mut ParsedBoard) {
        assert_width_normalized(body);

        if !body.is_empty() && !body[0].is_empty() {
            for row in body {
                row.pop();
            }
        }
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
                if !tile.is_empty_floor() {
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

                if !body[row][column].is_empty_floor() {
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
                layout_ok = cell.is_empty_floor();
                is_cell_for_layout = true;
            }
        } else {
            // odd rows
            if x == 0 {
                // row start half hexes are always layout cells
                layout_ok = cell.is_empty_floor();
                is_cell_for_layout = true;
            } else if x_parity == odd_row_x_parity {
                is_cell_for_layout = false;
            } else {
                layout_ok = cell.is_empty_floor();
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
                    has_non_floor_left_in_odd_row || ((i % 2 == 1) && !body[i][0].is_empty_floor())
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

impl HexobanBoardParser {
    fn reindexed_rect(
        body: &ParsedBoard, source: BoardRect, destination_top: usize,
    ) -> ParsedBoard {
        assert_width_normalized(body);
        assert!(source.left.saturating_add(source.width) <= Self::width(body));
        assert!(source.top.saturating_add(source.height) <= Self::height(body));

        if source.width == 0 || source.height == 0 {
            return ParsedBoard::new();
        }

        let parity_flips = source.top.is_multiple_of(2) != destination_top.is_multiple_of(2);
        let shifts_span_both_parities = parity_flips && source.height > 1;
        let minimum_shift = if parity_flips && !shifts_span_both_parities {
            source.top % 2
        } else {
            0
        };
        let destination_width = source
            .width
            .saturating_add(usize::from(shifts_span_both_parities));
        let destination_height = destination_top.saturating_add(source.height);
        let mut destination = vec![vec![TileKind::Floor; destination_width]; destination_height];

        // Odd-r row parity flips need a half-column compensation. Offsetting source odd rows by
        // one column is the integer representation of that rigid shift; subtracting the minimum
        // offset keeps the complete-cell bounding box tight when only one row parity remains.
        for (source_y, source_row) in body.iter().enumerate().skip(source.top).take(source.height) {
            let destination_y = destination_top + (source_y - source.top);
            let raw_shift = if parity_flips { source_y % 2 } else { 0 };
            let destination_x = raw_shift - minimum_shift;
            destination[destination_y][destination_x..destination_x + source.width]
                .copy_from_slice(&source_row[source.left..source.left + source.width]);
        }

        destination
    }
}

impl BoardResizer for HexobanBoardParser {
    const TESSELLATION: Tessellation = Tessellation::Hexoban;

    fn add_rows_top(body: &mut ParsedBoard, count: usize) {
        *body = Self::reindexed_rect(
            body,
            BoardRect {
                left:   0,
                top:    0,
                width:  Self::width(body),
                height: Self::height(body),
            },
            count,
        );
    }

    fn remove_rows_top(body: &mut ParsedBoard, count: usize) {
        *body = Self::reindexed_rect(
            body,
            BoardRect {
                left:   0,
                top:    count,
                width:  Self::width(body),
                height: Self::height(body).saturating_sub(count),
            },
            0,
        );
    }

    fn crop(body: &mut ParsedBoard, source: BoardRect) {
        *body = Self::reindexed_rect(body, source, 0);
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
    use std::collections::HashSet;

    use indoc::indoc;

    // `super::*` is this module's own scope; `super::super::*` is `game_board`'s, which the
    // `GameBoard`-level submodules below need. Both supply `TileKind`, `ParsedBoard` and
    // friends, but always the same item by two paths, so the overlap is not ambiguous.
    use super::super::*;
    use super::*;
    use crate::Size2D;

    /// A clockwise turn, cell by cell.
    ///
    /// Deliberately *not* asserted against `printed()`: Hexoban's external text form is a separate
    /// encoding that `convert_to_external` normalizes to canonical scheme1, and it differs from the
    /// internal geometry by at least a global half-tile shift. Section 2 of
    /// `doc/dev-notes/board-geometry-and-transformations.md` warns against reading geometry off
    /// that ASCII, so a text fixture here would pin the printer as much as the rotation.
    ///
    /// Instead one cell at a time is marked and located after the turn - the idiom of part F of
    /// `doc/dev-notes/geometry_probe.rs`. Expected positions are computed from the section 4 map
    /// `odd-r -> cube -> rotate -> odd-r` plus the smallest-area anchor, which for 4x3 is
    /// `dx = 2, dy = 0`, giving a 4x5 result. Three rows is the least that shows both row parities.
    mod test_rotation {
        use super::*;

        #[rustfmt::skip]
        #[test]
        fn it_rotates_every_cell_to_its_computed_position() -> Result<(), BoardSyntaxError> {
            const WIDTH: usize = 4;
            const HEIGHT: usize = 3;

            let expectations: [((usize, usize), (usize, usize)); 12] = [
                ((0, 0), (2, 0)), ((1, 0), (2, 1)), ((2, 0), (3, 2)), ((3, 0), (3, 3)),
                ((0, 1), (1, 1)), ((1, 1), (2, 2)), ((2, 1), (2, 3)), ((3, 1), (3, 4)),
                ((0, 2), (0, 1)), ((1, 2), (1, 2)), ((2, 2), (1, 3)), ((3, 2), (2, 4)),
            ];

            for ((x, y), wanted) in expectations {
                let mut tiles = [TileKind::Floor; WIDTH * HEIGHT];
                tiles[y * WIDTH + x] = TileKind::Wall;

                let mut board =
                    GameBoard::parsed_from_tiles(&tiles, WIDTH, HEIGHT, Tessellation::Hexoban)?;
                board.rotate(Rotation::Clockwise);

                assert_eq!((board.width(), board.height()), (4, 5));
                assert_eq!(
                    board.iter().find(|(_, tile)| *tile == TileKind::Wall).map(|(at, _)| at),
                    Some(wanted),
                    "the cell at ({x}, {y})"
                );
            }

            Ok(())
        }
    }

    /// The four text encodings of a hexoban board, plus the layout the parser rejects.
    ///
    /// Every `it_parses_scheme_*` here parses *and* prints back, asserting the canonical
    /// text - the `parses` in the name undersells it.
    mod test_encoding_schemes {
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

        /// The eight `scheme<N>_type<T>` tests below are two boards, each written four ways. See
        /// module docs for what the numbers mean: `scheme<N>` is the text encoding, and schemes 2
        /// and 3 put tiles in column 0, so **a board line starting with a tile is legal
        /// Hexoban**. `type<T>` is a property of the board itself, not of the text.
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
    }

    /// Named Hexocet puzzles, each parsed and then printed back against a hand-written
    /// expectation. The `it_parses_*` names predate the print assertion.
    mod test_puzzle_round_trips {
        use super::*;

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
    }

    mod test_resizing {
        use super::*;

        /// The four `BoardResizer` edge-dispatch wrappers, with a count above one, on a board that
        /// has rows.
        ///
        /// The 16 `it_resizes_*` tests below call the leaf methods (`add_columns_right` and
        /// friends) directly and always with a count of one, so without this nothing drives
        /// `add_columns`/`remove_columns`'s `match edge` on a non-empty board — the only other
        /// Hexoban calls are in `test_empty_boards`, where the early returns fire first — and
        /// nothing resizes a Hexoban board by more than one line on any edge but Top.
        ///
        /// A batched call is asserted to equal two single steps rather than against a new expected
        /// board, which pins the batched text transitively: the count-one text is already pinned
        /// below for every edge. The equality holds only because Bottom and Right never shift
        /// content and never add a perpendicular padding line (§6 of
        /// `doc/dev-notes/board-geometry-and-transformations.md`), and because
        /// `impl BoardResizer for HexobanBoardParser` overrides only the Top row methods and
        /// `crop`, so both edges here fall through to count-insensitive generic defaults. On Top or
        /// Left it would fail, which is the subject of `parser.rs`'s
        /// `even_batch_differs_from_two_odd_resizes_on_trioban_and_octoban`.
        #[test]
        fn it_resizes_by_more_than_one_line_through_the_edge_dispatch()
        -> Result<(), BoardSyntaxError> {
            let src = indoc! {"---#-#-#-#----------
                               --#-------#---------
                               -#-@-----#----------
                               --#-$---$-#-#-#-#-#-
                               -#---.---.---------#
                               --#---------------#-
                               -#-#-#-#-#-#-#-#-#--"};

            // The source board is 10x7; each operation applies two lines to one edge.
            type Resize = dyn Fn(&mut ParsedBoard, usize) -> usize;
            let operations: [(&str, &Resize, (usize, usize)); 4] = [
                (
                    "add_columns(Right)",
                    &|body, count| {
                        HexobanBoardParser::add_columns(body, VerticalEdge::Right, count)
                    },
                    (12, 7),
                ),
                (
                    "add_rows(Bottom)",
                    &|body, count| {
                        HexobanBoardParser::add_rows(body, HorizontalEdge::Bottom, count)
                    },
                    (10, 9),
                ),
                (
                    "remove_columns(Right)",
                    &|body, count| {
                        HexobanBoardParser::remove_columns(body, VerticalEdge::Right, count)
                    },
                    (8, 7),
                ),
                (
                    "remove_rows(Bottom)",
                    &|body, count| {
                        HexobanBoardParser::remove_rows(body, HorizontalEdge::Bottom, count)
                    },
                    (10, 5),
                ),
            ];

            for (label, resize, expected_size) in operations {
                let mut batched = HexobanBoardParser::parse(src)?;
                assert_eq!(resize(&mut batched, 2), 2, "{label} should apply both lines");

                let mut stepwise = HexobanBoardParser::parse(src)?;
                assert_eq!(resize(&mut stepwise, 1), 1, "{label} should apply one line");
                assert_eq!(resize(&mut stepwise, 1), 1, "{label} should apply one line");

                assert_eq!(
                    (
                        HexobanBoardParser::width(&batched),
                        HexobanBoardParser::height(&batched)
                    ),
                    expected_size,
                    "{label}"
                );
                assert_eq!(
                    HexobanBoardParser::print(&batched, true),
                    HexobanBoardParser::print(&stepwise, true),
                    "{label}: one batched call should match two single steps"
                );
            }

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

            let result = indoc! {"-----------------------
                              ----#-#-#-#------------
                              ---#-------#-----------
                              --#-@-----#------------
                              ---#-$---$-#-#-#-#-#---
                              --#---.---.---------#--
                              ---#---------------#---
                              --#-#-#-#-#-#-#-#-#----"};

            let resized_width: usize = 11;
            let resized_height: usize = 8;
            let mut puzzle = HexobanBoardParser::parse(src)?;

            HexobanBoardParser::add_rows(&mut puzzle, HorizontalEdge::Top, 1);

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

            HexobanBoardParser::add_rows(&mut puzzle, HorizontalEdge::Bottom, 1);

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

            HexobanBoardParser::add_rows(&mut puzzle, HorizontalEdge::Top, 1);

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

            HexobanBoardParser::add_rows(&mut puzzle, HorizontalEdge::Bottom, 1);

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

            let result = indoc! {"---#-------#-----------
                              --#-@-----#------------
                              ---#-$---$-#-#-#-#-#---
                              --#---.---.---------#--
                              ---#---------------#---
                              --#-#-#-#-#-#-#-#-#----"};

            let resized_width: usize = 11;
            let resized_height: usize = 6;
            let mut puzzle = HexobanBoardParser::parse(src)?;

            HexobanBoardParser::remove_rows(&mut puzzle, HorizontalEdge::Top, 1);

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

            HexobanBoardParser::remove_rows(&mut puzzle, HorizontalEdge::Bottom, 1);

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

            HexobanBoardParser::remove_rows(&mut puzzle, HorizontalEdge::Top, 1);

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

            HexobanBoardParser::remove_rows(&mut puzzle, HorizontalEdge::Bottom, 1);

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

            HexobanBoardParser::add_columns_left(&mut puzzle, 1);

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

            HexobanBoardParser::add_columns_right(&mut puzzle, 1);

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

            HexobanBoardParser::add_columns_left(&mut puzzle, 1);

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

            HexobanBoardParser::add_columns_right(&mut puzzle, 1);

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

            HexobanBoardParser::remove_columns_left(&mut puzzle, 1);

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

            HexobanBoardParser::remove_columns_right(&mut puzzle, 1);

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

            HexobanBoardParser::remove_columns_left(&mut puzzle, 1);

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

            HexobanBoardParser::remove_columns_right(&mut puzzle, 1);

            assert_eq!(HexobanBoardParser::print(&puzzle, true), result, "{}", &fail_msg);
            assert_eq!(HexobanBoardParser::width(&puzzle), resized_width);
            assert_eq!(HexobanBoardParser::height(&puzzle), resized_height);

            Ok(())
        }
    }

    /// Regressions in `find_first_non_floor()` and the parity derivation in
    /// `analyze_cell_position()`. `it_round_trips_single_wall_boards_of_every_small_shape`
    /// is the exhaustive guard for the others.
    mod test_row_parity_detection {
        use super::*;

        #[test]
        fn it_parses_board_that_is_wider_than_it_is_high() -> Result<(), BoardSyntaxError> {
            // `find_first_non_floor` used to iterate rows up to board *width*, indexing out of
            // bounds on any board having more columns than rows and no non floor tile
            // to stop the search.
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
        fn it_derives_row_parities_from_first_non_floor_in_odd_row() -> Result<(), BoardSyntaxError>
        {
            // Row parities are derived from the `x` parity of the first non floor tile. When that
            // tile was in an odd row they used to be derived from the still
            // uninitialized parity value instead, making every such board an illegal
            // layout.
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
            // Exhaustive guard for both of the above: every shape up to 4x9, with the single wall
            // at every position in turn. Shapes where the wall sits in an odd row, or
            // below row index `width`, are the ones that used to fail.
            for width in 1..5_usize {
                for height in 1..10_usize {
                    for wall_y in 0..height {
                        for wall_x in 0..width {
                            let mut expected: ParsedBoard = std::iter::repeat_n(
                                std::iter::repeat_n(TileKind::Floor, width)
                                    .collect::<Vec<TileKind>>(),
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

        /// Boards below are all scheme2: tiles of even rows sit in even columns, column 0
        /// included. Searching for the first non floor tile used to skip position `(0, 0)`, so
        /// whether such a board parsed depended on whether it happened to have a *second*
        /// tile in the row to derive row parities from. `"#-#-"` parsed, `"#-"` did not,
        /// even though both use the same scheme.
        #[test]
        fn it_parses_board_whose_first_tile_is_in_the_first_column() -> Result<(), BoardSyntaxError>
        {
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
    }

    mod test_empty_boards {
        use super::*;

        #[test]
        fn when_input_has_no_columns_parse_returns_empty_board() -> Result<(), BoardSyntaxError> {
            for text in ["|", "3|", "  |  "] {
                assert!(HexobanBoardParser::parse(text)?.is_empty());
            }

            Ok(())
        }

        #[test]
        fn when_board_is_empty_editing_does_not_panic() -> Result<(), BoardSyntaxError> {
            // Editing an empty board exercises every resizer path.
            let mut board = HexobanBoardParser::parse("")?;

            HexobanBoardParser::add_rows(&mut board, HorizontalEdge::Top, 1);
            HexobanBoardParser::remove_rows(&mut board, HorizontalEdge::Top, 1);
            HexobanBoardParser::remove_rows(&mut board, HorizontalEdge::Bottom, 1);
            HexobanBoardParser::trim(&mut board);
            HexobanBoardParser::add_rows(&mut board, HorizontalEdge::Top, 1);
            HexobanBoardParser::add_columns(&mut board, VerticalEdge::Left, 1);
            HexobanBoardParser::remove_rows(&mut board, HorizontalEdge::Bottom, 1);
            HexobanBoardParser::remove_columns(&mut board, VerticalEdge::Right, 1);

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

    /// Resizing through [GameBoard](crate::GameBoard) rather than through
    /// [HexobanBoardParser] directly, so these also see `normalize_dimensions()` -
    /// `hexoban_top_resize_does_not_normalize_by_content` only means anything at that level.
    mod test_game_board_resizing {
        use super::*;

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
    }

    /// Trimming through [GameBoard](crate::GameBoard), which crops both axes at once.
    mod test_game_board_trimming {
        use super::*;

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
    }

    /// [GameBoard::normalize()](crate::GameBoard::normalize()) is implemented in
    /// `game_board.rs` and does not dispatch, but it reaches geometry through `crop()`, which
    /// does - so the Hexoban expectation belongs here.
    mod test_normalization {
        use super::*;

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
    }
}
