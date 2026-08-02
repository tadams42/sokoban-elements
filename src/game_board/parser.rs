use itertools::Itertools;

use super::edges::{HorizontalEdge, VerticalEdge};
use super::errors::{BoardSyntaxError, BoardSyntaxErrorKind};
use crate::rle::Rle;
use crate::utilities::is_blank;
use crate::{Tessellation, TileKind};

pub(super) type ParsedBoard = Vec<Vec<TileKind>>;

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

/// Extends board data to at least `width` columns and `height` rows with
/// [TileKind::Floor](crate::TileKind::Floor).
///
/// Callers pass targets already maximized against the current size, so rows are never truncated.
/// The empty board is grown too: it has no rows to widen, and every row it then gains is built at
/// the wanted width.
///
/// This needs no [BoardResizer] and no [Tessellation] dispatch. Only the Top and Left edges shift
/// existing content, so only they can break tile geometry; growing right and down is
/// dimension-local in every tessellation and never needs a perpendicular padding line.
pub(crate) fn grown(body: &mut ParsedBoard, width: usize, height: usize) {
    assert_width_normalized(body);

    for row in body.iter_mut() {
        row.resize(width, TileKind::Floor);
    }

    let missing_rows = height.saturating_sub(body.len());
    body.extend(std::iter::repeat_n(vec![TileKind::Floor; width], missing_rows));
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

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) struct BoardRect {
    pub(super) left:   usize,
    pub(super) top:    usize,
    pub(super) width:  usize,
    pub(super) height: usize,
}

fn to_i64(value: usize) -> i64 { i64::try_from(value).unwrap_or(i64::MAX) }

fn copied_rect(
    body: &ParsedBoard, source: BoardRect, destination_left: usize, destination_top: usize,
) -> ParsedBoard {
    assert_width_normalized(body);
    let body_width = body.first().map_or(0, Vec::len);
    assert!(source.left.saturating_add(source.width) <= body_width);
    assert!(source.top.saturating_add(source.height) <= body.len());

    if source.width == 0 || source.height == 0 {
        return ParsedBoard::new();
    }

    let destination_width = destination_left.saturating_add(source.width);
    let destination_height = destination_top.saturating_add(source.height);
    let mut destination = vec![vec![TileKind::Floor; destination_width]; destination_height];

    for (source_row, destination_row) in body
        .iter()
        .skip(source.top)
        .take(source.height)
        .zip(destination.iter_mut().skip(destination_top))
    {
        destination_row[destination_left..destination_left + source.width]
            .copy_from_slice(&source_row[source.left..source.left + source.width]);
    }

    destination
}

fn best_crop_offset(tessellation: Tessellation, source: BoardRect) -> (usize, usize) {
    let mut best: Option<(usize, usize, usize)> = None;

    for (extra_left, extra_top) in [(0_usize, 0_usize), (1, 0), (0, 1), (1, 1)] {
        let dx = to_i64(extra_left) - to_i64(source.left);
        let dy = to_i64(extra_top) - to_i64(source.top);
        if !tessellation.is_rigid_translation(dx, dy) {
            continue;
        }

        let area = source
            .width
            .saturating_add(extra_left)
            .saturating_mul(source.height.saturating_add(extra_top));
        if best.is_none_or(|(_, _, best_area)| area < best_area) {
            best = Some((extra_left, extra_top, area));
        }
    }

    // Every supported integer translation lattice has period at most two on each axis.
    best.map_or((0, 0), |(extra_left, extra_top, _)| (extra_left, extra_top))
}

/// Resizes boards in one batch while preserving the tessellation's tile geometry.
pub trait BoardResizer {
    const TESSELLATION: Tessellation;

    fn width(body: &ParsedBoard) -> usize {
        assert_width_normalized(body);
        if body.is_empty() { 0 } else { body[0].len() }
    }

    fn height(body: &ParsedBoard) -> usize {
        assert_width_normalized(body);

        body.len()
    }

    fn add_rows_top(body: &mut ParsedBoard, count: usize) {
        let source = BoardRect {
            left:   0,
            top:    0,
            width:  Self::width(body),
            height: Self::height(body),
        };
        let extra_left = usize::from(!Self::TESSELLATION.is_rigid_translation(0, to_i64(count)));
        *body = copied_rect(body, source, extra_left, count);
    }

    fn add_rows_bottom(body: &mut ParsedBoard, count: usize) {
        let width = Self::width(body);
        body.extend(std::iter::repeat_n(vec![TileKind::Floor; width], count));
    }

    fn add_columns_left(body: &mut ParsedBoard, count: usize) {
        let source = BoardRect {
            left:   0,
            top:    0,
            width:  Self::width(body),
            height: Self::height(body),
        };
        let extra_top = usize::from(!Self::TESSELLATION.is_rigid_translation(to_i64(count), 0));
        *body = copied_rect(body, source, count, extra_top);
    }

    fn add_columns_right(body: &mut ParsedBoard, count: usize) {
        assert_width_normalized(body);
        let new_width = Self::width(body).saturating_add(count);
        for row in body {
            row.resize(new_width, TileKind::Floor);
        }
    }

    fn remove_rows_top(body: &mut ParsedBoard, count: usize) {
        let count = count.min(Self::height(body));
        if count == 0 {
            return;
        }
        let source = BoardRect {
            left:   0,
            top:    count,
            width:  Self::width(body),
            height: Self::height(body) - count,
        };
        let extra_left = usize::from(!Self::TESSELLATION.is_rigid_translation(0, -to_i64(count)));
        *body = copied_rect(body, source, extra_left, 0);
    }

    fn remove_rows_bottom(body: &mut ParsedBoard, count: usize) {
        assert_width_normalized(body);
        body.truncate(body.len().saturating_sub(count));
    }

    fn remove_columns_left(body: &mut ParsedBoard, count: usize) {
        let width = Self::width(body);
        let count = count.min(width);
        if count == 0 {
            return;
        }
        let source = BoardRect {
            left:   count,
            top:    0,
            width:  width.saturating_sub(count),
            height: Self::height(body),
        };
        let extra_top = usize::from(!Self::TESSELLATION.is_rigid_translation(-to_i64(count), 0));
        *body = copied_rect(body, source, 0, extra_top);
    }

    fn remove_columns_right(body: &mut ParsedBoard, count: usize) {
        assert_width_normalized(body);
        let new_width = Self::width(body).saturating_sub(count);
        for row in body {
            row.truncate(new_width);
        }
    }

    fn add_rows(body: &mut ParsedBoard, edge: HorizontalEdge, count: usize) -> usize {
        if Self::width(body) == 0 || count == 0 {
            return 0;
        }
        match edge {
            HorizontalEdge::Top => Self::add_rows_top(body, count),
            HorizontalEdge::Bottom => Self::add_rows_bottom(body, count),
        }
        count
    }

    /// Removing more rows than board has removes all of them.
    fn remove_rows(body: &mut ParsedBoard, edge: HorizontalEdge, count: usize) -> usize {
        let count = count.min(Self::height(body));
        if count == 0 {
            return 0;
        }
        match edge {
            HorizontalEdge::Top => Self::remove_rows_top(body, count),
            HorizontalEdge::Bottom => Self::remove_rows_bottom(body, count),
        }
        count
    }

    fn add_columns(body: &mut ParsedBoard, edge: VerticalEdge, count: usize) -> usize {
        if Self::height(body) == 0 || count == 0 {
            return 0;
        }
        match edge {
            VerticalEdge::Left => Self::add_columns_left(body, count),
            VerticalEdge::Right => Self::add_columns_right(body, count),
        }
        count
    }

    /// Removing more columns than board has removes all of them, leaving rows of zero length.
    /// [GameBoard](crate::GameBoard) collapses those into the empty board.
    fn remove_columns(body: &mut ParsedBoard, edge: VerticalEdge, count: usize) -> usize {
        let count = count.min(Self::width(body));
        if count == 0 {
            return 0;
        }
        match edge {
            VerticalEdge::Left => Self::remove_columns_left(body, count),
            VerticalEdge::Right => Self::remove_columns_right(body, count),
        }
        count
    }

    fn crop(body: &mut ParsedBoard, source: BoardRect) {
        let (extra_left, extra_top) = best_crop_offset(Self::TESSELLATION, source);
        *body = copied_rect(body, source, extra_left, extra_top);
    }

    fn trim(body: &mut ParsedBoard) {
        assert_width_normalized(body);

        let mut left = Self::width(body);
        let mut top = Self::height(body);
        let mut right = 0;
        let mut bottom = 0;
        let mut found = false;

        for (y, row) in body.iter().enumerate() {
            for (x, tile) in row.iter().enumerate() {
                if tile.is_border_element() {
                    found = true;
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x);
                    bottom = bottom.max(y);
                }
            }
        }

        if !found {
            body.clear();
            return;
        }

        Self::crop(
            body,
            BoardRect {
                left,
                top,
                width: right - left + 1,
                height: bottom - top + 1,
            },
        );
    }
}
