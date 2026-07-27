use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Read, Seek, Write};
use std::path::Path;

use super::slc_file_format::{SlcReader, SlcWriter};
use super::sok_file_format::{SokReader, SokWriter};
use super::{IoReadError, IoWriteError, ReaderSettings, WriterSettings};
use crate::{Collection, Puzzle, Tessellation};

/// All supported Sokoban file formats.
///
/// Depending on file format, following restrictions apply:
///
/// | File extension | restrictions                                                                        |
/// | -------------- | ----------------------------------------------------------------------------------- |
/// | `.sok`         | Any [Tessellation] puzzles, allows mixing different [Tessellation] in the same file |
/// | `.hsb`         | Only [Hexoban](Tessellation::Hexoban) puzzles                                       |
/// | `.tsb`         | Only [Trioban](Tessellation::Trioban) puzzles                                       |
/// | `.xsb`         | Only [Sokoban](Tessellation::Sokoban) puzzles                                       |
/// | `.txt`         | Only [Sokoban](Tessellation::Sokoban) puzzles                                       |
/// | `.slc`         | Only [Sokoban](Tessellation::Sokoban) puzzles                                       |
///
/// If file format restricts [Tessellation] of [Puzzle](crate::Puzzle) in it, `sokoban_files` will:
///
/// - refuse to save [Puzzle](crate::Puzzle) of different [Tessellation] into these files
/// - assume exact [Tessellation] for [Puzzle](crate::Puzzle) loaded from these files
///
/// If file format doesn't restrict [Tessellation] of [Puzzle](crate::Puzzle) in it,
/// `sokoban_files` will allow and implement it too.
///
/// # Todo
///
/// - make writing of metadata optional
/// - make writer for individual Puzzles
///   - with optional metadata
///   - with optional saved games
/// - JSON file format?
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FileFormat {
    /// XML format associated with [Sokoban for Windows](https://www.sourcecode.se/sokoban/index.php).
    ///
    /// Files typically end with `.slc` extension.
    ///
    /// <div class="warning">
    ///
    /// This is lossy format:
    /// - it doesn't support writing any tessellation except [Sokoban](Tessellation::Sokoban)
    /// - it doesn't support writing [Sokoban+](crate::SokobanPlus), saved games, notes, etc...
    /// - [Collection] writer reports error if trying to write [Puzzle](crate::Puzzle) that is not
    ///   [Sokoban](Tessellation::Sokoban), but it silently skips writing unsupported data for
    ///   supported tessellation.
    ///
    /// </div>
    SokobanSLC,

    /// XSokoban file format.
    ///
    /// Files typically end with `.xsb` extension.
    ///
    /// <div class="warning">
    ///
    /// This is lossy format:
    /// - it doesn't support writing any tessellation except [Sokoban](Tessellation::Sokoban)
    /// - it doesn't support writing [Sokoban+](crate::SokobanPlus), saved games, notes, etc...
    /// - [Collection] writer reports error if trying to write [Puzzle](crate::Puzzle) that is not
    ///   [Sokoban](Tessellation::Sokoban), but it silently skips writing unsupported data for
    ///   supported tessellation!
    ///
    /// </div>
    Xsb,

    /// Same as [FileFormat::Xsb], different file extension.
    ///
    /// Files typically end with `.txt` extension.
    ///
    /// <div class="warning">
    ///
    /// This is lossy format:
    /// - it doesn't support writing any tessellation except [Sokoban](Tessellation::Sokoban)
    /// - it doesn't support writing [Sokoban+](crate::SokobanPlus), saved games, notes, etc...
    /// - [Collection] writer reports error if trying to write [Puzzle](crate::Puzzle) that is not
    ///   [Sokoban](Tessellation::Sokoban), but it silently skips writing unsupported data for
    ///   supported tessellation!
    ///
    /// </div>
    Txt,

    /// File format base on `Xsb` but for [Hexoban](Tessellation::Hexoban)
    /// puzzles.
    ///
    /// Files typically end with `.hsb`
    ///
    /// <div class="warning">
    ///
    /// This is lossy format:
    /// - it doesn't support writing any tessellation except [Hexoban](Tessellation::Hexoban)
    /// - it doesn't support writing [Sokoban+](crate::SokobanPlus), saved games, notes, etc...
    /// - [Collection] writer reports error if trying to write [Puzzle](crate::Puzzle) that is not
    ///   [Hexoban](Tessellation::Hexoban), but it silently skips writing unsupported data for
    ///   supported tessellation!
    ///
    /// </div>
    Hsb,

    /// File format base on `Xsb` but for [Trioban](Tessellation::Trioban)
    /// puzzles.
    ///
    /// Files typically end with `.tsb`
    ///
    /// <div class="warning">
    ///
    /// This is lossy format:
    /// - it doesn't support writing any tessellation except [Trioban](Tessellation::Trioban)
    /// - it doesn't support writing [Sokoban+](crate::SokobanPlus), saved games, notes, etc...
    /// - [Collection] writer reports error if trying to write [Puzzle](crate::Puzzle) that is not
    ///   [Trioban](Tessellation::Trioban), but it silently skips writing unsupported data for
    ///   supported tessellation.
    ///
    /// </div>
    Tsb,

    /// Plain text format defined by [SokobanYASC](https://sourceforge.net/projects/sokobanyasc/).
    ///
    /// Files typically end with `.sok` extension.
    ///
    /// This is most versatile file format because it supports saving complete [Collection],
    /// [Puzzle](crate::Puzzle) and [SavedGame](crate::SavedGame) info along with [Sokoban+](),
    /// differing [Tessellation]s in the same file, author and similar metadata etc..
    ///
    /// ```txt
    /// ::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
    /// ::         Sokoban (c) by Falcon Co., Ltd., Japan         ::
    /// ::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
    /// ::                    File Format 0.17                    ::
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
    /// ::   key/value properties, such as "Author: Name". Lines  ::
    /// ::   beginning with "::" are comments meant to be read    ::
    /// ::   only by a person examining the file in a text        ::
    /// ::   editor, and should not be displayed by the Sokoban   ::
    /// ::   program.                                             ::
    /// ::                                                        ::
    /// ::   The optional but recommended property                ::
    /// ::   "Collection: Name" assigns a name to the puzzle      ::
    /// ::   collection. When a collection is copied from the     ::
    /// ::   internet, for example, and pasted into a Sokoban     ::
    /// ::   program, this information allows the collection to   ::
    /// ::   be saved with the proper name.                       ::
    /// ::                                                        ::
    /// :: Titles                                                 ::
    /// ::   A title line is the last non-blank text line before  ::
    /// ::   a board, a saved game, or a solution, provided the   ::
    /// ::   line is preceded  by a blank line or it is the only  ::
    /// ::   text line at this position in the file.              ::
    /// ::                                                        ::
    /// ::   Title lines are optional unless a single or a last   ::
    /// ::   text line from a preceding puzzle, saved game,       ::
    /// ::   solution, or file header can be mistaken for a title ::
    /// ::   line.                                                ::
    /// ::                                                        ::
    /// :: Puzzle Notes                                           ::
    /// ::   Two special key/value pairs are supported in puzzle  ::
    /// ::   notes: "Title" and "Author", hence, titles can       ::
    /// ::   either come from a title line or from a key/value    ::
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
    /// :: Floor..................: -  _ :..................Floor ::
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
    /// ::   Moves may be run-length encoded, e.g., "3r4U" means  ::
    /// ::   "rrrUUUU", and "2(3(dr)R)" means "drdrdrRdrdrdrR".   ::
    /// ::   Each line must, however, have at least one proper    ::
    /// ::   non-digit character. Spaces between moves are        ::
    /// ::   allowed.                                             ::
    /// ::                                                        ::
    /// ::   Jumps and pulls: Only in reverse mode saved games    ::
    /// ::   and solutions.                                       ::
    /// ::                                                        ::
    /// ::   Reverse mode saved games and solutions must begin    ::
    /// ::   with a jump, even if it is empty. An example:        ::
    /// ::   "[]U[rr]d".                                          ::
    /// ::                                                        ::
    /// ::   Pusher changes: Only in puzzles with multiple        ::
    /// ::   pushers, e.g., Multiban. Moves inside the braces     ::
    /// ::   depict the relative movement to get from the         ::
    /// ::   currently active pusher to the next active pusher.   ::
    /// ::   At game start, a "{...}" sequence activates the      ::
    /// ::   pusher relative to the top-left pusher. An example:  ::
    /// ::   "{rddd}Urr{uul}uLU". If the top-left pusher is the   ::
    /// ::   first active pusher, then the empty "{}" can be      ::
    /// ::   omitted.                                             ::
    /// ::                                                        ::
    /// ::   The current position is optional and defaults to the ::
    /// ::   position after the last move.                        ::
    /// ::                                                        ::
    /// ::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::
    /// ```
    SokobanYASC,
}

impl FileFormat {
    const SLC_EXT: &'static str = "slc";
    const TXT_EXT: &'static str = "txt";
    const HSB_EXT: &'static str = "hsb";
    const TSB_EXT: &'static str = "tsb";
    const XSB_EXT: &'static str = "xsb";
    const SOK_EXT: &'static str = "sok";

    /// File extension for given file format.
    pub fn file_extension(&self) -> &str {
        match self {
            FileFormat::SokobanYASC => FileFormat::SOK_EXT,
            FileFormat::SokobanSLC => FileFormat::SLC_EXT,
            FileFormat::Txt => FileFormat::TXT_EXT,
            FileFormat::Xsb => FileFormat::XSB_EXT,
            FileFormat::Hsb => FileFormat::HSB_EXT,
            FileFormat::Tsb => FileFormat::TSB_EXT,
        }
    }

    /// [Some] if file format restricts allowed [Tessellation], otherwise [None].
    pub fn restricted_to_tessellation(&self) -> Option<Tessellation> {
        match self {
            FileFormat::SokobanSLC => Some(Tessellation::Sokoban),
            FileFormat::Xsb => Some(Tessellation::Sokoban),
            FileFormat::Txt => Some(Tessellation::Sokoban),
            FileFormat::Tsb => Some(Tessellation::Trioban),
            FileFormat::Hsb => Some(Tessellation::Hexoban),
            FileFormat::SokobanYASC => None,
        }
    }

    /// [Some] if there exists a [FileFormat] for file extension from `path`, otherwise [None].
    pub fn from_file_extension(path: impl AsRef<Path>) -> Option<Self> {
        let ext = path.as_ref().extension()?.to_ascii_lowercase();

        match ext.to_str()? {
            Self::SLC_EXT => Some(Self::SokobanSLC),
            Self::XSB_EXT => Some(Self::Xsb),
            Self::TXT_EXT => Some(Self::Txt),
            Self::HSB_EXT => Some(Self::Hsb),
            Self::TSB_EXT => Some(Self::Tsb),
            Self::SOK_EXT => Some(Self::SokobanYASC),
            _ => None,
        }
    }

    /// Loads [Collection].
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
    /// use sokoban_files::*;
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
    /// use sokoban_files::*;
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
        R: Read + BufRead + Seek,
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
        }
    }

    /// Loads [Collection] from file.
    ///
    /// ⚠️ [ReaderSettings::file_format] is ignored and is instead constructed from `src_file_path`.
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

    /// Writes [Collection].
    ///
    /// Assumes `dest` is not buffered.
    ///
    /// # Examples
    ///
    /// Write collection to file:
    ///
    /// ```rust, no_run
    /// use std::fs::File;
    /// use std::path::Path;
    ///
    /// use sokoban_files::*;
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
    /// use sokoban_files::*;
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
    /// use sokoban_files::*;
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
        let mut dest = BufWriter::new(dest);

        let restrict_tessellation = settings.file_format.restricted_to_tessellation();

        match settings.file_format {
            FileFormat::SokobanSLC => SlcWriter::new().write_collection(collection, &mut dest),
            FileFormat::SokobanYASC => {
                SokWriter::new(None, false, settings).write_collection(collection, &mut dest)
            }
            FileFormat::Xsb | FileFormat::Hsb | FileFormat::Tsb | FileFormat::Txt => {
                SokWriter::new(restrict_tessellation, true, settings)
                    .write_collection(collection, &mut dest)
            }
        }
    }

    /// Writes [Collection] to file.
    ///
    /// ⚠️ [WriterSettings::file_format] is ignored and is instead constructed from
    /// `dest_file_path`.
    pub fn save_to_file(
        &self, collection: &Collection, dest_file_path: impl AsRef<Path>,
        settings: Option<WriterSettings>,
    ) -> Result<(), IoWriteError> {
        if let Some(file_format) = FileFormat::from_file_extension(&dest_file_path) {
            let mut dest = BufWriter::new(File::create(&dest_file_path)?);

            let settings = if let Some(s) = settings {
                WriterSettings { file_format, ..s }
            } else {
                WriterSettings {
                    file_format,
                    ..WriterSettings::default()
                }
            };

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
        R: Read + BufRead + Seek;
}

pub(in crate::io) trait FileFormatWriter {
    fn write_collection<W>(
        &self, collection: &Collection, dest: &mut W,
    ) -> Result<(), IoWriteError>
    where
        W: Write;

    #[allow(dead_code)]
    fn write_puzzle<W>(
        &self, puzzle: &Puzzle, puzzle_idx: usize, dest: &mut W,
    ) -> Result<(), IoWriteError>
    where
        W: Write;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_file_formats() -> Vec<FileFormat> {
        vec![
            FileFormat::SokobanYASC,
            FileFormat::SokobanSLC,
            FileFormat::Txt,
            FileFormat::Xsb,
            FileFormat::Hsb,
            FileFormat::Tsb,
        ]
    }

    /// Guards against a new [FileFormat] gaining an extension that
    /// [from_file_extension()](FileFormat::from_file_extension()) doesn't know: that lookup fails
    /// open, returning [None] rather than failing to compile.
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
}
