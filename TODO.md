# TODO

## Reconstructing the board from `SavedGame`?

- `SavedGame` should be full solution, and verifying this is not in the scope - we should just
  assume it is
- we already have replay mechanism implemented
- this functionality belongs in `manyban-engine`

Can we reconstruct game board by replaying that `SavedGame`?

## Duplicate board checker?

Detects that ie. all following boards are 100% similar

```
######   ######   ######   ######
#@ $.#   # @$.#   #  $.#   #  $.#
#  $.#   #  $.#   #@ $.#   # @$.#
######   ######   ######   ######
```

Comparison of two boards:

- union of playable areas only: must use normalized board -> trim -> remove outer walls (or
  normalize them, fixing jagged edges)
- normalize position of every pusher (canonical position of pusher inside of it's reachable area
  mentioned in `./crates/manyban-engine/doc/dev-notes/zobrist-hash-canonical-pusher-position.md`)
- compare all combinations of rotated and mirrored boards between two boards
- of course, comparison should work only for boards of the same tessellation

## Move-like titles in other programs' files?

`.sok` and similar formats don't mark where moves begin, so `SokReader` treats every line that has
only move characters as moves. `is_saved_game_line()` in `src/saved_game.rs` accepts move characters
of all tessellations: `l u r d w e n s`, in both cases. Some words have no other letters, so a title
or a note line that is one of them is read as moves:

- `Dull` before a board becomes a saved game of the previous puzzle
- `Dull` directly above moves is joined with them, and `R` becomes `DullR`
- `Sue` in a Sokoban file makes reading the whole file fail, because `S` and `e` are not Sokoban
  moves

This affects only files written by other programs. `SokWriter` never writes such lines: it puts the
title into notes as `Title: Dull` and writes note lines in quotes. Titles that look like a *board*
are already solved for other programs' files too, by `SokReader::find_text_lines()`. See "Special
cases not covered by the specification" in docs of `FileFormat::SokobanYASC`.

What SokobanYASC does: it accepts only `u d l r` as moves, so `Sue` is not a problem there. It reads
`Dull` as moves, same as we do. Its own titles can't look like that, because it puts quotes around
them.

Options:

1. Accept only move characters of the puzzle's tessellation. This solves `Sue` in Sokoban files, but
   not `Dull`.
   - Tessellation has to be known before `split_into_saved_games()`, but it is read from notes only
     after that, in `parse_notes()`.
   - The downside is why this wasn't done: when a file has wrong or missing tessellation info, moves
     would silently become notes. Now reading that file fails with an error.
2. Like 1, but only for lines that are also where a title would be: a single line, after a blank
   line and before a board or moves. Longer runs of wrong moves would still be an error.
3. Leave it as it is. It is documented, and `Dull` can't be told apart from a real untitled solution.

## Titles with a colon?

SokobanYASC doesn't accept a title line that has `:` in it, because it looks like a tag, ie.
`Author: Name`. It also doesn't accept `=` in the title of the first puzzle. We write these titles
as they are. So when SokobanYASC opens our file, puzzle `Level 1: Intro` loses its title, and the
title line ends up in notes of whatever is before it.

We read such files correctly. This is only about other programs reading files written by us.

Known from the SokobanYASC source, `ConvertLastLinesToATitle()` in `SokFile_.pas`. It was not tried
in the program itself.

Possible solution: `SokWriter` already writes some titles into notes as `Title: ...`, and both
SokobanYASC and `SokReader` prefer that one over the title line. Do the same when the title has `:`
or `=`. To decide:

- What to write as the title line? With the real title, SokobanYASC still adds that line to notes of
  the previous puzzle. With the default one, ie. `Level 2`, it doesn't, but the file is less readable
  for humans.
- Is it worth it? Titles with a colon are common, so this changes how many ordinary files are
  written.
- `.xsb`, `.txt`, `.hsb` and `.tsb` are written without notes, so this can't help there.
- Titles of saved games have the same problem.
