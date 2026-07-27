use std::cmp::Ordering;

use itertools::Itertools;

use super::errors::{BoardSyntaxError, BoardSyntaxErrorKind};
use crate::TileKind;
use crate::rle::Rle;
use crate::utilities::is_blank;

pub type ParsedBoard = Vec<Vec<TileKind>>;

pub struct ParserCommon;

impl ParserCommon {
    pub const BOX: char = '$';
    pub const BOX_ALT1: char = 'b';
    pub const BOX_ON_GOAL: char = '*';
    pub const BOX_ON_GOAL_ALT1: char = 'B';
    pub const FLOOR: char = ' ';
    pub const VISIBLE_FLOOR: char = '-';
    pub const VISIBLE_FLOOR_ALT1: char = '_';
    pub const GOAL: char = '.';
    pub const GOAL_ALT1: char = 'o';
    pub const PUSHER: char = '@';
    pub const PUSHER_ALT1: char = 'p';
    pub const PUSHER_ALT2: char = 'm';
    pub const PUSHER_ON_GOAL: char = '+';
    pub const PUSHER_ON_GOAL_ALT1: char = 'P';
    pub const PUSHER_ON_GOAL_ALT2: char = 'M';
    pub const WALL: char = '#';
    // pub const PUSHER_ON_BOX: char = '!';

    pub const RLE_GROUP_START: char = Rle::GROUP_START;
    pub const RLE_GROUP_END: char = Rle::GROUP_END;
    pub const RLE_EOL: char = Rle::EOL;

    /// Checks if character represents board cell having pusher on it
    pub const fn is_pusher(ch: char) -> bool {
        (ch == Self::PUSHER)
            || (ch == Self::PUSHER_ALT1)
            || (ch == Self::PUSHER_ALT2)
            || (ch == Self::PUSHER_ON_GOAL)
            || (ch == Self::PUSHER_ON_GOAL_ALT1)
            || (ch == Self::PUSHER_ON_GOAL_ALT2)
    }

    /// Checks if character represents board cell having box on it
    pub const fn is_box(ch: char) -> bool {
        (ch == Self::BOX)
            || (ch == Self::BOX_ALT1)
            || (ch == Self::BOX_ON_GOAL)
            || (ch == Self::BOX_ON_GOAL_ALT1)
    }

    /// Checks if character represents board cell having goal on it
    pub const fn is_goal(ch: char) -> bool {
        (ch == Self::GOAL)
            || (ch == Self::GOAL_ALT1)
            || (ch == Self::BOX_ON_GOAL)
            || (ch == Self::BOX_ON_GOAL_ALT1)
            || (ch == Self::PUSHER_ON_GOAL)
            || (ch == Self::PUSHER_ON_GOAL_ALT1)
            || (ch == Self::PUSHER_ON_GOAL_ALT2)
    }

    /// Checks if character represents empty floor board cell
    pub const fn is_empty_floor(ch: char) -> bool {
        (ch == Self::FLOOR) || (ch == Self::VISIBLE_FLOOR) || (ch == Self::VISIBLE_FLOOR_ALT1)
    }

    /// Checks if character represents wall board cell
    pub const fn is_wall(ch: char) -> bool { ch == Self::WALL }
}

/// Tests if `input` contains only characters that are valid in game board strings.
///
/// This method doesn't test if `input` is a valid game board. The only way to do that is
/// to actually [parse](GameBoard::parsed()) it.
pub(crate) fn is_board_line(line: &str) -> bool {
    !line
        .chars()
        .all(|c| c.is_whitespace() || c.is_ascii_digit())
        && line.chars().all(|c| {
            c.is_whitespace()
                || c.is_ascii_digit()
                || ParserCommon::is_pusher(c)
                || ParserCommon::is_box(c)
                || ParserCommon::is_goal(c)
                || ParserCommon::is_empty_floor(c)
                || ParserCommon::is_wall(c)
                || (c == ParserCommon::RLE_EOL)
                || (c == ParserCommon::RLE_GROUP_START)
                || (c == ParserCommon::RLE_GROUP_END)
        })
}

#[inline(always)]
pub(crate) fn index_x(position: usize, width: usize) -> usize { position % width }

#[inline(always)]
pub(crate) fn index_y(position: usize, width: usize) -> usize { position / width }

pub(crate) fn index_1d(x: usize, y: usize, width: usize) -> Option<usize> {
    // y * width + x
    y.checked_mul(width)?.checked_add(x)
}

/// Asserts the board data invariant that all rows are of equal length.
///
/// Board editing primitives rely on it and are only ever reachable through
/// [GameBoard](crate::GameBoard), which upholds it.
pub(crate) fn assert_width_normalized(body: &ParsedBoard) {
    assert!(
        body.iter().map(|row| row.len()).all_equal(),
        "expects width-normalized board data"
    );
}

/// Collapses board data that has rows but no columns into the empty board.
///
/// Editing primitives are free to produce rows of zero length on their way to a final result (ie.
/// removing more columns than there are, or adding rows to an empty board). Such data is not a
/// valid [GameBoard](crate::GameBoard): a board with no columns is the empty board. See
/// `GameBoard` docs.
///
/// Board data is width-normalized, so testing the first row is enough.
pub(crate) fn normalize_dimensions(body: &mut ParsedBoard) {
    assert_width_normalized(body);

    if body.first().is_some_and(Vec::is_empty) {
        body.clear();
    }
}

pub trait BoardParser {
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
        let max_width = lines.iter().map(|s| s.chars().count()).max().unwrap_or(0);

        // A board with no columns is the empty board. Reachable for input that is not blank, but
        // RLE-decodes to nothing, ie. "|" or "3 ". No character validation is skipped here:
        // `max_width` of zero means every decoded line was empty.
        if max_width == 0 {
            return Ok(ParsedBoard::new());
        }

        let mut body: ParsedBoard = Vec::with_capacity(lines.len());
        for (row_idx, line) in lines.iter().enumerate() {
            let mut row: Vec<TileKind> = Vec::with_capacity(max_width);
            for (col_idx, ch) in line.chars().enumerate() {
                row.push(Self::tile_kind_from_char(ch, row_idx, col_idx)?);
            }
            // Board data is always width-normalized: shorter rows are padded with floor tiles. See
            // `GameBoard` docs.
            row.resize(max_width, TileKind::Floor);
            body.push(row);
        }

        Ok(body)
    }

    fn tile_kind_from_char(
        c: char, row_idx: usize, col_idx: usize,
    ) -> Result<TileKind, BoardSyntaxError> {
        if c == ParserCommon::BOX || c == ParserCommon::BOX_ALT1 {
            Ok(TileKind::Box)
        } else if c == ParserCommon::BOX_ON_GOAL || c == ParserCommon::BOX_ON_GOAL_ALT1 {
            Ok(TileKind::BoxOnGoal)
        } else if c == ParserCommon::FLOOR
            || c == ParserCommon::VISIBLE_FLOOR
            || c == ParserCommon::VISIBLE_FLOOR_ALT1
        {
            Ok(TileKind::Floor)
        } else if c == ParserCommon::GOAL || c == ParserCommon::GOAL_ALT1 {
            Ok(TileKind::Goal)
        } else if c == ParserCommon::PUSHER
            || c == ParserCommon::PUSHER_ALT1
            || c == ParserCommon::PUSHER_ALT2
        {
            Ok(TileKind::Pusher)
        } else if c == ParserCommon::PUSHER_ON_GOAL
            || c == ParserCommon::PUSHER_ON_GOAL_ALT1
            || c == ParserCommon::PUSHER_ON_GOAL_ALT2
        {
            Ok(TileKind::PusherOnGoal)
        } else if c == ParserCommon::WALL {
            Ok(TileKind::Wall)
        } else {
            Err(BoardSyntaxError::new(BoardSyntaxErrorKind::IllegalCharacter {
                input: c,
                x:     col_idx,
                y:     row_idx,
            }))
        }
    }
}

pub trait BoardPrinter {
    /// # Todo
    ///
    /// If there are empty rows or empty columns in the board, they should always be printed using
    /// visible (non-blank) floor character! Check that this also applies to all types currently
    /// implementing this trait. Can it be enforced in implementors? At least document what
    /// implementors of this method are expected to do.
    fn print(parsed_board: &ParsedBoard, use_visible_floor: bool) -> String {
        let retv: String = parsed_board
            .iter()
            .map(|tiles_vec| -> String {
                tiles_vec
                    .iter()
                    .map(|tile| Self::tile_kind_to_char(*tile, use_visible_floor))
                    .collect()
            })
            .map(|s| -> String {
                if !use_visible_floor {
                    s.trim_end_matches(ParserCommon::FLOOR).to_string()
                } else {
                    s
                }
            })
            .collect::<Vec<String>>()
            .join("\n");

        retv
    }

    fn tile_kind_to_char(tile: TileKind, use_visible_floor: bool) -> char {
        match tile {
            TileKind::Box => ParserCommon::BOX,
            TileKind::BoxOnGoal => ParserCommon::BOX_ON_GOAL,
            TileKind::Pusher => ParserCommon::PUSHER,
            TileKind::PusherOnGoal => ParserCommon::PUSHER_ON_GOAL,
            TileKind::Goal => ParserCommon::GOAL,
            TileKind::Wall => ParserCommon::WALL,
            TileKind::Floor => {
                if use_visible_floor {
                    ParserCommon::VISIBLE_FLOOR
                } else {
                    ParserCommon::FLOOR
                }
            }
        }
    }
}

/// # Todo
///
/// Trioban and Octoban add/remove rows/cols top/left are problematic: origin must stay the same but
/// adding one left column radically changes board layout. This should either be prevented or
/// amortized.
///
/// Prevented:
///
/// - return error for `add_*` methods -> they already do
/// - return error for `remove_*` methods -> they don't already
/// - adding this only for Trioban and Octoban messes API for everybody
///   - but, maybe it makes sense to add it anyway?
///   - errors that are not currently handled: remove when there is nothing to remove
///
/// Amortized:
///
/// - do it but, visually correct
/// - if user ie. wants to add 3 rows top, add 4 (or 2?) instead
/// - needs visual debugging
/// - thing is, we still can't get away with error return values
/// - this way, leaking tessellation abstraction is implicit and hidden
/// - theoretically, clients don't have to understand leaking abstraction if every operation is
///   smart enough to always do the right thing?
///   - render all possible cases before deciding
///   - render hexoban add/remove top/left
///   - does it also radically change board?
pub trait BoardResizer {
    fn width(body: &ParsedBoard) -> usize {
        assert_width_normalized(body);
        if body.is_empty() { 0 } else { body[0].len() }
    }

    fn height(body: &ParsedBoard) -> usize {
        assert_width_normalized(body);

        body.len()
    }

    fn add_row_top(body: &mut ParsedBoard) {
        let width = Self::width(body);
        body.insert(0, std::iter::repeat_n(TileKind::Floor, width).collect());
    }

    fn add_row_bottom(body: &mut ParsedBoard) {
        let width = Self::width(body);
        body.push(std::iter::repeat_n(TileKind::Floor, width).collect());
    }

    fn add_column_left(body: &mut ParsedBoard) {
        assert_width_normalized(body);
        for row in body {
            row.insert(0, TileKind::Floor);
        }
    }

    fn add_column_right(body: &mut ParsedBoard) {
        assert_width_normalized(body);
        for row in body {
            row.push(TileKind::Floor);
        }
    }

    fn remove_row_top(body: &mut ParsedBoard) {
        assert_width_normalized(body);
        if !body.is_empty() {
            body.remove(0);
        }
    }

    fn remove_row_bottom(body: &mut ParsedBoard) {
        assert_width_normalized(body);
        body.pop();
    }

    fn remove_column_left(body: &mut ParsedBoard) {
        let width = Self::width(body);
        if width > 0 {
            for row in body {
                row.remove(0);
            }
        }
    }

    fn remove_column_right(body: &mut ParsedBoard) {
        assert_width_normalized(body);
        for row in body {
            row.pop();
        }
    }

    fn trim_left(body: &mut ParsedBoard) {
        let width = Self::width(body);

        let mut amount = width;

        for row in body.iter_mut() {
            for (x, col) in row.iter().enumerate() {
                if col.is_border_element() {
                    if x < amount {
                        amount = x;
                    }
                    break;
                }
            }
        }

        for _ in 0..amount {
            Self::remove_column_left(body);
        }
    }

    fn trim_right(body: &mut ParsedBoard) {
        assert_width_normalized(body);
        Self::reverse_columns(body);
        Self::trim_left(body);
        Self::reverse_columns(body);
    }

    fn trim_top(body: &mut ParsedBoard) {
        let mut amount = Self::height(body);

        for (y, row) in body.iter().enumerate() {
            let border_found = row.iter().any(|t| t.is_border_element());
            if border_found {
                if y < amount {
                    amount = y;
                }
                break;
            }
        }

        for _ in 0..amount {
            Self::remove_row_top(body);
        }
    }

    fn trim_bottom(body: &mut ParsedBoard) {
        Self::reverse_rows(body);
        Self::trim_top(body);
        Self::reverse_rows(body);
    }

    fn reverse_rows(body: &mut ParsedBoard) {
        assert_width_normalized(body);
        body.reverse();
    }

    fn reverse_columns(body: &mut ParsedBoard) {
        assert_width_normalized(body);
        for row in body {
            row.reverse();
        }
    }

    /// # Todo
    ///
    /// Growing an empty board is order dependent: `resize(2, 0, 3, 0)` yields a 3x2 board (columns
    /// are added left, *after* rows), while `resize(0, 2, 3, 0)` yields the empty board (columns
    /// are added right, *before* there are any rows to add them to). Reordering these four loops
    /// is not a fix on its own - see the trait level `# Todo` on Trioban and Octoban layout
    /// shifting on top/left operations.
    fn resize(
        body: &mut ParsedBoard, cols_left: i8, cols_right: i8, rows_top: i8, rows_bottom: i8,
    ) {
        for _ in 0..rows_bottom.abs() {
            match rows_bottom.cmp(&0) {
                Ordering::Greater => Self::add_row_bottom(body),
                Ordering::Less => Self::remove_row_bottom(body),
                _ => {}
            };
        }

        for _ in 0..cols_right.abs() {
            match cols_right.cmp(&0) {
                Ordering::Greater => Self::add_column_right(body),
                Ordering::Less => Self::remove_column_right(body),
                _ => {}
            };
        }

        for _ in 0..rows_top.abs() {
            match rows_top.cmp(&0) {
                Ordering::Greater => Self::add_row_top(body),
                Ordering::Less => Self::remove_row_top(body),
                _ => {}
            };
        }

        for _ in 0..cols_left.abs() {
            match cols_left.cmp(&0) {
                Ordering::Greater => Self::add_column_left(body),
                Ordering::Less => Self::remove_column_left(body),
                _ => {}
            };
        }
    }

    fn trim(body: &mut ParsedBoard) {
        Self::trim_top(body);
        Self::trim_bottom(body);
        Self::trim_left(body);
        Self::trim_right(body);
    }
}
