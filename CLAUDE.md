# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this repository is

A `cargo` workspace with two members:

| crate                     | role                                                                  |
| ------------------------- | --------------------------------------------------------------------- |
| `crates/sokoban-elements` | the library — parsing/writing boards, saved games and file formats     |
| `crates/manyban-engine`   | `publish = false` game engine built on it                             |

Everything below — every bare `src/…` and `doc/…` path — is relative to
**`crates/sokoban-elements/`** unless the section says otherwise; `### The manyban-engine crate`
below covers the other one and marks its paths. Commands are run from the **workspace root**, which
is also where `Cargo.lock`, `target/`, `README.md`, `TODO.md`, `LICENSE` and every dotfile
(`.cargo/`, `.rustfmt.toml`, `.clippy.toml`, `.rust-analyzer.toml`) sit. `/target` and `/scratchpad`
in `.gitignore` are root-anchored.

**The dependency edge is one-way: `manyban-engine → sokoban-elements`.** Nothing in
`sokoban-elements` may call into the engine, not even from a test — there is no dev-dependency back
edge and adding one would be a cycle. That constraint is what shapes several decisions below, and it
is the first thing to check when something "obviously" belongs on the other side.

## Commands

```sh
cargo +nightly fmt                              # ALWAYS nightly - see below
cargo test                                      # lib tests + doctests
cargo test game_board::tests                    # one module, submodules included
cargo test game_board::tests::test_resizing     # one submodule - see `### Tests`
cargo test it_pads_short_rows                   # substring filter - may match several tests
cargo test game_board::tests::test_parsing::it_pads_short_rows_to_board_width -- --exact   # one
cargo test --doc                                # doctests only
cargo test --all-features                       # the only way to run the serde tests
cargo clippy --all-targets --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
```

`.cargo/config.toml` defines aliases that bundle the flags this crate wants everywhere
(`--all-features` so optional-feature code is covered, `--all-targets` so `#[cfg(test)]` code is
linted). Prefer them over retyping the long forms:

```sh
cargo chk       # check   --workspace --all-targets --all-features
cargo clp       # clippy  --no-deps --workspace --all-targets --all-features
cargo tests     # test    --workspace --all-features   (`cargo tests --doc` for doctests only)
cargo docs      # doc     --no-deps --workspace --all-features
cargo nextests  # nextest run --workspace --all-features --show-progress only
```

`cargo-nextest` is installed and much faster, but it **runs no doctests**, so `cargo nextests` has
to be paired with `cargo tests --doc` — and this crate keeps a lot of behavior in doctests.

`cargo docs` denies rustdoc warnings on its own — `.cargo/config.toml` sets
`[build] rustdocflags = ["-D", "warnings"]`, so a broken intra-doc link is `error: could not
document`, not a warning. The explicit `RUSTDOCFLAGS="-D warnings"` prefix above is therefore
belt-and-braces, and still the right habit outside this repo.

**Do not "simplify" that key back to `[env] RUSTDOCFLAGS`.** It was written that way and it silently
did nothing: cargo reads `RUSTDOCFLAGS` from its own environment when it starts, whereas `[env]`
only populates the environment of the processes cargo *then spawns* — so rustdoc lints never saw it,
and `cargo docs` passed over a broken link for as long as the block existed. Both directions are
tested. Publishing was never affected either way: the root `Cargo.toml`'s `[workspace.metadata.docs.rs]`
passes `-D warnings` through `rustdoc-args`.

Every serde test is `#[cfg(feature = "serde")]` (Cargo has no optional dev-dependencies), so plain
`cargo test` runs **none** of them. Use `cargo test --all-features` — or `cargo tests` — when
touching anything they cover.

**Formatting requires nightly.** `.rustfmt.toml` relies on nightly-only options (`fn_single_line`,
`group_imports`, `imports_granularity`, `struct_field_align_threshold`, `wrap_comments`,
`format_code_in_doc_comments`, `reorder_impl_items`). Plain `cargo fmt` on stable prints a
`can't set ...` warning per option and then **reformats anyway with them dropped**, mangling the
whole repo while exiting 0. Always `cargo +nightly fmt`, then `git diff --stat` to confirm only
intended files changed.

`cargo +nightly fmt --check` currently passes on a clean checkout. Generated files are the likely
place for it to come back on a toolchain bump, so if `fmt` starts rewriting files you did not touch
— historically `src/rle/grammar.rs` and `src/saved_game/grammar.rs` — revert those (`git checkout
--`) to keep a change focused, unless cleaning up formatting is the actual task. Either way, `git
diff --stat` after formatting.

After `cargo clean --doc` or deleting `target/doc` by hand, run `touch crates/sokoban-elements/build.rs` — otherwise the
build script doesn't re-run and doc images vanish (see `build.rs`).

## Architecture

### Flat public API over private modules

Every module in `src/lib.rs` is private; the public surface is a flat set of re-exports. Inside the
crate, refer to types as `crate::TileKind`, never by module path. Doc examples use
`use sokoban_elements::*;`. A new public type must be added to the `pub use` list in `src/lib.rs` or it
is unnameable by callers.

Because that list is the entire public surface, **moving a type between modules is not a public API
change** — which is why the file layout gets reorganized freely. Two groupings are worth knowing:

- `GameBoard` itself is in `src/game_board.rs`, but a good part of its impl is in siblings:
  `index.rs` (the `Index`/`IndexMut` impls), `iterator.rs` (`GameBoardIter` and `IntoIterator for
  &GameBoard`), plus `edges.rs`, `errors.rs`, `transform.rs` and the parser family described below.
  Neither of the first two varies by tessellation.
- `src/piece.rs` holds the four ID newtypes *and* the three piece structs `Pusher` / `Boxbox` /
  `Goal` — see `### ID newtypes and piece structs` below.

Both crates in the workspace are library-only, and `sokoban-elements`' only targets are the lib and
`build.rs`. There is deliberately no `src/main.rs` and no `src/bin/` in either, and neither
`Cargo.toml` declares a `[[bin]]`. Cargo auto-discovers either path, so adding one silently adds a
binary target to every build and test run — don't, unless a binary is genuinely wanted.

### Four game tessellations, three different dispatch patterns

`Tessellation` is `Sokoban | Hexoban | Trioban | Octoban`, and nearly every text operation varies by
tessellation. The three subsystems dispatch differently — match the local pattern rather than
unifying them:

- **`src/game_board/`** — traits with default method bodies (`BoardParser`, `BoardPrinter`,
  `BoardResizer`, all in `src/game_board/parser.rs`) plus four unit-struct implementors in
  `src/game_board/<tessellation>.rs`. `game_board/sokoban.rs`, `game_board/trioban.rs` and
  `game_board/octoban.rs` are stubs: they inherit every default and declare nothing but
  `BoardResizer`'s `const TESSELLATION`. Only `game_board/hexoban.rs` overrides (and is ~2000 lines,
  because hex boards are stored in a dense "internal" form and converted to/from the printed
  "external" form via `HexobanHelper::convert_to_internal` / `convert_to_external`). Shared
  behavior therefore belongs in a trait default in `parser.rs`; Hexoban usually needs a matching
  override. Each of the four files says this in its own `//!` header.

  **Always name the directory when naming one of these files.** Three modules are called
  `hexoban.rs` — under `src/tessellation/`, `src/game_board/` and `src/saved_game/` — and so on for
  the other three. A bare `hexoban.rs` is ambiguous, `cargo test hexoban` matches all three, and
  each file's `//!` header opens by naming which of the three it is.
- **`src/saved_game/`** — plain structs with inherent associated functions
  (`<Tessellation>MovesParser::direction_to_char` / `char_to_direction`), dispatched by an explicit
  `match tessellation` in `src/saved_game/parser.rs`. No trait involved. `replay.rs` is tessellation-
  agnostic instead: it reaches geometry only through `Point2D::neighbor()`, so it needs no arm per
  tessellation.
- **`src/tessellation/`** — the geometry itself, in four private sibling modules
  (`sokoban.rs`, `hexoban.rs`, `trioban.rs`, `octoban.rs`), each exposing the same four items:
  `KNOWN_DIRECTIONS`, `TILE_SHAPES`, `tile_shape_from_pos()` and `neighbor_checked()`.
  `Tessellation` reaches them via four separate `match self` blocks in its own inherent methods
  (`known_directions`, `tile_shapes`, `tile_shape_from_pos`, `neighbor`). Note the two
  `tile_shape_from_pos()` arities: Sokoban and Hexoban take no arguments (one shape everywhere),
  Trioban and Octoban take `(x, y)`.

`GameBoard` and `SavedGame` themselves each `match self.tessellation` to pick an implementor, so
adding a tessellation means touching every such match — but **those matches announce themselves**.
`Tessellation` is a plain same-crate enum with no `#[non_exhaustive]`, and no `match` on it anywhere
in either crate has a `_` arm, so a fifth variant is `error[E0004]` at every one of them and `cargo
chk` prints the full list. Don't go hunting for them by hand. The two places the compiler stays silent
each carry a `//` comment saying so: the three `ALL_TESSELLATIONS: [Tessellation; 4]` copies
(`grep -rn 'ALL_TESSELLATIONS: \[' crates/`), and the `SokWriter::variant_name()` /
`SokReader::parse_tessellation_str()` pair, where only the writer matches on the variant itself so
the crate can end up writing a name it refuses to read back. The third silent one is miswiring, per
the next paragraph — an arm compiles whichever module it points at.

**The `Tessellation` match arms are easy to miswire.** All four arms of a block are the same shape,
the module names echo the variant names, and getting two arms crossed compiles cleanly. "fix:
`Tessellation` dispatched `Sokoban` and `Hexoban` to each other's module" fixed exactly that:
`Sokoban` and `Hexoban` had been swapped in `tile_shape_from_pos()` and `neighbor()`, so a Sokoban
board ran hexoban geometry and `Direction::Up` — absent from hexoban's `KNOWN_DIRECTIONS` — returned
`None` from every position. Only two of the six possible pairwise swaps compile at all; the other
four are caught by the arity difference above. Both compiling swaps (`Sokoban`/`Hexoban` and
`Trioban`/`Octoban`) are now caught by `tessellation::tests`, which is also the only coverage of the
dispatch itself — the tests in the four submodules call `neighbor_checked()` directly and never go
through `Tessellation`.

`BoardResizer::TESSELLATION` is a second arm of the same family: each implementor names its own
variant in one line, and naming the wrong one compiles and silently applies another tiling's
padding rule. All four are pinned by
`game_board::tests::test_resizing::resizer_implementors_identify_their_tessellation`.

### GameBoard data model and its invariant

`ParsedBoard = Vec<Vec<TileKind>>`, row-major: outer `Vec` is rows (y), inner is columns (x). Origin
`(0, 0)` is top-left, Y grows downward.

**Rows are always width-normalized** — every row has exactly `width()` tiles, with short parsed rows
padded using `TileKind::Floor`. This is load-bearing, not incidental:

- `BoardResizer` methods call `assert_width_normalized(body)` (`src/game_board/parser.rs`), and they
  are reachable from the public resizing methods (`add_rows()` / `remove_columns()` / `trim()` and
  friends). Rigid mirroring and rotation instead go through `src/game_board/transform.rs`.
- `Index<usize>` (linear `y * width + x`) relies on it *silently*: `pos % width` is always in range,
  so on ragged data the only bounds check is the row lookup, and an out-of-range column returns the
  **wrong tile** instead of panicking.

**A board with no columns is the empty board** — `width() == 0` if and only if `height() == 0`.
Width-normalization alone does not give this: N rows of length 0 *are* all equal length, so the
`assert_width_normalized` checks hold vacuously while every `Index` access panics and `iter()`
yields nothing. Both clauses together are what make indexing and iteration well defined.

Enforcement is a funnel at the `GameBoard` boundary, not in the resizer primitives: private
`GameBoard::normalize_dimensions()` (wrapping `normalize_dimensions` in `parser.rs`) is called by
`parsed()`, `parsed_from_tiles()` and by every mutator — `grow()`, `add_rows()`, `remove_rows()`,
`add_columns()`, `remove_columns()`, `trim()`, `mirror()`, `rotate()`, `enclose()`. **A new
`&mut self` method must call it**; that is the one way this leaks, and it leaks silently. The
primitives themselves are left free to produce zero-length rows in intermediate states, since
`normalize_dimensions()` cleans up after the whole call. (`new()` is the one constructor that does
not call it — it hand-rolls the same collapse, returning empty data whenever either dimension is
zero.)

Do not confuse it with public `GameBoard::normalize()`, which is a different and *destructive*
operation: it runs a `StaticBoardAnalysis`, replaces every non-playable tile with floor,
reconstructs missing walls around the play area, and crops to the bounding box of what it kept —
playable area **union** significant walls. That one is a board-content rewrite a caller asks for, not
an invariant fixup.

The union is load-bearing, and getting it wrong was a real bug: the flooring loop retains
`playable_area ∪ significant_walls` while the crop used `bounds(significant_walls)` alone, so a
playable tile on the board edge — which has no off-board neighbour that could become a significant
wall — was deleted four lines after being retained. Two consequences to keep in mind:

- `normalize()` does **not** produce a closed board. A play area that reaches the board edge is
  confined by the edge, not by a wall, and no wall is invented for it.
- `playable_area()` is a flood fill seeded from pusher positions, so a board with **no pusher** has
  no playable area and therefore no significant walls either. The retained set is empty; `normalize()`
  returns early and leaves the board alone. Before the fix, the flooring loop wiped every tile and
  the crop's `min_x().unwrap_or(0)` fallback collapsed the result to a 1x1 floor board.

### Editing is one edge at a time

There is deliberately no `resize(cols_left, cols_right, rows_top, rows_bottom)`. It existed and was
removed: with four edges changing in one call, the result depended on the order the four loops
happened to run in, and some orders collapsed the board to empty while others didn't. The four
`add_*`/`remove_*` methods take a `HorizontalEdge` (`Top`/`Bottom`, for rows) or a `VerticalEdge`
(`Left`/`Right`, for columns) plus a `usize` count and return the `usize` they actually applied, so
sequencing is the caller's to choose. Three consequences worth knowing:

- **Removals saturate.** `remove_rows(Top, 42)` on a 11-row board removes 11, it is not an error.
  Removing every column removes the rows with it, per the invariant above.
- **A Top or Left edit can change the *perpendicular* dimension.** Only Top and Left shift existing
  content, so only they can break tile geometry, and the fix is one padding line across the other
  axis: `add_rows(Top, 1)` on a Trioban or Octoban board also adds a left column, and
  `add_columns(Left, 1)` also adds a top row. Hexoban needs it on odd Top counts when the retained
  board spans both row parities. Even counts need nothing, so one batched call differs from N
  single-line calls — that is deliberate. Bottom and Right never pad. Commit "feat!: add GameBoard
  rotation and rigid mirroring" introduced all of this;
  `doc/dev-notes/board-geometry-and-transformations.md` §6 and §7 are the reference. - **An emptied
  board cannot be grown back one edge at a time.** Because `normalize_dimensions()` runs at the end
  of *each* call, `add_rows` on an empty board produces zero-length rows that are immediately
  collapsed away, and `add_columns` has no rows to add to.

`grow(width: NonZeroU16, height: NonZeroU16)` is the way back from the empty board, and one of the
two resizing methods that are not per-edge. It takes each axis to `max(current, wanted)`, so it never
shrinks and a call asking for less than the current size on both axes is a no-op. Because it only
ever extends Bottom and Right — dimension-local in every tessellation, per
`doc/dev-notes/board-geometry-and-transformations.md` §6 — it needs no `match self.tessellation`
and adds no perpendicular padding line, so existing tiles keep their `(x, y)`. Its primitive is the
free `grown()` in `parser.rs`, next to `normalize_dimensions()`, not a `BoardResizer` method: a
four-arm match for a tessellation-independent operation is exactly the miswire surface `mirror()`
and `rotate()` avoid. The `usize::MAX` saturation the arguments suggest is unreachable —
`NonZeroU16` caps a request at 65535 and `usize: From<u16>` is guaranteed — so the only saturation
in play is the one `Size2D::size()` already does on `width * height`.

`enclose()` is the other non-per-edge one, and it is where "is this board closed?" is answered.
`StaticBoardAnalysis::flood_fill()` stops at walls **and at the board edge**, so the play area is
always confined by the two together; a board is closed exactly when the edge is doing none of that
work, which is what the new `StaticBoardAnalysis::is_playable_area_confined()` reports. So enclosing
needs no inward wall reconstruction — every on-board position beside the play area and not in it is
already a wall, because that is why the flood stopped there. `enclose()` therefore only has to make
room: grow one line on each edge the play area's bounding box touches, then turn every
`is_empty_floor()` tile on the resulting outer edge into a wall. Three things that are deliberate:

- **The growth order is fixed: Bottom, Right, Top, Left.** Only Top and Left shift content and may
  add a perpendicular padding line, so a board leaking both would otherwise get different dimensions
  depending on order — the same order-dependence that removed `resize()`. Pinned by
  `game_board::tests::test_enclosing::enclose_is_deterministic_when_two_edges_leak`.
- **Walling the outer edge afterwards is what makes it a single pass.** Every added line is floor,
  and so is any perpendicular padding line, so nothing has to track where those landed. Growth only
  moves content *away* from an edge, so an untouched edge stays untouched.
- It over-reaches slightly: dead floor on an edge that was *not* grown becomes wall too. That floor
  is outside the play area so the puzzle is unchanged, and an already-closed board returns early, so
  `enclose()` is idempotent.

`GameBoard` supports `Index`/`IndexMut` for `(x, y)`, for `Point2D` and for linear `usize` — all six
impls in `src/game_board/index.rs` — and `iter()` / `for .. in &board` yielding row-major
`((x, y), TileKind)` pairs. Tiles are returned by copy (`TileKind` is `Copy`).

Note `TileShape` is *not* stored per tile — it is derived from position by
`Tessellation::tile_shape_from_pos(x, y)`.

### The manyban-engine crate

**Paths in this subsection and the two that follow it are relative to `crates/manyban-engine/`.**

The engine holds everything that asks a question about *playing* a board rather than about what is
written on one. Its public surface is a flat `pub use` list over private modules, exactly like
`sokoban-elements`, and it consists of five things:

| type | module | what it owns |
| ---- | ------ | ------------ |
| `SavedGameUtilities` | `src/saved_game_utilities.rs` | `metrics`, `is_solution`, `is_replayable`, `converted_to_forward`, plus `SavedGameMetrics` and the `SavedGameConversionError` family |
| `GameBoardUtilities` | `src/game_board_utilities.rs` | `is_playable`, `starting_boxes_and_goals`, plus `GameBoardIsPlayable` |
| `SokobanPlusUtilities` | `src/sokoban_plus_utilities.rs` | `reversed`, `is_playable`, plus `SokobanPlusIsPlayable` |
| `PathUtilities` | `src/path_utilities.rs` | `pusher_path`, `pusher_reachable_area`, and the private `is_pusher_obstacle` they share |
| `ZobristHasher` | `src/zobrist_hasher.rs` | incremental game-state hashing |

The four `*Utilities` types are **namespaces, not values** — unit structs holding associated
functions, because a cross-crate inherent `impl` on `SavedGame` is `E0116`. Each takes what it acts
on as its first argument: `SavedGameUtilities::metrics(&saved_game, Some(&board))`. Do not add state
or a constructor to one; an extension trait is the alternative if method syntax ever becomes worth
the trade. `ZobristHasher` is not one of them — it is an ordinary stateful type that happens to live
here, so don't fold it into `GameBoardUtilities`.

What the engine needed from `sokoban-elements` to be possible at all, all of it additive:
`SavedGame::moves_count()`/`pushes_count()`, `SokobanPlus::box_plus_ids()`/`goal_plus_ids()`,
`StaticBoardAnalysis::size()`/`tessellation()`, and `flood_path()` plus
`build_box()`/`build_goal()`/`build_pusher()` promoted to `pub`. Adding another such accessor is the
normal way to unblock engine work — the thing that is *not* available is calling the engine from
`sokoban-elements`.

`StaticBoardAnalysis` itself stays in `sokoban-elements`: `GameBoard::normalize()`, `enclose()`,
`pushers()`, `boxes()` and `goals()` all depend on it. Only the pusher-walking half left.

### The one place a board and a saved game meet

Four functions on `SavedGameUtilities` pair a `SavedGame` with a `GameBoard`, and all four are the
same replay (`src/saved_game_utilities/replay.rs`) asking a different question:

- `metrics(saved_game, board: Option<&GameBoard>)` — four of the six metrics come from the step
  sequence alone; `box_lines` and `box_changes` need to know *which box* each push moved, which no
  saved-game text format encodes, so they are `Option<usize>`. Commit "refact!: removed unimplemented
  `SavedGame` solution metrics" had removed these four as `todo!()`, arguing the set belongs in a game
  engine — which is where they now are.
- `is_replayable(saved_game, on: &GameBoard) -> (bool, usize)` — the `usize` is the **count of steps
  that replayed**, not the index of the last one, so `(false, 0)` is "nothing replayed" and
  `(true, 0)` is "no steps". Since jump and pusher-change sections replay as whole units, a section
  failing part way contributes zero steps.
- `is_solution(saved_game, to: &GameBoard, sokoban_plus: Option<&SokobanPlus>) -> bool` — see the
  Sokoban+ note below. It also requires `to` to be playable, which is
  `GameBoardUtilities::is_playable()` plus `SokobanPlusUtilities::is_playable()` when tags are given.
  Without that, a board with no boxes reports itself solved by every game. This is the *only* caller
  of either playability check in either crate.
- `converted_to_forward(saved_game, board, sokoban_plus) -> Result<SavedGame, SavedGameConversionError>`
  — the odd one out: it *returns a game* rather than a fact about one, and it is the only one of the
  four that is fallible. See `### Inverting a reverse solution` below.

`sokoban-elements` keeps `SavedGame::moves_count()` and `pushes_count()` rather than deferring to
`metrics()`, because the `.sok` writer builds a save game's default title out of exactly those two
and cannot call the engine. `metrics()` calls them in turn, so there is one implementation, not two.

Things to know before touching `replay.rs`:

- **It is not the engine's public face and must not grow into one.** Private module, no public state
  type, no legality API, no undo — the crate around it is the engine now, but this replay is still
  only a way to answer the four questions above. Four `pub(super)` entry points (`box_metrics`,
  `replayed_steps`, `is_solution`, `pusher_after_last_push_or_pull`) over one private
  `played_steps()` prologue;
  `run()` returns how many steps it applied, and every `apply_*` leaves the state untouched when it
  fails, which is what makes that count meaningful. The fourth entry point is deliberately shaped as
  a *question about a replay* rather than as exposed state: there is no trajectory type and no
  per-step API, and it takes no step count — a count could cut a `[...]` or `{...}` run in half,
  whereas the `PushOrPull` it actually cuts at is always a single step.
- **Any illegality returns `None`/`false`, never an error** — walking into a wall, a push with no box,
  a pusher-change path ending nowhere. That is also how a mismatched board is detected, so loosening a
  check silently turns "wrong board" into believable-but-wrong numbers.
- **Sokoban+ tags join on position, never on piece id.** `BoxID` and `GoalID` come from two separate
  scans — `boxes()` over `has_box()`, `goals()` over `has_goal()`, and `has_goal()` also matches
  `BoxOnGoal` *and* `PusherOnGoal` — so the n-th box and the n-th goal are not a pair. `GameBoard`'s
  own doctest shows it: on `"#####|#@$*#|#####"` the only goal is `GoalID(0)` while the box on it is
  `BoxID(1)`. `plus_ids()` therefore keys both sides by `Point2D`, and `Replay::starts` records where
  each box began so its tag can be looked up after it has moved. `boxes[i].plus_id ==
  goals[i].plus_id` is always wrong.
- **A reverse game is replayed from the *solved* position**, boxes taken from the goal cells per
  `SolvingMode::Reverse`, so callers pass the puzzle's board in either solving mode. Pushers are not
  moved by that switch, which is why boxes and pushers are tracked as separate collections rather
  than as tiles: in reverse a pusher can legitimately start on top of a box.
- **Pulls find their box by the invariant `neighbor(box, direction) == pusher`**, not by stepping
  back with `Direction::opposite()` — the invariant needs no assumption about the geometry. That
  `opposite()` *is* the geometric inverse in all four tessellations, for every legal direction, is a
  separate fact, and since "test: pin `opposite()` as the geometric inverse of `neighbor()`" it is
  pinned by `sokoban-elements`' `tessellation::tests::opposite_is_the_geometric_inverse_of_neighbor`
  rather than merely true — a test in the *other* crate, so a change there can break this one.
  `convert.rs` depends on it; `apply_pull` still doesn't, and the comment there says so.
- **A pull may not start from a cell that holds a box.** The pulled box lands on the cell the pusher
  vacates, and `Replay::boxes` is a `HashMap` keyed by position, so without the guard in `apply_pull`
  the box underneath was *replaced* rather than the pull rejected — and `is_solution()`, which
  iterates only live boxes, then reported a solution for a game that lost one. Reachable because a
  `PusherOnGoal` cell seeds a box under the pusher and `apply_jump` allows landing on a box. Fixed by
  "fix: a pull may not stack two boxes on one cell"; `SolvingMode::Reverse` requires stepping off the
  box first, so no legal game is rejected.
- **Jumps and pusher changes are consumed as runs, not single steps.** A jump is only complete once
  the pusher lands (nothing along the way is validated — it passes over walls); a `{...}` path names
  the next pusher and moves nobody, and nothing guarantees the path itself is walkable, so only its
  endpoint is checked.
- A box line survives pusher repositioning — the last-push tracker is deliberately *not* cleared by
  moves, jumps or pusher changes. `box_lines <= pushing_sessions` is therefore **not** an invariant
  (nor is the reverse); `src/saved_game_utilities/replay.rs`'s
  `a_box_change_needs_no_pause_in_pushing` and `a_box_line_survives_repositioning_of_the_pusher` pin
  both directions.

### Inverting a reverse solution

`SavedGameUtilities::converted_to_forward()` (`src/saved_game_utilities/convert.rs`, private module,
thin public function) turns a reverse-mode solution into a forward-mode one. `TODO.md` asked whether
that needs a solver or game engine; it does not. The whole of it is: reverse the step order and flip
every direction with `opposite()`. Nothing else is possible only because `Step` stores push and pull as
**one** variant (`PushOrPull`), disambiguated by the game's `SolvingMode` — so no step ever changes
variant, and a converted sequence is the same steps read backwards.

Four things that are load-bearing and easy to undo by accident:

- **The input must be a solution**, checked with the public `is_solution()`. Not a nicety: a reverse
  game's *final* box placement is the forward game's *starting* one, so a partial reverse game has no
  forward expression at all. It also subsumes tessellation mismatch and non-replayability, which is
  why `NotASolution` is the first thing tried and covers so much.
- **Only the steps between the first and the last `PushOrPull` are kept.** The reason is not that the
  rest is idle walking (though it is). In reverse mode the pusher may stand *on* a box and walk away;
  inverted, that move would step *onto* a box, which `apply_move` refuses. Since a pull can't start
  from a box-occupied cell (see the `apply_pull` bullet above), the pusher is provably box-free from
  the first pull onward — the window is exactly the region where the one reverse-mode phenomenon with
  no forward counterpart cannot occur. It is also what removes jumps, because a rule-conforming
  reverse game keeps them all before the first pull.
- **The walk is prepended, not inverted.** A forward game starts where the board puts its pusher,
  which is generally not where the reverse game's last pull ended, so the gap is closed with
  `PathUtilities::pusher_path()` over the board's own occupancy. Consequence:
  `pushes_count`/`box_lines`/`box_changes` survive the round trip, `moves_count`/`pusher_lines` do
  not, and the result is not move-optimal.
- **The result is re-checked with `is_solution()` before being returned.** One extra replay, and it
  converts "silently emits a wrong forward game" into `ResultIsNotASolution`.

Single-pusher only (`MultiplePushers` otherwise), and a jump inside the window is `JumpInsideSolution`.
**`doc/dev-notes/converting-reverse-solutions.md` is the reference for both**, and is where the design
discussion lives rather than in `TODO.md`. The two things to know before touching either limit:

- The jump rule is not a convention this crate could relax — jumping only before the first pull is what
  makes reverse solving *sound*, since a mid-play jump would need a teleport in the forward game.
  Rejecting one structurally is cheap and correct; deciding whether a given one is *repairable* needs a
  full forward re-simulation, whose only other use is answering that same question.
- Multiban is doable but needs two things the single-pusher case did not: a recorded trajectory, because
  `{...}` runs must be recomputed rather than inverted (their paths are relative to whoever is active),
  and a routing prologue when the pusher position *sets* differ. That second one is anonymous MAPF —
  easier than the labeled NP-hard variant precisely because `Replay` tracks pushers by position only —
  but it is a graph algorithm. That used to be the argument against building it at all; now that this
  *is* the engine crate, the only question left is whether it is worth the work.

`is_solution()` can return `true` for a game `converted_to_forward()` rejects. That is deliberate and
documented on all three of `is_solution()`, `is_replayable()` and `converted_to_forward()`: the replay
answers questions about geometry and occupancy, never about the rules of the solving mode, so a
rule-breaking snapshot still parses, replays, and round trips. The conversion is the only place that
notices, and it reports rather than enforces.

### Text formats and generated PEG parsers

Run-length encoding (`Rle`) is a preprocessing step shared by board and saved-game parsing. Both RLE
and saved-game syntax are PEG grammars parsed with `peginator`.

`src/rle/grammar.rs` and `src/saved_game/grammar.rs` are **generated — never edit them by hand**.
Edit the corresponding `grammar.peg` and regenerate; the exact commands (including the railroad-
diagram SVG for the docs) are recorded at the top of `src/rle/parser.rs` and
`src/saved_game/parser.rs`. They are run from the directory *above* the crate root.

### Error type convention

Each fallible subsystem pairs a public `XxxErrorKind` enum with a `XxxError(Box<ErrorPayload>)`
newtype exposing `kind()`, a hand-written `Display`, and `Error::source`. The `Box` keeps the error
small in `Result`. Follow this shape for new errors rather than deriving from a helper crate — there
is no `thiserror`/`anyhow` dependency.

### Playability is a report, not an error

Both live in `manyban-engine` now: `GameBoardUtilities::is_playable(&board) -> GameBoardIsPlayable`
and `SokobanPlusUtilities::is_playable(&plus, for_boxes_count) -> SokobanPlusIsPlayable`. They
deliberately break the error convention above: both return a struct of `pub bool` flags, one per
cause, with `impl From<X> for bool` (`true` when no flag is set) and a `Display` listing the failures
or `"playable"`. The `SokobanPlus` one used to return `Result<(), SokobanPlusNotPlayableError>`; that
type is gone.

The reasoning, which applies to any similar check added later: unplayable data is a *state* to ask
about, not a failure. Invalid Sokoban+ parses, exports and round trips deliberately, and `GameBoard`
places no restrictions on itself at all — that is why *asking* moved to the engine while the data
types stayed. Nothing in either crate calls either function on a caller's behalf except
`replay.rs`'s private `is_playable()`, which combines the two for `is_solution()`.

Two traps:

- `SokobanPlusUtilities::is_playable()` takes a **count** and never looks at a board. It compares
  only the *assigned* tag multisets against each other and against that count — the `None` slots of
  `box_plus_ids()`/`goal_plus_ids()` are flattened away first — so an empty `SokobanPlus` is
  playable for any board, and `has_non_equal_count_of_boxes_and_goals` is a multiset comparison
  despite its name — `"1 1 3 3"` against `"1 1 1 3"` sets it though both assign four tags.
- `size_is_too_small` is `width * height < MIN_PLAYABLE_TILES` (3), via `Size2D::size()` because that
  saturates rather than overflowing. It is a floor for degenerate boards only: a `1x3` corridor is
  playable, and no real puzzle is ever rejected by it.

Neither struct is `#[non_exhaustive]`, so adding a flag is a breaking change.

### ID newtypes and piece structs

`BoxID`, `GoalID`, `PusherID` and `PlusID` are bounded newtypes, all four in `src/piece.rs`. Their
trait impls are generated by three local `macro_rules!` — `implement_piece_id_construct_from_int!`
and `implement_piece_id!` for the first three, `implement_plus_id_construct_from_int!` for `PlusID`.
Both macros are invoked for the same ten integer types (`u8`..`u64`, `usize`, `i8`..`i64`, `isize`),
but the two families differ in what they produce: `BoxID` / `GoalID` / `PusherID` get `From<u8>`
(always valid — both maxima exceed 255) and `TryFrom` for the other nine, checked against
`MAX_BOXES_COUNT` / `MAX_PUSHERS_COUNT`. `PlusID` wraps a `NonZeroU16` and gets **no `From` at
all**, only ten `TryFrom` impls, so `PlusID::new(0)` and every out-of-`u16` value are errors.
Reverse-direction `PartialEq` impls are deliberately omitted — see the comment in `src/piece.rs`
citing std's cross-crate considerations.

`src/piece.rs` also holds the three piece structs, which are plain `pub` field bags: `Pusher`
(`id`, `x`, `y`) plus `Boxbox` and `Goal` (the same three and `plus_id: Option<PlusID>`). `Boxbox`
is spelled that way because `Box` is taken. They are produced by `StaticBoardAnalysis`, by
`GameBoard::pushers()` / `boxes()` / `goals()`, and by `manyban-engine`'s
`GameBoardUtilities::starting_boxes_and_goals()` — the last of those is what applies `SolvingMode`,
so in `Reverse` it builds boxes from goal tiles and goals from box tiles, and tags them through
`SokobanPlusUtilities::reversed()`. That is also why the three `StaticBoardAnalysis::build_*`
constructors are `pub` rather than `pub(crate)`: they carry the `BoxID` / `GoalID` bound checks the
engine has to apply to the reversed arrangement. It was called `pieces()` until commit "refact!:
rename `GameBoard::pieces()` to `starting_boxes_and_goals()`"; the old name read as the aggregate of
the other three and so implied pushers, which it has never returned.

### Optional `serde` and `json` features

Both off by default: `serde = ["dep:serde"]` and `json = ["dep:serde_json", "serde"]`. They are
separate so that `serde` alone drags in no JSON parser — it stays usable for the compact formats
noted below. `serde_json` is *also* an unconditional dev-dependency, since the serde tests are gated
on `serde` and must still build under `--features serde` alone.

`json` adds `FileFormat::Json` (`src/io/json_file_format.rs`), whose whole implementation is
`serde_json::to_writer_pretty` / `from_str` over a `Collection`. Consequences worth knowing:

- The variant is `#[cfg(feature = "json")]`, which is why `FileFormat` is `#[non_exhaustive]` — the
  reasoning is a `//` comment on the attribute itself.
- `#[cfg]` is not legal on an `else if`, which is why `from_file_extension()` is a `match`. It still
  fails open — `it_maps_every_file_extension_to_its_format` is what catches a missing arm.
- A board that fails to parse surfaces as `IoReadErrorKind::JsonSyntaxError`, not
  `BoardSyntaxError`: `GameBoard::deserialize` flattens the cause through `de::Error::custom`. The
  test `when_a_board_does_not_parse_it_is_reported_as_a_json_error` pins this.
- `src/io/tests_data/small_collection.json` is generated from its `.sok` twin, so it only proves
  self-consistency on its own — `it_agrees_with_the_sok_reader` is what gives it meaning. Regenerate
  both together.
- Build/test combinations that matter: `cargo test`, `--features serde`, `--features json`,
  `--all-features`.

Impls are attached with
`#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]` next to the existing
`#[derive(..)]`, using fully-qualified paths so no file needs a feature-gated `use`.

Three types are different. `GameBoard`, `SavedGame` and `SokobanPlus` have private fields plus
invariants that only their constructors enforce, so each has a hand-written impl in a
`#[cfg(feature = "serde")] mod serde_impl` at the bottom of its file, delegating to a private
`XxxRepr` mirror struct that carries `deny_unknown_fields`:

- `GameBoard` → `{ tessellation, board }`, `printed(true)` out and `parsed()` back in.
  `printed(true)` is load-bearing: with `false` the default printer trims trailing floor columns
  and the board loses width.
- `SavedGame` → `{ tessellation, moves, title, solved_by, notes, current_move_idx }`, no
  `solving_mode` (it is recoverable from the leading `[]` jump section). `current_move_idx` is
  `Option` because the moves text can also encode it as `*`. Empty `moves` is the empty forward
  game — `parsed("")` fails, so that case is special-cased.
- `SokobanPlus` → `{ boxorder, goalorder }` as dense `Vec<Option<PlusID>>`. The text form round
  trips losslessly too, but it encodes "no ID" as a marker value (`0`, or `99` under
  `parsed_legacy()`), so decoding it depends on the reader's marker convention; the array form has
  no marker, and a non-Rust client decodes it without reimplementing those rules. That consumer
  argument is the load-bearing one — the format was first justified by the text form collapsing
  interior gaps and losing a `PlusID(99)`, and both of those turned out to be bugs, since fixed.
  The serde impl does not build that array itself: it serializes `box_plus_ids()` / `goal_plus_ids()`,
  the public typed accessors, and deserializes back through the `BoxID` / `GoalID`-checked setters.
  The pair to keep in step is therefore `pieces_order()` (text, marker-based) and `plus_ids()`
  (typed, `Option`-based), both private in `src/sokoban_plus.rs`: they perform the same dense
  expansion and a change to one must be mirrored in the other. `serde_impl::dense()` used to be a
  third copy of it and is gone — do not reintroduce one.
- The four ID newtypes get `serde(try_from = "u16", into = "u16")`, so their bounds are enforced on
  deserialize. A bare `derive` there would silently bypass `MAX_BOXES_COUNT` / `MAX_PUSHERS_COUNT`.

`skip_serializing`, `skip_serializing_if`, `skip_deserializing`, `flatten` and `untagged` are
**banned crate-wide** — compact formats write struct fields positionally — while `#[serde(default)]`
and `deny_unknown_fields` are safe, the latter on the three mirrors only and never on
`Puzzle`/`Collection`/settings. Nothing enforces any of that; the rule and its reasoning are the
comment block above the `mod` list in `src/lib.rs`, with the placement half in `src/puzzle.rs`.

Board text is full of `#`, and edition 2024 reserves `"#` inside raw strings — JSON fixtures
containing boards need `r##"..."##`, not `r#"..."#`.

### Doc assets via build.rs

`build.rs` copies `doc/img` and `doc/puzzles` into `<target>/doc/static.files/sokoban-elements/`, so doc
comments can link them as `../static.files/sokoban-elements/img/foo.png`. The directory is the package
name **verbatim, with the hyphen** — `sokoban_elements` (underscore) 404s. Every such link in `src/`
currently uses the hyphen and resolves to a real file under `doc/img` (29 links over 28 distinct
files — `rle_grammar.svg` is linked twice — spread across `tessellation.rs`,
`static_board_analysis.rs`, `game_board.rs`, `saved_game.rs` and `piece.rs`). `doc/puzzles` holds
real `.sok` files; nothing in `src/` currently reads them.

Neither `README.md` nor `src/lib.rs.md` references an image, so this applies only to `///` comments.
Note `RUSTDOCFLAGS="-D warnings" cargo doc` does **not** catch a broken asset link — rustdoc checks
intra-doc links, not image paths — so check new links by opening the page.

### Ignored directories

`scratchpad/` is used for temporary scripts, notes, experiments and similar. It is not
used by any part of codebase and can be safely ignored by any codebase analysis.

## Conventions

### Lints shape the code

`src/lib.rs` warns on `clippy::panic`, `unwrap_used`, `unwrap_in_result`, `expect_used`,
`as_conversions`, `default_numeric_fallback`, `cast_*`, and more. Lint attributes are per-crate and
do **not** propagate across the workspace, so `crates/manyban-engine/src/lib.rs` carries its own copy
of the same block — a change to one has to be mirrored in the other. Consequences in practice:

- No bare `panic!` / `.unwrap()` / `.expect()` in library code. Prefer `unwrap_or_else`, `ok_or`,
  `checked_*`. Where panicking is genuinely the contract (e.g. `Index` impls), annotate the method
  with `#[allow(clippy::panic)]` rather than relaxing the crate lint.
- Bind numeric literals with an explicit type (`let position: usize = 4;`) instead of relying on
  integer fallback.
- Use `usize::from` / `TryFrom` instead of `as`.
- `.clippy.toml` permits `unwrap`/`expect` in tests, so tests need no ceremony.

Baseline is **zero** warnings, under every feature combination (verified for no-features,
`--features serde`, `--features json` and `--all-features`, each with `--all-targets`). Treat any
warning as yours. Note `.clippy.toml` permits `unwrap`/`expect` in tests.

A warning in test code only appears with `--all-targets` — plain `cargo clippy --all-features`
compiles no `#[cfg(test)]` code, so it stays silent no matter what the tests contain. Clippy also
caches aggressively: a second run with the same flags is silent even when warnings exist. To get a
true count, `cargo clean -p sokoban-elements -p manyban-engine` first, or you will "confirm" a clean
tree that isn't one.

### Tests

Inline `#[cfg(test)] mod tests` at the bottom of the file under test — there is no `tests/`
directory. `use super::*;`, stock `#[test]` with `assert!` / `assert_eq!` /
`assert!(matches!(..))`. `sokoban-elements` has four dev-dependencies: `indoc` (multi-line board
fixtures), `tempfile` (round-trip tests in the four `src/io/*_file_format.rs` files), `serde_json`
(kept unconditional, see the features section above) and `const_format` (`concatcp!`).
`manyban-engine` has `indoc` and `const_format`, the latter used only by
`src/saved_game_utilities/{replay,convert}.rs` to assemble board fixtures as `const`.
No `rstest`, no `pretty_assertions`. Tests return `Result<(), XxxError>` and use `?` rather than
unwrapping, ending in `Ok(())`. Names are prose-style `it_*` / `when_*`. Private state is in scope,
so a test may reach for it (e.g. `board.data`) where that state *is* what's being asserted — an
internal invariant, say — but not otherwise.

Board fixtures whose rows have meaningful leading spaces are better built as an array plus
`.join("\n")` than with `indoc!`.

**A large `mod tests` is grouped into topical `mod test_*` submodules**, each opening with
`use super::*;` so it inherits the parent's imports and helpers — glob-importing a parent's private
`use` bindings is allowed for descendants, so nothing has to be re-imported or made `pub`.

**A test belongs to the module holding the code it exercises**, which is not always where the public
function lives — and since the split, not always in the same crate. The places board behavior is
tested, and what decides between them:

- **`game_board.rs`** — `GameBoard`'s own contracts: that each of its dispatching methods reaches
  the right implementor, that every `&mut self` method calls `normalize_dimensions()`, the
  empty-board invariant, cross-tessellation `ALL_TESSELLATIONS` sweeps, and the methods that do
  *not* dispatch (`grow()`, `normalize()`, `enclose()`, serde).
- **`manyban-engine`'s own modules** — anything about *playing* a board, even when the fixture is a
  board and the assertion reads like a board assertion. `starting_boxes_and_goals()` and
  `is_playable()` are tested in `src/game_board_utilities{.rs,/is_playable.rs}`, pusher walking in
  `src/path_utilities.rs`, and so on. A `sokoban-elements` test may not call the engine, so a test
  that needs to is in the wrong crate by construction.
- **`game_board/parser.rs`** — the shared default `BoardParser` / `BoardPrinter` / `BoardResizer`
  bodies that `sokoban.rs`, `trioban.rs` and `octoban.rs` inherit verbatim. That includes the
  `[Trioban, Octoban]` parity-padding sweeps: both tessellations share one rule
  (`is_rigid_translation` is `(dx + dy) % 2 == 0` in each), so those are one assertion about one
  default, not two tessellations' geometry.
- **`game_board/<tessellation>.rs`** — that tessellation's own geometry: Hexoban's overrides, and
  per-tessellation transform expectations.
- **`src/tessellation/<tessellation>.rs`** — the raw coordinate maps themselves (`transformed_raw`,
  `is_rigid_translation`), in `mod test_transforms`.

Three traps in that split:

- **A Sokoban-only test is not automatically a Sokoban test.** Most use Sokoban as the simplest
  vehicle for a `GameBoard`-level contract — `when_board_is_resized_rows_stay_width_normalized` is
  about `normalize_dimensions()`, not about squares. Move a test down only when its *subject* is the
  tessellation.
- **`trioban.rs` and `octoban.rs` are stubs** — a `//!` header and four lines of code — so a test
  placed there exercises `parser.rs` or `src/tessellation/`, not that file. Both are near-empty on
  purpose; don't pad them.
- **A parsing test that merely *asserts* on a played quantity is still a parsing test.** Three tests
  in `saved_game.rs` asserted jump and move counts through `metrics()` while their subject was
  `parsed()` / `from_steps()`; they stayed put and now assert through `steps()`, `moves_count()` and
  `pushes_count()`. Only move a test when the thing it is *about* moved.

Test modules are **self-contained**: each carries its own copy of the fixtures and assertion
helpers it uses, and shares nothing with a parent or sibling. Some duplication is deliberate —
`board_text()` and `board()` already existed in four copies before any of this, and
`content_signature()` / `adjacency_signature()` are now in two. Do not hoist them into a shared
module, tempting as it looks. The one thing to remember: `assert_invariant()` and `assert_empty()`
encode the width-normalization and empty-board invariants, so a change to what those *mean* has to
reach every copy — `grep -rn 'fn assert_invariant' crates/`.

**A submodule changes a test's path**, so `-- --exact` filters and any doc that names a test have to
carry it: `game_board::tests::test_parsing::it_pads_short_rows_to_board_width`, not
`game_board::tests::it_pads_short_rows_to_board_width`. `cargo test game_board::tests` still matches
everything, and a bare test name still works as a substring filter.

`#[rustfmt::skip]` interacts badly with all of this: rustfmt skips the item *entirely*, indentation
included, so a skipped fn moved into a submodule keeps its old indent and no `fmt` run will fix it.
Re-indent it by hand. `pieces_board()` in `game_board.rs` is one; every `neighbor_checked` test in
the four `src/tessellation/*.rs` files is another, which is why those ~110 stay flat while a single
new `mod test_transforms` sits beside them.

### Docs

`///` on public items, with `# Usage` / `# Examples` / `# Grammar` / `# Todo` headings. Intra-doc
links use the explicit-path form: `[TileKind](crate::TileKind)`. Doc examples are compiled and run,
and use the hidden-`main` pattern:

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
behavior — several describe known rough edges (e.g. Trioban/Octoban resizing shifting board layout).

Crate-level documentation is `src/lib.rs.md`, included via `#![doc = include_str!("./lib.rs.md")]`,
so edits there change the rendered crate docs. It describes the game tessellations (grid
tessellations), rules variants (Classic / Multiban / Sokoban+), and solving modes (forward / reverse,
including jump rules) that the types in this crate model, then adds a `## Usage` walkthrough and a
`## Feature flags` section. Its four doctests run as `src/./lib.rs.md - (line N)`.

`README.md` is a separate, shorter file at the **workspace root** (`readme.workspace = true`, from
the root `Cargo.toml`'s `readme = "README.md"`, for crates.io and GitHub) — `src/lib.rs` does not
include it. Commit "docs: split `README.md` and `lib.rs` included
docs." split the two, and **everything from the title through the `## Usage` heading is
byte-identical** in both; that heading is the last shared line. Below it they diverge deliberately —
`README.md` has one short example and a `## Dev notes` section, `src/lib.rs.md` has the full
walkthrough and `## Feature flags`.

Nothing enforces the shared prefix, and it *has* rotted before until they were re-synced. So an edit
above `## Usage` must be made in both files, and `README.md` is the canonical side when they
disagree — it is the file that gets edited in practice. `README.md`'s own `## Dev notes` carries the
`diff <(sed …)` check to run afterwards.

### Board text in examples

Board text in doc examples is written as a stacked array of row strings joined with `"\n"`, so that a
human reading the example can see the board:

````rust
/// ```rust
/// #[rustfmt::skip]
/// let board_text = [
///     "#####",
///     "#@$.#",
///     "#####",
/// ]
/// .join("\n");
///
/// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
/// ```
````

Not the one-line `"#####|#@$.#|#####"` form, even though `parsed()` accepts it. Two exemptions:
examples whose subject *is* run-length encoding (`src/rle.rs`, the `# Grammar` section of
`GameBoard::parsed()`, the spec quote in `src/io/file_format.rs`), and the serde wire-format example
in the `# Serde` section of `GameBoard`'s own doc comment (`src/game_board.rs:172`), which shows the
literal on-the-wire string `"#####\n#@$.#\n#####"` and would misdocument the format in any other
shape.

**`#[rustfmt::skip]` is load-bearing.** `format_code_in_doc_comments = true` means rustfmt formats
code inside `///` fences as if it were real code, and it will destroy a stacked board array. The
relevant defaults are `array_width = 60` and `short_array_element_width_threshold = 10`, so:

- under 60 chars flattened, the array is collapsed onto one line — `["#####", "#@$.#", "#####"]`;
- over 60 chars but with every row literal 10 chars or shorter, it is *fill-packed*: all rows crammed
  onto one line inside the brackets, which is worse than either alternative.

A stacked array survives unaided only when the flattened form exceeds 60 chars **and** some row
literal exceeds 10 (row content ≥ 9 columns). That is the whole reason the two 19-column, 11-row
boards — `GameBoard`'s own `# Usage` example and the `# Examples` block of `parsed()`, currently
`src/game_board.rs:76` and `:252` — carry no attribute while every smaller one needs one. Two traps:

- The attribute must be a **visible** line. `# #[rustfmt::skip]` is silently useless — rustdoc-hidden
  lines are stripped before rustfmt ever sees the code block, so it protects nothing.
- It covers the `let` only, not the `GameBoard::parsed(..)` call under it, which rustfmt still wraps
  per `fn_call_width = 70`.

Inside `///` fences, board text is `#[rustfmt::skip]`'s only job — all 14 doc-comment uses are
stacked board arrays. It is used far more often in ordinary code (~130 times, mostly the aligned
expectation tables in `src/tessellation/*.rs` and the fixtures in `src/saved_game/replay.rs`), and
those uses have nothing to do with this rule.

Existing tests were deliberately not retrofitted, so test fixtures still come in every form. New
tests should prefer a readable board anyway: `indoc!` is the established idiom there (see `### Tests`)
and rustfmt never reformats a string literal's contents.

### Public API stability

No version of this crate has ever been published, so there are no downstream users and no
compatibility surface to protect. Breaking a public API needs no deprecation period, no migration
shim and no `#[deprecated]` ceremony — rename it, change its signature, or delete it. Mark the commit
subject (`feat!:` / `refactor!:`) and move on.

### Git

Conventional-commit subjects (`feat:`, `fix:`, `refact:`, `docs:`) with type names in backticks.
`main` tracks `origin/main`.

- Committing straight onto `main` is fine — no branch and no PR for ordinary work.
- **Do not push to `origin`.** Publishing the branch is the user's call, not part of finishing a
  task.
