mod helpers;
mod reader;
mod writer;

pub use reader::SokReader;
pub use writer::SokWriter;

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::{BufReader, Cursor};
    use std::path::PathBuf;

    use indoc::indoc;
    use tempfile::NamedTempFile;

    use super::super::file_format::{FileFormatReader, FileFormatWriter};
    use super::super::{IoReadError, IoReadErrorKind, WriterSettings};
    use super::*;
    use crate::utilities::is_blank;
    use crate::{Collection, GameBoard, Puzzle, SavedGame, SokobanPlus, Tessellation};

    macro_rules! tests_data_dir {
        () => {
            concat!(env!("CARGO_MANIFEST_DIR"), "/src/io/tests_data/")
        };
    }

    #[test]
    fn it_reads_collection_from_file() -> Result<(), IoReadError> {
        let collection = {
            let data_dir = PathBuf::from(tests_data_dir!());
            let src_file_path = data_dir.join("Original_and_Extra.sok");
            let mut file = BufReader::new(File::open(src_file_path)?);
            SokReader::new(None, true).read(&mut file)?
        };

        assert_eq!(collection.title, "Original & Extra");
        assert_eq!(collection.author, "Thinking Rabbit");
        assert_eq!(collection.created_at, "2022-07-01  01:05:06");
        assert_eq!(collection.updated_at, "2022-07-02  09:48:22");
        assert_eq!(
            collection.notes,
            ["Originate from: original.slc", "Some collection notes",].join("\n")
        );

        assert_eq!(collection.puzzles.len(), 91);

        let puzzle = &collection.puzzles[0];
        assert_eq!(puzzle.title, "Level 1");
        assert_eq!(puzzle.author, "author name");
        assert_eq!(puzzle.notes, ["Time: 00:01:00", "", "Some puzzle notes"].join("\n"));

        assert!(puzzle.sokoban_plus.is_some());
        if let Some(sp) = &puzzle.sokoban_plus {
            assert_eq!(sp.boxorder(), "1 2 3 4 5 6");
            assert_eq!(sp.goalorder(), "6 5 4 3 2 1");
        }

        let board = indoc! {"    #####
                                 #   #
                                 #$  #
                               ###  $##
                               #  $ $ #
                             ### # ## #   ######
                             #   # ## #####  ..#
                             # $  $          ..#
                             ##### ### #@##  ..#
                                 #     #########
                                 #######"};

        assert_eq!(puzzle.board.printed(false), board);

        if puzzle.board.tessellation() == Tessellation::Sokoban {
            assert!(!puzzle.saved_games.is_empty());
            let saved_game = &puzzle.saved_games[0];

            assert_eq!(
                saved_game.notes,
                [
                    "Some save game notes",
                    "Optimizer: YASS 2.86",
                    "Time: 00:00:47",
                ]
                .join("\n")
            );

            assert_eq!(
                saved_game.printed_steps(),
                [
                    "ullluuuLUllDlldddrRRRRRRRRRRRRlllllllllllllulldRRRRRRRRRRRRRdrUlllllll",
                    "uuululldDDuulldddrRRRRRRRRRRuRRlDllllllluuulLulDDDuulldddrRRRRRRRRRRdR",
                    "RlUllllllluuulluuurDDluulDDDDDuulldddrRRRRRRRRRRRllllllluuuLLulDDDuull",
                    "dddrRRRRRRRRRRuRDldR"
                ]
                .join("")
            );

            assert_eq!(saved_game.solved_by, "only human");
        } else {
            return Err(IoReadError::from(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "PuzzleStorage should have at least one Puzzle after parsing",
            )));
        }

        Ok(())
    }

    #[test]
    fn it_loads_puzzle_without_title() -> Result<(), IoReadError> {
        let collection = {
            let src_file_path =
                PathBuf::from(tests_data_dir!()).join("parser_test_puzzle_no_title.sok");
            let mut file = BufReader::new(File::open(src_file_path)?);
            SokReader::new(None, true).read(&mut file)?
        };

        assert!(is_blank(&collection.puzzles[0].title));
        assert!(!is_blank(&collection.puzzles[0].board.printed(false)));

        Ok(())
    }

    #[test]
    fn it_loads_puzzle_with_multiple_saved_games() -> Result<(), IoReadError> {
        let collection = {
            let src_file_path =
                PathBuf::from(tests_data_dir!()).join("parser_test_multiple_saved_games.sok");
            let mut file = BufReader::new(File::open(src_file_path)?);
            SokReader::new(None, true).read(&mut file)?
        };

        if collection.puzzles[0].board.tessellation() == Tessellation::Sokoban {
            assert_eq!(collection.puzzles[0].saved_games.len(), 3);
            assert_eq!(
                collection.puzzles[0].saved_games[1].title,
                [
                    "This is note for first save game, but parser can't know that and should ",
                    "recognize it as heading of next save game."
                ]
                .join("")
            );
        }

        Ok(())
    }

    #[test]
    fn it_loads_last_saved_game_notes() -> Result<(), IoReadError> {
        let collection = {
            let src_file_path =
                PathBuf::from(tests_data_dir!()).join("parser_test_last_saved_game_notes.sok");
            let mut file = BufReader::new(File::open(src_file_path)?);
            SokReader::new(None, true).read(&mut file)?
        };

        assert_eq!(
            collection.puzzles[1].title,
            "This is note for last save game, not heading line"
        );
        assert_eq!(
            collection.puzzles[1].notes,
            "but parser can't know that and should recognize it as heading line"
        );

        Ok(())
    }

    #[test]
    fn it_correctly_loads_mixed_tessellations_collection() -> Result<(), IoReadError> {
        let collection = {
            let src_file_path = PathBuf::from(tests_data_dir!()).join("mixed_collection.sok");
            let mut file = BufReader::new(File::open(src_file_path)?);
            SokReader::new(None, true).read(&mut file)?
        };

        assert_eq!(
            collection
                .puzzles
                .iter()
                .filter(|p| { p.board.tessellation() == Tessellation::Sokoban })
                .count(),
            4
        );
        assert_eq!(
            collection
                .puzzles
                .iter()
                .filter(|p| { p.board.tessellation() == Tessellation::Hexoban })
                .count(),
            5
        );

        Ok(())
    }

    #[test]
    fn it_defaults_to_sokoban_if_not_specified() -> Result<(), IoReadError> {
        let collection = {
            let src_file_path =
                PathBuf::from(tests_data_dir!()).join("parser_test_variant_type_not_specified.sok");
            let mut file = BufReader::new(File::open(src_file_path)?);
            SokReader::new(None, true).read(&mut file)?
        };

        for puzzle in &collection.puzzles {
            assert!(puzzle.board.tessellation() == Tessellation::Sokoban);
        }

        Ok(())
    }

    #[test]
    fn it_uses_tessellation_value_from_collection_notes_even_if_hint_given()
    -> Result<(), IoReadError> {
        let collection = {
            let src_file_path = PathBuf::from(tests_data_dir!())
                .join("parser_test_variant_type_specified_global.sok");
            let mut file = BufReader::new(File::open(src_file_path)?);
            SokReader::new(Some(Tessellation::Octoban), true).read(&mut file)?
        };

        for puzzle in &collection.puzzles {
            assert!(puzzle.board.tessellation() == Tessellation::Trioban);
        }

        Ok(())
    }

    #[test]
    fn it_uses_tessellation_value_from_puzzle_notes_and_ignores_hint_and_collection_notes()
    -> Result<(), IoReadError> {
        let collection = {
            let src_file_path = PathBuf::from(tests_data_dir!())
                .join("parser_test_variant_type_specified_puzzle1.sok");
            let mut file = BufReader::new(File::open(src_file_path)?);
            SokReader::new(Some(Tessellation::Octoban), true).read(&mut file)?
        };

        assert!(collection.puzzles[0].board.tessellation() == Tessellation::Sokoban);
        assert!(collection.puzzles[1].board.tessellation() == Tessellation::Hexoban);

        Ok(())
    }

    #[test]
    fn it_uses_value_from_hint_when_nothing_is_specified_in_file() -> Result<(), IoReadError> {
        let collection = {
            let src_file_path = PathBuf::from(tests_data_dir!())
                .join("parser_test_variant_type_specified_puzzle2.sok");
            let mut file = BufReader::new(File::open(src_file_path)?);
            SokReader::new(Some(Tessellation::Trioban), true).read(&mut file)?
        };

        assert!(collection.puzzles[0].board.tessellation() == Tessellation::Trioban);
        assert!(collection.puzzles[1].board.tessellation() == Tessellation::Hexoban);

        Ok(())
    }

    #[test]
    fn errors_have_line_numbers() {
        let puzzle = "A title\n\n#####\n#@$.#\n#####\n\n";

        for (rest, expected) in [
            ("save\nRnE\n", IoReadErrorKind::SavedGameSyntaxError { ln: 8 }),
            (
                "Game: Foo\n",
                IoReadErrorKind::UnknownTessellationName {
                    ln:   7,
                    name: "Foo".to_string(),
                },
            ),
            (
                "boxorder: x\ngoalorder: 1\n",
                IoReadErrorKind::SokobanPlusSyntaxError { ln: 7 },
            ),
            (
                "boxorder: 1\ngoalorder: x\n",
                IoReadErrorKind::SokobanPlusSyntaxError { ln: 8 },
            ),
            (
                "B title\n\n99999999999#\n#@#\n",
                IoReadErrorKind::BoardSyntaxError { ln: 9 },
            ),
        ] {
            let data = format!("{puzzle}{rest}");
            let error = SokReader::new(None, false)
                .read(&mut data.as_bytes())
                .unwrap_err();

            assert_eq!(error.kind(), &expected, "{data}");
        }
    }

    #[test]
    fn it_writes_collection_to_file() -> Result<(), Box<dyn std::error::Error>> {
        let original = {
            let src_file_path = PathBuf::from(tests_data_dir!()).join("Original_and_Extra.sok");
            let mut file = BufReader::new(File::open(src_file_path)?);
            SokReader::new(None, true).read(&mut file)?
        };

        let saved = {
            // Create a file inside of `std::env::temp_dir()`.
            let mut file1 = NamedTempFile::new()?;
            // Re-open it.
            let mut file2 = BufReader::new(file1.reopen()?);
            // Write some test data to the first handle.
            SokWriter::new(false, WriterSettings::default())
                .write_collection(&original, &mut file1)?;
            // Read collect from second handle

            SokReader::new(None, true).read(&mut file2)?
        };

        assert_eq!(original.puzzles.len(), saved.puzzles.len());
        assert_eq!(original.puzzles, saved.puzzles);

        Ok(())
    }

    /// [`ReaderSettings::legacy_sokoban_plus`](crate::ReaderSettings) has to reach
    /// [`SokobanPlus::parsed_legacy()`](crate::SokobanPlus::parsed_legacy()) and nothing else. No
    /// fixture carries a `99`, so without this the whole flag is unguarded.
    #[test]
    fn it_reads_99_as_a_plus_id_unless_legacy_sokoban_plus_is_set()
    -> Result<(), Box<dyn std::error::Error>> {
        let data = indoc! {"
            #####
            #@$.#
            #####

            boxorder: 99 3
            goalorder: 3 99
        "};

        let collection = SokReader::new(None, false).read(&mut Cursor::new(data.as_bytes()))?;
        let sokoban_plus = collection.puzzles[0]
            .sokoban_plus
            .as_ref()
            .expect("Sokoban+");
        assert_eq!(sokoban_plus.boxorder(), "99 3");

        let collection = SokReader::new(None, true).read(&mut Cursor::new(data.as_bytes()))?;
        let sokoban_plus = collection.puzzles[0]
            .sokoban_plus
            .as_ref()
            .expect("Sokoban+");
        assert_eq!(sokoban_plus.boxorder(), "0 3");

        Ok(())
    }

    /// `boxorder` and `goalorder` are written into the file verbatim, so a collapsed interior gap
    /// renumbers boxes on the next read - and that read succeeds, so nothing signals it.
    #[test]
    fn it_writes_sokoban_plus_interior_gaps_to_file() -> Result<(), Box<dyn std::error::Error>> {
        let mut original = {
            let src_file_path = PathBuf::from(tests_data_dir!()).join("Original_and_Extra.sok");
            let mut file = BufReader::new(File::open(src_file_path)?);
            SokReader::new(None, true).read(&mut file)?
        };
        original.puzzles[0].sokoban_plus = Some(SokobanPlus::parsed("1 0 0 2", "2 0 0 1")?);

        let mut file1 = NamedTempFile::new()?;
        let mut file2 = BufReader::new(file1.reopen()?);
        SokWriter::new(false, WriterSettings::default()).write_collection(&original, &mut file1)?;

        let written = std::fs::read_to_string(file1.path())?;
        assert!(written.contains("boxorder: 1 0 0 2"), "{written}");
        assert!(written.contains("goalorder: 2 0 0 1"), "{written}");

        let saved = SokReader::new(None, true).read(&mut file2)?;
        assert_eq!(original.puzzles, saved.puzzles);

        Ok(())
    }

    #[test]
    fn when_collection_has_no_metadata_first_puzzle_keeps_its_title()
    -> Result<(), Box<dyn std::error::Error>> {
        let data = "First\n\n#####\n#@$.#\n#####\n";
        let original = SokReader::new(None, false).read(&mut Cursor::new(data.as_bytes()))?;
        assert_eq!(original.puzzles[0].title, "First");

        let mut written: Vec<u8> = Vec::new();
        SokWriter::new(false, WriterSettings::default())
            .write_collection(&original, &mut written)?;
        let reread = SokReader::new(None, false).read(&mut Cursor::new(written))?;

        assert_eq!(reread, original);

        Ok(())
    }

    #[test]
    fn saved_game_lines_are_wrapped_unless_length_is_zero() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut collection = Collection::new();
        collection.puzzles.push(Puzzle {
            board:        GameBoard::parsed("#@---#", Tessellation::Sokoban)?,
            title:        String::new(),
            author:       String::new(),
            notes:        String::new(),
            saved_games:  vec![SavedGame::parsed("rrrlr", Tessellation::Sokoban)?],
            sokoban_plus: None,
        });

        for (wrap_savegame_lines_at, expected) in [(0, "\nrrrlr\n"), (2, "\nrr\nrl\nr\n")] {
            let settings = WriterSettings {
                wrap_savegame_lines_at,
                ..WriterSettings::default()
            };
            let mut data: Vec<u8> = Vec::new();
            SokWriter::new(false, settings).write_collection(&collection, &mut data)?;

            assert!(String::from_utf8(data)?.contains(expected));
        }

        Ok(())
    }

    /// Titles and notes that look like boards or moves. See `SokReader::find_text_lines()`.
    mod test_ambiguous_lines {
        use super::*;
        use crate::{Collection, GameBoard, Puzzle, SavedGame};

        const BOARD: &str = "#####\n#@$.#\n#####";

        fn read(data: &str) -> Result<Collection, IoReadError> {
            SokReader::new(None, false).read(&mut Cursor::new(data.as_bytes()))
        }

        fn titles(collection: &Collection) -> Vec<&str> {
            collection
                .puzzles
                .iter()
                .map(|p| p.title.as_str())
                .collect()
        }

        fn sizes(collection: &Collection) -> Vec<(usize, usize)> {
            collection
                .puzzles
                .iter()
                .map(|p| (p.board.width(), p.board.height()))
                .collect()
        }

        #[test]
        fn it_reads_puzzle_titles_that_look_like_a_board() -> Result<(), IoReadError> {
            for title in ["#1", "# 12", "#50 (3)", "Bob", "Mop", "---", "*"] {
                let collection =
                    read(&format!("{title}\n\n{BOARD}\n\nSome notes\n\n{title}\n\n{BOARD}\n"))?;

                assert_eq!(titles(&collection), [title, title]);
                assert_eq!(sizes(&collection), [(5, 3), (5, 3)], "{title}");
                assert_eq!(collection.puzzles[0].notes, "Some notes", "{title}");
            }

            Ok(())
        }

        #[test]
        fn it_reads_saved_game_titles_that_look_like_a_board() -> Result<(), IoReadError> {
            for title in ["#1", "Bob"] {
                let collection = read(&format!("First\n\n{BOARD}\n\n{title}\nR\n"))?;

                assert_eq!(titles(&collection), ["First"]);
                assert_eq!(collection.puzzles[0].saved_games[0].title, title);
                assert_eq!(collection.puzzles[0].saved_games[0].printed_steps(), "R");
            }

            Ok(())
        }

        #[test]
        fn floor_only_lines_in_notes_are_not_a_board() -> Result<(), IoReadError> {
            let collection = read(&format!("First\n\n{BOARD}\n\nAbove\n-----\nBelow\n\n___\n"))?;

            assert_eq!(sizes(&collection), [(5, 3)]);
            assert_eq!(collection.puzzles[0].notes, "Above\n-----\nBelow\n\n___");

            Ok(())
        }

        #[test]
        fn boards_with_one_row_are_still_boards() -> Result<(), IoReadError> {
            let collection = read("#@$.#\n\n#@$.#\n\n  5#\n")?;
            assert_eq!(sizes(&collection), [(5, 1), (5, 1), (7, 1)]);

            let collection = read("One\n\n@$.\n\nTwo\n\n.$@\n")?;
            assert_eq!(titles(&collection), ["One", "Two"]);
            assert_eq!(sizes(&collection), [(3, 1), (3, 1)]);

            Ok(())
        }

        #[test]
        fn boards_encoded_in_one_line_are_still_boards() -> Result<(), IoReadError> {
            let collection = read("5#|#@$.#|5#\n\n-3#|#@.#|#$-#|4#-\n")?;
            assert_eq!(sizes(&collection), [(5, 3), (5, 4)]);

            Ok(())
        }

        /// Titles that [`SokReader`] would take for a board or moves without help from the writer.
        const AMBIGUOUS_TITLES: [&str; 9] = [
            "#1",
            "# 12",
            "Bob",
            "---",
            "5#",
            "#@$.#|#####",
            "Dull",
            "Sue",
            "3r4U",
        ];

        fn collection(board: &str, title: &str) -> Result<Collection, Box<dyn std::error::Error>> {
            let mut saved_game = SavedGame::parsed("R", Tessellation::Sokoban)?;
            saved_game.title = title.to_string();

            let puzzle = Puzzle {
                board:        GameBoard::parsed(board, Tessellation::Sokoban)?,
                title:        title.to_string(),
                author:       String::new(),
                notes:        String::new(),
                sokoban_plus: None,
                saved_games:  vec![saved_game.clone(), saved_game],
            };

            let mut collection = Collection::new();
            collection.puzzles = vec![puzzle.clone(), puzzle];

            Ok(collection)
        }

        fn written(
            collection: &Collection, suppress_extra: bool,
        ) -> Result<String, Box<dyn std::error::Error>> {
            let mut data: Vec<u8> = Vec::new();
            SokWriter::new(suppress_extra, WriterSettings::default())
                .write_collection(collection, &mut data)?;

            Ok(String::from_utf8(data)?)
        }

        #[test]
        fn ambiguous_titles_round_trip() -> Result<(), Box<dyn std::error::Error>> {
            for title in AMBIGUOUS_TITLES {
                let original = collection(BOARD, title)?;
                let text = written(&original, false)?;

                assert_eq!(read(&text)?.puzzles, original.puzzles, "{title}");
                assert!(text.contains(&format!("\nLevel 2\n\n{BOARD}\n\nTitle: {title}\n")));
                assert!(text.contains(&format!("\nSave game 1/1\nR\n\nTitle: {title}\n")));
            }

            Ok(())
        }

        #[test]
        fn other_titles_are_written_only_once() -> Result<(), Box<dyn std::error::Error>> {
            for title in ["Some title", "50", "'Bob'"] {
                let original = collection(BOARD, title)?;
                let text = written(&original, false)?;

                assert_eq!(read(&text)?.puzzles, original.puzzles, "{title}");
                assert!(!text.contains("\nTitle: "), "{title}");
            }

            Ok(())
        }

        #[test]
        fn when_there_are_no_notes_ambiguous_titles_are_quoted()
        -> Result<(), Box<dyn std::error::Error>> {
            for title in AMBIGUOUS_TITLES {
                let quoted = format!("'{title}'");
                let reread = read(&written(&collection(BOARD, title)?, true)?)?;

                assert_eq!(titles(&reread), [&quoted, &quoted]);
                assert_eq!(sizes(&reread), [(5, 3), (5, 3)], "{title}");
                assert!(reread.puzzles.iter().all(|p| p.saved_games.is_empty()));
            }

            Ok(())
        }

        /// `SokobanYASC` doesn't count leading floor-only rows as a part of the board, so it would
        /// read the row as the title line.
        #[test]
        fn when_first_row_is_floor_only_title_is_in_notes_too()
        -> Result<(), Box<dyn std::error::Error>> {
            let board = format!("-----\n{BOARD}");

            let original = collection(&board, "Some title")?;
            let text = written(&original, false)?;
            assert_eq!(read(&text)?.puzzles, original.puzzles);
            assert!(text.contains(&format!("\nSome title\n\n-\n{BOARD}\n\nTitle: Some title\n")));

            let text = written(&collection(&board, "")?, false)?;
            assert!(text.contains(&format!("\nLevel 2\n\n-\n{BOARD}\n\nTitle: Level 2\n")));

            Ok(())
        }

        #[test]
        fn line_breaks_in_one_line_values_become_spaces() -> Result<(), Box<dyn std::error::Error>>
        {
            let mut original = collection(BOARD, "two\r\n\n  lines\n")?;
            original.title = "three\nlines".to_string();
            original.puzzles[0].author = "an\nauthor".to_string();

            let reread = read(&written(&original, false)?)?;

            assert_eq!(reread.title, "three lines");
            assert_eq!(titles(&reread), ["two lines", "two lines"]);
            assert_eq!(reread.puzzles[0].author, "an author");
            assert_eq!(reread.puzzles[0].saved_games[1].title, "two lines");

            Ok(())
        }

        #[test]
        fn ambiguous_lines_in_notes_are_quoted() -> Result<(), Box<dyn std::error::Error>> {
            let notes = "A note by\nSue\n\n-----\n Bob\n\n#1";
            let expected = "A note by\n'Sue'\n\n-----\n'Bob'\n\n'#1'";

            let mut original = collection(BOARD, "Some title")?;
            original.notes = notes.to_string();
            for puzzle in &mut original.puzzles {
                puzzle.notes = notes.to_string();
                puzzle.saved_games[0].notes = notes.to_string();
            }

            let reread = read(&written(&original, false)?)?;

            assert_eq!(titles(&reread), ["Some title", "Some title"]);
            // Blank lines in collection notes are never kept.
            assert_eq!(reread.notes, expected.replace("\n\n", "\n"));
            for puzzle in &reread.puzzles {
                assert_eq!(puzzle.notes, expected);
                assert_eq!(puzzle.saved_games.len(), 2);
                assert_eq!(puzzle.saved_games[0].notes, expected);
                assert_eq!(puzzle.saved_games[0].printed_steps(), "R");
            }

            Ok(())
        }
    }
}
