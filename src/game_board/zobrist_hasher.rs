use std::collections::VecDeque;
use std::num::{NonZeroU64, NonZeroUsize};

use ahash::{AHashMap, AHashSet};
use fastrand::*;
use indexmap::IndexSet;
use itertools::Itertools;

use crate::{
    Boxbox, PlusID, Point2D, Size2D, SokobanPlus, StaticBoardAnalysis, Tessellation, TileKind,
};

/// Implements [Zobrist hashing](https://en.wikipedia.org/wiki/Zobrist_hashing) for [GameBoard].
///
/// # Zobrist hashing
///
/// Zobrist hash is 64b integer hash derived from positions of all boxes and pushers on
/// board.
///
/// This hash is "resistant" to moving board pieces. Moving pusher and/or box will
/// change board hash. Undoing that move will return hash to previous value.
///
/// This kind of hash is reliable way for identifying board positions. Sokoban solvers
/// might need this to operate.
///
/// # Limitations
///
/// `ZobristHasher` is only useful for relatively small game boards because, as with all
/// things Sokoban, memory space requirements for it escalate quickly. This is best
/// demonstrated by example.
///
/// For each unique box, we need `width * height` random bitstrings. For each unique
/// pusher we also need `width * height` random bitstrings.
///
/// For purposes of Zobrist hashing, all pushers are equal. In regular Sokoban game, all boxes are
/// equal too. This means we need total of this many random bitstrings:
///
/// ```math
/// (1 + 1) * width * height
/// ```
///
/// But, in Sokoban+, not all boxes are equal and instead we have groups of equal boxes (which are
/// equal by Sokoban+ ID). Total number of required bitstrings in this case is:
///
/// ```math
/// (1 + unique_box_plus_ids_count) * width * height
/// ```
///
/// Assuming a board sized 900 x 700, with 5000 boxes and 1000 unique Sokoban+ IDs, we'd need to
/// generate over 630M random bitstrings:
///
/// ```math
/// (1 + 1000) * 900 * 700 = 630_630_000
/// ```
///
/// Generating this many random numbers is not only slow, but, since they need to be persisted
/// during whole lifetime of `ZobristHasher` object, it will also consume a huge amount of memory
/// (4.7 GiB).
///
/// For this reasons, [ZobristHasher::new()] will return `None` if it detects that memory usage
/// requirements are too high.
///
/// # Sokoban+
///
/// Hashing the same [GameBoard] with or without [SokobanPlus](crate::SokobanPlus) will by
/// design yield different hash value.
/// # Usage
///
/// ```rust
/// use sokoban_files::*;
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

    // Reference to box box bitstrings for each box position
    boxes:            AHashMap<Point2D, usize>,
    // One set of Zobrist bitstrings for each unique box. If Sokoban+ is enabled, boxes are grouped
    // by Sokoban+ ID. If not, then all the boxes are the same and this collection contains
    // only one set of Zobrist bitstrings.
    boxes_bitstrings: Box<[Box<[u64]>]>,

    initial_hash:            u64,
    hash:                    u64,
    is_sokoban_plus_enabled: bool,
}

impl ZobristHasher {
    /// Creates new Zobrist hasher for given game board.
    ///
    /// `max_mem_bytes` is used to prevent hasher from consuming too much memory. If not provided
    /// `ZobristHasher` will use internal default.
    ///
    /// `seed` is used for random number generator.
    ///
    /// Returns `None` if hasher predicts it would've used too much memory or if `board`
    /// is not playable.
    pub fn new<I>(
        board: I, size: Size2D, tessellation: Tessellation, sokoban_plus: Option<&SokobanPlus>,
        seed: Option<NonZeroU64>, max_mem_bytes: Option<NonZeroUsize>,
    ) -> Option<Self>
    where
        I: Iterator<Item = TileKind>,
    {
        let analysis = StaticBoardAnalysis::new(board, size, tessellation, sokoban_plus).ok()?;

        let boxes = analysis.boxes();
        let pushers = analysis.goals();
        let use_sokoban_plus = sokoban_plus.is_some();

        let playable_area = Box::from_iter(analysis.playable_area().into_iter().sorted());

        let max_mem_bytes: usize =
            max_mem_bytes.map_or(Self::DEFAULT_MAX_BITSTRINGS_COUNT, |v| v.into());

        let total_bitstrings_count =
            Self::total_bitstrings_count(playable_area.len(), boxes, use_sokoban_plus);

        let seed: u64 = seed.map_or(Self::DEFAULT_RND_SEED, |v| v.into());

        if (total_bitstrings_count * Self::BITSTRING_SIZE_BYTES) > max_mem_bytes {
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
                    Self::box_bitstring_identifier(b.plus_id, use_sokoban_plus),
                )
            })),
        };

        let mut initial_hash = retv.generate_bitstrings(seed, boxes);

        for boxbox in boxes.iter() {
            initial_hash ^= retv.box_bitstring(
                &retv.boxes_bitstrings
                    [Self::box_bitstring_identifier(boxbox.plus_id, retv.is_sokoban_plus_enabled)],
                Point2D::new(boxbox.x, boxbox.y),
            );
        }
        for pusher in pushers.iter() {
            initial_hash ^= retv.pusher_bitstring(Point2D {
                x: pusher.x,
                y: pusher.y,
            });
        }

        retv.initial_hash = initial_hash;
        retv.hash = initial_hash;

        Some(retv)
    }

    /// Game board hash before any pusher/box had been moved.
    pub fn initial_hash(&self) -> u64 { self.initial_hash }

    /// Current game board hash value.
    pub fn hash(&self) -> u64 { self.hash }

    pub fn is_sokoban_plus_enabled(&self) -> bool { self.is_sokoban_plus_enabled }

    /// Notifies hasher of game board update so it can calculate new [hash()](Self::hash()) value.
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
    /// `old_pos` and `new_pos` must be related to the same `GameBoard` hasher was created from in
    /// the first place.
    pub fn pusher_moved(&mut self, old_pos: Point2D, new_pos: Point2D) {
        self.hash ^= self.pusher_bitstring(old_pos);
        self.hash ^= self.pusher_bitstring(new_pos);
    }

    /// Notifies hasher of game board update so it can calculate new [hash()](Self::hash()) value.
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
    /// `old_pos` and `new_pos` must be related to the same `GameBoard` hasher was created from in
    /// the first place.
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

    #[inline(always)]
    fn box_bitstring_identifier(plus_id: Option<PlusID>, is_sokoban_plus_enabled: bool) -> usize {
        if is_sokoban_plus_enabled {
            plus_id.map_or(0, usize::from)
        } else {
            0
        }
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

    // Number of bitstrings that fit into 32 MiB.
    //
    // It takes 250 ms to generate this many random bitstrings on my CPU, so it is reasonable
    // enough. This value should be able to accommodate any reasonable sized board and, more
    // importantly, any currently existing game board.
    const DEFAULT_MAX_BITSTRINGS_COUNT: usize = 32 * 1024 * 1024 / Self::BITSTRING_SIZE_BYTES;

    fn total_bitstrings_count(
        playable_area_size: usize, boxes: &[Boxbox], is_sokoban_plus_enabled: bool,
    ) -> usize {
        let unique_pushers_count = 1_usize;

        let per_piece_bitstrings_count = playable_area_size;

        let unique_boxes_ids =
            Self::boxes_bitstrings_identifiers(boxes, is_sokoban_plus_enabled).len();

        per_piece_bitstrings_count * (
            // one for each unique box position
            unique_boxes_ids
            // one for any pusher position
            + unique_pushers_count
        )
            // one for initial hash
            + 1
    }

    fn boxes_bitstrings_identifiers(
        boxes: &[Boxbox], is_sokoban_plus_enabled: bool,
    ) -> AHashSet<usize> {
        AHashSet::from_iter(
            boxes
                .iter()
                .map(|b| Self::box_bitstring_identifier(b.plus_id, is_sokoban_plus_enabled)),
        )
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

    #[allow(clippy::expect_used)]
    fn generate_bitstrings(&mut self, seed: u64, boxes: &[Boxbox]) -> u64 {
        let total_bitstrings_needed = Self::total_bitstrings_count(
            self.playable_area.len(),
            boxes,
            self.is_sokoban_plus_enabled,
        );

        let mut bitstrings = Self::bitstrings_pool(total_bitstrings_needed, seed);
        let initial_hash = *bitstrings
            .last()
            .expect("Bug: ZobristHasher bitstrings had not been generated!");
        bitstrings.shift_remove_index(bitstrings.len() - 1);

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
    use super::*;
    use crate::{BoardSyntaxError, GameBoard};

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
    fn test_hash_is_updated_consistently() -> Result<(), BoardSyntaxError> {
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
}
