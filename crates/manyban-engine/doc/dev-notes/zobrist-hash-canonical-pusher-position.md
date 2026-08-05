> We can define (game) state equivalence as follows:
>
> One state is equivalent to another state if the positions of the boxes are equal, and the man is
> in the same part of the reachable space, meaning the man in the one state can walk to the position
> of the man in the other state without moving any boxes.

Current hasher implementation produces different hash for different position of the same
pusher. But this is not that useful. While pusher is moving inside of it's reachable
area (and not pushing any box), all the game states are equal (from the standpoint of
solver). Therefore they all should produce exact same hash.

Even outside of the realm of Sokoban solvers, this is useful property. For example,
comparing following 4 boards by their hash should return `true`:

```
######   ######   ######   ######
#@ $.#   # @$.#   #  $.#   #  $.#
#  $.#   #  $.#   #@ $.#   # @$.#
######   ######   ######   ######
```

This is basically the same board. No matter that pusher has changed position - board is
visually the same one and represents exact same Sokoban problem to solve.

Current implementation leaves enforcing of this to callers: it has
`pusher_moved(old_pos, new_pos)`. It let's caller choose.

Is keeping track of pusher(s) by some canonical position inside of reachable area a job
of hasher or solver? How could our hasher implement this, so that it enforces above
reality? Calculating "reachable" area on every hashing request beats the purpose.
Caching "reachable" area(s) is possible, but I don't think it is maintainable without
occasionally recalculating new flood fill.

## Where I'd draw the line

There's a clean split hiding in this question:

- **"What is reachable"** is game-engine knowledge — geometry, walls, boxes, and the rules variant in play.
- **"Which cell of a region is the canonical one"** is a hashing convention, exactly like "which bitstring index does this position get".

The hasher legitimately owns the second and should stay out of the first. That line also matches how `replay.rs` treats itself: it answers four fixed questions and reaches geometry only through `Point2D::neighbor()`, rather than growing a state type. (When this was written both it and the hasher lived in `sokoban-elements`, and the note said "is not an engine and must not grow into one" — the crate boundary has since moved, but the argument about *which component* owns reachability has not.)

And the convention genuinely is worth centralizing, because it has to be *stable*. Two callers picking different canonical cells produce incomparable hashes with no symptom other than a solver that mysteriously re-expands states.

## Why eager canonicalization in `pusher_moved()` is the wrong shape

Three reasons, in increasing order of how much they matter:

**It destroys the defining property.** Zobrist's whole point is O(1) update. A flood fill per call makes it O(playable area). That isn't a slow hasher, it's a different data structure wearing a hasher's name.

**The granularity is mismatched.** A solver doing normalized search doesn't want a canonical hash after every *step* — it wants one after every *push*. Many such solvers don't track individual pusher steps at all; they enumerate pushes directly. Canonicalizing per step means N flood fills to produce one state that matters, and N−1 hash values nobody asked for.

**It duplicates the single most expensive thing in the search.** The solver computed that reachable region already — that's *how* it generated the legal pushes. Recomputing it inside the hasher doubles the hot loop.

## Your cache intuition is right, and worse than you said

Merges are the easy direction: removing a box can join two regions, and union-find handles that in near-constant time. **Splits are the problem** — pushing a box into a corridor cell can cut one region in two, and union-find has no delete. What you actually need is fully-dynamic connectivity, which exists but whose constant factors are dramatically worse than just re-running a bounded BFS on a board that fits in cache.

Which is why real solvers don't cache regions at all. They BFS once per expanded node and reuse the result for every successor. The marginal cost of canonicalization there is *zero* — the region is already sitting in a local variable.

That's the argument that settles it: the cheap design isn't "hasher computes reachability efficiently", it's "hasher never computes reachability because the caller already has it."

## What the implementations would look like

**A. Hasher remembers where it last reported the pusher.** Independent of canonicalization, and worth doing on its own. Today `pusher_moved(old, new)` makes the caller supply `old`. Under canonicalization, `old` is the *previous canonical cell*, not where the pusher physically stands — the two diverge permanently, and getting it wrong XORs in a bitstring that was never folded out. No panic, just a silently wrong number: the same failure class as the goals-for-pushers bug. If the hasher tracked reported positions (`pusher_moved_to(PusherID, pos)`), the caller couldn't desynchronize.

**B. Caller passes the region, hasher owns the convention.** Something like `pusher_moved_within(&BoardArea)`: the hasher picks the canonical cell and XORs against its remembered position. No duplicated work, no geometry in the hasher, convention centralized.

The minimal version of this is almost embarrassingly small. `BoardArea` is a `BitVec` over linear board indices, so its `iter()` yields positions in row-major order — deterministic, and the first element is the reading-order-first cell. So the entire feature could be a free function returning `area.iter().next()`, with a doc comment saying "this, and only this, is the canonical cell." No hasher change at all. The value is the naming and the guarantee, not the code.

One trap if you go this way: `Point2D`'s derived `Ord` is `(x, y)`, i.e. column-major, which is a *different* order from `BoardArea`'s row-major iteration. The hasher already depends on the `Ord` one for its `binary_search`. Both are deterministic; they just disagree, so whichever you pick, document it as "first in *this* order" rather than "top-left-most".

**C. Hasher flood-fills internally, gated by a constructor flag.** What it'd cost: the hasher would need `tessellation` and `size`, which it currently doesn't store — it has the free-cell set implicitly (`playable_area` minus the `boxes` keys) but no way to enumerate neighbors. So two fields, technically easy. I'd still avoid it, and not mainly for the cost: the flag isn't recoverable from the hash value, so two hashers over the same board with different settings produce incomparable numbers with nothing to notice it by. Same silent-incomparability problem as the Sokoban+ grouping, minus the panic that made that one obvious.

## The Multiban wrinkle is the real blocker

Canonicalization is a *single-pusher* concept, and generalizing it isn't an implementation detail:

- Two pushers in the **same** region collapsing to the same canonical cell means their two bitstrings XOR to zero and both pushers vanish from the hash. You'd have to canonicalize the multiset — "the k smallest cells of the region" — not each pusher independently.
- Reachability in Multiban has to treat *other pushers* as obstacles, which `playable_area()` deliberately does not (it's defined ignoring boxes and other pushers). So the hasher's own notion of the area is the wrong input.
- Whether pushers block each other at all depends on the rules variant, which the solver knows and the hasher doesn't.

Since this crate models Multiban as a first-class rules variant, a canonicalization feature that quietly only works for one pusher would be a poor fit. That pushes hard toward option B: let the solver, which knows its variant, hand over the region.

## The invariant to keep either way

Whatever you build, the thing that must not break is the property the new tests are built around: **a hash reached incrementally equals a hash computed from scratch on the resulting board.** Canonicalization makes that harder to hold, because `new()` would then also have to canonicalize — meaning `initial_hash()` becomes "hash of the canonical form of the starting position", not "hash of the board as written". Both paths have to agree, and if they don't, the symptom is exactly bug #1: everything self-consistent within one instance, wrong across instances. That test is the one that catches it.
