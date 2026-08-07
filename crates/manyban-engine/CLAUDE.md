# CLAUDE.md — manyban-engine

Same filter as the workspace-root `CLAUDE.md`: this records what an edit breaks with **no compiler,
test or CI signal**. That file still applies in full — commands, lints, test placement, docs,
commit conventions — and is not repeated here. **Paths in this file are relative to
`crates/manyban-engine/`.**

## What this crate is

The engine holds everything that asks a question about *playing* a board rather than about what is
written on one. Its public surface is a flat `pub use` list over private modules, exactly like
`sokoban-elements`, and it consists of five things:

| type                   | module                          | what it owns                                                                                                                         |
| ---------------------- | ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `SavedGameUtilities`   | `src/saved_game_utilities.rs`   | `metrics`, `is_solution`, `is_replayable`, `converted_to_forward`, plus `SavedGameMetrics` and the `SavedGameConversionError` family |
| `GameBoardUtilities`   | `src/game_board_utilities.rs`   | `is_playable`, `starting_boxes_and_goals`, plus `GameBoardIsPlayable`                                                                |
| `SokobanPlusUtilities` | `src/sokoban_plus_utilities.rs` | `reversed`, `is_playable`, plus `SokobanPlusIsPlayable`                                                                              |
| `PathUtilities`        | `src/path_utilities.rs`         | `pusher_path`, `pusher_reachable_area`, and the private `is_pusher_obstacle` they share                                              |
| `ZobristHasher`        | `src/zobrist_hasher.rs`         | incremental game-state hashing (see `doc/dev-notes/zobrist-hash-canonical-pusher-position.md`)                                       |

The four `*Utilities` types are **namespaces, not values** — unit structs holding associated
functions, because a cross-crate inherent `impl` on `SavedGame` is `E0116`. Each takes what it acts
on as its first argument: `SavedGameUtilities::metrics(&saved_game, Some(&board))`. Do not add
state or a constructor to one; an extension trait is the alternative if method syntax ever becomes
worth the trade. `ZobristHasher` is not one of them — it is an ordinary stateful type that happens
to live here, so don't fold it into `GameBoardUtilities`.

**The dependency edge is one-way.** Adding another accessor to `sokoban-elements` is the normal way
to unblock engine work — the thing that is *not* available is calling the engine from
`sokoban-elements`, not even from a test. `StaticBoardAnalysis` stays on that side and fits its
scope: it searches a single board state, never a series of them.

## The one place a board and a saved game meet

Four functions on `SavedGameUtilities` pair a `SavedGame` with a `GameBoard`, and all four are the
same replay asking a different question. **`src/saved_game_utilities/replay.rs`'s `//!` header is
the reference** for what that module is and is not; read it before touching it. It is not the
engine's public face and must not grow into one — no public state type, no legality API, no undo.

What the code does not say, and an edit can break silently:

- **Any illegality returns `None`/`false`, never an error.** That is also how a *mismatched board* is
  detected, so loosening a check silently turns "wrong board" into believable-but-wrong numbers.
- **Sokoban+ tags join on position, never on piece id.** `BoxID` and `GoalID` come from two separate
  scans, and `has_goal()` also matches `BoxOnGoal` *and* `PusherOnGoal`, so the n-th box and the
  n-th goal are not a pair. `boxes[i].plus_id == goals[i].plus_id` is **always wrong** — hence
  `plus_ids()` keying both sides by `Point2D`, and `Replay::starts`.
- **A pull may not start from a cell that holds a box.** The pulled box lands on the cell the pusher
  vacates and `Replay::boxes` is keyed by position, so dropping the guard in `apply_pull` *replaces*
  the box underneath instead of rejecting the pull — and `is_solution()` then reports a solution for
  a game that lost a box.
- **`opposite()` is the geometric inverse of `neighbor()`** in all four tessellations. `convert.rs`
  depends on it; `apply_pull` deliberately does not. It is pinned by *`sokoban-elements`'*
  `tessellation::tests::opposite_is_the_geometric_inverse_of_neighbor`, so a change in the other
  crate can break this one.
- **`box_lines <= pushing_sessions` is not an invariant**, nor is the reverse: a box line survives
  pusher repositioning, because the last-push tracker is deliberately not cleared by moves, jumps or
  pusher changes.

`sokoban-elements` keeps `SavedGame::moves_count()` and `pushes_count()` rather than deferring to
`metrics()`, because the `.sok` writer builds a save game's default title out of exactly those two
and cannot call the engine. `metrics()` calls them in turn, so there is one implementation.

## Inverting a reverse solution

`SavedGameUtilities::converted_to_forward()` (`src/saved_game_utilities/convert.rs`) turns a
reverse-mode solution into a forward-mode one by reversing the step order and flipping every
direction. **`doc/dev-notes/converting-reverse-solutions.md` is the reference**, including for the
single-pusher and no-jump-inside-the-solution limits and for what Multiban would need; the design
discussion lives there rather than in `TODO.md`.

Four things that are load-bearing and easy to undo by accident:

- **The input must be a solution**, checked with the public `is_solution()`. A reverse game's final
  box placement is the forward game's starting one, so a partial reverse game has no forward
  expression at all.
- **Only the steps between the first and the last `PushOrPull` are kept** — not because the rest is
  idle walking, but because in reverse mode a pusher may stand *on* a box and walk away, and
  inverted that move would step *onto* one. From the first pull onward the pusher is provably
  box-free.
- **The walk is prepended, not inverted**, via `PathUtilities::pusher_path()`. Consequence:
  `pushes_count`/`box_lines`/`box_changes` survive the round trip, `moves_count`/`pusher_lines` do
  not, and the result is not move-optimal.
- **The result is re-checked with `is_solution()` before being returned**, which converts "silently
  emits a wrong forward game" into `ResultIsNotASolution`.

`is_solution()` can return `true` for a game `converted_to_forward()` rejects. That is deliberate:
the replay answers questions about geometry and occupancy, never about the rules of the solving
mode, so a rule-breaking snapshot still parses, replays and round trips. The conversion is the only
place that notices, and it reports rather than enforces.

## Playability is a report, not an error

`GameBoardUtilities::is_playable(&board)` and
`SokobanPlusUtilities::is_playable(&plus, for_boxes_count)` deliberately break the error convention
of the root `CLAUDE.md`: both return a struct of `pub bool` flags, one per cause, with
`impl From<X> for bool` (`true` when no flag is set) and a `Display` listing the failures or
`"playable"`.

The reasoning, which applies to any similar check added later: unplayable data is a *state* to ask
about, not a failure. Invalid Sokoban+ parses, exports and round trips deliberately, and `GameBoard`
places no restrictions on itself at all — that is why *asking* moved to the engine while the data
types stayed. Nothing in either crate calls either function on a caller's behalf except
`replay.rs`'s private `is_playable()`, which combines the two for `is_solution()`.

Two traps:

- `SokobanPlusUtilities::is_playable()` takes a **count** and never looks at a board. It compares
  only the *assigned* tag multisets against each other and against that count, so an empty
  `SokobanPlus` is playable for any board, and `has_non_equal_count_of_boxes_and_goals` is a
  multiset comparison despite its name — `"1 1 3 3"` against `"1 1 1 3"` sets it though both assign
  four tags.
- `size_is_too_small` is a floor for degenerate boards only: a `1x3` corridor is playable, and no
  real puzzle is ever rejected by it.

Neither struct is `#[non_exhaustive]`, so adding a flag is a breaking change.

## Tests

Test placement follows the root `CLAUDE.md`, and the rule that decides between the crates is there:
anything about *playing* a board is tested here, even when the fixture is a board and the assertion
reads like a board assertion. A `sokoban-elements` test may not call the engine, so a test that
needs to is in the wrong crate by construction.

Dev-dependencies are `indoc` and `const_format`, the latter used only by
`src/saved_game_utilities/{replay,convert}.rs` to assemble board fixtures as `const`.
