use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use super::json_file_format::{JsonReader, JsonWriter};
use super::slc_file_format::{SlcReader, SlcWriter};
use super::sok_file_format::{SokReader, SokWriter};
use super::{IoReadError, IoWriteError, ReaderSettings, WriterSettings};
use crate::game_board::is_readable_board;
use crate::{Collection, Tessellation};

/// All supported Sokoban file formats.
///
/// Depending on file format, following restrictions apply:
///
/// | File extension | restrictions                                                                            |
/// | -------------- | --------------------------------------------------------------------------------------- |
/// | `.sok`         | Any [`Tessellation`] puzzles, allows mixing different [`Tessellation`] in the same file |
/// | `.hsb`         | Only [`Hexoban`](Tessellation::Hexoban) puzzles                                         |
/// | `.tsb`         | Only [`Trioban`](Tessellation::Trioban) puzzles                                         |
/// | `.xsb`         | Only [`Sokoban`](Tessellation::Sokoban) puzzles                                         |
/// | `.txt`         | Only [`Sokoban`](Tessellation::Sokoban) puzzles                                         |
/// | `.slc`         | Only [`Sokoban`](Tessellation::Sokoban) puzzles                                         |
/// | `.json`        | Any [`Tessellation`] puzzles, allows mixing different [`Tessellation`] in the same file |
///
/// If file format restricts [`Tessellation`] of [`Puzzle`](crate::Puzzle) in it, `sokoban_elements`
/// will:
///
/// - refuse to save [`Puzzle`](crate::Puzzle) of different [`Tessellation`] into these files
/// - assume exact [`Tessellation`] for [`Puzzle`](crate::Puzzle) loaded from these files
///
/// If file format doesn't restrict [`Tessellation`] of [`Puzzle`](crate::Puzzle) in it,
/// `sokoban_elements` will allow and implement it too.
///
/// # Todo
///
/// - make writing of metadata optional
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
// `#[non_exhaustive]` makes adding a file format a non-breaking change. Matches inside this crate
// keep their exhaustiveness checking regardless.
#[non_exhaustive]
pub enum FileFormat {
    /// XML format associated with [Sokoban for Windows](https://www.sourcecode.se/sokoban/index.php).
    ///
    /// Files typically end with `.slc` extension.
    ///
    /// <div class="warning">
    ///
    /// This is lossy format:
    /// - it doesn't support writing any tessellation except [`Sokoban`](Tessellation::Sokoban)
    /// - it doesn't support writing [`Sokoban+`](crate::SokobanPlus), saved games, notes, etc...
    /// - [`Collection`] writer reports error if trying to write [`Puzzle`](crate::Puzzle) that is
    ///   not [`Sokoban`](Tessellation::Sokoban), but it silently skips writing unsupported data for
    ///   supported tessellation.
    ///
    /// </div>
    SokobanSLC,

    /// `XSokoban` file format.
    ///
    /// Files typically end with `.xsb` extension.
    ///
    /// <div class="warning">
    ///
    /// This is lossy format:
    /// - it doesn't support writing any tessellation except [`Sokoban`](Tessellation::Sokoban)
    /// - it doesn't support writing [`Sokoban+`](crate::SokobanPlus), saved games, notes, etc...
    /// - [`Collection`] writer reports error if trying to write [`Puzzle`](crate::Puzzle) that is
    ///   not [`Sokoban`](Tessellation::Sokoban), but it silently skips writing unsupported data for
    ///   supported tessellation!
    /// - titles that look like a board, moves or a tag are written in quotes, see
    ///   [`SokobanYASC`](Self::SokobanYASC)
    ///
    /// </div>
    Xsb,

    /// Same as [`FileFormat::Xsb`], different file extension.
    ///
    /// Files typically end with `.txt` extension.
    ///
    /// <div class="warning">
    ///
    /// This is lossy format:
    /// - it doesn't support writing any tessellation except [`Sokoban`](Tessellation::Sokoban)
    /// - it doesn't support writing [`Sokoban+`](crate::SokobanPlus), saved games, notes, etc...
    /// - [`Collection`] writer reports error if trying to write [`Puzzle`](crate::Puzzle) that is
    ///   not [`Sokoban`](Tessellation::Sokoban), but it silently skips writing unsupported data for
    ///   supported tessellation!
    /// - titles that look like a board, moves or a tag are written in quotes, see
    ///   [`SokobanYASC`](Self::SokobanYASC)
    ///
    /// </div>
    Txt,

    /// File format base on `Xsb` but for [`Hexoban`](Tessellation::Hexoban)
    /// puzzles.
    ///
    /// Files typically end with `.hsb`
    ///
    /// <div class="warning">
    ///
    /// This is lossy format:
    /// - it doesn't support writing any tessellation except [`Hexoban`](Tessellation::Hexoban)
    /// - it doesn't support writing [`Sokoban+`](crate::SokobanPlus), saved games, notes, etc...
    /// - [`Collection`] writer reports error if trying to write [`Puzzle`](crate::Puzzle) that is
    ///   not [`Hexoban`](Tessellation::Hexoban), but it silently skips writing unsupported data for
    ///   supported tessellation!
    /// - titles that look like a board, moves or a tag are written in quotes, see
    ///   [`SokobanYASC`](Self::SokobanYASC)
    ///
    /// </div>
    Hsb,

    /// File format base on `Xsb` but for [`Trioban`](Tessellation::Trioban)
    /// puzzles.
    ///
    /// Files typically end with `.tsb`
    ///
    /// <div class="warning">
    ///
    /// This is lossy format:
    /// - it doesn't support writing any tessellation except [`Trioban`](Tessellation::Trioban)
    /// - it doesn't support writing [`Sokoban+`](crate::SokobanPlus), saved games, notes, etc...
    /// - [`Collection`] writer reports error if trying to write [`Puzzle`](crate::Puzzle) that is
    ///   not [`Trioban`](Tessellation::Trioban), but it silently skips writing unsupported data for
    ///   supported tessellation.
    /// - titles that look like a board, moves or a tag are written in quotes, see
    ///   [`SokobanYASC`](Self::SokobanYASC)
    ///
    /// </div>
    Tsb,

    /// Plain text format defined by [SokobanYASC](https://sourceforge.net/projects/sokobanyasc/).
    ///
    /// Files typically end with `.sok` extension.
    ///
    /// This is most versatile file format because it supports saving complete [`Collection`],
    /// [`Puzzle`](crate::Puzzle) and [`SavedGame`](crate::SavedGame) info along with
    /// [`Sokoban+`](crate::SokobanPlus), differing [`Tessellation`]s in the same file, author
    /// and similar metadata etc..
    ///
    /// ```txt
    /// ::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
    /// ::         Sokoban (c) by Falcon Co., Ltd., Japan         ::
    /// ::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
    /// ::                    File Format 0.20                    ::
    /// ::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
    /// ::                                                        ::
    /// :: File Notes                                  Optional   ::
    /// :: Puzzle 1                                    Required   ::
    /// ::    Title                                    Optional*  ::
    /// ::    Board                                    See legend ::
    /// ::    Puzzle Notes                             Optional   ::
    /// ::    Saved Game or Solution 1                 Optional   ::
    /// ::      Title                                  Optional*  ::
    /// ::      Moves                                  See legend ::
    /// ::      Notes                                  Optional   ::
    /// ::    Saved Game or Solution 2                 Optional   ::
    /// ::    ... (more saved games and solutions)                ::
    /// :: Puzzle 2                                    Optional   ::
    /// :: ... (more puzzles)                                     ::
    /// ::                                                        ::
    /// :: Remarks:                                               ::
    /// ::                                                        ::
    /// :: File Notes                                             ::
    /// ::   File notes consist of unstructured text and          ::
    /// ::   key/value properties, such as "Author: Name".        ::
    /// ::                                                        ::
    /// ::   Lines beginning with "::" are comments intended only ::
    /// ::   for someone examining the file in a text editor and  ::
    /// ::   should not be displayed by the Sokoban program.      ::
    /// ::                                                        ::
    /// ::   The optional but recommended property                ::
    /// ::   "Collection: Name" assigns a name to the puzzle      ::
    /// ::   collection. This helps to preserve the collection's  ::
    /// ::   name when copied from a source, such as the          ::
    /// ::   internet, and pasted into a Sokoban program.         ::
    /// ::                                                        ::
    /// :: Titles                                                 ::
    /// ::   A title line is the last non-blank text line before  ::
    /// ::   a board, saved game, or solution, provided the line  ::
    /// ::   is either preceded by a blank line or is the only    ::
    /// ::   text line in that position in the file.              ::
    /// ::                                                        ::
    /// ::   Title lines are optional unless a single or last     ::
    /// ::   text line from a preceding puzzle, saved game,       ::
    /// ::   solution, or file notes can be mistaken for a title  ::
    /// ::   line.                                                ::
    /// ::                                                        ::
    /// :: Puzzle Notes                                           ::
    /// ::   Two special key/value pairs are supported in puzzle  ::
    /// ::   notes: "Title" and "Author", hence, titles can be    ::
    /// ::   specified either in a title line or as a key/value   ::
    /// ::   pair.                                                ::
    /// ::                                                        ::
    /// ::::::::::::::::::::::::::: Board ::::::::::::::::::::::::::
    /// :: Legend.................:      :.................Legend ::
    /// ::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
    /// :: Wall...................: #  # :...................Wall ::
    /// :: Pusher.................: p  @ :.................Pusher ::
    /// :: Pusher on goal square..: P  + :..Pusher on goal square ::
    /// :: Box....................: b  $ :....................Box ::
    /// :: Box on goal square.....: B  * :.....Box on goal square ::
    /// :: Goal square............: .  . :............Goal square ::
    /// :: Floor..................:      :..................Floor ::
    /// :: Floor..................: -    :..................Floor ::
    /// :: Floor..................: _    :..................Floor ::
    /// ::                                                        ::
    /// :: Remarks:                                               ::
    /// ::                                                        ::
    /// ::   The first and last non-empty square in each row must ::
    /// ::   be a wall or a box on a goal. An empty interior row  ::
    /// ::   must be written with at least one "-" or "_".        ::
    /// ::                                                        ::
    /// ::::::::::::::::::::::::::: Moves ::::::::::::::::::::::::::
    /// :: Legend.................:      :.................Legend ::
    /// ::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
    /// :: Move pusher up.........: u  U :.......Push/pull box up ::
    /// :: Move pusher down.......: d  D :.....Push/pull box down ::
    /// :: Move pusher left.......: l  L :.....Push/pull box left ::
    /// :: Move pusher right......: r  R :....Push/pull box right ::
    /// :: Begin jump.............: [  ] :...............End jump ::
    /// :: Begin pusher change....: {  } :......End pusher change ::
    /// :: Current position.......: *  * :.......Current position ::
    /// ::                                                        ::
    /// :: Remarks:                                               ::
    /// ::                                                        ::
    /// ::   Jumps and pulls appear only in reverse mode saved    ::
    /// ::   games and solutions. Jumps are used to move the      ::
    /// ::   pusher to the desired location before the reverse    ::
    /// ::   mode game begins.                                    ::
    /// ::                                                        ::
    /// ::   Reverse mode saved games and solutions must start    ::
    /// ::   with a jump, even if it is empty, e.g., "[]Urrd".    ::
    /// ::                                                        ::
    /// ::   Pusher changes apply only to puzzles with multiple   ::
    /// ::   pushers, such as Multiban. Moves inside the braces   ::
    /// ::   indicate the relative movement needed to switch from ::
    /// ::   the currently active pusher to the next active       ::
    /// ::   pusher. At the start of a game, a "{...}" sequence   ::
    /// ::   activates the pusher relative to the top-left        ::
    /// ::   pusher. For example: "{rddd}Urr{uul}uLU". If the     ::
    /// ::   top-left pusher is the first active pusher, the      ::
    /// ::   empty "{}" can be omitted.                           ::
    /// ::                                                        ::
    /// ::   The current position marker is optional and defaults ::
    /// ::   to the position after the last move.                 ::
    /// ::                                                        ::
    /// ::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
    /// ```
    ///
    /// # Special cases not covered by the specification
    ///
    /// Nothing in the format marks where a board or moves begin. Readers recognize them by their
    /// characters, and some of these characters are letters and digits. Titles and notes can
    /// therefore look like a board (`Bob`, `#1`) or like moves (`Dull`, `Sue`).
    ///
    /// A blank line always separates title, board, notes and moves, also when it has spaces in it.
    /// A space is a floor too, but a row with only spaces can't be told apart from a separator. A
    /// floor-only row has to have at least one visible floor, `-` or `_`. A line with only digits
    /// is neither a board nor moves, because digits only count what comes after them.
    ///
    /// When writing:
    ///
    /// - A title that looks like a board or moves is replaced by a default one, ie. `Level 1`. The
    ///   real title is written into notes as `Title: Bob`. Nothing is lost, because readers prefer
    ///   the title from notes.
    /// - A line in notes that looks like a board or moves is written in quotes, ie. `'Sue'`. The
    ///   quotes stay there when the file is read back. Lines like `-----` are not quoted.
    /// - The same is done with any title that has `:` or `=` in it, ie. `Level 1: Intro`. Readers
    ///   of this crate don't need it, except for real tags like `Author: Bob`. `SokobanYASC` does,
    ///   because it doesn't accept such title lines.
    /// - A board that would be read back as text is an error,
    ///   [`BoardNotAllowedByFileFormat`](crate::IoWriteErrorKind::BoardNotAllowedByFileFormat), and
    ///   nothing is written. See the rules for reading below. Blank boards are left out.
    /// - Line breaks in titles and other values that take one line are replaced by spaces.
    /// - A board row that has only floors is written with at least one `-`. If it is the first row,
    ///   the title is also written into notes. `SokobanYASC` doesn't treat that row as a part of
    ///   the board and would use it as the title.
    /// - Floors at the end of a row are not written, unless
    ///   [`print_visible_floor`](crate::WriterSettings::print_visible_floor) is `true` or the row
    ///   would have less than three tiles.
    /// - Saved games without moves are left out.
    /// - [`Collection::email`] and [`Collection::url`] are not written. Use [`Json`](Self::Json) to
    ///   keep them.
    /// - [`current_move_idx`](crate::SavedGame::current_move_idx) of a saved game is deliberately
    ///   not written, so after writing and reading back it is `0`. Use [`Json`](Self::Json) to keep
    ///   it.
    ///
    /// When reading:
    ///
    /// - The `*` marker in moves of a saved game sets its
    ///   [`current_move_idx`](crate::SavedGame::current_move_idx). Without the marker it is `0`,
    ///   and not the position after the last move as the specification says.
    /// - Consecutive lines are a board if at least three rows in them are at least three tiles wide
    ///   and have something besides floors. Anything smaller is text. `SokobanYASC` does the same.
    ///   When there is a pusher, only one of these rows has to be that wide, because floors at the
    ///   end of a row may be left out.
    /// - A board row starts with a wall or a box on goal, not counting floors before it. It doesn't
    ///   end with a digit. Any other line is text and the board ends there, even if there is no
    ///   blank line between them. `Mop` and `#1` directly above a board are its title.
    /// - An open board, with a row that starts with something else, is therefore read only in part
    ///   or as text. There is no error.
    /// - Lines that have only floors, ie. `-----`, are a board only together with other board rows.
    /// - A line has moves if all letters in it are moves in the [`Tessellation`] of the puzzle.
    ///   `Sue` is text in Sokoban puzzles. When tessellation of the puzzle is missing or wrong,
    ///   moves can become notes without an error.
    /// - Moves don't end with a digit, so `ur2` is text. Directly below other moves, only that line
    ///   is text.
    /// - `Dull` is a valid saved game in all tessellations, so it is always read as moves.
    /// - A line with a known tag, ie. `Title: Foo` or `Author: Name`, is never a title line. Other
    ///   lines with a colon can be, and so can `Game: 2`, because `2` is not a [`Tessellation`].
    ///
    /// [`Xsb`](Self::Xsb), [`Txt`](Self::Txt), [`Hsb`](Self::Hsb) and [`Tsb`](Self::Tsb) files are
    /// read in the same way. They are written without notes, so there a title that looks like a
    /// board, moves or a tag is written in quotes, ie. `'Bob'`. Titles like `Level 1: Intro` are
    /// written as they are.
    SokobanYASC,

    /// JSON serialized [`Collection`].
    ///
    /// Files typically end with `.json` extension.
    ///
    /// The document is exactly what `serde_json` produces for a [`Collection`] - there is no
    /// envelope and no version field - written pretty printed. It is lossless and unrestricted: it
    /// stores complete [`Collection`], [`Puzzle`](crate::Puzzle) and
    /// [`SavedGame`](crate::SavedGame) data along with [`Sokoban+`](crate::SokobanPlus), and it
    /// allows mixing [`Tessellation`]s in one file.
    /// [`SokobanYASC`](Self::SokobanYASC) also allows mixing them, but it doesn't keep everything,
    /// see "Special cases not covered by the specification" there. See the `# Serde` sections of
    /// those types for the shape of each.
    ///
    /// <div class="warning">
    ///
    /// Unlike the other formats, this one has no options:
    ///
    /// - [`WriterSettings::print_visible_floor`] and [`WriterSettings::wrap_savegame_lines_at`] are
    ///   ignored. `print_visible_floor` *has* to be: boards are always serialized with visible
    ///   floors, because trimming them loses board width.
    /// - [`ReaderSettings::legacy_sokoban_plus`] is ignored. `Sokoban+` is stored as typed arrays
    ///   rather than as text, so it has no `99` marker to reinterpret.
    ///
    /// Two reading quirks are worth knowing:
    ///
    /// - A board or saved game that fails to parse is reported as
    ///   [`JsonSyntaxError`](crate::IoReadErrorKind::JsonSyntaxError), not as
    ///   [`BoardSyntaxError`](crate::IoReadErrorKind::BoardSyntaxError), because `serde` flattens
    ///   the underlying error into a message. To tell malformed JSON apart from JSON this crate's
    ///   types rejected, downcast `Error::source` to `serde_json::Error` and inspect its
    ///   `classify()`.
    /// - Every field of [`Collection`] is optional, so any JSON object at all reads as a valid -
    ///   possibly empty - collection. That is not specific to this format: a `.sok` file with no
    ///   board in it also reads as an empty collection.
    ///
    /// </div>
    Json,
}

impl FileFormat {
    const SLC_EXT: &'static str = "slc";
    const TXT_EXT: &'static str = "txt";
    const HSB_EXT: &'static str = "hsb";
    const TSB_EXT: &'static str = "tsb";
    const XSB_EXT: &'static str = "xsb";
    const SOK_EXT: &'static str = "sok";
    const JSON_EXT: &'static str = "json";

    /// File extension for given file format.
    pub fn file_extension(&self) -> &str {
        match self {
            FileFormat::SokobanYASC => FileFormat::SOK_EXT,
            FileFormat::SokobanSLC => FileFormat::SLC_EXT,
            FileFormat::Txt => FileFormat::TXT_EXT,
            FileFormat::Xsb => FileFormat::XSB_EXT,
            FileFormat::Hsb => FileFormat::HSB_EXT,
            FileFormat::Tsb => FileFormat::TSB_EXT,
            FileFormat::Json => FileFormat::JSON_EXT,
        }
    }

    /// [`Some`] if file format restricts allowed [`Tessellation`], otherwise [`None`].
    pub fn restricted_to_tessellation(&self) -> Option<Tessellation> {
        match self {
            FileFormat::SokobanSLC | FileFormat::Xsb | FileFormat::Txt => {
                Some(Tessellation::Sokoban)
            }
            FileFormat::Tsb => Some(Tessellation::Trioban),
            FileFormat::Hsb => Some(Tessellation::Hexoban),
            FileFormat::SokobanYASC | FileFormat::Json => None,
        }
    }

    /// [`Some`] if there exists a [`FileFormat`] for file extension from `path`, otherwise
    /// [`None`].
    pub fn from_file_extension(path: impl AsRef<Path>) -> Option<Self> {
        let ext = path.as_ref().extension()?.to_ascii_lowercase();

        match ext.to_str()? {
            Self::SLC_EXT => Some(Self::SokobanSLC),
            Self::XSB_EXT => Some(Self::Xsb),
            Self::TXT_EXT => Some(Self::Txt),
            Self::HSB_EXT => Some(Self::Hsb),
            Self::TSB_EXT => Some(Self::Tsb),
            Self::SOK_EXT => Some(Self::SokobanYASC),
            Self::JSON_EXT => Some(Self::Json),
            _ => None,
        }
    }

    /// Loads [`Collection`].
    ///
    /// ⚠️ Expects source is UTF-8 encoded, but doesn't validate that expectation.
    ///
    /// # Examples
    ///
    /// Reading from file:
    ///
    /// ```rust, no_run
    /// use std::fs::File;
    /// use std::io::BufReader;
    /// use std::path::Path;
    ///
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), IoReadError> {
    /// let path = Path::new("Original and Extra.sok");
    /// let mut reader = BufReader::new(File::open(path)?);
    /// let settings = ReaderSettings::default();
    /// let collection = FileFormat::read(&mut reader, settings)?;
    /// #     Ok(())
    /// # }
    /// ```
    ///
    /// Reading from in-memory string:
    ///
    /// ```rust, no_run
    /// use std::io::Cursor;
    ///
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), IoReadError> {
    /// let mut settings = ReaderSettings::default();
    /// settings.file_format = FileFormat::Xsb;
    ///
    /// let data: String = "sokoban collection data read from elsewhere...".to_string();
    /// let mut reader = Cursor::new(data.as_bytes());
    ///
    /// let collection = FileFormat::read(&mut reader, settings)?;
    /// let puzzle = &collection.puzzles[0];
    /// #     Ok(())
    /// # }
    /// ```
    pub fn read<R>(src: &mut R, settings: ReaderSettings) -> Result<Collection, IoReadError>
    where
        R: BufRead,
    {
        let tessellation_hint = settings.file_format.restricted_to_tessellation();

        match settings.file_format {
            FileFormat::SokobanSLC => SlcReader::new().read(src),
            FileFormat::SokobanYASC
            | FileFormat::Xsb
            | FileFormat::Hsb
            | FileFormat::Tsb
            | FileFormat::Txt => {
                SokReader::new(tessellation_hint, settings.legacy_sokoban_plus).read(src)
            }
            FileFormat::Json => JsonReader::new().read(src),
        }
    }

    /// Loads [`Collection`] from file.
    ///
    /// ⚠️ [`ReaderSettings::file_format`] is ignored and is instead constructed from
    /// `src_file_path`.
    pub fn read_from_path(
        src_file_path: impl AsRef<Path>, settings: Option<ReaderSettings>,
    ) -> Result<Collection, IoReadError> {
        if let Some(file_format) = Self::from_file_extension(&src_file_path) {
            let mut reader = BufReader::new(File::open(&src_file_path)?);

            let settings = if let Some(s) = settings {
                ReaderSettings { file_format, ..s }
            } else {
                ReaderSettings {
                    file_format,
                    ..ReaderSettings::default()
                }
            };

            Self::read(&mut reader, settings)
        } else {
            let extension: String = match src_file_path.as_ref().extension() {
                Some(s) => s.to_string_lossy().to_string(),
                None => String::new(),
            };
            Err(IoReadError::new_invalid_extension_error(&extension))
        }
    }

    /// Writes [`Collection`].
    ///
    /// Assumes `dest` is not buffered.
    ///
    /// Nothing is written if [`Collection`] has a [`Puzzle`](crate::Puzzle) with [`Tessellation`]
    /// or a board that the file format doesn't allow.
    ///
    /// # Examples
    ///
    /// Write collection to file:
    ///
    /// ```rust, no_run
    /// use std::fs::File;
    /// use std::path::Path;
    ///
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), IoWriteError> {
    /// let collection = Collection::new();
    ///
    /// let settings = WriterSettings::default();
    /// let file_with_extension =
    ///     format!("Original and Extra.{}", settings.file_format.file_extension());
    /// let path = Path::new(&file_with_extension);
    /// let mut file = File::create(path)?;
    ///
    /// FileFormat::write(&mut file, &collection, settings)?;
    /// #     Ok(())
    /// # }
    /// ```
    ///
    /// Write collection to in-memory string:
    ///
    /// ```rust, no_run
    /// use std::io::Cursor;
    ///
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), IoWriteError> {
    /// let collection = Collection::new();
    ///
    /// let settings = WriterSettings::default();
    /// let mut bytes: Vec<u8> = Vec::new();
    /// let mut writer = Cursor::new(&mut bytes);
    ///
    /// FileFormat::write(&mut writer, &collection, settings)?;
    ///
    /// let collection_text = String::from_utf8(bytes).unwrap();
    /// #     Ok(())
    /// # }
    /// ```
    ///
    /// Write collection to stdout
    ///
    /// ```rust, no_run
    /// use sokoban_elements::*;
    ///
    /// # fn main() -> Result<(), IoWriteError> {
    /// let collection = Collection::new();
    /// let settings = WriterSettings::default();
    /// let mut stdout = std::io::stdout();
    /// FileFormat::write(&mut stdout, &collection, settings)?;
    /// #     Ok(())
    /// # }
    /// ```
    pub fn write<W>(
        dest: &mut W, collection: &Collection, settings: WriterSettings,
    ) -> Result<(), IoWriteError>
    where
        W: Write,
    {
        settings
            .file_format
            .check_puzzles(collection, settings.print_visible_floor)?;

        let mut dest = BufWriter::new(dest);

        match settings.file_format {
            FileFormat::SokobanSLC => SlcWriter::new().write_collection(collection, &mut dest),
            FileFormat::SokobanYASC => {
                SokWriter::new(false, settings).write_collection(collection, &mut dest)
            }
            FileFormat::Xsb | FileFormat::Hsb | FileFormat::Tsb | FileFormat::Txt => {
                SokWriter::new(true, settings).write_collection(collection, &mut dest)
            }
            FileFormat::Json => JsonWriter::new().write_collection(collection, &mut dest),
        }?;

        // Everything above wrote into the buffer, so this is where a failing `dest` is found out.
        // Leaving it to `BufWriter::drop()` would discard the error and report success.
        dest.flush().map_err(|e| IoWriteError::new_io_error(e, 0))
    }

    /// Writers don't check this on their own, so it has to be done before calling any of them.
    fn check_puzzles(
        self, collection: &Collection, print_visible_floor: bool,
    ) -> Result<(), IoWriteError> {
        for (puzzle_idx, puzzle) in collection.puzzles.iter().enumerate() {
            let tessellation = puzzle.board.tessellation();
            if self
                .restricted_to_tessellation()
                .is_some_and(|allowed| tessellation != allowed)
            {
                return Err(IoWriteError::new_variant_not_allowed_error(puzzle_idx, tessellation));
            }

            // Blank boards are left out of text formats, so they can't be misread.
            if self.recognizes_boards_by_characters()
                && !puzzle.board.is_blank()
                && !is_readable_board(&SokWriter::board_text(&puzzle.board, print_visible_floor))
            {
                return Err(IoWriteError::new_board_not_allowed_error(puzzle_idx));
            }
        }

        Ok(())
    }

    /// Tests if nothing in the file format marks where a board begins and ends.
    const fn recognizes_boards_by_characters(self) -> bool {
        match self {
            Self::SokobanYASC | Self::Xsb | Self::Txt | Self::Hsb | Self::Tsb => true,
            Self::SokobanSLC | Self::Json => false,
        }
    }

    /// Writes [`Collection`] to file.
    ///
    /// An existing file is overwritten. It is left as it is if [`Collection`] has a
    /// [`Puzzle`](crate::Puzzle) with [`Tessellation`] or a board that the file format doesn't allow.
    ///
    /// ⚠️ [`WriterSettings::file_format`] is ignored and is instead constructed from
    /// `dest_file_path`.
    pub fn save_to_file(
        collection: &Collection, dest_file_path: impl AsRef<Path>, settings: Option<WriterSettings>,
    ) -> Result<(), IoWriteError> {
        if let Some(file_format) = FileFormat::from_file_extension(&dest_file_path) {
            let settings = if let Some(s) = settings {
                WriterSettings { file_format, ..s }
            } else {
                WriterSettings {
                    file_format,
                    ..WriterSettings::default()
                }
            };

            // `write()` checks this too, but creating the file already deletes its old contents.
            file_format.check_puzzles(collection, settings.print_visible_floor)?;

            // Deliberately unbuffered: `write()` does its own buffering and flushes it. Wrapping
            // here too would add a second buffer that only `Drop` ever empties, discarding any
            // error it hit.
            let mut dest = File::create(&dest_file_path)?;

            FileFormat::write(&mut dest, collection, settings)
        } else {
            let extension: String = match dest_file_path.as_ref().extension() {
                Some(s) => s.to_string_lossy().to_string(),
                None => String::new(),
            };
            Err(IoWriteError::new_invalid_extension_error(&extension))
        }
    }
}

pub(in crate::io) trait FileFormatReader {
    fn read<R>(&mut self, src: &mut R) -> Result<Collection, IoReadError>
    where
        R: BufRead;
}

pub(in crate::io) trait FileFormatWriter {
    fn write_collection<W>(
        &self, collection: &Collection, dest: &mut W,
    ) -> Result<(), IoWriteError>
    where
        W: Write;
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::path::PathBuf;

    use super::*;
    use crate::{IoWriteErrorKind, Puzzle};

    macro_rules! tests_data_dir {
        () => {
            concat!(env!("CARGO_MANIFEST_DIR"), "/src/io/tests_data/")
        };
    }

    fn all_file_formats() -> Vec<FileFormat> {
        vec![
            FileFormat::SokobanYASC,
            FileFormat::SokobanSLC,
            FileFormat::Txt,
            FileFormat::Xsb,
            FileFormat::Hsb,
            FileFormat::Tsb,
            FileFormat::Json,
        ]
    }

    /// The lossless formats, ie. the ones that can hold a whole [`Collection`].
    fn lossless_file_formats() -> Vec<FileFormat> {
        vec![FileFormat::SokobanYASC, FileFormat::Json]
    }

    fn small_collection() -> Result<Collection, IoReadError> {
        let src_file_path = PathBuf::from(tests_data_dir!()).join("small_collection.sok");

        FileFormat::read_from_path(src_file_path, None)
    }

    /// Guards against a new [`FileFormat`] gaining an extension that
    /// [`from_file_extension()`](FileFormat::from_file_extension()) doesn't know: that lookup fails
    /// open, returning [`None`] rather than failing to compile.
    #[test]
    fn it_maps_every_file_extension_to_its_format() {
        for file_format in all_file_formats() {
            let path = format!("collection.{}", file_format.file_extension());

            assert_eq!(FileFormat::from_file_extension(&path), Some(file_format));
            assert_eq!(
                FileFormat::from_file_extension(path.to_uppercase()),
                Some(file_format)
            );
        }
    }

    #[test]
    fn when_extension_is_unknown_there_is_no_format() {
        assert_eq!(FileFormat::from_file_extension("collection.bin"), None);
        assert_eq!(FileFormat::from_file_extension("collection"), None);
        assert_eq!(FileFormat::from_file_extension(""), None);
    }

    /// Fails every write, but only once something is actually handed to it - which, behind a
    /// [`BufWriter`], is at flush time.
    struct FailingWriter;

    impl Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "no"))
        }

        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    /// A collection small enough to fit inside [`BufWriter`]'s buffer, so that nothing reaches the
    /// destination until that buffer is emptied.
    fn tiny_collection() -> Result<Collection, crate::BoardSyntaxError> {
        let mut collection = Collection::new();
        collection.puzzles.push(Puzzle {
            board:        crate::GameBoard::parsed("#####\n#@$.#\n#####", Tessellation::Sokoban)?,
            title:        "Tiny".to_string(),
            author:       String::new(),
            notes:        String::new(),
            saved_games:  Vec::new(),
            sokoban_plus: None,
        });

        Ok(collection)
    }

    fn with_trioban_puzzle() -> Result<Collection, crate::BoardSyntaxError> {
        let mut collection = tiny_collection()?;
        let mut puzzle = collection.puzzles[0].clone();
        puzzle.board = crate::GameBoard::parsed("#####\n#@$.#\n#####", Tessellation::Trioban)?;
        collection.puzzles.push(puzzle);

        Ok(collection)
    }

    #[test]
    fn when_tessellation_is_not_allowed_nothing_is_written()
    -> Result<(), Box<dyn std::error::Error>> {
        let collection = with_trioban_puzzle()?;

        for file_format in all_file_formats() {
            let Some(allowed) = file_format.restricted_to_tessellation() else {
                continue;
            };

            let mut data: Vec<u8> = Vec::new();
            let error = FileFormat::write(
                &mut data,
                &collection,
                WriterSettings {
                    file_format,
                    ..WriterSettings::default()
                },
            )
            .unwrap_err();

            let first_rejected = usize::from(allowed == Tessellation::Sokoban);
            assert_eq!(error.puzzle_idx(), first_rejected, "{file_format:?}");
            assert_eq!(
                error.kind(),
                &IoWriteErrorKind::VariantNotAllowedByFileFormat {
                    variant: collection.puzzles[first_rejected].board.tessellation(),
                },
                "{file_format:?}"
            );
            assert!(data.is_empty(), "{file_format:?}");
        }

        Ok(())
    }

    #[test]
    fn when_tessellation_is_not_allowed_existing_file_is_kept()
    -> Result<(), Box<dyn std::error::Error>> {
        let collection = with_trioban_puzzle()?;

        for file_format in [FileFormat::SokobanSLC, FileFormat::Xsb] {
            let file = tempfile::Builder::new()
                .suffix(&format!(".{}", file_format.file_extension()))
                .tempfile()?;
            std::fs::write(file.path(), "old contents")?;

            let result = FileFormat::save_to_file(&collection, file.path(), None);

            assert!(result.is_err(), "{file_format:?}");
            assert_eq!(std::fs::read_to_string(file.path())?, "old contents");
        }

        Ok(())
    }

    #[test]
    fn when_a_board_would_be_read_as_text_nothing_is_written()
    -> Result<(), Box<dyn std::error::Error>> {
        for (file_format, tessellation) in [
            (FileFormat::SokobanYASC, Tessellation::Sokoban),
            (FileFormat::Txt, Tessellation::Sokoban),
            (FileFormat::Xsb, Tessellation::Sokoban),
            (FileFormat::Hsb, Tessellation::Hexoban),
            (FileFormat::Tsb, Tessellation::Trioban),
            (FileFormat::SokobanSLC, Tessellation::Sokoban),
            (FileFormat::Json, Tessellation::Sokoban),
        ] {
            for board in ["-----", "-#-#-\n#-@-#\n-@-#-\n#-#-#", "-#-#-"] {
                let mut collection = tiny_collection()?;
                collection.puzzles[0].board =
                    crate::GameBoard::parsed("-#-#-\n#-@-#\n-#-#-", tessellation)?;
                let mut puzzle = collection.puzzles[0].clone();
                puzzle.board = crate::GameBoard::parsed(board, tessellation)?;
                collection.puzzles.push(puzzle);

                let mut data: Vec<u8> = Vec::new();
                let result = FileFormat::write(
                    &mut data,
                    &collection,
                    WriterSettings {
                        file_format,
                        ..WriterSettings::default()
                    },
                );

                // Blank boards are left out.
                if board == "-----"
                    || matches!(file_format, FileFormat::SokobanSLC | FileFormat::Json)
                {
                    result?;
                } else {
                    let error = result.unwrap_err();
                    assert_eq!(error.kind(), &IoWriteErrorKind::BoardNotAllowedByFileFormat);
                    assert_eq!(error.puzzle_idx(), 1);
                    assert!(data.is_empty(), "{file_format:?}");
                }
            }
        }

        Ok(())
    }

    /// What is checked has to be what is written, also without visible floors.
    #[test]
    fn boards_that_are_allowed_are_never_lost() -> Result<(), Box<dyn std::error::Error>> {
        for (file_format, tessellation) in [
            (FileFormat::SokobanYASC, Tessellation::Trioban),
            (FileFormat::Tsb, Tessellation::Trioban),
            (FileFormat::SokobanYASC, Tessellation::Sokoban),
            (FileFormat::Xsb, Tessellation::Sokoban),
        ] {
            for board in ["-#---\n#@$.#\n--#--", "#--\n#--\n###"] {
                let mut collection = tiny_collection()?;
                collection.puzzles[0].board = crate::GameBoard::parsed(board, tessellation)?;
                let file = tempfile::Builder::new()
                    .suffix(&format!(".{}", file_format.file_extension()))
                    .tempfile()?;

                FileFormat::save_to_file(&collection, file.path(), None)?;
                let reread = FileFormat::read_from_path(file.path(), None)?;

                assert_eq!(reread.puzzles, collection.puzzles, "{file_format:?} {board}");
            }
        }

        Ok(())
    }

    /// Writers write into a buffer, so a broken destination is only found out when that buffer is
    /// emptied. Left to `BufWriter::drop()`, the error is discarded and writing reports success.
    #[test]
    fn when_the_destination_fails_writing_reports_it() -> Result<(), Box<dyn std::error::Error>> {
        let collection = tiny_collection()?;

        for file_format in all_file_formats() {
            let result = FileFormat::write(
                &mut FailingWriter,
                &collection,
                WriterSettings {
                    file_format,
                    ..WriterSettings::default()
                },
            );

            assert!(result.is_err(), "{file_format:?} reported success");
        }

        Ok(())
    }

    #[test]
    fn it_reads_from_sources_that_cannot_seek() -> Result<(), IoReadError> {
        let mut source: &[u8] = b"Tiny\n\n#####\n#@$.#\n#####\n";
        let collection = FileFormat::read(&mut source, ReaderSettings::default())?;

        assert_eq!(collection.puzzles.len(), 1);

        Ok(())
    }

    #[test]
    fn it_round_trips_a_collection_through_write_and_read() -> Result<(), Box<dyn std::error::Error>>
    {
        let collection = small_collection()?;

        for file_format in lossless_file_formats() {
            let mut data: Vec<u8> = Vec::new();
            FileFormat::write(
                &mut data,
                &collection,
                WriterSettings {
                    file_format,
                    ..WriterSettings::default()
                },
            )?;

            let reread = FileFormat::read(
                &mut Cursor::new(data),
                ReaderSettings {
                    file_format,
                    ..ReaderSettings::default()
                },
            )?;

            assert_eq!(reread, collection, "failed for {file_format:?}");
        }

        Ok(())
    }

    /// Readers end a board at the first blank line, or skip lines without text, so a floor-only row
    /// written as a blank line would split the board or shrink it.
    #[test]
    fn it_round_trips_boards_with_floor_only_rows() -> Result<(), Box<dyn std::error::Error>> {
        // Hexoban text has its own layout, so every board is built from the same tiles instead.
        let source = crate::GameBoard::parsed(
            "-----\n#####\n#@$.#\n-----\n#####\n-----",
            Tessellation::Sokoban,
        )?;
        let tiles: Vec<_> = source.iter().map(|(_, tile)| tile).collect();

        for file_format in all_file_formats() {
            let tessellation = file_format
                .restricted_to_tessellation()
                .unwrap_or(Tessellation::Sokoban);
            let board = crate::GameBoard::parsed_from_tiles(
                &tiles,
                source.width(),
                source.height(),
                tessellation,
            )?;

            let mut collection = tiny_collection()?;
            collection.puzzles[0].board = board.clone();

            for print_visible_floor in [false, true] {
                let mut data: Vec<u8> = Vec::new();
                FileFormat::write(
                    &mut data,
                    &collection,
                    WriterSettings {
                        file_format,
                        print_visible_floor,
                        ..WriterSettings::default()
                    },
                )?;

                let reread = FileFormat::read(
                    &mut Cursor::new(data),
                    ReaderSettings {
                        file_format,
                        ..ReaderSettings::default()
                    },
                )?;
                let boards: Vec<_> = reread.puzzles.iter().map(|p| &p.board).collect();

                assert_eq!(boards, [&board], "failed for {file_format:?}");
            }
        }

        Ok(())
    }

    #[test]
    fn it_round_trips_a_collection_through_a_file() -> Result<(), Box<dyn std::error::Error>> {
        let collection = small_collection()?;

        for file_format in lossless_file_formats() {
            // The format is taken from the file extension, so a suffix-less temporary file would
            // be rejected as an unknown format.
            let file = tempfile::Builder::new()
                .suffix(&format!(".{}", file_format.file_extension()))
                .tempfile()?;

            FileFormat::save_to_file(&collection, file.path(), None)?;
            let reread = FileFormat::read_from_path(file.path(), None)?;

            assert_eq!(reread, collection, "failed for {file_format:?}");
        }

        Ok(())
    }
}
