// Generated code - `clippy::all` alone is not enough: the workspace lint table also
// enables pedantic, restriction and nursery lints, none of which are members of `all`.
#[allow(clippy::all, clippy::pedantic, clippy::restriction, clippy::nursery)]
mod grammar;

mod parser;

use std::error::Error;
use std::fmt::{Display, Formatter};

use parser::Parser;

/// String run-length decoding specialized for game boards and saved games.
///
/// Decoding only: this crate reads run-length encoded data but never writes it.
///
/// ```sok_file_format
/// ::   Boards may be run-length encoded (RLE), e.g.,        ::
/// ::   "###----p.#" may be encoded as "3#4-p.#", and        ::
/// ::   "#-#-#-##-#-#-#" may be encoded as "2(3(#-)#)".      ::
/// ::   A row cannot be split over multiple lines.           ::
/// ::                                                        ::
/// ::   Rows may be combined on a single line by using "|"   ::
/// ::   as a row separator, e.g., "--3#|3#-#|#pb.#|5#".      ::
/// ::   A "|" at the end of a line is optional and may be    ::
/// ::   omitted.                                             ::
/// ```
///
/// and
///
/// ```sok_file_format
/// ::   Moves may be run-length encoded, e.g., "3r4U" means  ::
/// ::   "rrrUUUU", and "2(3(dr)R)" means "drdrdrRdrdrdrR".   ::
/// ::   Each line must, however, have at least one proper    ::
/// ::   non-digit character. Spaces between moves are        ::
/// ::   allowed.                                             ::
/// ```
pub(crate) struct Rle {}

impl Rle {
    pub const GROUP_START: char = '(';
    pub const GROUP_END: char = ')';
    pub const EOL: char = '|';

    /// Decodes run-length encoded string.
    ///
    /// # Arguments
    ///
    /// - `input`
    ///   - must contain at least one non-digit character
    ///   - must not end with digit
    ///   - may contain recursive groups marked by [`GROUP_START`](Rle::GROUP_START) and
    ///     [`GROUP_END`](Rle::GROUP_END)
    ///   - whitespace is not skipped, it is treated as any other character
    /// - `drop_spaces`
    ///   - if true, filters decoded output dropping any ASCII whitespace
    pub fn decode(input: &str, drop_spaces: bool) -> Result<String, RleSyntaxError> {
        Parser::parse(input, drop_spaces)
    }
}

#[derive(Debug, Clone)]
enum RleSyntaxErrorKind {
    DecodingFailure { position: usize, input: String },
}

#[derive(Debug, Clone)]
pub(crate) struct RleSyntaxError(RleSyntaxErrorKind);

impl Display for RleSyntaxError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            RleSyntaxErrorKind::DecodingFailure { position, input } => {
                write!(
                    f,
                    "run length decoding syntax error, check that all pairs of opened parens \
                    '(' are correctly closed with ')', at {position}, in \"{input}\""
                )
            }
        }
    }
}

impl Error for RleSyntaxError {}
