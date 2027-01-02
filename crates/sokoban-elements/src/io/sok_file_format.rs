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
            ("save\nR[u\n", IoReadErrorKind::SavedGameSyntaxError { ln: 8 }),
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
                "B title\n\n99999999999#\n#@#\n###\n",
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

    /// Titles and notes that look like boards or moves. See docs of `SokReader`.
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
        fn boards_with_less_than_three_rows_are_text() -> Result<(), IoReadError> {
            for small in [
                "#@$.#",
                "4-#@$.#4-",
                "#@$.#(2-)",
                "####\n#@.#",
                "###|#@#",
                "*",
                "@$.",
            ] {
                let collection = read(&format!("A\n\n{small}\n\n{BOARD}\n\n{small}\n"))?;

                assert_eq!(sizes(&collection), [(5, 3)], "{small}");
                assert_eq!(collection.puzzles[0].notes, small);
            }

            Ok(())
        }

        /// Also in `SokobanYASC`, where these lines don't belong to the board either.
        #[test]
        fn lines_that_cannot_be_rows_end_the_board() -> Result<(), IoReadError> {
            for title in ["Mop", "#1", "dws001", "@$.", "50"] {
                let collection = read(&format!("{title}\n{BOARD}\n\n{title}\n{BOARD}\n{title}"))?;

                assert_eq!(titles(&collection), [title, title]);
                assert_eq!(sizes(&collection), [(5, 3), (5, 3)], "{title}");
                assert_eq!(collection.puzzles[1].notes, title);
            }

            Ok(())
        }

        #[test]
        fn banners_in_notes_are_not_a_board() -> Result<(), IoReadError> {
            for notes in [
                "-----\nBob\n-----",
                "***\n*\n***\nfoo",
                "***",
                "|",
                "(",
                "3(",
            ] {
                let collection = read(&format!("First\n\n{BOARD}\n\nAbove\n{notes}\n"))?;

                assert_eq!(sizes(&collection), [(5, 3)], "{notes}");
                assert_eq!(collection.puzzles[0].notes, format!("Above\n{notes}"));
                assert!(collection.puzzles[0].saved_games.is_empty(), "{notes}");
            }

            Ok(())
        }

        #[test]
        fn broken_run_length_encoding_is_an_error_and_not_text() {
            for board in [
                "5#|#(@$.#|5#",
                "#####\n#@$.#)\n#####",
                "#####\n99999999999#\n#@$.#\n#####",
            ] {
                let error = read(&format!("A\n\n{board}\n")).unwrap_err();

                assert_eq!(error.kind(), &IoReadErrorKind::BoardSyntaxError { ln: 3 }, "{board}");
            }
        }

        #[test]
        fn words_with_letters_of_other_tessellations_are_not_moves() -> Result<(), IoReadError> {
            let collection = read(&format!("Sue\n\n{BOARD}\n\nBy\nSue\nfoo\n\nSue\nR\n"))?;
            let puzzle = &collection.puzzles[0];
            assert_eq!(puzzle.notes, "By\nSue\nfoo");
            assert_eq!(puzzle.saved_games.len(), 1);
            assert_eq!(puzzle.saved_games[0].title, "Sue");
            assert_eq!(puzzle.saved_games[0].printed_steps(), "R");

            // In Octoban all of its letters are moves.
            let collection = read(&format!("{BOARD}\n\nGame: Octoban\n\nSue\n"))?;
            assert_eq!(collection.puzzles[0].saved_games[0].printed_steps(), "Sue");

            Ok(())
        }

        #[test]
        fn moves_cannot_end_with_a_digit() -> Result<(), IoReadError> {
            // `w` and `s` are not moves in Sokoban, so `dws001` alone would not test the digit.
            for title in ["ur2", "dws001"] {
                let collection = read(&format!("{BOARD}\n\n{title}\n\n{BOARD}\n\nll4\nUr\n"))?;

                assert_eq!(titles(&collection), ["", title]);
                assert!(collection.puzzles[0].saved_games.is_empty(), "{title}");
                // Some programs may split a count from its move when they wrap lines.
                assert_eq!(collection.puzzles[1].saved_games[0].printed_steps(), "llUUUUr");
            }

            Ok(())
        }

        #[test]
        fn lines_that_end_with_a_digit_below_moves_are_notes() -> Result<(), IoReadError> {
            for (text, moves, notes) in [
                ("llR\nr1", "llR", "r1"),
                ("llR\nr1\nu2 \nfoo", "llR", "r1\nu2 \nfoo"),
                ("ll4\nU\nr1", "llUUUU", "r1"),
            ] {
                let collection = read(&format!("{BOARD}\n\nA\n{text}\n"))?;
                assert_eq!(collection.puzzles[0].saved_games.len(), 1, "{text:?}");
                let saved_game = &collection.puzzles[0].saved_games[0];

                assert_eq!(saved_game.title, "A");
                assert_eq!(saved_game.printed_steps(), moves);
                assert_eq!(saved_game.notes, notes);
            }

            let collection = read(&format!("{BOARD}\n\nu2\nr1\n"))?;
            assert!(collection.puzzles[0].saved_games.is_empty());
            assert_eq!(collection.puzzles[0].notes, "u2\nr1");

            Ok(())
        }

        #[test]
        fn tags_are_not_title_lines() -> Result<(), IoReadError> {
            let collection = read(&format!(
                "Title: Collection\n\n{BOARD}\nTitle: One\n\n{BOARD}\nTitle: Two\n\nAuthor: Me\n\n\
                 Level 3: Intro\n\n{BOARD}\n"
            ))?;

            assert_eq!(collection.title, "Collection");
            assert_eq!(titles(&collection), ["One", "Two", "Level 3: Intro"]);
            assert_eq!(collection.puzzles[1].author, "Me");

            Ok(())
        }

        #[test]
        fn no_known_tag_is_a_title_line() -> Result<(), IoReadError> {
            for tag in [
                "Author: Me",
                "Title: Foo",
                "Collection: Foo",
                "goalorder: 1",
                "boxorder: 1",
                "Solver: Me",
                "Game: Sokoban",
                "Date Created: today",
                "Date of Last Change: today",
            ] {
                for tag in [tag.to_string(), tag.to_uppercase(), tag.replace(':', " =")] {
                    let collection = read(&format!("{BOARD}\n\n{tag}\n\n{BOARD}\n"))?;

                    assert_eq!(collection.puzzles[1].title, "", "{tag}");
                }
            }

            Ok(())
        }

        #[test]
        fn game_tag_with_unknown_name_can_be_a_title() -> Result<(), Box<dyn std::error::Error>> {
            let text = format!("Game: 1\n\n{BOARD}\n\nGame: 2\n\n{BOARD}\n\nGame: 3\nR\n");
            let collection = read(&text)?;

            assert_eq!(titles(&collection), ["Game: 1", "Game: 2"]);
            assert_eq!(collection.puzzles[1].saved_games[0].title, "Game: 3");
            assert_eq!(read(&written(&collection, false)?)?.puzzles, collection.puzzles);
            assert_eq!(titles(&read(&written(&collection, true)?)?), ["Game: 1", "Game: 2"]);

            // Where a title can't be, it is still an error.
            for (text, ln) in [
                (format!("Game: chess\nfoo\n\n{BOARD}\n"), 1),
                (format!("{BOARD}\n\nGame: chess\nfoo\n\n{BOARD}\n"), 5),
                (format!("{BOARD}\n\nGame: chess\nGame: Hexoban\n"), 5),
            ] {
                let name = "chess".to_string();
                let error = read(&text).unwrap_err();
                assert_eq!(error.kind(), &IoReadErrorKind::UnknownTessellationName { ln, name });
            }

            Ok(())
        }

        #[test]
        fn last_game_tag_above_moves_is_used() -> Result<(), IoReadError> {
            for (header, text, expected) in [
                ("Game: Trioban\nGame: Octoban\n\nA", "", Tessellation::Octoban),
                ("A", "Game: Trioban\nGame: Octoban", Tessellation::Octoban),
                // `***` is not moves, so the tag below it still counts.
                ("A", "***\nGame: Octoban", Tessellation::Octoban),
                // Neither is `ur2`.
                ("A", "ur2\nGame: Octoban", Tessellation::Octoban),
                // `Sue` is moves only in Octoban.
                ("A", "Game: Octoban\nSue\nGame: Trioban", Tessellation::Octoban),
                ("A", "Sue\nGame: Octoban", Tessellation::Octoban),
            ] {
                let collection = read(&format!("{header}\n\n{BOARD}\n\n{text}\n"))?;

                assert_eq!(
                    collection.puzzles[0].board.tessellation(),
                    expected,
                    "{header} {text}"
                );
            }

            Ok(())
        }

        #[test]
        fn game_tag_below_a_saved_game_is_its_note() -> Result<(), IoReadError> {
            let collection = read(&format!("{BOARD}\n\nFirst\nR\n\nGame: chess\n"))?;
            let puzzle = &collection.puzzles[0];

            assert_eq!(puzzle.board.tessellation(), Tessellation::Sokoban);
            assert_eq!(puzzle.saved_games[0].notes, "Game: chess");

            Ok(())
        }

        #[test]
        fn boards_encoded_in_one_line_are_still_boards() -> Result<(), IoReadError> {
            let collection = read("5#|#@$.#|5#\n\n-3#|#@.#|#$-#|4#-\n")?;
            assert_eq!(sizes(&collection), [(5, 3), (5, 4)]);

            Ok(())
        }

        /// Titles that [`SokReader`] would take for a board or moves without help from the writer.
        const AMBIGUOUS_TITLES: [&str; 11] = [
            "Title: Foo",
            "Author=Bob",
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

        /// `SokobanYASC` doesn't accept them as title lines.
        #[test]
        fn titles_with_tag_delimiters_are_written_into_notes()
        -> Result<(), Box<dyn std::error::Error>> {
            for title in ["Level 1: Intro", "2+2=4"] {
                let original = collection(BOARD, title)?;
                let text = written(&original, false)?;
                assert_eq!(read(&text)?.puzzles, original.puzzles, "{title}");
                assert!(text.contains(&format!("\nLevel 2\n\n{BOARD}\n\nTitle: {title}\n")));
                assert!(text.contains(&format!("\nSave game 1/1\nR\n\nTitle: {title}\n")));

                let text = written(&original, true)?;
                assert_eq!(titles(&read(&text)?), [title, title]);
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

        /// Without visible floors, some rows of these boards are shorter than three tiles.
        #[test]
        fn boards_with_short_rows_round_trip() -> Result<(), Box<dyn std::error::Error>> {
            for (text, tessellation) in [
                ("-#---\n#@$.#\n--#--", Tessellation::Trioban),
                ("##--\n#@$#\n-#.#\n----", Tessellation::Trioban),
                ("#--\n#--\n###", Tessellation::Sokoban),
                ("#--\n#--\n###", Tessellation::Octoban),
            ] {
                let mut original = collection(BOARD, "A")?;
                original.puzzles[0].saved_games.clear();
                original.puzzles[1].saved_games.clear();
                original.puzzles[1].board = GameBoard::parsed(text, tessellation)?;
                original.puzzles.push(original.puzzles[0].clone());

                let text = written(&original, false)?;
                assert_eq!(read(&text)?.puzzles, original.puzzles, "{text}");
                // `SokobanYASC` doesn't count shorter rows.
                let short_row = |row: &str| row.starts_with([' ', '#']) && row.len() < 3;
                assert!(!text.lines().any(short_row), "{text}");
            }

            Ok(())
        }

        /// Other programs and people leave out floors at the end of a row.
        #[test]
        fn closed_trioban_boards_with_short_rows_are_boards() -> Result<(), IoReadError> {
            for board in [" #\n#@$.#\n  #", "##\n#@$#\n -#.#"] {
                let collection = read(&format!("A\n\n{board}\n\nGame: Trioban\n"))?;

                assert_eq!(titles(&collection), ["A"], "{board}");
                assert_eq!(collection.puzzles[0].board.height(), 3, "{board}");
            }

            Ok(())
        }

        /// Goes through many titles, boards and notes that are hard to read back. What was written
        /// has to be read as the same puzzles.
        #[test]
        fn hard_titles_boards_and_notes_round_trip() -> Result<(), Box<dyn std::error::Error>> {
            let titles = [
                "Plain",
                "Bob",
                "Dull",
                "Sue",
                "Mop",
                "#1",
                "dws001",
                "-----",
                "|",
                "(",
                "3(",
                "***",
                "*",
                "Level 1: Intro",
                "a = b",
                "Author: Bob",
                "Title: X",
                "[]",
                "50",
            ];
            let boards = [
                "#####\n#@$.#\n#####",
                "-----\n#####\n#@$.#\n#####",
                "#####\n#@$.#\n#####\n-----",
                "###\n---\n#@#\n###",
                "***\n*@*\n***",
                // Without visible floors, two rows are too short.
                "#--\n#@-\n###",
            ];
            let notes = [
                "",
                "plain",
                "-----\nfoo",
                "|\nfoo",
                "(\nfoo",
                "3(",
                "***",
                "Bob",
                "Sue",
                "foo\n\nDull",
                "#1",
                "dws001",
                "a\n\nLevel 1: Intro",
                "Bob\n---\nBob\n---\nBob",
                "-----\nfoo\n-----",
            ];
            // Ambiguous lines in notes are written in quotes, and quotes stay when they are read.
            let unquoted = |notes: &str| notes.replace('\'', "");

            for title in titles {
                // All puzzles with this title are in one collection. Reading many small ones takes
                // too long.
                let mut original = Collection::new();
                for (board, notes) in itertools::iproduct!(boards, notes) {
                    let mut puzzle = collection(board, title)?.puzzles.remove(0);
                    puzzle.notes = notes.to_string();
                    puzzle.saved_games.truncate(1);
                    puzzle.saved_games[0].notes = notes.to_string();

                    // Without saved games, the next title comes directly after notes of the puzzle.
                    let mut without_saved_games = puzzle.clone();
                    without_saved_games.saved_games.clear();
                    original.puzzles.extend([puzzle, without_saved_games]);
                }

                for print_visible_floor in [true, false] {
                    let settings = WriterSettings {
                        print_visible_floor,
                        ..WriterSettings::default()
                    };
                    let mut data: Vec<u8> = Vec::new();
                    SokWriter::new(false, settings).write_collection(&original, &mut data)?;
                    let mut reread = read(&String::from_utf8(data)?)
                        .map_err(|error| format!("{title}: {error}"))?;

                    for (puzzle, expected) in reread.puzzles.iter_mut().zip(&original.puzzles) {
                        puzzle.notes = unquoted(&puzzle.notes);
                        for saved_game in &mut puzzle.saved_games {
                            saved_game.notes = unquoted(&saved_game.notes);
                        }
                        assert_eq!(puzzle, expected);
                    }
                    assert_eq!(reread.puzzles.len(), original.puzzles.len(), "{title}");
                }
            }

            Ok(())
        }
    }
}
