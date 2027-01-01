use itertools::Itertools;

use super::errors::{BoardSyntaxError, BoardSyntaxErrorKind};
use crate::TileKind;
use crate::rle::Rle;
use crate::utilities::is_blank;

/// row-major: outer `Vec` is rows (`y`), inner is columns (`x`). Origin `(0, 0)` is top-left, `y`
/// grows downward.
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
/// to actually [`parse`](GameBoard::parsed()) it.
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

/// Tests if `line` is a [board line](is_board_line) that has nothing but floors in it.
pub(crate) fn is_floor_line(line: &str) -> bool {
    is_board_line(line)
        && line.chars().all(|c| {
            c.is_whitespace()
                || c.is_ascii_digit()
                || ParserCommon::is_empty_floor(c)
                || (c == ParserCommon::RLE_EOL)
                || (c == ParserCommon::RLE_GROUP_START)
                || (c == ParserCommon::RLE_GROUP_END)
        })
}

/// Tests if `line` is a [board line](is_board_line) that starts and ends with a wall, ignoring
/// floors around them.
pub(crate) fn is_walled_line(line: &str) -> bool {
    let is_padding = |c: char| {
        c.is_whitespace()
            || c.is_ascii_digit()
            || ParserCommon::is_empty_floor(c)
            || (c == ParserCommon::RLE_GROUP_START)
    };
    let is_floor = |c: char| ParserCommon::is_empty_floor(c) || c.is_whitespace();

    is_board_line(line)
        && line
            .trim_start_matches(is_padding)
            .starts_with(ParserCommon::WALL)
        && line
            .trim_end_matches(is_floor)
            .ends_with(ParserCommon::WALL)
}

/// Asserts the board data invariant that all rows are of equal length.
///
/// Board editing primitives rely on it and are only ever reachable through
/// [`GameBoard`](crate::GameBoard), which upholds it.
pub(super) fn assert_width_normalized(body: &ParsedBoard) {
    assert!(
        body.iter().map(std::vec::Vec::len).all_equal(),
        "expects width-normalized board data"
    );
}

/// Collapses board data that has rows but no columns into the empty board.
///
/// Editing primitives are free to produce rows of zero length on their way to a final result (ie.
/// removing more columns than there are, or adding rows to an empty board). Such data is not a
/// valid [`GameBoard`](crate::GameBoard): a board with no columns is the empty board. See
/// `GameBoard` docs.
///
/// Board data is width-normalized, so testing the first row is enough.
pub(super) fn normalize_dimensions(body: &mut ParsedBoard) {
    assert_width_normalized(body);

    if body.first().is_some_and(Vec::is_empty) {
        body.clear();
    }
}

pub(super) trait BoardParser {
    fn parse(board: &str) -> Result<ParsedBoard, BoardSyntaxError> {
        let mut rows = Self::parsed_rows(board)?;
        let max_width = rows.iter().map(Vec::len).max().unwrap_or(0);

        // A board with no columns is the empty board. Reachable for input that is not blank, but
        // RLE-decodes to nothing, ie. "|" or "3 ".
        if max_width == 0 {
            return Ok(ParsedBoard::new());
        }

        // Board data is always width-normalized: shorter rows are padded with floor tiles. See
        // `GameBoard` docs.
        for row in &mut rows {
            row.resize(max_width, TileKind::Floor);
        }

        Ok(rows)
    }

    /// Decodes board text and reads every character of it as a tile.
    ///
    /// Rows are as long as their lines of text, so their widths may differ.
    fn parsed_rows(board: &str) -> Result<Vec<Vec<TileKind>>, BoardSyntaxError> {
        if is_blank(board) {
            return Ok(Vec::new());
        }

        Rle::decode(board, false)
            .map_err(|e| {
                BoardSyntaxError::new_with_source(BoardSyntaxErrorKind::RleDecodingFailed, Some(e))
            })?
            .trim_start_matches('\n')
            .trim_end()
            .split('\n')
            .enumerate()
            .map(|(row_idx, line)| {
                line.chars()
                    .enumerate()
                    .map(|(col_idx, ch)| Self::tile_kind_from_char(ch, row_idx, col_idx))
                    .collect()
            })
            .collect()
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

pub(super) trait BoardPrinter {
    /// Prints board text, one line per row.
    ///
    /// Implementors must never print a blank line, whatever `use_visible_floor` is. Text formats
    /// end a board at the first blank line, so a floor-only row printed as one cuts the board in
    /// two. Trailing floors may be left out when `use_visible_floor` is `false`.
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
                if use_visible_floor {
                    return s;
                }

                let trimmed = s.trim_end_matches(ParserCommon::FLOOR);
                if trimmed.is_empty() {
                    ParserCommon::VISIBLE_FLOOR.to_string()
                } else {
                    trimmed.to_string()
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

#[cfg(test)]
mod tests {
    use indoc::indoc;

    use super::*;
    use crate::{GameBoard, Tessellation};

    /// The default `BoardParser::parse` / `BoardPrinter::print` bodies, exercised through
    /// Sokoban - the tessellation that overrides nothing.
    mod test_parsing {
        use super::*;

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
    }

    /// The default `BoardPrinter::print` body, shared by every tessellation except Hexoban.
    mod test_printing {
        use super::*;

        const TESSELLATIONS: [Tessellation; 3] = [
            Tessellation::Sokoban,
            Tessellation::Trioban,
            Tessellation::Octoban,
        ];

        #[test]
        fn when_floor_is_not_visible_floor_only_rows_are_still_not_blank()
        -> Result<(), BoardSyntaxError> {
            let source = indoc! {"-----
                                  #####
                                  #@$.#
                                  -----
                                  -----
                                  ####-
                                  -----"};
            let expected = indoc! {"-
                                    #####
                                    #@$.#
                                    -
                                    -
                                    ####
                                    -"};

            for tessellation in TESSELLATIONS {
                let board = GameBoard::parsed(source, tessellation)?;
                let printed = board.printed(false);

                assert_eq!(printed, expected, "{tessellation:?}");
                assert_eq!(GameBoard::parsed(&printed, tessellation)?, board, "{tessellation:?}");
            }

            Ok(())
        }

        #[test]
        fn when_floor_is_not_visible_leading_floors_are_spaces() -> Result<(), BoardSyntaxError> {
            for tessellation in TESSELLATIONS {
                let board = GameBoard::parsed("--#-$--\n#@-.#--", tessellation)?;

                assert_eq!(board.printed(false), "  # $\n#@ .#", "{tessellation:?}");
            }

            Ok(())
        }
    }
}
