# Doc images

Images of boards are made by a script in [manyban-editor][script], with its `manyban-skins render`
command. No released Sokoban program was used to make them, so don't take them as an example of how
any real one draws boards. To make all of them again, run this in a clone of `manyban-editor`:

```sh
uv run scripts/doc_images/make.py <path to this directory>
```

They show the sample skins of `manyban-editor`: `dragons-lair`, `golden-hexagons`,
`golden-triangles` and `golden-octagons`. The skins are released under [CC0 1.0][cc0], and the origin
of their elements is written in [their README][skins].

The script doesn't make `*_coordinates.png`, `*_polygon.png`, `hexoban_scheme1.png`,
`hexoban_scheme2.png` and `octoban_proportions.png`. They show only outlines, coordinates or text.

`rle_grammar.svg` and `saved_game_text_grammar.svg` are generated from PEG grammars with
`peginator-cli`. The commands are at the top of `src/rle/parser.rs` and `src/saved_game/parser.rs`.

Never rename or delete an image in this directory, because published docs link to it. See "Doc
images" in `DEV_NOTES.md`.

[script]: https://github.com/tadams42/manyban-editor/tree/main/scripts/doc_images
[skins]: https://github.com/tadams42/manyban-editor/blob/main/skins/README.md
[cc0]: https://creativecommons.org/publicdomain/zero/1.0/
