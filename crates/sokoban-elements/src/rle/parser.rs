// Regenerate grammar:
//
// ```
// peginator-cli --railroad src/rle/grammar.peg > doc/img/rle_grammar.svg
// peginator-cli src/rle/grammar.peg | rustfmt +nightly > src/rle/grammar.rs
// ```
//
// Grammar described by these rules is similar to following Peg.JS grammar
// (pegsh http://phrogz.net/js/pegsh/):
//
// ```
// grammar               = atoms_or_rle_or_group+
// atoms_or_rle_or_group = atoms / rle_chunk / group
// atom_or_group         = atom / group
// rle_chunk             = count atom_or_group
// group                 = "(" atoms_or_rle_or_group+ ")"
// atoms                 = atom+
// atom                  = [^()0-9]
// count                 = [0-9]+
// ```

use peginator::PegParser;

use super::grammar::{CharsOrGroup, Rle as RleGrammar, RleChunk, Section};
use super::{Rle, RleSyntaxError, RleSyntaxErrorKind};

pub struct Parser {}

impl Parser {
    pub fn parse(input: &str, drop_spaces: bool) -> Result<String, RleSyntaxError> {
        let rle = RleGrammar::parse(input).map_err(|e| {
            RleSyntaxError(RleSyntaxErrorKind::DecodingFailure {
                position: e.position,
                input:    input.into(),
            })
        })?;

        let retv = Self::process_sections(&rle.sections)?;

        Ok(retv
            .chars()
            .map(|chr| if chr == Rle::EOL { '\n' } else { chr })
            .filter(|chr| {
                if drop_spaces {
                    !chr.is_ascii_whitespace()
                } else {
                    true
                }
            })
            .collect())
    }

    fn process_section(section: &Section) -> Result<String, RleSyntaxError> {
        match section {
            Section::Chars(chars) => Ok(chars.clone()),
            Section::Group(group) => Self::process_sections(group),
            Section::RleChunk(rle_chunk) => Self::process_rle_chunk(rle_chunk),
        }
    }

    fn process_sections(sections: &[Section]) -> Result<String, RleSyntaxError> {
        let mut retv = String::new();
        for section in sections {
            let decoded = Self::process_section(section)?;
            Self::check_len(retv.len().checked_add(decoded.len()))?;
            retv.push_str(&decoded);
        }

        Ok(retv)
    }

    fn process_rle_chunk(rle_chunk: &RleChunk) -> Result<String, RleSyntaxError> {
        // Count has only digits, so parsing fails only when it is too large.
        let Ok(count) = rle_chunk.count.parse::<usize>() else {
            return Err(RleSyntaxError(RleSyntaxErrorKind::TooLong));
        };

        match &rle_chunk.data {
            CharsOrGroup::Chars(chars) => {
                // Count belongs only to the first character, which may be longer than one byte.
                let first_len = chars.chars().next().map_or(0, char::len_utf8);
                let (first, rest) = chars.split_at(first_len);
                let mut retv = Self::repeated(first, count)?;
                retv.push_str(rest);
                Ok(retv)
            }
            CharsOrGroup::Group(group) => Self::repeated(&Self::process_sections(group)?, count),
        }
    }

    fn repeated(data: &str, count: usize) -> Result<String, RleSyntaxError> {
        Self::check_len(data.len().checked_mul(count))?;
        Ok(data.repeat(count))
    }

    /// `None` is a length that doesn't fit in `usize`.
    fn check_len(len: Option<usize>) -> Result<(), RleSyntaxError> {
        if len.is_some_and(|len| len <= Rle::MAX_DECODED_LEN) {
            Ok(())
        } else {
            Err(RleSyntaxError(RleSyntaxErrorKind::TooLong))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_decodes_rle_encoded_string() -> Result<(), RleSyntaxError> {
        for (input, output) in [
            ("3r4U", "rrrUUUU"),
            ("3rabcd4U", "rrrabcdUUUU"),
            ("2(3(dr)R)", "drdrdrRdrdrdrR"),
            ("4a4b2cd3e", "aaaabbbbccdeee"),
            ("aa2(bb)cc2(dd2(ee)ff)", "aabbbbccddeeeeffddeeeeff"),
            ("2a4b2c2d2e|2e2f2d4e2f", "aabbbbccddee\neeffddeeeeff"),
            ("2a4b2c2d2e5 2e2f2d4e2f", "aabbbbccddee     eeffddeeeeff"),
            ("2abc3def3(adfdf)2abc3def", "aabcdddefadfdfadfdfadfdfaabcdddef"),
            ("2abc3def3(2a3bc)2abc3def", "aabcdddefaabbbcaabbbcaabbbcaabcdddef"),
            (
                "2abc3def2(fdsfs2(dfgh)gtr)2abc3def",
                "aabcdddeffdsfsdfghdfghgtrfdsfsdfghdfghgtraabcdddef",
            ),
            (
                "2abc3def2(2a2bc2(2a3b)2d)2abc3def",
                "aabcdddefaabbcaabbbaabbbddaabbcaabbbaabbbddaabcdddef",
            ),
            ("2(abcd)efgh", "abcdabcdefgh"),
            ("2(3abcd)efgh", "aaabcdaaabcdefgh"),
            ("2(abcd)3efgh", "abcdabcdeeefgh"),
            ("(abcd)3efgh", "abcdeeefgh"),
            ("(ab3cd)efgh", "abcccdefgh"),
            ("(ab2(3c)d)efgh", "abccccccdefgh"),
            ("efgh(ab3cd)", "efghabcccd"),
        ] {
            assert_eq!(Parser::parse(input, false)?, output);
        }

        Ok(())
    }

    #[test]
    fn it_preserves_new_lines() -> Result<(), RleSyntaxError> {
        for (input, output) in [
            ("\n\n\n", "\n\n\n"),
            ("\n|\n", "\n\n\n"),
            ("|||", "\n\n\n"),
            ("\n  3r   4U\n", "\n  rrr   UUUU\n"),
            (
                "3-#-#-#-#10-|2-#7-#9-|-#-@5-#10-",
                "---#-#-#-#----------\n--#-------#---------\n-#-@-----#----------",
            ),
        ] {
            assert_eq!(Parser::parse(input, false)?, output);
        }

        Ok(())
    }

    #[test]
    fn it_refuses_to_decode_only_digits() {
        assert!(Parser::parse("12345678", false).is_err());
        assert!(Parser::parse("  1 2  3  \t 45 \n \r678", false).is_err());
    }

    #[test]
    fn count_applies_to_characters_longer_than_one_byte() -> Result<(), RleSyntaxError> {
        assert_eq!(Parser::parse("3\u{e9}#", false)?, "\u{e9}\u{e9}\u{e9}#");
        assert_eq!(Parser::parse("2\u{a0}#", false)?, "\u{a0}\u{a0}#");

        Ok(())
    }

    #[test]
    fn when_decoded_data_would_be_too_long_it_is_an_error() -> Result<(), RleSyntaxError> {
        let max = Rle::MAX_DECODED_LEN;
        assert_eq!(Parser::parse(&format!("{max}#"), false)?.len(), max);

        for input in [
            format!("{}#", max + 1),
            format!("{max}#2-"),
            format!("2({max}#)"),
            "9999(9999(9999(9999(9999(9999#)))))".to_string(),
            // Largest count that fits in `usize`, and one that doesn't
            format!("{}#", usize::MAX),
            "99999999999999999999999#".to_string(),
        ] {
            assert!(Parser::parse(&input, false).is_err(), "{input}");
        }

        Ok(())
    }
}
