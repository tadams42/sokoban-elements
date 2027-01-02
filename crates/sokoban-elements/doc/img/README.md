# Doc images

Images of boards were made with my experimental board renderer. No released Sokoban program was used
to make them, so don't take them as an example of how any real one draws boards.

`rle_grammar.svg` and `saved_game_text_grammar.svg` are generated from PEG grammars with
`peginator-cli`. The commands are at the top of `src/rle/parser.rs` and `src/saved_game/parser.rs`.

Never rename or delete an image in this directory, because published docs link to it. See "Doc
images" in `DEV_NOTES.md`.
