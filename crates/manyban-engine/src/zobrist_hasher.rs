use std::collections::VecDeque;
use std::num::{NonZeroU64, NonZeroUsize};

use ahash::AHashMap;
use fastrand::Rng;
use indexmap::IndexSet;
use itertools::Itertools;
use sokoban_elements::{
    Boxbox, PlusID, Point2D, Size2D, SokobanPlus, StaticBoardAnalysis, Tessellation, TileKind,
};

/// Implements [Zobrist hashing](https://en.wikipedia.org/wiki/Zobrist_hashing) for
/// [`GameBoard`](sokoban_elements::GameBoard).
///
/// # Zobrist hashing
///
/// Zobrist hash is 64b integer hash derived from positions of all boxes and pushers on
/// board.
///
/// The scheme is the one used by chess engines, with chess' `(piece_kind, square)` pairs replaced
/// by Sokoban's `(piece_kind, board position)` pairs: one random 64b bitstring is generated for
/// every such pair and the hash of a board position is the `XOR` of the bitstrings of all pieces
/// currently on the board.
///
/// Because `XOR` is its own inverse, a piece is moved by cancelling its bitstring at the old
/// position and folding in its bitstring at the new one. This makes updates *incremental*: they
/// cost two `XOR`s, no matter the board size. Moving a pusher and/or a box will change board hash,
/// undoing that move will return hash to previous value.
///
/// This kind of hash is reliable way for identifying board positions. Sokoban solvers
/// might need this to operate.
///
/// # What is and isn't part of the hash
///
/// Only *positions of pushers and boxes* are hashed - they are the only thing a game can change.
/// Everything static is not part of the hash and is instead baked into the bitstring tables:
///
/// - Walls and goals do not contribute. Two boards that differ only in where their goals are will
///   hash to the same value, and moving a box onto a goal is just an ordinary box move.
/// - **All pushers are equal.** Two pushers exchanging positions is not a change of position, so it
///   does not change the hash. This is the right notion for Multiban, but it differs from
///   [`SavedGame`](sokoban_elements::SavedGame) and its replay, where pusher identity does matter.
/// - Boxes are equal too, unless Sokoban+ is in use - see below.
///
/// # Comparing hashes
///
/// Bitstrings are indexed by a position's rank inside the board's
/// [`playable_area()`](StaticBoardAnalysis::playable_area()), and the tables themselves are drawn
/// from a `seed`. Two hashes are therefore only comparable when they come from the same board, the
/// same `seed` and the same Sokoban+ grouping. A hash is an identity for a *position within one
/// solving session*, not a board fingerprint that travels between boards.
///
/// Within those bounds, a hash reached by incremental updates is equal to the hash a freshly
/// constructed `ZobristHasher` computes for the resulting board. That is what makes the hash usable
/// as a transposition table key.
///
/// # Pusher-exact, not normalized
///
/// This hasher identifies a position *exactly*, pusher position included. Solvers commonly want the
/// coarser notion instead - box layout plus the pusher's *reachable region*, so that every pusher
/// position within one region collapses to a single state. Such normalization is not done here; a
/// caller wanting it has to canonicalize the pusher position (say, to the smallest reachable one)
/// before reporting the move.
///
/// # Sokoban+
///
/// In a regular Sokoban game all boxes are interchangeable and a single set of box bitstrings is
/// enough. Under [`SokobanPlus`](sokoban_elements::SokobanPlus) boxes are only interchangeable
/// within their Sokoban+ ID, so boxes are grouped by that ID and each group gets its own set of
/// bitstrings.
///
/// Consequently, exchanging positions of two boxes carrying *different* Sokoban+ IDs changes the
/// hash, while exchanging two boxes carrying the *same* ID (or two boxes of a board hashed without
/// Sokoban+) does not.
///
/// Grouping is all that matters: a [`SokobanPlus`](sokoban_elements::SokobanPlus) that assigns no
/// IDs at all, or one that assigns the same ID to every box, imposes no grouping and hashes a board
/// exactly like no Sokoban+ would.
///
/// # Limitations
///
/// `ZobristHasher` is only useful for relatively small game boards because, as with all
/// things Sokoban, memory space requirements for it escalate quickly. This is best
/// demonstrated by example.
///
/// We need one random bitstring per (piece kind, position) pair, for every position in the board's
/// [`playable_area()`](StaticBoardAnalysis::playable_area()) - positions outside of it are
/// unreachable and get no bitstrings. Since all pushers are equal, they need one set of bitstrings
/// between them, and so do all boxes in a regular Sokoban game:
///
/// ```math
/// (1 + 1) * playable_area
/// ```
///
/// But, in Sokoban+, not all boxes are equal and instead we have groups of equal boxes (which are
/// equal by Sokoban+ ID). Total number of required bitstrings in this case is:
///
/// ```math
/// (1 + unique_box_plus_ids_count) * playable_area
/// ```
///
/// Assuming a board whose playable area is 630 000 positions, with 1000 unique Sokoban+ IDs among
/// its boxes, we'd need to generate over 630M random bitstrings:
///
/// ```math
/// (1 + 1000) * 630_000 = 630_630_000
/// ```
///
/// Generating this many random numbers is not only slow, but, since they need to be persisted
/// during whole lifetime of `ZobristHasher` object, it will also consume a huge amount of memory
/// (4.7 GiB).
///
/// For this reasons, [`ZobristHasher::new()`] will return `None` if it detects that memory usage
/// requirements are too high.
///
/// # Usage
///
/// ```rust
/// use manyban_engine::*;
/// use sokoban_elements::*;
///
/// # fn main() -> Result<(), BoardSyntaxError> {
/// let board_text = [
///     "#########",
///     "#      @#",
///     "# + $   #",
///     "#     . #",
///     "# $ . $ #",
///     "#     $.#",
///     "#########",
/// ]
/// .join("\n");
///
/// let board = GameBoard::parsed(&board_text, Tessellation::Sokoban)?;
///
/// let pusher_old_pos = Point2D::new(7, 1);
/// let pusher_new_pos = Point2D::new(7, 2);
///
/// let box_old_pos = Point2D::new(4, 2);
/// let box_new_pos = Point2D::new(4, 3);
///
/// let mut hasher = ZobristHasher::new(
///     board.iter().map(|(_, t)| t),
///     board.size(),
///     board.tessellation(),
///     None,
///     None,
///     None,
/// )
/// .unwrap();
///
/// let old_hash = hasher.hash();
/// hasher.pusher_moved(pusher_old_pos, pusher_new_pos);
/// assert_ne!(hasher.hash(), old_hash);
/// hasher.pusher_moved(pusher_new_pos, pusher_old_pos);
/// assert_eq!(hasher.hash(), old_hash);
///
/// let old_hash = hasher.hash();
/// hasher.box_moved(box_old_pos, box_new_pos);
/// assert_ne!(hasher.hash(), old_hash);
/// hasher.box_moved(box_new_pos, box_old_pos);
/// assert_eq!(hasher.hash(), old_hash);
///
/// # Ok(())
/// # }
/// ```
pub struct ZobristHasher {
    // Sorted GameBoard positions
    playable_area: Box<[Point2D]>,

    // A set of Zobrist bitstrings for game board elements having pusher on them,
    pusher_bitstrings: Box<[u64]>,

    // Index into `boxes_bitstrings` of the group each box position currently belongs to
    boxes:            AHashMap<Point2D, usize>,
    // One set of Zobrist bitstrings for each group of mutually interchangeable boxes. If Sokoban+
    // is enabled, boxes are grouped by Sokoban+ ID. If not, then all the boxes are the same
    // and this collection contains only one set of Zobrist bitstrings.
    boxes_bitstrings: Box<[Box<[u64]>]>,

    initial_hash:            u64,
    hash:                    u64,
    is_sokoban_plus_enabled: bool,
}

impl ZobristHasher {
    /// Creates new Zobrist hasher for given game board.
    ///
    /// `max_mem_bytes` is used to prevent hasher from consuming too much memory. If not provided
    /// `ZobristHasher` will use [`DEFAULT_MAX_MEM_BYTES`](Self::DEFAULT_MAX_MEM_BYTES).
    ///
    /// `seed` is used for random number generator. If not provided, a fixed internal default is
    /// used, which makes construction reproducible.
    ///
    /// Returns `None` if:
    ///
    /// - `board` doesn't parse into a [`StaticBoardAnalysis`]
    /// - hasher predicts it would've used more than `max_mem_bytes` of memory
    /// - `board` has no pushers, and therefore no playable area to hash positions in
    /// - `board` has a box outside of its
    ///   [`playable_area()`](StaticBoardAnalysis::playable_area()), ie. a box no pusher can ever
    ///   reach
    ///
    /// The last two are not a full playability check - see
    /// [`GameBoardUtilities::is_playable()`](crate::GameBoardUtilities::is_playable()) for that.
    /// They are the preconditions this hasher itself needs.
    pub fn new<I>(
        board: I, size: Size2D, tessellation: Tessellation, sokoban_plus: Option<&SokobanPlus>,
        seed: Option<NonZeroU64>, max_mem_bytes: Option<NonZeroUsize>,
    ) -> Option<Self>
    where
        I: Iterator<Item = TileKind>,
    {
        let analysis = StaticBoardAnalysis::new(board, size, tessellation, sokoban_plus).ok()?;

        let boxes = analysis.boxes();
        let pushers = analysis.pushers();
        let use_sokoban_plus = sokoban_plus.is_some();

        let area = analysis.playable_area();

        // Bitstrings only exist for positions inside playable area, so every piece must be in
        // there. Pushers always are - playable area is flood filled from their positions - but with
        // no pushers at all there is no playable area and nothing to index bitstrings by.
        if pushers.is_empty() || !boxes.iter().all(|b| area.contains(Point2D::new(b.x, b.y))) {
            return None;
        }

        let playable_area = Box::from_iter(area.into_iter().sorted());

        let box_groups = Self::box_groups(boxes, use_sokoban_plus);

        let max_mem_bytes: usize = max_mem_bytes.map_or(Self::DEFAULT_MAX_MEM_BYTES, |v| v.into());

        let total_bitstrings_count =
            Self::total_bitstrings_count(playable_area.len(), box_groups.len());

        let seed: u64 = seed.map_or(Self::DEFAULT_RND_SEED, |v| v.into());

        if total_bitstrings_count.saturating_mul(Self::BITSTRING_SIZE_BYTES) > max_mem_bytes {
            return None;
        }

        let mut retv = Self {
            initial_hash: 0,
            hash: 0,
            is_sokoban_plus_enabled: use_sokoban_plus,

            boxes_bitstrings: Box::default(),
            pusher_bitstrings: Box::default(),

            playable_area,

            boxes: AHashMap::from_iter(boxes.iter().map(|b| {
                (
                    Point2D::new(b.x, b.y),
                    Self::box_group_idx(&box_groups, b.plus_id, use_sokoban_plus),
                )
            })),
        };

        let mut initial_hash = retv.generate_bitstrings(seed, box_groups.len());

        // XOR is commutative, so the order pieces are folded in doesn't matter.
        for (pos, group) in retv.boxes.iter() {
            initial_hash ^= retv.box_bitstring(&retv.boxes_bitstrings[*group], *pos);
        }
        for pusher in pushers.iter() {
            initial_hash ^= retv.pusher_bitstring(Point2D::new(pusher.x, pusher.y));
        }

        retv.initial_hash = initial_hash;
        retv.hash = initial_hash;

        Some(retv)
    }

    /// Game board hash before any pusher/box had been moved.
    pub fn initial_hash(&self) -> u64 { self.initial_hash }

    /// Current game board hash value.
    pub fn hash(&self) -> u64 { self.hash }

    /// `true` if boxes are grouped by their Sokoban+ IDs, ie. if a
    /// [`SokobanPlus`](sokoban_elements::SokobanPlus) was given to [`new()`](Self::new()).
    ///
    /// Note that this says nothing about that Sokoban+ assigning any IDs: an empty
    /// [`SokobanPlus`](sokoban_elements::SokobanPlus) is "enabled" yet groups nothing.
    pub fn is_sokoban_plus_enabled(&self) -> bool { self.is_sokoban_plus_enabled }

    /// Notifies hasher of game board update so it can calculate new [`hash()`](Self::hash()) value.
    ///
    /// # Panics
    ///
    /// This method assumes that `old_pos` and `new_pos` had already been used and verified by
    /// caller while calculating and performing pusher movement. From that reasoning it follows that
    /// any preconditions' violations in this method are non-issue and returning `Result<>` would've
    /// just been confusing.
    ///
    /// On the other hand, this method must defend from those violations and therefore it will panic
    /// in following situations:
    ///
    /// `old_pos` and `new_pos` must be positions in playable area of the same `GameBoard` hasher
    /// was created from in the first place.
    pub fn pusher_moved(&mut self, old_pos: Point2D, new_pos: Point2D) {
        self.hash ^= self.pusher_bitstring(old_pos);
        self.hash ^= self.pusher_bitstring(new_pos);
    }

    /// Notifies hasher of game board update so it can calculate new [`hash()`](Self::hash()) value.
    ///
    /// # Panics
    ///
    /// This method assumes that `old_pos` and `new_pos` had already been used and verified by
    /// caller while calculating and performing box movement. From that reasoning it follows that
    /// any preconditions' violations in this method are non-issue and returning `Result<>` would've
    /// just been confusing.
    ///
    /// On the other hand, this method must defend from those violations and therefore it will panic
    /// in following situations:
    ///
    /// `old_pos` and `new_pos` must be positions in playable area of the same `GameBoard` hasher
    /// was created from in the first place, and there must be a box at `old_pos`.
    #[allow(clippy::panic)]
    pub fn box_moved(&mut self, old_pos: Point2D, new_pos: Point2D) {
        let ident = self
            .boxes
            .remove(&old_pos)
            .unwrap_or_else(|| panic!("No such box position {old_pos}"));

        let src = &self.boxes_bitstrings[ident];

        self.hash ^= self.box_bitstring(src, old_pos);
        self.hash ^= self.box_bitstring(src, new_pos);
        self.boxes.insert(new_pos, ident);
    }

    /// Groups of mutually interchangeable boxes, in order of their first appearance on board.
    ///
    /// A group's position in returned set is its index into
    /// [`boxes_bitstrings`](Self::boxes_bitstrings), so the set must be *dense* - Sokoban+ IDs
    /// themselves are not, they are arbitrary non-zero integers. It must also be deterministic, or
    /// two hashers over the same board and seed would assign different bitstrings to the same box.
    fn box_groups(boxes: &[Boxbox], is_sokoban_plus_enabled: bool) -> IndexSet<Option<PlusID>> {
        if !is_sokoban_plus_enabled {
            // All boxes are equal, so one group is enough - and a board with no boxes at all needs
            // no group.
            let mut retv = IndexSet::with_capacity(1);
            if !boxes.is_empty() {
                retv.insert(None);
            }
            return retv;
        }

        IndexSet::from_iter(boxes.iter().map(|b| b.plus_id))
    }

    #[inline(always)]
    fn box_group_idx(
        groups: &IndexSet<Option<PlusID>>, plus_id: Option<PlusID>, is_sokoban_plus_enabled: bool,
    ) -> usize {
        let key = if is_sokoban_plus_enabled {
            plus_id
        } else {
            None
        };

        // Groups were built from the very boxes this is called for, so the lookup always hits.
        groups.get_index_of(&key).unwrap_or_default()
    }

    #[inline(always)]
    fn pusher_bitstring(&self, pos: Point2D) -> u64 {
        self.pusher_bitstrings[self.bitstring_idx(pos)]
    }

    #[inline(always)]
    fn box_bitstring(&self, src: &[u64], pos: Point2D) -> u64 { src[self.bitstring_idx(pos)] }

    #[allow(clippy::panic)]
    #[inline(always)]
    fn bitstring_idx(&self, pos: Point2D) -> usize {
        self.playable_area
            .binary_search(&pos)
            .unwrap_or_else(|_| panic!("Position {pos} not found!"))
    }

    const DEFAULT_RND_SEED: u64 = 42;
    const BITSTRING_SIZE_BYTES: usize = 8;

    /// Default memory budget for generated bitstrings: 32 MiB.
    ///
    /// It takes 250 ms to generate this many random bitstrings on my CPU, so it is reasonable
    /// enough. This value should be able to accommodate any reasonable sized board and, more
    /// importantly, any currently existing game board.
    pub const DEFAULT_MAX_MEM_BYTES: usize = 32 * 1024 * 1024;

    fn total_bitstrings_count(playable_area_size: usize, box_groups_count: usize) -> usize {
        // All pushers are equal, so they share a single set of bitstrings.
        const UNIQUE_PUSHERS_COUNT: usize = 1;

        // Saturate rather than overflow: an absurd count is rejected by the memory budget anyway.
        playable_area_size
            .saturating_mul(box_groups_count.saturating_add(UNIQUE_PUSHERS_COUNT))
            // one for initial hash
            .saturating_add(1)
    }

    fn bitstrings_pool(count: usize, seed: u64) -> IndexSet<u64> {
        // Use IndexSet to preserve insert order and thus not mess up randomness used to
        // create our data
        let mut rng = Rng::with_seed(seed);
        let mut bitstrings: IndexSet<u64> = IndexSet::with_capacity(count);
        while bitstrings.len() < count {
            bitstrings.insert(rng.u64(1..));
        }
        bitstrings
    }

    /// Fills in bitstring tables and returns the per-board random constant that seeds
    /// [`initial_hash()`](Self::initial_hash()).
    ///
    /// That constant is not part of classic Zobrist hashing, where an empty board hashes to `0`.
    /// It is a fixed `XOR` offset - a bijection - so it changes no hash equality, it just keeps
    /// hashes of near-empty boards from being suspiciously small.
    #[allow(clippy::expect_used)]
    fn generate_bitstrings(&mut self, seed: u64, box_groups_count: usize) -> u64 {
        let total_bitstrings_needed =
            Self::total_bitstrings_count(self.playable_area.len(), box_groups_count);

        let mut bitstrings = Self::bitstrings_pool(total_bitstrings_needed, seed);
        let initial_hash = bitstrings
            .pop()
            .expect("Bug: ZobristHasher bitstrings had not been generated!");

        let per_piece_bitstrings_count = self.playable_area.len();

        let mut data: VecDeque<Box<[u64]>> = VecDeque::from_iter(
            bitstrings
                .into_iter()
                .chunks(per_piece_bitstrings_count)
                .into_iter()
                .map(|c| c.collect::<Vec<u64>>().into_boxed_slice()),
        );

        self.pusher_bitstrings = data
            .pop_front()
            .expect("Bug: ZobristHasher bitstrings construction failed!");
        self.boxes_bitstrings = Box::from_iter(data);

        initial_hash
    }
}

#[cfg(test)]
mod tests {
    use sokoban_elements::{BoardSyntaxError, GameBoard, SokobanPlusSyntaxError};

    use super::*;

    fn board_text() -> String {
        //   012345678
        [
            "#########", // 0
            "#      @#", // 1
            "# + $   #", // 2
            "#     . #", // 3
            "# $ . $ #", // 4
            "#     $.#", // 5
            "#########", // 6
        ]
        .join("\n")
    }

    fn hasher_for(board_text: &str, sokoban_plus: Option<&SokobanPlus>) -> Option<ZobristHasher> {
        let board = GameBoard::parsed(board_text, Tessellation::Sokoban).unwrap();
        ZobristHasher::new(
            board.iter().map(|(_, t)| t),
            board.size(),
            board.tessellation(),
            sokoban_plus,
            None,
            None,
        )
    }

    /// Hash of `board_text` as computed by a freshly constructed hasher.
    fn hash_of(board_text: &str, sokoban_plus: Option<&SokobanPlus>) -> u64 {
        hasher_for(board_text, sokoban_plus).unwrap().hash()
    }

    #[test]
    fn it_hashes_game_board() -> Result<(), BoardSyntaxError> {
        let board = GameBoard::parsed(&board_text(), Tessellation::Sokoban)?;
        let hasher = ZobristHasher::new(
            board.iter().map(|(_, t)| t),
            board.size(),
            board.tessellation(),
            None,
            None,
            None,
        )
        .unwrap();

        assert_ne!(hasher.hash(), 0);

        Ok(())
    }

    #[test]
    fn a_move_and_its_undo_restore_the_hash() -> Result<(), BoardSyntaxError> {
        let board = GameBoard::parsed(&board_text(), Tessellation::Sokoban)?;

        let pusher_old_pos = Point2D::new(7, 1);
        let pusher_new_pos = Point2D::new(7, 2);

        let box_old_pos = Point2D::new(4, 2);
        let box_new_pos = Point2D::new(4, 3);

        let mut hasher = ZobristHasher::new(
            board.iter().map(|(_, t)| t),
            board.size(),
            board.tessellation(),
            None,
            None,
            None,
        )
        .unwrap();

        let old_hash = hasher.hash();
        hasher.pusher_moved(pusher_old_pos, pusher_new_pos);
        assert_ne!(hasher.hash(), old_hash);
        hasher.pusher_moved(pusher_new_pos, pusher_old_pos);
        assert_eq!(hasher.hash(), old_hash);

        let old_hash = hasher.hash();
        hasher.box_moved(box_old_pos, box_new_pos);
        assert_ne!(hasher.hash(), old_hash);
        hasher.box_moved(box_new_pos, box_old_pos);
        assert_eq!(hasher.hash(), old_hash);

        Ok(())
    }

    // The tests above only exercise `x ^ b ^ b == x`, which holds for any bitstring table
    // whatsoever - including one keyed by the wrong piece kind. The tests below are the ones that
    // pin down *which* board features the hash actually tracks.

    #[test]
    fn an_incrementally_updated_hash_equals_one_computed_from_scratch() {
        //                      012345
        let start = ["######", "#@ $.#", "######"].join("\n");
        let stepped = ["######", "# @$.#", "######"].join("\n");
        let pushed = ["######", "#  @*#", "######"].join("\n");

        let mut hasher = hasher_for(&start, None).unwrap();
        assert_eq!(hasher.hash(), hash_of(&start, None));

        hasher.pusher_moved(Point2D::new(1, 1), Point2D::new(2, 1));
        assert_eq!(hasher.hash(), hash_of(&stepped, None));

        hasher.box_moved(Point2D::new(3, 1), Point2D::new(4, 1));
        hasher.pusher_moved(Point2D::new(2, 1), Point2D::new(3, 1));
        assert_eq!(hasher.hash(), hash_of(&pushed, None));

        // ...and back again
        hasher.pusher_moved(Point2D::new(3, 1), Point2D::new(2, 1));
        hasher.box_moved(Point2D::new(4, 1), Point2D::new(3, 1));
        hasher.pusher_moved(Point2D::new(2, 1), Point2D::new(1, 1));
        assert_eq!(hasher.hash(), hash_of(&start, None));
        assert_eq!(hasher.hash(), hasher.initial_hash());
    }

    #[test]
    fn boards_differing_only_in_pusher_position_hash_differently() {
        let left = ["######", "#@ $.#", "######"].join("\n");
        let right = ["######", "# @$.#", "######"].join("\n");

        assert_ne!(hash_of(&left, None), hash_of(&right, None));
    }

    #[test]
    fn boards_differing_only_in_box_position_hash_differently() {
        let left = ["######", "#@$ .#", "######"].join("\n");
        let right = ["######", "#@ $.#", "######"].join("\n");

        assert_ne!(hash_of(&left, None), hash_of(&right, None));
    }

    #[test]
    fn goals_are_not_part_of_the_hash() {
        // Same pusher, same box, goal moved from (4, 1) to (2, 1).
        let left = ["######", "#@ $.#", "######"].join("\n");
        let right = ["######", "#@.$ #", "######"].join("\n");

        assert_eq!(hash_of(&left, None), hash_of(&right, None));
    }

    #[test]
    fn a_pusher_on_a_goal_hashes_like_a_pusher_on_a_floor() {
        let on_floor = ["#####", "#@$.#", "#####"].join("\n");
        let on_goal = ["#####", "#+$.#", "#####"].join("\n");

        assert_eq!(hash_of(&on_floor, None), hash_of(&on_goal, None));
    }

    #[test]
    fn a_box_on_a_goal_hashes_like_a_box_on_a_floor() {
        let on_floor = ["#####", "#@$.#", "#####"].join("\n");
        let on_goal = ["#####", "#@*.#", "#####"].join("\n");

        assert_eq!(hash_of(&on_floor, None), hash_of(&on_goal, None));
    }

    // A board with two boxes at (2, 1) and (3, 1), two goals, and a lone pusher. Reaching
    // `{(3, 1), (4, 1)}` by moving the *first* box or by moving the *second* one tells the two
    // boxes apart - if they are tellable apart at all.
    //
    // Note that intermediate states here are not legal Sokoban positions (the pusher never moves).
    // `ZobristHasher` neither knows nor cares - move legality is the caller's business.
    fn two_boxes_reaching_the_same_positions_by_moving_either_one(
        sokoban_plus: Option<&SokobanPlus>,
    ) -> (u64, u64) {
        //                     0123456
        let text = ["#######", "#@$$..#", "#######"].join("\n");

        let first = Point2D::new(2, 1);
        let second = Point2D::new(3, 1);
        let free = Point2D::new(4, 1);

        let mut moved_first = hasher_for(&text, sokoban_plus).unwrap();
        moved_first.box_moved(first, free);

        let mut moved_second = hasher_for(&text, sokoban_plus).unwrap();
        moved_second.box_moved(second, free);
        moved_second.box_moved(first, second);

        (moved_first.hash(), moved_second.hash())
    }

    #[test]
    fn without_sokoban_plus_boxes_are_interchangeable() {
        let (moved_first, moved_second) =
            two_boxes_reaching_the_same_positions_by_moving_either_one(None);

        assert_eq!(moved_first, moved_second);
    }

    #[test]
    fn boxes_with_different_sokoban_plus_ids_are_not_interchangeable()
    -> Result<(), SokobanPlusSyntaxError> {
        let sokoban_plus = SokobanPlus::parsed("1 2", "2 1")?;
        let (moved_first, moved_second) =
            two_boxes_reaching_the_same_positions_by_moving_either_one(Some(&sokoban_plus));

        assert_ne!(moved_first, moved_second);

        Ok(())
    }

    #[test]
    fn boxes_with_the_same_sokoban_plus_id_are_interchangeable()
    -> Result<(), SokobanPlusSyntaxError> {
        let sokoban_plus = SokobanPlus::parsed("1 1", "1 1")?;
        let (moved_first, moved_second) =
            two_boxes_reaching_the_same_positions_by_moving_either_one(Some(&sokoban_plus));

        assert_eq!(moved_first, moved_second);

        Ok(())
    }

    #[test]
    fn sparse_sokoban_plus_ids_are_grouped_densely() -> Result<(), SokobanPlusSyntaxError> {
        // Sokoban+ IDs are arbitrary non-zero integers and are used as bitstring group *keys*, not
        // as group indices. Nothing here may depend on them being small or contiguous.
        let sokoban_plus = SokobanPlus::parsed("42 7", "7 42")?;
        let (moved_first, moved_second) =
            two_boxes_reaching_the_same_positions_by_moving_either_one(Some(&sokoban_plus));

        assert_ne!(moved_first, moved_second);

        Ok(())
    }

    #[test]
    fn sokoban_plus_that_groups_nothing_hashes_like_no_sokoban_plus()
    -> Result<(), SokobanPlusSyntaxError> {
        let text = ["#######", "#@$$..#", "#######"].join("\n");

        let plain = hash_of(&text, None);

        // Assigns no IDs at all...
        let empty = SokobanPlus::default();
        assert_eq!(hash_of(&text, Some(&empty)), plain);

        // ...and assigns one and the same ID to everything.
        let uniform = SokobanPlus::parsed("1 1", "1 1")?;
        assert_eq!(hash_of(&text, Some(&uniform)), plain);

        // Grouping boxes apart, on the other hand, changes the bitstring tables.
        let grouping = SokobanPlus::parsed("1 2", "2 1")?;
        assert_ne!(hash_of(&text, Some(&grouping)), plain);

        Ok(())
    }

    #[test]
    fn it_reports_whether_sokoban_plus_is_enabled() {
        let text = ["#######", "#@$$..#", "#######"].join("\n");

        assert!(!hasher_for(&text, None).unwrap().is_sokoban_plus_enabled());
        assert!(
            hasher_for(&text, Some(&SokobanPlus::default()))
                .unwrap()
                .is_sokoban_plus_enabled()
        );
    }

    // All pushers are equal, exactly like all boxes of a board hashed without Sokoban+.
    #[test]
    fn pushers_are_interchangeable() {
        //                    0123456
        let text = ["#######", "#@ @$.#", "#######"].join("\n");

        let first = Point2D::new(1, 1);
        let second = Point2D::new(3, 1);
        let free = Point2D::new(2, 1);

        let mut moved_first = hasher_for(&text, None).unwrap();
        moved_first.pusher_moved(first, free);

        let mut moved_second = hasher_for(&text, None).unwrap();
        moved_second.pusher_moved(second, free);
        moved_second.pusher_moved(first, second);

        assert_eq!(moved_first.hash(), moved_second.hash());

        // Both ended up with pushers at (2, 1) and (3, 1).
        let expected = ["#######", "# @@$.#", "#######"].join("\n");
        assert_eq!(moved_first.hash(), hash_of(&expected, None));
    }

    #[test]
    fn moving_one_of_several_pushers_changes_the_hash() {
        let text = ["#######", "#@ @$.#", "#######"].join("\n");

        let mut hasher = hasher_for(&text, None).unwrap();
        let before = hasher.hash();
        hasher.pusher_moved(Point2D::new(1, 1), Point2D::new(2, 1));

        assert_ne!(hasher.hash(), before);
    }

    #[test]
    fn initial_hash_is_not_affected_by_moves() {
        let text = ["######", "#@ $.#", "######"].join("\n");

        let mut hasher = hasher_for(&text, None).unwrap();
        let initial = hasher.initial_hash();
        assert_eq!(initial, hasher.hash());

        hasher.pusher_moved(Point2D::new(1, 1), Point2D::new(2, 1));

        assert_eq!(hasher.initial_hash(), initial);
        assert_ne!(hasher.hash(), initial);
    }

    #[test]
    fn hashing_is_reproducible_for_a_given_seed() -> Result<(), BoardSyntaxError> {
        let board = GameBoard::parsed(&board_text(), Tessellation::Sokoban)?;

        let hash_with_seed = |seed: Option<NonZeroU64>| -> u64 {
            ZobristHasher::new(
                board.iter().map(|(_, t)| t),
                board.size(),
                board.tessellation(),
                None,
                seed,
                None,
            )
            .unwrap()
            .hash()
        };

        let default_seed = hash_with_seed(None);

        assert_eq!(default_seed, hash_with_seed(None));
        assert_eq!(
            default_seed,
            hash_with_seed(NonZeroU64::new(ZobristHasher::DEFAULT_RND_SEED))
        );
        assert_ne!(default_seed, hash_with_seed(NonZeroU64::new(1)));

        Ok(())
    }

    #[test]
    fn max_mem_bytes_is_counted_in_bytes() -> Result<(), BoardSyntaxError> {
        let board = GameBoard::parsed(&board_text(), Tessellation::Sokoban)?;

        let build = |max_mem_bytes: Option<NonZeroUsize>| -> Option<ZobristHasher> {
            ZobristHasher::new(
                board.iter().map(|(_, t)| t),
                board.size(),
                board.tessellation(),
                None,
                None,
                max_mem_bytes,
            )
        };

        // Playable area of this board is its whole 7x5 interior, and without Sokoban+ its boxes
        // form a single group.
        let playable_area_size: usize = 7 * 5;
        let expected_count = ZobristHasher::total_bitstrings_count(playable_area_size, 1);
        assert_eq!(expected_count, playable_area_size * 2 + 1);

        let needed_bytes = expected_count * ZobristHasher::BITSTRING_SIZE_BYTES;

        assert!(build(NonZeroUsize::new(needed_bytes)).is_some());
        assert!(build(NonZeroUsize::new(needed_bytes - 1)).is_none());

        // The default budget is that same unit, and is roomy enough for this board.
        assert!(needed_bytes < ZobristHasher::DEFAULT_MAX_MEM_BYTES);
        assert!(build(None).is_some());
        assert_eq!(ZobristHasher::DEFAULT_MAX_MEM_BYTES, 32 * 1024 * 1024);

        Ok(())
    }

    #[test]
    fn sokoban_plus_grows_the_memory_requirement_per_group() {
        let playable_area_size: usize = 100;

        assert_eq!(ZobristHasher::total_bitstrings_count(playable_area_size, 1), 201);
        assert_eq!(ZobristHasher::total_bitstrings_count(playable_area_size, 4), 501);
    }

    #[test]
    fn it_refuses_a_board_without_pushers() {
        let text = ["#####", "# $.#", "#####"].join("\n");

        assert!(hasher_for(&text, None).is_none());
    }

    #[test]
    fn it_refuses_a_board_with_a_box_outside_of_playable_area() {
        // Two rooms with no way between them: the pusher is in the first, a box in the second.
        let text = ["#####", "#@ .#", "#####", "#$ .#", "#####"].join("\n");

        assert!(hasher_for(&text, None).is_none());

        // Same board, minus the unreachable box.
        let text = ["#####", "#@ .#", "#####", "#  .#", "#####"].join("\n");

        assert!(hasher_for(&text, None).is_some());
    }

    #[test]
    fn a_board_with_no_boxes_is_hashable() {
        let text = ["#####", "#@ .#", "#####"].join("\n");

        let mut hasher = hasher_for(&text, None).unwrap();
        let before = hasher.hash();

        assert!(hasher.boxes_bitstrings.is_empty());

        hasher.pusher_moved(Point2D::new(1, 1), Point2D::new(2, 1));
        assert_ne!(hasher.hash(), before);
    }

    #[test]
    fn bitstrings_are_distinct_and_non_zero() {
        let text = ["#######", "#@$$..#", "#######"].join("\n");
        let hasher = hasher_for(&text, None).unwrap();

        let all: Vec<u64> = hasher
            .pusher_bitstrings
            .iter()
            .chain(hasher.boxes_bitstrings.iter().flat_map(|s| s.iter()))
            .copied()
            .collect();

        assert_eq!(all.len(), 2 * hasher.playable_area.len());
        assert!(!all.contains(&0));
        assert_eq!(all.iter().unique().count(), all.len());
    }

    #[test]
    fn playable_area_is_sorted_so_it_can_be_binary_searched() {
        let hasher = hasher_for(&board_text(), None).unwrap();

        assert!(hasher.playable_area.is_sorted());
        assert!(!hasher.playable_area.is_empty());
    }

    #[test]
    #[should_panic(expected = "No such box position")]
    fn moving_a_box_that_is_not_there_panics() {
        let text = ["######", "#@ $.#", "######"].join("\n");

        hasher_for(&text, None)
            .unwrap()
            .box_moved(Point2D::new(2, 1), Point2D::new(1, 1));
    }

    #[test]
    #[should_panic(expected = "not found")]
    fn moving_a_pusher_outside_of_playable_area_panics() {
        let text = ["######", "#@ $.#", "######"].join("\n");

        hasher_for(&text, None)
            .unwrap()
            .pusher_moved(Point2D::new(1, 1), Point2D::new(0, 0));
    }

    #[test]
    fn hexoban_boards_are_hashable() {
        let text = ["---#-#-#---", "--#-@-.-#--", "---#-$-#---", "----#-#----"].join("\n");

        let board = GameBoard::parsed(&text, Tessellation::Hexoban).unwrap();
        let mut hasher = ZobristHasher::new(
            board.iter().map(|(_, t)| t),
            board.size(),
            board.tessellation(),
            None,
            None,
            None,
        )
        .unwrap();

        let before = hasher.hash();
        let pushers = board.pushers().unwrap();
        let pusher = Point2D::new(pushers[0].x, pushers[0].y);
        let boxes = board.boxes(None).unwrap();
        let boxbox = Point2D::new(boxes[0].x, boxes[0].y);

        hasher.pusher_moved(pusher, boxbox);
        assert_ne!(hasher.hash(), before);
        hasher.pusher_moved(boxbox, pusher);
        assert_eq!(hasher.hash(), before);
    }
}
