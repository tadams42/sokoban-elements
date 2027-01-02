use super::errors::{BoardSyntaxError, BoardSyntaxErrorKind};
use super::tile_grid::TileGrid;
use crate::TileKind;
use crate::rle::Rle;
use crate::utilities::is_blank;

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
    pub const RLE_EOL: char = Rle::EOL;

    /// Tile that `ch` stands for, or `None` if it is not a tile.
    ///
    /// This is the only list of tile characters. Parsing and recognizing board lines both use it,
    /// so they can't disagree.
    pub const fn tile_kind(ch: char) -> Option<TileKind> {
        match ch {
            Self::BOX | Self::BOX_ALT1 => Some(TileKind::Box),
            Self::BOX_ON_GOAL | Self::BOX_ON_GOAL_ALT1 => Some(TileKind::BoxOnGoal),
            Self::FLOOR | Self::VISIBLE_FLOOR | Self::VISIBLE_FLOOR_ALT1 => Some(TileKind::Floor),
            Self::GOAL | Self::GOAL_ALT1 => Some(TileKind::Goal),
            Self::PUSHER | Self::PUSHER_ALT1 | Self::PUSHER_ALT2 => Some(TileKind::Pusher),
            Self::PUSHER_ON_GOAL | Self::PUSHER_ON_GOAL_ALT1 | Self::PUSHER_ON_GOAL_ALT2 => {
                Some(TileKind::PusherOnGoal)
            }
            Self::WALL => Some(TileKind::Wall),
            _ => None,
        }
    }

    /// Checks if character represents empty floor board cell
    pub const fn is_empty_floor(ch: char) -> bool {
        matches!(Self::tile_kind(ch), Some(TileKind::Floor))
    }
}

/// Tests if `c` can be in a board line, but doesn't stand for a tile.
const fn is_not_a_tile(c: char) -> bool { c.is_whitespace() || Rle::is_rle_char(c) }

/// Tests if `line` has only characters that are valid in game board strings.
///
/// This is a quick first look at a line of a file, and not a test for a valid board. Only
/// [parsing](crate::GameBoard::parsed()) can tell that.
///
/// # Lines with only whitespace and digits are rejected
///
/// A space is a floor, so a line of spaces could be a floor-only row. But text formats use blank
/// lines to separate title, board, notes and saved games, and nothing else tells where a board
/// ends. A blank line is therefore always a separator. Who writes the file has to write at least
/// one visible floor, `-` or `_`, in a floor-only row. [`BoardPrinter::print()`] does that.
///
/// Digits are only counts of run-length encoding. Without anything to count, `12` is not a row. In
/// files it is usually a title, and `3  ` is a line of spaces.
pub(crate) fn is_board_line(line: &str) -> bool {
    !line
        .chars()
        .all(|c| c.is_whitespace() || c.is_ascii_digit())
        && line
            .chars()
            .all(|c| is_not_a_tile(c) || ParserCommon::tile_kind(c).is_some())
}

/// Tests if `line` is a [board line](is_board_line) that has nothing but floors in it.
pub(crate) fn is_floor_line(line: &str) -> bool {
    is_board_line(line)
        && line
            .chars()
            .all(|c| is_not_a_tile(c) || ParserCommon::is_empty_floor(c))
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

pub(super) trait BoardParser {
    fn parse(board: &str) -> Result<TileGrid, BoardSyntaxError> {
        Ok(TileGrid::from_rows(&Self::parsed_rows(board)?))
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
                    .map(|(col_idx, ch)| {
                        ParserCommon::tile_kind(ch).ok_or_else(|| {
                            BoardSyntaxError::new(BoardSyntaxErrorKind::IllegalCharacter {
                                input: ch,
                                x:     col_idx,
                                y:     row_idx,
                            })
                        })
                    })
                    .collect()
            })
            .collect()
    }
}

pub(super) trait BoardPrinter {
    /// Prints board text, one line per row.
    ///
    /// Implementors must never print a blank line, whatever `use_visible_floor` is. Text formats
    /// end a board at the first blank line, so a floor-only row printed as one cuts the board in
    /// two. Trailing floors may be left out when `use_visible_floor` is `false`.
    fn print(board: &TileGrid, use_visible_floor: bool) -> String {
        let retv: String = board
            .rows()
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
        fn every_tile_character_is_parsed_and_recognized() -> Result<(), BoardSyntaxError> {
            for (characters, expected) in [
                ("#", TileKind::Wall),
                ("@pm", TileKind::Pusher),
                ("+PM", TileKind::PusherOnGoal),
                ("$b", TileKind::Box),
                ("*B", TileKind::BoxOnGoal),
                (".o", TileKind::Goal),
                (" -_", TileKind::Floor),
            ] {
                for character in characters.chars() {
                    let row = format!("#{character}#");
                    let board = GameBoard::parsed(&row, Tessellation::Sokoban)?;

                    assert_eq!(board[(1, 0)], expected, "{character:?}");
                    assert!(is_board_line(&row), "{character:?}");
                }
            }

            Ok(())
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
