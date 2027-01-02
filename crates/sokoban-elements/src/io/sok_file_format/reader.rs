use std::io::BufRead;
use std::mem;

use itertools::Itertools;
use regex::Regex;

use super::super::errors::IoReadError;
use super::super::file_format::FileFormatReader;
use super::helpers::{
    AUTHOR, BOXORDER, COLLECTION, CollectionData, DATE_CREATED, DATE_OF_LAST_CHANGE, GOALORDER,
    KNOWN_TAGS, NumberedLine, PuzzleData, RAW_FILE_NOTES, SOLVER, SavedGameData, TAG_DELIMITERS,
    TITLE, VARIANT,
};
use crate::game_board::{is_board_block, is_board_row};
use crate::saved_game::{ends_with_digit, is_moves_block, is_moves_line};
use crate::utilities::is_blank;
use crate::{Collection, Tessellation};

/// Reads `.sok` and the other text formats.
///
/// Nothing in these formats marks where a board or moves begin, so they are recognized by their
/// characters. That is done once, for the whole file, by splitting it into blocks:
///
/// 1. [`split_into_puzzles()`](Self::split_into_puzzles()) takes consecutive lines that can be
///    board rows. They are a board if [`is_board_block()`] says so, otherwise they are text.
/// 2. [`split_into_saved_games()`](Self::split_into_saved_games()) does the same for moves, in text
///    between two boards. Tessellation of the puzzle has to be known by then.
/// 3. Titles and tags are then taken out of the remaining text, and what is left are notes.
///
/// A single line is never enough to tell a board from a title. See
/// `doc/dev-notes/file-formats.md` for the reasons, and for what `SokobanYASC` does.
///
/// # Todo
///
/// - add url / email tags?
/// - when reading titles read "Title" but then check if it is the same as "title line"
pub struct SokReader {
    data:                CollectionData,
    notes_parser:        SokNotesTags,
    legacy_sokoban_plus: bool,
}

impl FileFormatReader for SokReader {
    fn read<R>(&mut self, src: &mut R) -> Result<Collection, IoReadError>
    where
        R: BufRead,
    {
        self.read_and_split(src)?;
        self.parse_title_lines();
        self.parse_notes()?;
        self.data.create_collection(self.legacy_sokoban_plus)
    }
}

impl SokReader {
    // Uses `tessellation_hint` for any encountered [`Puzzle`] that doesn't have
    // associated tessellation info.
    //
    // If provided `tessellation_hint` is [`None`], these puzzles` will use
    // [`Sokoban`](Tessellation::Sokoban).
    pub fn new(tessellation_hint: Option<Tessellation>, legacy_sokoban_plus: bool) -> Self {
        Self {
            legacy_sokoban_plus,
            data: CollectionData::new(tessellation_hint),
            notes_parser: SokNotesTags::new(),
        }
    }

    fn read_and_split<R>(&mut self, src: &mut R) -> Result<(), IoReadError>
    where
        R: BufRead,
    {
        let mut lines: Vec<NumberedLine> = Vec::new();

        for (number, line) in (1..).zip(src.lines()) {
            lines.push(NumberedLine { ln: line?, number });
        }

        self.split_into_puzzles(&lines);

        Ok(())
    }

    /// Splits `lines` into puzzles, and the text after each board into its saved games and notes.
    fn split_into_puzzles(&mut self, lines: &[NumberedLine]) {
        let mut text_after_boards: Vec<Vec<NumberedLine>> = Vec::new();

        for run in lines.chunk_by(|l, r| is_board_row(&l.ln) == is_board_row(&r.ln)) {
            let text = run.iter().map(|num_ln| &num_ln.ln).join("\n");

            if is_board_row(&run[0].ln) && is_board_block(&text) {
                let mut puzzle = PuzzleData::new(run[0].number);
                puzzle.board = text;
                self.data.puzzles.push(puzzle);
                text_after_boards.push(Vec::new());
            } else {
                text_after_boards
                    .last_mut()
                    .unwrap_or(&mut self.data.notes)
                    .extend_from_slice(run);
            }
        }

        let header_tessellation = self
            .notes_parser
            .find_tessellation(&self.data.notes)
            .or(self.data.header_tessellation_hint)
            .unwrap_or(Tessellation::Sokoban);

        for (puzzle, text) in self.data.puzzles.iter_mut().zip(text_after_boards) {
            puzzle.tessellation = self
                .notes_parser
                .find_puzzle_tessellation(&text, header_tessellation);
            Self::split_into_saved_games(puzzle, &text);
        }
    }

    fn split_into_saved_games(puzzle: &mut PuzzleData, lines: &[NumberedLine]) {
        let is_moves = |num_ln: &NumberedLine| is_moves_line(&num_ln.ln, puzzle.tessellation);

        for run in lines.chunk_by(|l, r| is_moves(l) == is_moves(r)) {
            // Moves can't end with a digit. Lines that do are notes, ie. `r1` directly below moves.
            let moves_len = run
                .iter()
                .rposition(|num_ln| !ends_with_digit(&num_ln.ln))
                .map_or(0, |idx| idx + 1);
            let (moves_lines, _) = run.split_at(moves_len);
            let moves = moves_lines.iter().map(|num_ln| num_ln.ln.trim()).join("");

            let text = if is_moves(&run[0]) && is_moves_block(&moves) {
                let mut saved_game = SavedGameData::new(run[0].number);
                saved_game.moves = moves;
                puzzle.saved_games.push(saved_game);
                &run[moves_len..]
            } else {
                run
            };

            puzzle
                .saved_games
                .last_mut()
                .map_or(&mut puzzle.notes, |saved_game| &mut saved_game.notes)
                .extend_from_slice(text);
        }
    }

    fn parse_notes(&mut self) -> Result<bool, IoReadError> {
        self.notes_parser
            .extract_collection_attributes(&mut self.data)?;
        Self::cleanup_whitespace(&mut self.data.notes);

        for puzzle in &mut self.data.puzzles {
            self.notes_parser.extract_puzzle_attributes(puzzle)?;

            for save_game in &mut puzzle.saved_games {
                self.notes_parser.extract_save_game_attributes(save_game);
                Self::cleanup_whitespace(&mut save_game.notes);
            }

            Self::cleanup_whitespace(&mut puzzle.notes);
        }
        Ok(true)
    }

    fn parse_title_lines(&mut self) {
        let puzzles_len = self.data.puzzles.len();
        for puzzle_idx in 0..puzzles_len {
            let title = Self::get_and_remove_title_line(Self::choose_ref_notes_before_puzzle(
                &mut self.data,
                puzzle_idx,
            ));
            self.data.puzzles[puzzle_idx].title = title;

            let saves_len = self.data.puzzles[puzzle_idx].saved_games.len();
            for save_idx in 0..saves_len {
                let title = Self::get_and_remove_title_line(
                    Self::choose_ref_notes_before_save_game(&mut self.data, puzzle_idx, save_idx),
                );
                self.data.puzzles[puzzle_idx].saved_games[save_idx].title = title;
            }
        }
    }

    fn choose_ref_notes_before_puzzle(
        data: &mut CollectionData, puzzle_idx: usize,
    ) -> &mut Vec<NumberedLine> {
        if puzzle_idx == 0 {
            &mut data.notes
        } else {
            let previous_puzzle = &mut data.puzzles[puzzle_idx - 1];
            if previous_puzzle.saved_games.is_empty() {
                &mut previous_puzzle.notes
            } else {
                let last_idx = previous_puzzle.saved_games.len() - 1;
                &mut previous_puzzle.saved_games[last_idx].notes
            }
        }
    }

    fn choose_ref_notes_before_save_game(
        data: &mut CollectionData, puzzle_idx: usize, saved_game_idx: usize,
    ) -> &mut Vec<NumberedLine> {
        let puzzle = &mut data.puzzles[puzzle_idx];
        if saved_game_idx == 0 {
            &mut puzzle.notes
        } else {
            &mut puzzle.saved_games[saved_game_idx - 1].notes
        }
    }

    fn get_and_remove_title_line(notes: &mut Vec<NumberedLine>) -> String {
        // :: Titles                                                 ::
        // ::   A title line is the last non-blank text line before  ::
        // ::   a board, a saved game, or a solution, provided the   ::
        // ::   line is preceded by a blank line or it is the only   ::
        // ::   text line at this position in the file.              ::
        // ::                                                        ::
        // ::   Title lines are optional unless a single or a last   ::
        // ::   text line from a preceding puzzle, saved game,       ::
        // ::   solution, or file header can be mistaken for a title ::
        // ::   line.                                                ::
        let candidate_index = notes.iter().rposition(|num_ln| !is_blank(&num_ln.ln));

        match candidate_index {
            Some(idx) => {
                let mut preceding_index: Option<usize> = None;
                if idx > 0 {
                    preceding_index = Some(idx - 1);
                }

                let mut following_index: Option<usize> = None;
                if idx < notes.len() - 1 {
                    following_index = Some(idx + 1);
                }

                let preceding_ok = if let Some(pi) = preceding_index {
                    is_blank(&notes[pi].ln)
                } else {
                    true
                };
                let following_ok = if let Some(fi) = following_index {
                    is_blank(&notes[fi].ln)
                } else {
                    true
                };

                // `Title: Foo` directly below a board belongs to that board. Without this test it
                // would be the title line of the next one.
                if preceding_ok && following_ok && !is_tag_line(&notes[idx].ln) {
                    let title_line = notes[idx].ln.trim().to_string();
                    notes.remove(idx);
                    title_line
                } else {
                    String::new()
                }
            }
            None => String::new(),
        }
    }

    fn cleanup_whitespace(notes: &mut Vec<NumberedLine>) {
        let mut cleaned: Vec<NumberedLine> = Vec::new();

        for num_ln in notes
            .iter_mut()
            .dedup_by(|l, r| is_blank(&l.ln) && is_blank(&r.ln))
        {
            cleaned.push(NumberedLine {
                number: num_ln.number,
                ln:     mem::take(&mut num_ln.ln),
            });
        }

        if !cleaned.is_empty() && is_blank(&cleaned[0].ln) {
            cleaned.remove(0);
        }

        if !cleaned.is_empty() && is_blank(cleaned.last().map_or("", |l| &l.ln)) {
            cleaned.pop();
        }

        mem::swap(&mut cleaned, notes);
    }
}

/// Tests if `line` is one of the tags that [`SokReader`] takes out of notes, ie. `Author: Name`.
///
/// Any other text with a colon, ie. `Level 1: Intro`, can be a title. So can `Game: 2`, because `2`
/// is not a tessellation.
pub(super) fn is_tag_line(line: &str) -> bool {
    line.split_once(TAG_DELIMITERS).is_some_and(|(tag, value)| {
        let tag = tag.trim();

        if tag.eq_ignore_ascii_case(VARIANT) {
            SokNotesTags::tessellation_named(value).is_some()
        } else {
            KNOWN_TAGS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(tag))
        }
    })
}

struct SokNotesTags {
    tag_splitter: Regex,
}

impl SokNotesTags {
    #[expect(clippy::expect_used)]
    pub fn new() -> Self {
        Self {
            tag_splitter: Regex::new(&format!(
                "(?<tag>.*?)[{}](?<value>.*)",
                TAG_DELIMITERS.iter().join("")
            ))
            .expect("Bug: failed to construct Regex!"),
        }
    }

    /// `None` also when the name is not known. That line may be a title, and titles are not known
    /// yet. If it isn't one, taking tags out of notes reports the error.
    fn tessellation_from(&self, line: &NumberedLine) -> Option<Tessellation> {
        self.get_tag_data(VARIANT, &line.ln)
            .and_then(|name| Self::tessellation_named(&name))
    }

    /// Tessellation from the last `Game:` tag in `lines`.
    pub fn find_tessellation(&self, lines: &[NumberedLine]) -> Option<Tessellation> {
        lines
            .iter()
            .rev()
            .find_map(|line| self.tessellation_from(line))
    }

    /// Tessellation of the puzzle with this text after its board.
    ///
    /// Only tags above the first saved game count, because the ones below it are notes of that
    /// saved game.
    pub fn find_puzzle_tessellation(
        &self, lines: &[NumberedLine], default: Tessellation,
    ) -> Tessellation {
        let mut tessellation = default;

        for line in lines {
            if let Some(t) = self.tessellation_from(line) {
                tessellation = t;
            } else if is_moves_line(&line.ln, tessellation) && is_moves_block(&line.ln) {
                break;
            }
        }

        tessellation
    }

    pub fn is_raw_file_notes_line(line: &str) -> bool { line.starts_with(RAW_FILE_NOTES) }

    pub fn get_tag_data(&self, tag: &str, line: &str) -> Option<String> {
        let caps = self.tag_splitter.captures(line)?;
        (tag.to_lowercase().trim() == caps["tag"].to_lowercase().trim())
            .then(|| caps["value"].trim().to_string())
    }

    pub fn extract_collection_attributes(
        &self, dest: &mut CollectionData,
    ) -> Result<bool, IoReadError> {
        let mut remaining_lines: Vec<NumberedLine> = Vec::new();

        for line in &mut dest.notes {
            if let Some(s) = self.get_tag_data(TITLE, &line.ln) {
                dest.title = s;
            } else if let Some(s) = self.get_tag_data(AUTHOR, &line.ln) {
                dest.author = s;
            } else if let Some(s) = self.get_tag_data(COLLECTION, &line.ln) {
                dest.title = s;
            } else if let Some(s) = self.get_tag_data(DATE_CREATED, &line.ln) {
                dest.created_at = s;
            } else if let Some(s) = self.get_tag_data(DATE_OF_LAST_CHANGE, &line.ln) {
                dest.updated_at = s;
            } else if let Some(s) = self.get_tag_data(VARIANT, &line.ln) {
                let tessellation = Self::parse_tessellation_str(line.number, s.as_str())?;
                dest.was_tessellation_in_header = true;
                dest.header_tessellation_hint = Some(tessellation);
            } else if !Self::is_raw_file_notes_line(&line.ln) && !is_blank(&line.ln) {
                remaining_lines.push(NumberedLine {
                    number: line.number,
                    ln:     mem::take(&mut line.ln),
                });
            }
        }

        mem::swap(&mut dest.notes, &mut remaining_lines);
        Ok(true)
    }

    /// Except for tessellation, which has to be known before this. Here it is only an error when
    /// its name is not known. See
    /// [`find_puzzle_tessellation()`](Self::find_puzzle_tessellation()).
    pub fn extract_puzzle_attributes(&self, dest: &mut PuzzleData) -> Result<(), IoReadError> {
        let mut remaining_lines: Vec<NumberedLine> = Vec::new();

        for line in &mut dest.notes {
            if let Some(s) = self.get_tag_data(TITLE, &line.ln) {
                dest.title = s;
            } else if let Some(s) = self.get_tag_data(AUTHOR, &line.ln) {
                dest.author = s;
            } else if let Some(s) = self.get_tag_data(BOXORDER, &line.ln) {
                dest.boxorder = s;
                dest.boxorder_ln_number = line.number;
            } else if let Some(s) = self.get_tag_data(GOALORDER, &line.ln) {
                dest.goalorder = s;
                dest.goalorder_ln_number = line.number;
            } else if let Some(s) = self.get_tag_data(VARIANT, &line.ln) {
                Self::parse_tessellation_str(line.number, &s)?;
            } else {
                remaining_lines.push(NumberedLine {
                    number: line.number,
                    ln:     mem::take(&mut line.ln),
                });
            }
        }

        mem::swap(&mut dest.notes, &mut remaining_lines);
        Ok(())
    }

    pub fn extract_save_game_attributes(&self, dest: &mut SavedGameData) {
        let mut remaining_lines: Vec<NumberedLine> = Vec::new();

        for line in &mut dest.notes {
            if let Some(s) = self.get_tag_data(TITLE, &line.ln) {
                dest.title = s;
            } else if let Some(s) = self.get_tag_data(AUTHOR, &line.ln) {
                dest.solver = s;
            } else if let Some(s) = self.get_tag_data(SOLVER, &line.ln) {
                dest.solver = s;
            } else {
                remaining_lines.push(NumberedLine {
                    number: line.number,
                    ln:     mem::take(&mut line.ln),
                });
            }
        }

        mem::swap(&mut dest.notes, &mut remaining_lines);
    }

    // The one place a new `Tessellation` variant slips through the compiler. Its counterpart,
    // `SokWriter::variant_name()`, matches on the variant itself and so has to gain an arm - this
    // matches on text and keeps compiling, which means the crate would write a tessellation name it
    // then refuses to read back. Nothing fails until a round trip.
    fn tessellation_named(name: &str) -> Option<Tessellation> {
        match name.trim().to_lowercase().as_str() {
            "hexoban" => Some(Tessellation::Hexoban),
            "octoban" => Some(Tessellation::Octoban),
            "trioban" => Some(Tessellation::Trioban),
            "sokoban" | "" => Some(Tessellation::Sokoban),
            _ => None,
        }
    }

    fn parse_tessellation_str(ln_number: usize, value: &str) -> Result<Tessellation, IoReadError> {
        Self::tessellation_named(value)
            .ok_or_else(|| IoReadError::new_unknown_tessellation_error(ln_number, value))
    }
}
