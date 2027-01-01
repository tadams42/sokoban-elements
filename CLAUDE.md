# CLAUDE.md

This file records what an edit breaks with **no compiler, test or CI signal**. Anything a red
build, a failing test or a `///` comment at the point of edit already tells you is deliberately
not repeated here.

## What this repository is

A `cargo` workspace with two members:

| crate                     | role                                                               |
| ------------------------- | ------------------------------------------------------------------ |
| `crates/sokoban-elements` | the library — parsing/writing boards, saved games and file formats |
| `crates/manyban-engine`   | `publish = false` game engine built on it                          |

Bare `src/…` and `doc/…` paths below are relative to **`crates/sokoban-elements/`**; the engine's
own `CLAUDE.md` resolves them against its own crate root. Commands run from the **workspace root**,
which is also where
`Cargo.lock`, `target/`, `README.md`, `CHANGELOG.md`, `TODO.md`, `LICENSE` and every dotfile sit.
`/target` and `/scratchpad` in `.gitignore` are root-anchored.

**The dependency edge is one-way: `manyban-engine → sokoban-elements`.** Nothing in
`sokoban-elements` may call into the engine, not even from a test — there is no dev-dependency back
edge and adding one would be a cycle. That constraint shapes several decisions below, and it is the
first thing to check when something "obviously" belongs on the other side.

## Commands

```sh
cargo +nightly fmt                              # ALWAYS nightly - see below
cargo test                                      # lib tests + doctests
cargo test game_board::tests                    # one module, submodules included
cargo test it_pads_short_rows                   # substring filter - may match several tests
cargo test game_board::tests::test_parsing::it_pads_short_rows_to_board_width -- --exact   # one
cargo test --all-features                       # the only way to run the serde tests
```

`.cargo/config.toml` defines aliases that bundle the flags this crate wants everywhere
(`--all-features` so optional-feature code is covered, `--all-targets` so `#[cfg(test)]` code is
linted). Prefer them over retyping the long forms:

```sh
cargo chk        # check   --workspace --all-targets --all-features
cargo clp        # clippy  --no-deps --workspace --all-targets --all-features
cargo tests      # test    --workspace --all-features   (`cargo tests --doc` for doctests only)
cargo docs       # doc     --no-deps --all-features --package sokoban-elements
cargo nextests   # nextest run --workspace --all-features --show-progress only
cargo self-clean # cleans build artifacts only for crates in this workspace
```

`cargo-nextest` is installed and much faster, but it **runs no doctests**, so `cargo nextests` has
to be paired with `cargo tests --doc` — and this crate keeps a lot of behavior in doctests.

Every serde test is `#[cfg(feature = "serde")]` (Cargo has no optional dev-dependencies), so plain
`cargo test` runs **none** of them. Use `cargo test --all-features` — or `cargo tests` — when
touching anything they cover.

`cargo docs` denies rustdoc warnings on its own, via `[build] rustdocflags` in
`.cargo/config.toml`. Do not "simplify" that key to `[env] RUSTDOCFLAGS` — the comment on it
explains why that silently does nothing. docs.rs is configured by `[package.metadata.docs.rs]` in
`crates/sokoban-elements/Cargo.toml`; cargo has no inheritance for the `metadata` table, so the same
block under `[workspace.metadata.docs.rs]` would reach no package at all.

**Formatting requires nightly.** `.rustfmt.toml` relies on nightly-only options, and plain
`cargo fmt` on stable warns about each, then **reformats anyway with them dropped** — mangling the
repo while exiting 0. Always `cargo +nightly fmt`, then `git diff --stat`; if it rewrote files you
did not touch (historically the generated `grammar.rs` pair), `git checkout --` those.

## Architecture

Both crates are library-only. There is deliberately no `src/main.rs` and no `src/bin/` in either,
and neither `Cargo.toml` declares a `[[bin]]`. Cargo auto-discovers either path, so adding one
silently adds a binary target to every build and test run — don't, unless a binary is genuinely
wanted.

Crates organize code into private modules with a flat public API. Every module in `src/lib.rs` is
private; the public surface is a flat set of re-exports. Inside the crate, refer to types as
`crate::TileKind`, never by module path. Doc examples use `use sokoban_elements::*;`. A new public
type must be added to the `pub use` list in `src/lib.rs` or it is unnameable by callers.

Because that list is the entire public surface, **moving a type between modules is not a public API
change** — which is why the file layout gets reorganized freely.

Submodules usually group around a single "main" type: `game_board` declares `GameBoard` with
helpers in `game_board/`, `saved_game` declares `SavedGame` with helpers in `saved_game/`, `piece`
declares the piece types and IDs, `sokoban_plus` declares `SokobanPlus` and `PlusID`, and so on.

## Tessellation dispatch

Most behavior is specialized by the board's tessellation. For simplicity and API ergonomics, **no
traits and no generics** are used for this. Behavior is dispatched by `match self.tessellation`
from the parent type into a tessellation-specific submodule; `Tessellation` and `SavedGame` do
exactly that.

`GameBoard` needs more, since some behavior is shared between tessellations. It still dispatches by
`match self.tessellation`, but into types implementing the internal `BoardParser`, `BoardPrinter`
and `BoardResizer` traits in `src/game_board/parser.rs`. `Hexoban` overrides a lot; the others use
the defaults.

**Don't try unifying these two dispatch systems** — match the local pattern.

Two things that will *not* announce themselves:

- **`variant_name()` / `SokReader::parse_tessellation_str()`**, in `writer.rs` and `reader.rs` under
  `src/io/sok_file_format/`. The writer matches on the variant, so a new one is a compile error
  there; the reader matches on text and returns an error for anything it doesn't know. A new
  tessellation therefore gets *written* under a name the reader rejects, visible only at runtime.
  Both sides carry a comment.
- **A miswired arm compiles.** Resolving `Tessellation::Sokoban` to `hexoban_board::do_something()`
  builds fine and is wrong; only tests catch it.

A new `Tessellation` variant is `E0004` at every `match` on one, which is why `Tessellation` is a
plain same-crate enum with no `#[non_exhaustive]`. **Never add a `_` arm to a match on
`Tessellation`** — that is what forfeits the compile-time signal.

## GameBoard

1. board data is always width-normalized
2. a board with no columns and/or no rows is empty

Enforcement is in `GameBoard`, not in the submodule helpers. Private
`GameBoard::normalize_dimensions()` is called by `parsed()`, `parsed_from_tiles()` and by every
mutator. **A new `&mut self` method must call it**; that is the one way this leaks, and it leaks
silently. The primitives themselves are free to produce zero-length rows in intermediate states,
since `normalize_dimensions()` cleans up after the whole call. (`new()` is the one constructor that
does not call it — it hand-rolls the same collapse.)

Do not confuse it with public `GameBoard::normalize()`, which is a different and *destructive*
board-content rewrite a caller asks for: it floors every non-playable tile, reconstructs walls and
crops. Two consequences that are easy to break:

- The retained set is `playable_area ∪ significant_walls`, and so is the crop. Cropping to
  `bounds(significant_walls)` alone deletes a playable tile on the board edge — it has no off-board
  neighbour that could become a significant wall.
- `playable_area()` is a flood fill seeded from pusher positions, so a board with **no pusher** has
  no playable area, no significant walls, and `normalize()` returns early.

Resizing, mirroring, rotation and enclosing are documented on `GameBoard` itself (`# Board size`,
`# Transformations`, `# Normalization and enclosing`) and on the methods, in more detail than this
file would carry. The theory behind mirroring and rotation is
`doc/dev-notes/board-geometry-and-transformations.md`.

The one thing not written at the point of edit: **`enclose()`'s growth order (Bottom, Right, Top,
Left) is load-bearing.** Only Top and Left shift content and may add a perpendicular padding line,
so a board leaking on two edges would otherwise get different dimensions depending on order — the
same order-dependence that removed `resize()`.

## The manyban-engine crate

The engine holds everything that asks a question about *playing* a board rather than about what is
written on one — replaying a saved game against a board, playability, pusher paths, Zobrist hashing.
Its own **`crates/manyban-engine/CLAUDE.md`** covers it and is loaded when you work in that
directory; nothing about the engine is repeated here.

The one fact that belongs on this side: `StaticBoardAnalysis` stays in `sokoban-elements` and fits
its scope, because it searches a single board state, never a series of them. Adding an accessor here
is the normal way to unblock engine work — the edge that does not exist is the other direction.

## Text formats and generated PEG parsers

Run-length encoding (`Rle`) is a preprocessing step shared by board and saved-game parsing. Both RLE
and saved-game syntax are PEG grammars parsed with `peginator`.

**`Rle` decodes only, on purpose.** RLE output was a SokobanYASC authoring feature; `Rle::encode()`
and `WriterSettings::rle_encode` were removed, and the emitted `SOK_HEADER` no longer advertises RLE.
Nothing signals a regression here — an encoder can be re-added and every test still passes — so the
rule is: this crate reads RLE and never writes it. Reader-side docs on `GameBoard::parsed()` and
`SavedGame::parsed()` still document RLE as accepted input, which is why `doc/img/rle_grammar.svg`
is still linked.

`src/rle/grammar.rs` and `src/saved_game/grammar.rs` are **generated — never edit them by hand**.
Edit the corresponding `grammar.peg` and regenerate; the exact commands (including the railroad-
diagram SVG for the docs) are recorded at the top of `src/rle/parser.rs` and
`src/saved_game/parser.rs`. They are run from the directory *above* the crate root.

## Error type convention

Each fallible subsystem pairs a public `XxxErrorKind` enum with a `XxxError(Box<ErrorPayload>)`
newtype exposing `kind()`, a hand-written `Display`, and `Error::source`. The `Box` keeps the error
small in `Result`. Follow this shape for new errors rather than deriving from a helper crate — there
is no `thiserror`/`anyhow` dependency.

## ID newtypes and piece structs

`BoxID`, `GoalID`, `PusherID` and `PlusID` are bounded newtypes. The first three are in
`src/piece/piece_id.rs` and `PlusID` is in `src/sokoban_plus/plus_id.rs`, each file with its own
local `macro_rules!` generating trait impls. The two families differ deliberately:
`BoxID`/`GoalID`/`PusherID` get `From<u8>` (always valid — both maxima exceed 255) plus checked
`TryFrom` for the other nine integer types, while `PlusID` wraps a `NonZeroU16` and gets **no `From`
at all**, so `PlusID::new(0)` is an error. Reverse-direction `PartialEq` impls are deliberately
omitted — see the comment in either file citing std's cross-crate considerations.

`src/piece/board_pieces.rs` holds the three piece structs — `Pusher`, `Boxbox` and `Goal`, plain
`pub` field bags. `Boxbox` is spelled that way because `Box` is taken. They are produced by
`StaticBoardAnalysis`, by `GameBoard::pushers()`/`boxes()`/`goals()`, and by `manyban-engine`'s
`GameBoardUtilities::starting_boxes_and_goals()` — the last of those is what applies `SolvingMode`,
so in `Reverse` it builds boxes from goal tiles and goals from box tiles, and tags them through
`SokobanPlusUtilities::reversed()`. That is why the three `StaticBoardAnalysis::build_*`
constructors are `pub` rather than `pub(crate)`: they carry the `BoxID`/`GoalID` bound checks the
engine has to apply to the reversed arrangement.

## Optional `serde` and `json` features

Both off by default: `serde = ["dep:serde"]` and `json = ["dep:serde_json", "serde"]`. They are
separate so that `serde` alone drags in no JSON parser — it stays usable for the compact formats
noted below. `serde_json` is *also* an unconditional dev-dependency, since the serde tests are gated
on `serde` and must still build under `--features serde` alone.

`json` adds `FileFormat::Json` (`src/io/json_file_format.rs`), whose whole implementation is
`serde_json::to_writer_pretty`/`from_str` over a `Collection`. `src/io/tests_data/small_collection.json`
is generated from its `.sok` twin, so regenerate both together.

Impls are attached with
`#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]` next to the existing
`#[derive(..)]`, using fully-qualified paths so no file needs a feature-gated `use`.

Three types are different. `GameBoard`, `SavedGame` and `SokobanPlus` have private fields plus
invariants that only their constructors enforce, so each has a hand-written impl in a
`#[cfg(feature = "serde")] mod serde_impl` at the bottom of its file, delegating to a private
`XxxRepr` mirror struct that carries `deny_unknown_fields`:

- `GameBoard` → `{ tessellation, board }`, `printed(true)` out and `parsed()` back in.
  **`printed(true)` is load-bearing**: with `false` the default printer trims trailing floor columns
  and the board loses width.
- `SavedGame` → `{ tessellation, moves, title, solved_by, notes, current_move_idx }`, no
  `solving_mode` (it is recoverable from the leading `[]` jump section). Empty `moves` is the empty
  forward game — `parsed("")` fails, so that case is special-cased.
- `SokobanPlus` → `{ boxorder, goalorder }` as dense `Vec<Option<PlusID>>`, so that a non-Rust client
  need not reimplement the text form's "no ID" marker convention (`0`, or `99` under
  `parsed_legacy()`). The impl serializes `box_plus_ids()`/`goal_plus_ids()` and deserializes through
  the `BoxID`/`GoalID`-checked setters. The pair to keep in step is `pieces_order()` (text,
  marker-based) and `plus_ids()` (typed, `Option`-based), both private in `src/sokoban_plus.rs`: they
  perform the same dense expansion, so a change to one must be mirrored in the other. Do not
  reintroduce a third copy.
- The four ID newtypes get `serde(try_from = "u16", into = "u16")`, so their bounds are enforced on
  deserialize. A bare `derive` would silently bypass `MAX_BOXES_COUNT`/`MAX_PUSHERS_COUNT`.

`skip_serializing`, `skip_serializing_if`, `skip_deserializing`, `flatten` and `untagged` are
**banned crate-wide** — compact formats write struct fields positionally — while `#[serde(default)]`
and `deny_unknown_fields` are safe, the latter on the three mirrors only and never on
`Puzzle`/`Collection`/settings. Nothing enforces any of that; the rule and its reasoning are the
comment block above the `mod` list in `src/lib.rs`, with the placement half in `src/puzzle.rs`.

Board text is full of `#`, and edition 2024 reserves `"#` inside raw strings — JSON fixtures
containing boards need `r##"..."##`, not `r#"..."#`.

## Doc images are hosted, not shipped

Doc comments link images by absolute URL, pointing at `main`:

```text
https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/foo.png
```

**This is the only mechanism docs.rs supports.** Until v0.2.0 a `build.rs` copied `doc/img` into
`<target>/doc/static.files/` and the links were relative — that works locally, and every image still
404'd on docs.rs, which does not serve a crate's `static.files/` directory at all. Do not
reintroduce that approach and do not "fix" it by adjusting the relative path. Images are committed at
full size and served as-is; there is deliberately no derived, resized or recompressed copy, since
`exclude = ["doc/img/**"]` already keeps them out of the package.

**Filenames in `doc/img/` are a public URL surface.** Pointing at `main` means a wrong diagram can
be corrected for every published version by pushing a new file, with no release. The cost is that
renaming or deleting one breaks every already-published docs.rs page, silently. Replace contents
freely; **never rename or delete**. `scripts/check_doc_images.py` (the `doc image links` CI job)
guards this, including by comparing against the image names published in `v*` tags — which is why
that job checks out with `fetch-depth: 0`.

The script is offline, so it validates *names*, never whether a URL resolves. `cargo doc` doesn't
either — rustdoc checks intra-doc links only. After adding or renaming a link, sweep the URLs, and
note they resolve only once the image is **pushed**:

```sh
grep -rhoE 'https://raw\.githubusercontent\.com/[^ )"]+' crates/ --include='*.rs' | sort -u \
  | xargs -I{} sh -c 'printf "%s %s\n" "$(curl -sS -o /dev/null -w "%{http_code}" "{}")" "{}"' \
  | grep -v '^200 ' || echo "all image URLs OK"
```

## Ignored directories

`scratchpad/` is used for temporary scripts, notes, experiments and similar. It is not used by any
part of the codebase and can be safely ignored by any codebase analysis.

## Conventions

### Lints shape the code

Lints are configured in the workspace `Cargo.toml`; both crates use them unchanged. They warn on
`clippy::panic`, `unwrap_used`, `unwrap_in_result`, `expect_used`, `as_conversions`,
`default_numeric_fallback`, `cast_*`, and more. In practice:

- No bare `panic!`/`.unwrap()`/`.expect()` in library code. Prefer `unwrap_or_else`, `ok_or`,
  `checked_*`. Where panicking is genuinely the contract (e.g. `Index` impls), annotate the method
  with `#[allow(clippy::panic)]` rather than relaxing the crate lint.
- Bind numeric literals with an explicit type (`let position: usize = 4;`).
- Use `usize::from`/`TryFrom` instead of `as`.
- `.clippy.toml` permits `unwrap`/`expect` in tests, so tests need no ceremony.

Baseline is **zero** warnings under every feature combination. Two things that will otherwise let
you "confirm" a clean tree that isn't one: a warning in test code only appears with `--all-targets`,
and clippy caches aggressively — `cargo clean -p sokoban-elements -p manyban-engine` first.

### Tests

Inline `#[cfg(test)] mod tests` at the bottom of the file under test — there is no `tests/`
directory. `use super::*;`, stock `#[test]` with `assert!`/`assert_eq!`/`assert!(matches!(..))`.
Tests return `Result<(), XxxError>` and use `?` rather than unwrapping, ending in `Ok(())`. Names
are prose-style `it_*`/`when_*`. No `rstest`, no `pretty_assertions`. Private state is in scope, so
a test may reach for it (e.g. `board.data`) where that state *is* what's being asserted, but not
otherwise. Board fixtures whose rows have meaningful leading spaces are better built as an array
plus `.join("\n")` than with `indoc!`.

**A large `mod tests` is grouped into topical `mod test_*` submodules**, each opening with
`use super::*;` so it inherits the parent's imports and helpers.

**A test belongs to the module holding the code it exercises**, which is not always where the public
function lives — and since the workspace split, not always in the same crate:

- **`game_board.rs`** — `GameBoard`'s own contracts: that each dispatching method reaches the right
  implementor, that every `&mut self` method calls `normalize_dimensions()`, the empty-board
  invariant, cross-tessellation `Tessellation::ALL` sweeps, and the methods that do *not* dispatch
  (`grow()`, `normalize()`, `enclose()`, serde).
- **`manyban-engine`'s own modules** — anything about *playing* a board, even when the fixture is a
  board and the assertion reads like a board assertion. A `sokoban-elements` test may not call the
  engine, so a test that needs to is in the wrong crate by construction.
- **`game_board/parser.rs`** — the shared default `BoardParser`/`BoardPrinter`/`BoardResizer` bodies
  that `sokoban_board.rs`, `trioban_board.rs` and `octoban_board.rs` inherit verbatim. That includes
  the `[Trioban, Octoban]` parity-padding sweeps: both share one rule, so those are one assertion
  about one default, not two tessellations' geometry.
- **`game_board/<tessellation>_board.rs`** — that tessellation's own geometry: Hexoban's overrides,
  and per-tessellation transform expectations.
- **`src/tessellation/<tessellation>.rs`** — the raw coordinate maps themselves, in
  `mod test_transforms`.

Three traps in that split:

- **A Sokoban-only test is not automatically a Sokoban test.** Most use Sokoban as the simplest
  vehicle for a `GameBoard`-level contract. Move a test down only when its *subject* is the
  tessellation.
- **`trioban_board.rs` and `octoban_board.rs` are stubs**, so a test placed there exercises
  `game_board/parser.rs` or `src/tessellation/` instead. Both are near-empty on purpose; don't pad
  them.
- **A parsing test that merely *asserts* on a played quantity is still a parsing test.** Only move a
  test when the thing it is *about* moved.

Test modules are **self-contained**: each carries its own copy of the fixtures and assertion helpers
it uses, and shares nothing with a parent or sibling. The duplication is deliberate — do not hoist
them into a shared module, tempting as it looks. But `assert_invariant()` and `assert_empty()` encode
the width-normalization and empty-board invariants, so a change to what those *mean* has to reach
every copy: `grep -rn 'fn assert_invariant' crates/`.

**A submodule changes a test's path**, so `-- --exact` filters and any doc naming a test have to
carry it. Combined with `#[rustfmt::skip]` this bites twice: rustfmt skips a marked item *entirely*,
indentation included, so a skipped fn moved into a submodule keeps its old indent forever and has to
be re-indented by hand.

### Docs

`///` on public items, with `# Usage`/`# Examples`/`# Grammar`/`# Todo` headings. Intra-doc links
use the explicit-path form only when it can't be avoided: `[TileKind](crate::TileKind)`. Use shorter
paths where referenced type is already used in module: `[TileKind]`. Doc examples are compiled and
run, and use the hidden-`main` pattern:

````rust
/// ```rust
/// use sokoban_elements::*;
///
/// # fn main() -> Result<(), BoardSyntaxError> {
/// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
/// #     Ok(())
/// # }
/// ```
````

File-format specification quotes use a non-Rust `sok_file_format` fence so they aren't compiled.
`# Todo` sections are used as in-code design notes and are worth reading before changing nearby
behavior.

Crate-level documentation is `src/lib.rs.md`, included via `#![doc = include_str!("./lib.rs.md")]`.
`README.md` is a separate, shorter file, and the **real one is
`crates/sokoban-elements/README.md`** — the workspace root `README.md` is a symlink to it, for
GitHub. `LICENSE` is arranged the same way, which is what gets it into the published `.crate`:
cargo does not follow a symlink out of the package directory.

**Everything from the title through the `## Examples` heading is byte-identical in `README.md` and
`src/lib.rs.md`**, badges included; that heading is the last shared line, and below it they diverge
deliberately. Nothing enforces this and it has rotted before, so an edit above `## Examples` must be
made in both files. `README.md` is the canonical side when they disagree. `DEV_NOTES.md` carries the
`diff <(sed …)` check to run afterwards; if it ever reports a diff starting *at* the heading rather
than below it, the two headings have drifted apart again rather than the bodies diverging.

### Board text in examples

Board text in doc examples is written as a stacked array of row strings joined with `"\n"`, so that
a human reading the example can see the board:

````rust
/// ```rust
/// #[rustfmt::skip]
/// let board_text = [
///     "#####",
///     "#@$.#",
///     "#####",
/// ]
/// .join("\n");
````

Not the one-line `"#####|#@$.#|#####"` form, even though `parsed()` accepts it. Two exemptions:
examples whose subject *is* run-length encoding (`src/rle.rs`, the `# Grammar` section of
`GameBoard::parsed()`, the spec quote in `src/io/file_format.rs`), and the serde wire-format example
in `GameBoard`'s `# Serde` section, which shows the literal on-the-wire string and would misdocument
the format in any other shape.

**`#[rustfmt::skip]` is load-bearing.** `format_code_in_doc_comments = true` means rustfmt formats
code inside `///` fences as if it were real code, and it will destroy a stacked board array —
collapsing it onto one line, or fill-packing every row inside the brackets. A stacked array survives
unaided only when the flattened form exceeds `array_width = 60` **and** some row literal exceeds
`short_array_element_width_threshold = 10`, which is why the few widest boards carry no attribute
while every smaller one needs one. Two traps:

- The attribute must be a **visible** line. `# #[rustfmt::skip]` is silently useless — rustdoc-hidden
  lines are stripped before rustfmt ever sees the code block.
- It covers the `let` only, not the `GameBoard::parsed(..)` call under it, which rustfmt still wraps
  per `fn_call_width = 70`.

Existing tests were deliberately not retrofitted, so test fixtures still come in every form. New
tests should prefer a readable board anyway: `indoc!` is the established idiom there and rustfmt
never reformats a string literal's contents.

### Public API stability

`sokoban-elements` **is published on crates.io** — `v0.2.0` and `v0.2.1` are live, and their
docs.rs pages are public. It is nonetheless pre-1.0 and has no known downstream users, so breaking a
public API needs no deprecation period, no migration shim and no `#[deprecated]` ceremony — rename
it, change its signature, or delete it. Mark the commit subject (`feat!:`/`refactor!:`) and move on.

The one thing being published does change: under cargo's semver rules a `0.x` **minor** bump is the
breaking one, so a release carrying a `!` commit goes `0.2.x → 0.3.0`, never `0.2.x → 0.2.(x+1)`.
`manyban-engine` is `publish = false` but shares the version, so it moves in lockstep regardless.

### Git

Conventional-commit subjects (`feat:`, `fix:`, `refact:`, `docs:`) with type names in backticks.
`main` tracks `origin/main`.

- Committing straight onto `main` is fine — no branch and no PR for ordinary work.
- Pushing `main` to `origin` is fine without asking: the user is the sole maintainer. Wait until the
  commits are settled and need no more amends or rebases. Tags are different: only `/release` pushes
  them (see "CI and releasing").

### Changelog

`CHANGELOG.md` is written by hand, never generated from the commit log. A commit that changes
something a user of `sokoban-elements` would notice adds its entry under `## unreleased` in the same
commit. If the change alters something that is itself unreleased, edit the existing entry instead.

- Subsections, in this order and only when needed: `### Breaking changes`, `### Added`,
  `### Changed`, `### Fixed`. `/release` picks the version from them, so an entry in the wrong one
  gives a wrong version number.
- Entries are about `sokoban-elements` and don't say so. `manyban-engine` is unpublished and
  normally gets none.
- **Keep each entry on one line, however long.** The section becomes the GitHub release notes, and
  GitHub shows a line break inside an entry as a line break.
- **Don't rename the `## unreleased` heading**, and keep it when it is empty. `cargo release` finds
  it by exact text and adds `## vX.Y.Z (YYYY-MM-DD)` below it.

### CI and releasing

Two workflows in `.github/workflows/`. `ci.yml` runs on push and PR and is the record of what it
checks; it tracks floating `stable` deliberately, so a Rust release that widens a lint turns CI red
on an unrelated commit — the standing decision is to fix the code, not pin the toolchain.

`publish.yml` runs when a **`v*` tag is pushed**: it uploads `sokoban-elements` to crates.io, then
creates the GitHub release from the version's section in `CHANGELOG.md`. So **never push a tag
outside `/release`** — an upload can't be undone. It authenticates with trusted publishing (OIDC),
so no API token is stored in the repository. Two things that are easy to break:

- crates.io ties the trusted-publisher config to **this repository and this workflow's filename**,
  so renaming the file breaks publishing until crates.io is updated.
- Uploading and creating the release have to stay in one workflow. A release created with the
  built-in `GITHUB_TOKEN` starts no other workflow, so a `release:`-triggered upload never runs.

The job refuses to publish when the tag does not match the version in `Cargo.toml` or the changelog
has no entries for it. `workflow_dispatch` runs the upload path as a dry run and creates no release.

Version bumps are `cargo release` (config in the root `Cargo.toml`), set to `publish = false` and
`push = false` — it bumps, updates the changelog heading, commits and tags only. Both crates share
one version and move in lockstep even though `manyban-engine` is `publish = false`, because
`manyban-engine` declares `sokoban-elements = { version = "…", path = … }` and that string has to
track. **The full procedure is the `/release` skill, `.claude/skills/release/SKILL.md`, not here.**
Only the user starts it.
