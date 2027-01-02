use std::io::Write;

use itertools::Itertools;

use super::super::file_format::FileFormatWriter;
use super::super::{IoWriteError, WriterSettings};
use super::helpers::{
    AUTHOR, BOXORDER, COLLECTION, DATE_CREATED, DATE_OF_LAST_CHANGE, GOALORDER, RAW_FILE_NOTES,
    SOLVER, TAG_DELIMITERS, TITLE, VARIANT,
};
use super::reader::is_tag_line;
use crate::game_board::{MIN_BOARD_WIDTH, is_board_line, is_floor_line};
use crate::saved_game::is_saved_game_line;
use crate::utilities::is_blank;
use crate::{Collection, GameBoard, Puzzle, Tessellation};

const SOKOBAN_VARIANT: &str = "Sokoban";
const HEXOBAN_VARIANT: &str = "Hexoban";
const TRIOBAN_VARIANT: &str = "Trioban";
const OCTOBAN_VARIANT: &str = "Octoban";

// Exhaustive, so a new `Tessellation` variant has to be named here. Add it to
// `SokNotesTags::tessellation_named()` in the same commit: that one matches on text and will keep
// compiling without the new name, leaving the writer able to emit what the reader rejects.
const fn variant_name(tessellation: Tessellation) -> &'static str {
    match tessellation {
        Tessellation::Sokoban => SOKOBAN_VARIANT,
        Tessellation::Trioban => TRIOBAN_VARIANT,
        Tessellation::Hexoban => HEXOBAN_VARIANT,
        Tessellation::Octoban => OCTOBAN_VARIANT,
    }
}

/// Tests if readers could take `line` for a board or for moves.
///
/// Nothing in the format marks boards and moves, so they are recognized by their characters. Many
/// letters are among them: `Bob` looks like a board row, `Dull` and `Sue` look like moves. Written
/// as they are, such titles and notes would become extra puzzles and saved games, or make the whole
/// file unreadable.
///
/// This is stricter than [`SokReader`](super::SokReader), which needs more than one line to see a
/// board. Other programs may have weaker rules.
fn is_ambiguous(line: &str) -> bool { is_board_line(line) || is_saved_game_line(line) }

/// Surrounds `line` with quotes, which are neither board nor move characters. `SokobanYASC` does
/// the same.
fn quoted(line: &str) -> String { format!("'{}'", line.trim()) }

/// Joins all lines of `text` into one, for values that have only one line in the file.
fn single_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .join(" ")
}

/// Where the title of a puzzle or a saved game is written.
///
/// Readers prefer a `Title:` tag over the title line. When the title line can't have the real
/// title, the tag keeps it.
struct WrittenTitle {
    /// Text of the title line, always present.
    line: String,

    /// Value of the `Title:` tag in notes, if it is needed.
    tag: Option<String>,
}

impl WrittenTitle {
    /// `default_title` is used when `title` is empty, and as the title line when `title` can't be
    /// there. `has_notes` tells if the file format has notes, where the tag can be written.
    fn new(title: &str, default_title: String, has_notes: bool) -> Self {
        let title = single_line(title);

        if title.is_empty() {
            return Self {
                line: default_title,
                tag:  None,
            };
        }

        let is_misread = is_ambiguous(&title) || is_tag_line(&title);
        // `SokobanYASC` takes any line with a colon for a tag, and before the first puzzle also any
        // line with `=`. It adds `Level 1: Intro` to notes of the previous puzzle. We read such
        // titles correctly, so they stay as they are when there is no place for the tag.
        let is_misread_by_others = title.contains(TAG_DELIMITERS);

        if has_notes && (is_misread || is_misread_by_others) {
            Self {
                line: default_title,
                tag:  Some(title),
            }
        } else if is_misread {
            Self {
                line: quoted(&title),
                tag:  None,
            }
        } else {
            Self {
                line: title,
                tag:  None,
            }
        }
    }

    /// Adds the tag even if the title line has the real title.
    fn always_tagged(mut self) -> Self {
        self.tag.get_or_insert_with(|| self.line.clone());
        self
    }
}

pub struct SokWriter {
    suppress_extra: bool,
    settings:       WriterSettings,
}

impl FileFormatWriter for SokWriter {
    fn write_collection<W>(&self, collection: &Collection, dest: &mut W) -> Result<(), IoWriteError>
    where
        W: Write,
    {
        self.write_collection_header(collection, dest)?;
        for (idx, puzzle) in collection.puzzles.iter().enumerate() {
            self.puzzle_writer(
                puzzle,
                dest,
                !is_blank(&puzzle.author) && puzzle.author != collection.author,
                idx,
            )?;
        }

        Ok(())
    }
}

impl SokWriter {
    pub fn new(suppress_extra: bool, settings: WriterSettings) -> Self {
        Self {
            suppress_extra,
            settings,
        }
    }

    /// Text of `board`, exactly as it is written. Use it also to test if the board can be read
    /// back.
    ///
    /// Without visible floors, floors at the end of a row are left out. `SokobanYASC` doesn't count
    /// rows with less than three tiles, and too few of the others make the whole board text. Such
    /// rows get some of their floors back.
    pub fn board_text(board: &GameBoard, print_visible_floor: bool) -> String {
        let min_width = board.width().min(MIN_BOARD_WIDTH);

        board
            .printed(print_visible_floor)
            .lines()
            .map(|row| {
                if is_floor_line(row) {
                    row.to_string()
                } else {
                    format!("{row:-<min_width$}")
                }
            })
            .join("\n")
    }

    fn write_saved_game<W>(
        &self, dest: &mut W, puzzle: &Puzzle, idx: usize,
    ) -> Result<(), IoWriteError>
    where
        W: Write,
    {
        let saved_game = &puzzle.saved_games[idx];

        if saved_game.is_empty() {
            return Ok(());
        }

        // The default title needs only these two counts, both of which are facts about the step
        // sequence - so no board is involved and nothing has to be replayed.
        let pushes_count = saved_game.pushes_count();
        let default_title = format!(
            "Save game {}/{}",
            saved_game.moves_count() + pushes_count,
            pushes_count
        );
        let title = WrittenTitle::new(&saved_game.title, default_title, true);
        writeln!(dest, "{}", title.line)?;

        // TODO: `current_move_idx` is not written, on purpose. The format has the `*` marker for it
        // and `SokReader` reads it, so revisit this decision if clients need the index in `.sok`.
        // Docs of `FileFormat` and of `SavedGame::current_move_idx` have to be changed with it.
        let steps = saved_game.printed_steps();
        let moves = match usize::from(self.settings.wrap_savegame_lines_at) {
            0 => steps,
            line_len => {
                steps
                    .chars()
                    .chunks(line_len)
                    .into_iter()
                    .map(std::iter::Iterator::collect::<String>)
                    .join("\n")
            }
        };

        writeln!(dest, "{moves}")?;
        writeln!(dest)?;

        let mut written = false;

        if let Some(s) = title
            .tag
            .and_then(|title| Self::construct_tagged(TITLE, &title))
        {
            writeln!(dest, "{s}")?;
            written = true;
        }

        if let Some(s) = Self::construct_tagged(SOLVER, &saved_game.solved_by) {
            writeln!(dest, "{s}")?;
            written = true;
        }

        if !is_blank(&saved_game.notes) {
            Self::write_notes(dest, saved_game.notes.trim_end())?;
            written = true;
        }

        if written {
            writeln!(dest)?;
        }

        Ok(())
    }

    fn puzzle_writer<W>(
        &self, puzzle: &Puzzle, dest: &mut W, write_author: bool, puzzle_idx: usize,
    ) -> Result<(), IoWriteError>
    where
        W: Write,
    {
        if puzzle.board.is_blank() {
            return Ok(());
        }

        let board = Self::board_text(&puzzle.board, self.settings.print_visible_floor);

        let default_title = format!("Level {}", puzzle_idx + 1);
        let mut title = WrittenTitle::new(&puzzle.title, default_title, !self.suppress_extra);
        // `SokobanYASC` doesn't see a leading floor-only row as a part of the board and takes it
        // for the title line.
        if board.lines().next().is_some_and(is_floor_line) {
            title = title.always_tagged();
        }

        writeln!(dest, "{}", title.line)?;
        writeln!(dest)?;
        writeln!(dest, "{board}")?;
        writeln!(dest)?;

        if !self.suppress_extra {
            let mut written = false;

            if let Some(s) = title
                .tag
                .and_then(|title| Self::construct_tagged(TITLE, &title))
            {
                writeln!(dest, "{s}")?;
                written = true;
            }

            if puzzle.board.tessellation() != Tessellation::Sokoban
                && let Some(s) =
                    Self::construct_tagged(VARIANT, variant_name(puzzle.board.tessellation()))
            {
                writeln!(dest, "{s}")?;
                written = true;
            }

            if let Some(sokoban_plus) = &puzzle.sokoban_plus
                && !sokoban_plus.is_empty()
            {
                if let Some(s) = Self::construct_tagged(BOXORDER, &sokoban_plus.boxorder()) {
                    writeln!(dest, "{s}")?;
                }
                if let Some(s) = Self::construct_tagged(GOALORDER, &sokoban_plus.goalorder()) {
                    writeln!(dest, "{s}")?;
                }
                written = true;
            }

            if write_author {
                if let Some(s) = Self::construct_tagged(AUTHOR, &puzzle.author) {
                    writeln!(dest, "{s}")?;
                }
                written = true;
            }

            if !is_blank(&puzzle.notes) {
                Self::write_notes(dest, puzzle.notes.trim_end())?;
                written = true;
            }

            if written {
                writeln!(dest)?;
            }

            for (idx, _) in puzzle.saved_games.iter().enumerate() {
                self.write_saved_game(dest, puzzle, idx)?;
            }
        }

        Ok(())
    }

    fn construct_tagged(tag: &str, data: &str) -> Option<String> {
        (!is_blank(tag) && !is_blank(data))
            .then(|| format!("{}: {}", tag.trim(), single_line(data)))
    }

    /// Writes `notes`, quoting lines that readers could take for a board or moves.
    ///
    /// Floor-only lines, ie. `-----` used as a separator, are fine as they are. Neither
    /// [`SokReader`](super::SokReader) nor `SokobanYASC` read them as a board.
    fn write_notes<W>(dest: &mut W, notes: &str) -> Result<(), IoWriteError>
    where
        W: Write,
    {
        for line in notes.lines() {
            if is_ambiguous(line) && !is_floor_line(line) {
                writeln!(dest, "{}", quoted(line))?;
            } else {
                writeln!(dest, "{line}")?;
            }
        }

        Ok(())
    }

    fn write_collection_header<W>(
        &self, collection: &Collection, dest: &mut W,
    ) -> Result<(), IoWriteError>
    where
        W: Write,
    {
        if self.suppress_extra {
            return Ok(());
        }

        for line in SOK_HEADER.lines() {
            writeln!(dest, "{line}")?;
        }

        let mut some_written = false;

        if let Some(s) = Self::construct_tagged(DATE_CREATED, &collection.created_at) {
            writeln!(dest, "{s}")?;
            some_written = true;
        }

        if let Some(s) = Self::construct_tagged(DATE_OF_LAST_CHANGE, &collection.updated_at) {
            writeln!(dest, "{s}")?;
            some_written = true;
        }

        if some_written {
            writeln!(dest, "{}", RAW_FILE_NOTES.repeat(30))?;
        }

        if let Some(s) = Self::construct_tagged(COLLECTION, &collection.title) {
            writeln!(dest, "{s}")?;
        }

        if let Some(s) = Self::construct_tagged(AUTHOR, &collection.author) {
            writeln!(dest, "{s}")?;
        }

        if !is_blank(&collection.notes) {
            Self::write_notes(dest, collection.notes.trim())?;
        }

        // A title line has to be preceded by a blank line, otherwise the first puzzle loses its
        // title.
        writeln!(dest)?;

        Ok(())
    }
}

pub const SOK_HEADER: &str = r#####"::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
::         Sokoban (c) by Falcon Co., Ltd., Japan         ::
::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
::                    File Format 0.20                    ::
::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
::                                                        ::
:: File Notes                                  Optional   ::
:: Puzzle 1                                    Required   ::
::    Title                                    Optional*  ::
::    Board                                    See legend ::
::    Puzzle Notes                             Optional   ::
::    Saved Game or Solution 1                 Optional   ::
::      Title                                  Optional*  ::
::      Moves                                  See legend ::
::      Notes                                  Optional   ::
::    Saved Game or Solution 2                 Optional   ::
::    ... (more saved games and solutions)                ::
:: Puzzle 2                                    Optional   ::
:: ... (more puzzles)                                     ::
::                                                        ::
:: Remarks:                                               ::
::                                                        ::
:: File Notes                                             ::
::   File notes consist of unstructured text and          ::
::   key/value properties, such as "Author: Name".        ::
::                                                        ::
::   Lines beginning with "::" are comments intended only ::
::   for someone examining the file in a text editor and  ::
::   should not be displayed by the Sokoban program.      ::
::                                                        ::
::   The optional but recommended property                ::
::   "Collection: Name" assigns a name to the puzzle      ::
::   collection. This helps to preserve the collection's  ::
::   name when copied from a source, such as the          ::
::   internet, and pasted into a Sokoban program.         ::
::                                                        ::
:: Titles                                                 ::
::   A title line is the last non-blank text line before  ::
::   a board, saved game, or solution, provided the line  ::
::   is either preceded by a blank line or is the only    ::
::   text line in that position in the file.              ::
::                                                        ::
::   Title lines are optional unless a single or last     ::
::   text line from a preceding puzzle, saved game,       ::
::   solution, or file notes can be mistaken for a title  ::
::   line.                                                ::
::                                                        ::
:: Puzzle Notes                                           ::
::   Two special key/value pairs are supported in puzzle  ::
::   notes: "Title" and "Author", hence, titles can be    ::
::   specified either in a title line or as a key/value   ::
::   pair.                                                ::
::                                                        ::
::::::::::::::::::::::::::: Board ::::::::::::::::::::::::::
:: Legend.................:      :.................Legend ::
::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
:: Wall...................: #  # :...................Wall ::
:: Pusher.................: p  @ :.................Pusher ::
:: Pusher on goal square..: P  + :..Pusher on goal square ::
:: Box....................: b  $ :....................Box ::
:: Box on goal square.....: B  * :.....Box on goal square ::
:: Goal square............: .  . :............Goal square ::
:: Floor..................:      :..................Floor ::
:: Floor..................: -    :..................Floor ::
:: Floor..................: _    :..................Floor ::
::                                                        ::
:: Remarks:                                               ::
::                                                        ::
::   The first and last non-empty square in each row must ::
::   be a wall or a box on a goal. An empty interior row  ::
::   must be written with at least one "-" or "_".        ::
::                                                        ::
::::::::::::::::::::::::::: Moves ::::::::::::::::::::::::::
:: Legend.................:      :.................Legend ::
::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
:: Move pusher up.........: u  U :.......Push/pull box up ::
:: Move pusher down.......: d  D :.....Push/pull box down ::
:: Move pusher left.......: l  L :.....Push/pull box left ::
:: Move pusher right......: r  R :....Push/pull box right ::
:: Begin jump.............: [  ] :...............End jump ::
:: Begin pusher change....: {  } :......End pusher change ::
:: Current position.......: *  * :.......Current position ::
::                                                        ::
:: Remarks:                                               ::
::                                                        ::
::   Jumps and pulls appear only in reverse mode saved    ::
::   games and solutions. Jumps are used to move the      ::
::   pusher to the desired location before the reverse    ::
::   mode game begins.                                    ::
::                                                        ::
::   Reverse mode saved games and solutions must start    ::
::   with a jump, even if it is empty, e.g., "[]Urrd".    ::
::                                                        ::
::   Pusher changes apply only to puzzles with multiple   ::
::   pushers, such as Multiban. Moves inside the braces   ::
::   indicate the relative movement needed to switch from ::
::   the currently active pusher to the next active       ::
::   pusher. At the start of a game, a "{...}" sequence   ::
::   activates the pusher relative to the top-left        ::
::   pusher. For example: "{rddd}Urr{uul}uLU". If the     ::
::   top-left pusher is the first active pusher, the      ::
::   empty "{}" can be omitted.                           ::
::                                                        ::
::   The current position marker is optional and defaults ::
::   to the position after the last move.                 ::
::                                                        ::
::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::"#####;
