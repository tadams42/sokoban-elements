# Converting reverse solutions to forward ones

Internal reference for crate developers.

Read this before extending `SavedGameUtilities::converted_to_forward()`
(`src/saved_game_utilities/convert.rs`), and
before "fixing" the fact that `is_solution()` can answer `true` for a game `converted_to_forward()`
refuses. It records which of the two current limits is a rule of the game rather than a gap in the
code, and what generalizing to Multiban would actually cost.

Section 1 restates what the implementation does, so this document stands on its own — the reasoning
below refers to that description rather than to the code or to another document. It began as the
`TODO.md` item "Converting reverse `SavedGame` into forward one?", outgrew it, and is meant to be
picked up and argued with rather than acted on.

- [0. At a glance](#0-at-a-glance)
- [1. What the conversion does](#1-what-the-conversion-does)
- [2. Reverse mode jumps because its initial state is unknown](#2-reverse-mode-jumps-because-its-initial-state-is-unknown)
- [3. A jump after the first pull is a different animal](#3-a-jump-after-the-first-pull-is-a-different-animal)
- [4. SokobanYASC makes it a toggle, for searching](#4-sokobanyasc-makes-it-a-toggle-for-searching)
- [5. So is rejecting it cost, or impossibility?](#5-so-is-rejecting-it-cost-or-impossibility)
- [6. `is_solution()` and `converted_to_forward()` are allowed to disagree](#6-is_solution-and-converted_to_forward-are-allowed-to-disagree)
- [7. Multiban: what generalizes for free](#7-multiban-what-generalizes-for-free)
- [8. Multiban: what does not](#8-multiban-what-does-not)
- [9. Multiban: the routing problem, and why its name matters](#9-multiban-the-routing-problem-and-why-its-name-matters)
- [10. Where I'd draw the line](#10-where-id-draw-the-line)
- [11. If we pick this up again](#11-if-we-pick-this-up-again)
- [12. Where the code lives](#12-where-the-code-lives)

---

## 0. At a glance

Converting a reverse solution into a forward one needs no solver and no game engine: reverse the step
order, flip every direction with `opposite()`, and walk the pusher from where the board puts it to
where the inverted sequence starts. That is implemented and shipped.

Two cases are rejected, and they are not the same kind of thing:

| rejection | what it really is |
|---|---|
| `JumpInsideSolution` | a violation of the rule that makes reverse mode *sound*. Sometimes repairable, sometimes not, and you cannot tell which without re-simulating. |
| `MultiplePushers` | a genuine gap in the implementation. Doable, and the interesting part is not the code but that it needs trajectory state and a routing search. |

Both extensions push toward being a game engine, which `replay.rs` says in its own module doc it must
not become. That tension is the actual subject of this document.

---

## 1. What the conversion does

`SavedGame::converted_to_forward(board, sokoban_plus)`. Six steps, in this order — the order decides
which failure a caller is told about:

1. **Require a solution of `board`**, via the public `is_solution()`. Not a nicety: a reverse game's
   *final* box placement is the forward game's *starting* one, so a partial reverse game has no
   forward expression at all. Checking it first also subsumes tessellation mismatch, a game that does
   not fully replay, and an unplayable board, which is why `NotASolution` covers so much ground.
2. **A game already in forward mode is returned as a clone.** Because solution-hood was checked first,
   the method means one thing whichever mode it is handed: *given a solution, yield a forward
   solution*. It is therefore idempotent.
3. **Require a single pusher** on `board`, else `MultiplePushers`. Sections 7 to 9 are about this one.
4. **Keep only the steps from the first `PushOrPull` to the last.** Everything outside moves no box.
   Inverted, the leading part would become a trailing walk a forward solution has no use for, and the
   trailing part a leading walk that step 5 replaces anyway. A `Step::Jump` surviving inside that
   window is `JumpInsideSolution`, with its absolute step index attached; sections 2 to 5 are about
   *that* one.
5. **Invert the window and prepend a walk.** Reverse the step order and flip every direction with
   `Direction::opposite()`. `PusherChange` runs are dropped — with one pusher a `{...}` path can only
   ever reselect that same pusher, so it moves nobody. Then walk the pusher from the cell `board` puts
   it on to the cell the reverse game's last pull left it on, using
   `StaticBoardAnalysis::pusher_path()` over the board's own occupancy. No path means
   `PusherCannotReach`: reverse solving lets the pusher *begin* anywhere by jumping to it, so not
   every reverse solution has a forward counterpart to find. (Building the analysis is itself
   fallible, hence a sixth error kind, `BoardNotAnalyzable` — unreachable in practice, because the
   step 1 gate already rejects boards whose piece counts overflow their ID types.)
6. **Re-check the result with `is_solution()`**, else `ResultIsNotASolution`. One extra replay, and it
   turns "silently emits a wrong forward game" into an error.

Two properties of this shape are worth having in mind while reading the rest.

**No step ever changes variant.** `Step` stores push and pull as the *same* variant, `PushOrPull`,
disambiguated by the game's `SolvingMode`. That is the whole reason the conversion is a page of code
and not a project: a converted sequence is the same steps read backwards, with flipped directions.

**The window rule is not merely pruning.** In reverse solving the pusher may stand *on* a box and walk
away, and inverted, that move would have to step *onto* a box, which no forward game may do. Because a
pull may not start from a box-occupied cell, the pusher is provably box-free from the first pull
onward — so the kept window is exactly the region where the one reverse-mode phenomenon with no
forward counterpart cannot occur. It is also what removes jumps, since a game following the rules of
the mode keeps all of them before the first pull.

What survives the round trip: `pushes_count`, `box_lines`, `box_changes`. What does not:
`moves_count`, `pusher_lines`. The result is not move-optimal, because step 5 substitutes a shortest
walk for whatever walking the reverse game did.

---

## 2. Reverse mode jumps because its initial state is unknown

Forward mode has a fully determined starting position: the board says where every box, goal and pusher
is. Reverse mode does not. It starts from the *solved* position — boxes on goals — and a solved
position records nothing about where the pusher ended up. Different forward solutions of the same
puzzle finish with the pusher in different cells, sometimes in different regions of the board.

So reverse mode has to choose. That choice is what the leading `[...]` section is: **not a move, but
the selection of an underdetermined initial condition.** Two consequences already visible in this
crate:

- Reverse snapshots always carry a leading jump section, even an empty one. `Parser::print`
  (`sokoban-elements`' `src/saved_game/parser.rs`) prepends `[]` to any reverse game that does not
  already open with a
  jump, and `Parser::parse` infers `SolvingMode::Reverse` from the mere presence of a jump section.
  The mode is carried entirely by the moves text, which is why the serde form has no `solving_mode`
  field.
- A reverse game may start with the pusher standing *on* a box, because a `PusherOnGoal` cell seeds a
  box under it. The pusher's first action then has to be a jump — there is nowhere legal to step. That
  is also the phenomenon with no forward counterpart at all, and the reason section 1's window rule is
  load-bearing rather than cosmetic.

---

## 3. A jump after the first pull is a different animal

Once the first pull has happened, the state is determined. A jump from there is no longer a choice of
initial condition — it is a move, and an illegal one, since it passes over walls, boxes and pushers.

The reason that matters is not tidiness. **Reverse solving is only a valid way to solve a puzzle
because a reverse solution inverts into a forward one.** That is the whole claim of the mode: pull the
boxes back from the solved position, and what you have found, read backwards, is a way to push them
there. A jump in the middle breaks the claim, because the forward counterpart would need the same
teleport — and a teleport is not something a player may do.

So "jumps only before the first pull" is not a house rule bolted onto the mode. It *is* the soundness
condition of the mode. A reverse game that jumps mid-play proves that some sequence of box
configurations is reachable by pulls-with-teleports, which implies nothing whatsoever about forward
reachability.

That also settles what our conversion should do with such a game, and why the error is named
`JumpInsideSolution` rather than something about being unimplemented.

---

## 4. SokobanYASC makes it a toggle, for searching

SokobanYASC exposes jumping as an option on the player, and — per the description this crate's
`SolvingMode::Reverse` docs were written from — allows jumping after the first pull to be *optionally
enabled* when it helps search for a solution.

That is coherent once section 3 is in view. A solver exploring reverse mode may want to move box
configurations around without paying for pusher-reachability at every step, find a promising
arrangement, and repair the pusher path afterwards. Jumping is a cheap way to do that. The output of
such a search is a *search artifact*, not a solution in the sound sense — and turning it into one
means proving the jumps away, which is exactly the work section 5 describes.

**On provenance, since this was the open question that prompted the document:** the reading is right.
What is independently confirmed is the mechanism and its rationale — that the player's start position
is unknown in reverse mode because it corresponds to the final pushing position in forward play, that
repositioning happens by jumping before pulling, that reverse-mode snapshots always carry a leading
jump sequence, and that a player starting on top of a box must jump off it. The specific claim that
post-pull jumping is a *toggle intended to help solution search* comes from YASC's own documentation
as recorded in `sokoban-elements`' `src/saved_game/solving_mode.rs`; a quick pass over the public
wiki and secondary
sources did not restate it either way, so treat the toggle's exact wording as coming from YASC rather
than from an independent source. Nothing in the reasoning above depends on that wording.

---

## 5. So is rejecting it cost, or impossibility?

The `TODO.md` entry this document replaced said the reason was "cost, not impossibility". That was
too generous by half. It is both, and which one depends on the jump:

- **The jump's endpoints are connected by a walk**, in the box occupancy at that moment. Then the game
  is equivalent to one without the jump, the jump was pure convenience, and conversion is possible.
  The cost is knowing that occupancy — i.e. a second simulation, forwards, with a BFS per jump.
- **They are not connected** — the jump crossed a wall, or squeezed past boxes. Then no forward
  counterpart exists, and no amount of work produces one.

The two are indistinguishable from the outside. You cannot classify a post-pull jump without doing
the re-simulation that would repair the repairable case anyway. That is the honest statement of the
cost: it is not "expensive to fix", it is "expensive to even find out whether there is anything to
fix".

Worth noting what the current implementation does *not* do: it does not check whether the jump was
repairable and then give up. It rejects on structure alone — any `Step::Jump` between the first and
last `PushOrPull`. Cheap, total, and it never claims more than it checked.

---

## 6. `is_solution()` and `converted_to_forward()` are allowed to disagree

There is a reachable state where `is_solution()` returns `true` and `converted_to_forward()` returns
`Err(JumpInsideSolution)`. This is deliberate, and it is the right split, but it is surprising enough
to be worth stating plainly.

`is_solution()` asks a question about **geometry and occupancy**: replay these steps on this board and
see whether every box ends on a target cell carrying the matching `Sokoban+ ID`. It does not adjudicate
the rules of the solving mode. `is_replayable()`'s own doc has said so since it was written — reverse
mode rules that no part of this crate enforces, jumping only before the first pull among them, are not
checked. `replay.rs` applies a jump wherever it sits, and the grammar admits jump sections anywhere.

That is a defensible position for this crate to hold: it stores, parses and describes Sokoban *data*,
faithfully, including data that breaks a rule. A `.sok` file containing a rule-breaking reverse
snapshot should round-trip unchanged, and its metrics should still be computable. Enforcing the rule
in `is_solution()` would mean this crate silently refusing to describe files other tools wrote —
including files YASC itself produces with the toggle from section 4 enabled.

So `converted_to_forward()` is the first and only place in the crate that notices the rule, and it
*reports* rather than enforces: the game is still a solution, it just has no forward expression that
this crate can derive. The alternative shapes were considered and are worse:

- **Enforce it in `is_solution()`.** Breaks the archival contract above, and changes the meaning of a
  long-standing method to fix a wart in a new one.
- **Add a separate `follows_reverse_mode_rules()` report** in the style of `GameBoardIsPlayable`. Not
  unreasonable, and it would fit the "playability is a report, not an error" precedent. But the only
  caller would be the conversion, which already reports the same fact with a position attached, so it
  would be a second way to say one thing.

If a third caller ever wants the rule as a question, the report is the shape to build.

---

## 7. Multiban: what generalizes for free

More than it looks, because of one fact: **`Replay` tracks pushers by position only, never by
identity.** `apply_pusher_change` selects by matching a position (`pushers.iter().position(|p| *p ==
selected)`), `is_free` blocks by position, and only `has_other_pusher` consults an index — purely to
exclude the active pusher from its own collision check. Nothing anywhere cares *which* pusher is
which.

That has a pleasant consequence. The precondition for the inverted sequence to replay is not that each
pusher is back where the reverse game left it, but that the **set** of pusher positions matches. Any
bijection will do. Section 8 is where that turns out to matter more than it sounds.

Also free:

- The step inversion itself. `Move` and `PushOrPull` invert exactly as they do for one pusher, since
  `opposite()` is the geometric inverse in all four tessellations
  (`tessellation::tests::opposite_is_the_geometric_inverse_of_neighbor`).
- The window rule, unchanged. It is about the pusher/box overlap, not about pusher count.
- `{...}` path *emission*. `apply_pusher_change` validates only the endpoint of the path — nothing
  guarantees it is walkable — so any on-board path works, and a BFS with `is_obstacle = |_| false`
  produces one. This is the rare case where the replay's laxity is a gift.

---

## 8. Multiban: what does not

Two things, one of which the old `TODO.md` note understated and one it missed entirely.

**`{...}` runs inside the window must be recomputed, not inverted.** A pusher-change path is relative
to whichever pusher is active when it is read. Reversing the step order turns each switch A→B into a
switch B→A, so the emitted path has to run from B's position to A's — and those are *positions at that
moment in the game*. Getting them means recording the trajectory, or at least the active pusher's
position at every pusher-change boundary. That is a real addition to `replay.rs`: more than the single
`pusher_after_last_push_or_pull` query the single-pusher case needed, and the place where the "not a
game engine" line starts to bend. A per-step trajectory type is precisely what that module's doc says
it does not have.

**A box can be pulled out from under an inactive pusher.** `apply_pull` finds its box by the invariant
`neighbor(box, direction) == pusher` and never checks that the box's own cell is pusher-free. With two
or more pushers, one of them may be standing on a box — a `PusherOnGoal` cell seeds exactly that — and
the active pusher may legally pull that box away. Inverted, the corresponding push drives a box *onto*
a cell holding a pusher, which `is_free` refuses. So this is a third precondition, on top of matching
pusher positions (section 9) and recomputing the `{...}` paths just above.

The consolation: the self-check at the end of `to_forward()` catches it. The conversion would fail with
`ResultIsNotASolution` rather than emit a wrong game. That is what the extra replay is for, and it is
the argument for keeping it when the code grows.

---

## 9. Multiban: the routing problem, and why its name matters

When the pusher position sets *do* differ, the missing piece is a prologue: a sequence of `{select}`
plus moves that takes the configuration from the board's pusher positions to the ones the inverted
sequence needs, with boxes static and pushers blocking each other.

The size of that job is exactly the **symmetric difference** of the two sets:

| difference | what it costs |
|---|---|
| empty | nothing. One `{...}` to select the pusher that was active at the last pull, and done. |
| one cell each way | a single `pusher_path()` call — already implemented, with the other pushers as obstacles. The target is provably box-free and pusher-free, so it is a legal BFS target. |
| more | a routing search. |

That last row is where the interesting part is, and the name is worth getting right, because the
old note called it "multi-agent routing" and left it at that.

The general problem is multi-agent path finding, and **labeled MAPF — every agent has its own
assigned destination — is NP-hard** to solve optimally. That is the number that makes people give up.
But section 7 established that pusher identity is irrelevant here, so we do not have the labeled
problem. We have the **anonymous (unlabeled) variant: any pusher may end up on any of the target
cells**, and that variant is *substantially* easier — feasibility and optimal makespan admit
polynomial algorithms via flow reductions, and the sequential token-moving relative (pebble motion on
graphs) has polynomial feasibility tests too.

So the honest assessment is not "intractable". It is: a polynomial algorithm exists, it is a
graph-theoretic routing procedure of real substance, and putting one in this crate would be a much
larger claim about what this crate is than `pusher_path()` was. For the pusher counts real Multiban
puzzles use — two to four — even a naive approach works: walk them home one at a time and backtrack
over the orders, which is at most `n!` attempts of a BFS each. The cases that defeat greedy ordering
are the ones needing a pusher to step aside temporarily, and those are exactly where the real
algorithm earns its keep.

---

## 10. Where I'd draw the line

For the jump case: **leave it exactly as it is.** Structural rejection is cheap, correct, and never
overclaims. Repairing a repairable jump requires a forward re-simulation whose only other use is to
tell you whether repair was possible — a lot of machinery to convert some rule-breaking search
artifacts into solutions, when the tool that produced them could have been asked not to break the
rule.

For Multiban: **the empty-symmetric-difference case and the one-cell case are worth having** if
Multiban conversion is ever wanted. Together they need no trajectory recording, no routing, and reuse
`pusher_path()` unchanged; the only new output is one or two `{...}` sections. They would be honest
about their limit, since the precondition is checkable up front and reportable as a distinct error.

Everything past that — trajectory recording for `{...}` recomputation, anonymous MAPF for the
prologue — is a game engine growing inside a data-modelling crate. When this was first written the
conversion still lived in `sokoban-elements`, and the argument was that the machinery wanted a
different home: an engine crate alongside it, owning the replay state, the legality API and the
routing, leaving that one describing boards and saved games. **That home now exists and is this
crate**, so the objection no longer applies to any of it — what remains is only whether a routing
prologue is worth building, not whether it would be in the wrong place.

`doc/dev-notes/zobrist-hash-canonical-pusher-position.md` arrives at the same line from the other
direction — "what is reachable" is engine knowledge — and the pusher pathfinding it means moved here
in the same split, as `PathUtilities`.

Note the asymmetry that makes this bearable: **the two limits are reported, not silently wrong.**
A caller gets `MultiplePushers` or `JumpInsideSolution` with a position attached, and the self-check
stands behind everything that does convert. A crate that refuses precisely and explains why is in a
much better state than one that guesses.

---

## 11. If we pick this up again

The questions I would want answered first, in order:

1. **Is there a real user for Multiban conversion?** The current limits were chosen without one. If
   the answer is a solver, it can do this itself far more easily than we can, since it already has the
   reachability information (same argument as the Zobrist note's option B).
2. **Does the trajectory recording pay for anything else?** If a second caller wants per-step state,
   the "not an engine" line has already moved and the `{...}` recomputation is a free rider. If not,
   it is one feature's private cost and should be weighed as such.
3. **Would the anonymous-MAPF prologue be better as a public `StaticBoardAnalysis` method** — "route
   these pushers to these cells" — the way `pusher_path()` was extracted? That would at least put it
   where board-static reasoning lives, and make it testable on its own.

And one loose thread worth chasing, unrelated to Multiban: `apply_pull` not checking that the box's
own cell is pusher-free (section 8) is arguably the same class of bug as the box-stacking one fixed by
"fix: a pull may not stack two boxes on one cell". That one was reachable and produced a false
`is_solution()`. This one is currently harmless — pulling a box from under a pusher leaves a consistent
state, it just has no forward inverse — so it is not a bug today. But it is worth a second look before
anyone relies on pulls being invertible in general.

---

## 12. Where the code lives

| what | where |
|---|---|
| the conversion | `src/saved_game_utilities/convert.rs` (private module, `to_forward`) |
| its public function | `SavedGameUtilities::converted_to_forward()`, `src/saved_game_utilities.rs` |
| its errors | `SavedGameConversionErrorKind`, `src/saved_game_utilities/errors.rs` |
| the replay query it needs | `pusher_after_last_push_or_pull`, `src/saved_game_utilities/replay.rs` |
| the walk | `PathUtilities::pusher_path()`, `src/path_utilities.rs`, over `sokoban-elements`' `StaticBoardAnalysis::flood_path()` |
| the geometry it rests on | `sokoban-elements`' `tessellation::tests::opposite_is_the_geometric_inverse_of_neighbor` |
| reverse mode's rules, as prose | `sokoban-elements`' `src/saved_game/solving_mode.rs` and `src/lib.rs.md` |
| the tests, including the exact-steps pin | `mod tests` at the bottom of `src/saved_game_utilities/convert.rs` |

Unqualified paths in that table are relative to `crates/manyban-engine/`; the few that stayed behind
are marked. Both crates move types between modules freely, since each one's public surface is a flat
set of re-exports in its `src/lib.rs`. If a path has gone stale, the names are still the search
terms.

External references for section 4:

- [Sokoban reverse mode](https://sokoboxes.com/articles/sokoban-reverse-mode/)
- [Sok format — Sokoban Wiki](http://sokobano.de/wiki/index.php?title=Sok_format)
- [SokobanYASC](https://sourceforge.net/projects/sokobanyasc/)
