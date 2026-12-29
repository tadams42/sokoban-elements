use std::collections::{HashMap, VecDeque};

use crate::{
    BoardArea, BoardSyntaxError, BoardSyntaxErrorKind, BoxID, Boxbox, Direction, Goal, GoalID,
    Point2D, Pusher, PusherID, Size2D, SokobanPlus, Tessellation, TileKind,
};

/// Static analysis of game boards (outer walls, corners, play area...)
///
/// Static board features are categories of board positions that don't change semantics
/// even after pushers and boxes had been moved around board. For example:
///
/// - positions of outer walls
/// - position of "corners"
/// - active playable area
/// - pusher, box and goal IDs in starting position
/// - ...
///
/// This kind of analysis only makes sense when applied to finalized board designs, ie. a
/// [`GameBoard`](crate::GameBoard) that is no longer being edited.
///
/// # Glossary
///
/// All terms mean the same thing in every [`Tessellation`].
///
/// - **Playable area**: every position any pusher could reach if there were no boxes and no other
///   pushers on board. See [`playable_area()`](Self::playable_area()).
/// - **Blocked**: a position that is a wall or is off the board. Nothing can ever stand there.
/// - **Corner**: a playable position from which a box can never be pushed, because walls or the
///   board edge block at least one side of every push direction. See
///   [`corners()`](Self::corners()).
/// - **Touching**: two positions touch when they share an edge or a vertex. In `Hexoban` and
///   `Octoban` tiles that share a vertex always share an edge too. In `Sokoban` and `Trioban` they
///   don't have to.
/// - **Significant wall**: a non-playable position that touches the playable area. See
///   [`significant_walls()`](Self::significant_walls()).
/// - **Outer area**: positions outside of the board outline. See
///   [`outer_area()`](Self::outer_area()).
/// - **Outer wall**: a significant wall that touches the outer area, touches a gap in the outline
///   or lies on the board edge. See [`outer_walls()`](Self::outer_walls()).
/// - **Inner wall**: any other significant wall. See [`inner_walls()`](Self::inner_walls()).
/// - **Enclosed area**: walls and floors that no pusher can reach or touch, but which are still
///   inside of the board outline. Renderers may know these as "wall tops". See
///   [`enclosed_area()`](Self::enclosed_area()).
///
/// Every position on board belongs to exactly one of: playable area, outer walls, inner walls,
/// outer area or enclosed area.
pub struct StaticBoardAnalysis {
    tessellation: Tessellation,
    size:         Size2D,

    walls_positions:   BoardArea,
    pushers_positions: BoardArea,
    boxes_positions:   BoardArea,
    goals_positions:   BoardArea,

    boxes:   Box<[Boxbox]>,
    goals:   Box<[Goal]>,
    pushers: Box<[Pusher]>,
}

impl StaticBoardAnalysis {
    /// Builds a new [`StaticBoardAnalysis`] from a board scan.
    ///
    /// That way it is decoupled from [`GameBoard`](crate::GameBoard), with no loss of
    /// functionality.
    ///
    /// `board` has to yield exactly as many tiles as `size` declares, otherwise this returns
    /// [`InputSizeNotMatchedByDeclaredSize`](crate::BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize).
    /// Tiles missing from a scan that is too short would be treated as floors, and the analysis
    /// would describe a different board.
    pub fn new<I>(
        board: I, size: Size2D, tessellation: Tessellation, sokoban_plus: Option<&SokobanPlus>,
    ) -> Result<Self, BoardSyntaxError>
    where
        I: Iterator<Item = TileKind>,
    {
        let expected_len = size.size();

        let mut walls_pos = BoardArea::new(size);
        let mut pushers_pos = BoardArea::new(size);
        let mut boxes_pos = BoardArea::new(size);
        let mut goals_pos = BoardArea::new(size);

        let mut boxes: Vec<Boxbox> = Vec::default();
        let mut pushers: Vec<Pusher> = Vec::default();
        let mut goals: Vec<Goal> = Vec::default();

        let size_mismatch = |input: usize| {
            BoardSyntaxError::new(BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize {
                input,
                declared_width: size.width,
                declared_height: size.height,
            })
        };
        let mut tiles_count: usize = 0;

        for (idx, tile) in board.enumerate() {
            tiles_count = idx.saturating_add(1);
            if tiles_count > expected_len {
                return Err(size_mismatch(tiles_count));
            }

            let pos = Point2D::new_from_idx(idx, &size);

            if tile.is_wall() {
                walls_pos.add_point(pos);
            }

            if tile.has_pusher() {
                let p = Self::build_pusher(pushers.len(), pos.x, pos.y)?;
                pushers_pos.add_point(pos);
                pushers.push(p);
            }

            if tile.has_box() {
                let b = Self::build_box(boxes.len(), pos.x, pos.y, sokoban_plus)?;
                boxes_pos.add_point(pos);
                boxes.push(b);
            }

            if tile.has_goal() {
                let g = Self::build_goal(goals.len(), pos.x, pos.y, sokoban_plus)?;
                goals_pos.add_point(pos);
                goals.push(g);
            }
        }

        if tiles_count < expected_len {
            return Err(size_mismatch(tiles_count));
        }

        Ok(Self {
            tessellation,
            walls_positions: walls_pos,
            pushers_positions: pushers_pos,
            boxes_positions: boxes_pos,
            goals_positions: goals_pos,
            size,
            boxes: boxes.into_boxed_slice(),
            goals: goals.into_boxed_slice(),
            pushers: pushers.into_boxed_slice(),
        })
    }

    /// Flood fill with generic bordering predicate.
    ///
    /// `None` if `root` is off-board.
    ///
    /// # Todo
    ///
    /// It should probably return top-left position of found area, as an optimization
    pub fn flood_fill<F>(
        root: Point2D, is_obstacle: F, size: Size2D, tessellation: Tessellation,
    ) -> Option<BoardArea>
    where
        F: Fn(Point2D) -> bool,
    {
        let mut retv = BoardArea::new(size);
        let mut visited = BoardArea::new(size);
        let mut to_inspect: VecDeque<Point2D> = VecDeque::new();
        to_inspect.push_back(root);

        while !to_inspect.is_empty() {
            let current_position = to_inspect.pop_front()?;
            retv.add_point(current_position);

            for (_, neighbor) in current_position.neighbors(tessellation, size)? {
                if !visited.contains(neighbor) {
                    if !is_obstacle(neighbor) {
                        to_inspect.push_back(neighbor);
                    }
                    visited.add_point(neighbor);
                }
            }
        }

        Some(retv)
    }

    /// Dimensions of the board this analysis was built from.
    pub fn size(&self) -> Size2D { self.size }

    /// [`Tessellation`] of the board this analysis was built from.
    pub fn tessellation(&self) -> Tessellation { self.tessellation }

    /// Positions of walls on the board this analysis was built from.
    pub fn walls_positions(&self) -> &BoardArea { &self.walls_positions }

    /// Positions of boxes on the board this analysis was built from.
    pub fn boxes_positions(&self) -> &BoardArea { &self.boxes_positions }

    /// Positions of goals on the board this analysis was built from.
    pub fn goals_positions(&self) -> &BoardArea { &self.goals_positions }

    /// Positions of pushers on the board this analysis was built from.
    pub fn pushers_positions(&self) -> &BoardArea { &self.pushers_positions }

    /// See also: [`GameBoard::boxes()`](crate::GameBoard::boxes())
    pub fn boxes(&self) -> &[Boxbox] { &self.boxes }

    /// See also: [`GameBoard::goals()`](crate::GameBoard::goals())
    pub fn goals(&self) -> &[Goal] { &self.goals }

    /// See also: [`GameBoard::pushers()`](crate::GameBoard::pushers())
    pub fn pushers(&self) -> &[Pusher] { &self.pushers }

    /// All positions outside of the board outline.
    ///
    /// These are reachable from the board edge without crossing
    /// [`playable_area()`](Self::playable_area()) or
    /// [`significant_walls()`](Self::significant_walls()). They can hold floors, and also walls when
    /// the outline is more than one wall thick.
    ///
    /// Positions that are cut off from the board edge are in
    /// [`enclosed_area()`](Self::enclosed_area()) instead.
    pub fn outer_area(&self) -> BoardArea {
        let mut inside = self.significant_walls();
        inside.extend(self.playable_area());

        let mut retv = BoardArea::new(self.size);

        for pos in self.positions().filter(|pos| self.is_on_board_edge(*pos)) {
            if !inside.contains(pos)
                && !retv.contains(pos)
                && let Some(area) = Self::flood_fill(
                    pos,
                    |neighbor| inside.contains(neighbor),
                    self.size,
                    self.tessellation,
                )
            {
                retv.extend(area);
            }
        }

        retv
    }

    /// All positions inside of the board outline that are neither playable nor
    /// [`significant_walls()`](Self::significant_walls()).
    ///
    /// These are the insides of thick wall blocks, together with any floor that is walled in there.
    /// In following board they are marked with `E`:
    ///
    /// ```text
    /// #########      #########
    /// #@      #      #@      #
    /// # ##### #      # ##### #
    /// # ### # #      # #EEE# #
    /// # ##### #      # ##### #
    /// #       #      #       #
    /// #########      #########
    /// ```
    ///
    /// In following images, tiles that are not greyed out are positions returned by this method.
    ///
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/enclosed_area.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/hexoban_enclosed_area.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/trioban_enclosed_area.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/octoban_enclosed_area.png)
    ///
    /// # Usage
    ///
    /// Renderers can draw all of these as the top of a wall. That way a block looks solid, and a
    /// floor that no pusher can reach doesn't look like a part of the puzzle.
    ///
    /// Both walls and floors are included, since both should look the same. That means a position
    /// found here doesn't have to be a wall. Compare with
    /// [`walls_positions()`](Self::walls_positions()) where the difference matters. Unreachable
    /// boxes and goals are included too.
    pub fn enclosed_area(&self) -> BoardArea {
        let mut others = self.significant_walls();
        others.extend(self.playable_area());
        others.extend(self.outer_area());

        let mut retv = BoardArea::new(self.size);
        // Without playable area there is no outline, so nothing can be inside of it. The outer area
        // then covers the whole board and this stays empty.
        retv.extend(self.positions().filter(|pos| !others.contains(*pos)));
        retv
    }

    /// All board positions which are part of "active" board area.
    ///
    /// Active board area contains any position that is reachable by any of pushers as if there were
    /// no boxes and no other pushers on board.
    ///
    /// Any tile not included in this area may be replaced by wall. Resulting
    /// [`GameBoard`](crate::GameBoard) would no longer look exactly the same but will still have
    /// exact same solution.
    ///
    /// In following image, greyed out squares are the ones that will not be in set returned by this
    /// method:
    ///
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/playable_area1.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/hexoban_play_area.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/trioban_play_area.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/octoban_play_area.png)
    pub fn playable_area(&self) -> BoardArea {
        let is_obstacle = |pos: Point2D| -> bool { self.walls_positions.contains(pos) };

        let mut retv = BoardArea::new(self.size);

        let pushers = self.pushers_positions.clone();

        for pos in pushers {
            if let Some(rp) = Self::flood_fill(pos, is_obstacle, self.size, self.tessellation) {
                for pos in rp {
                    retv.add_point(pos);
                }
            }
        }

        retv
    }

    /// Is the [`playable_area()`](Self::playable_area()) confined by walls alone?
    ///
    /// `true` when no playable position lies on the board's outer edge. This is what "closed board"
    /// means, and it is the only thing it can mean: [`flood_fill()`](Self::flood_fill()) stops at
    /// walls and at the board edge, so the play area is *always* confined by walls together with
    /// the edge. A board is closed exactly when the edge is not doing any of that work.
    ///
    /// A board with no [`Pusher`] has no play area at all and is vacuously confined, as is the
    /// empty board.
    ///
    /// See also: [`GameBoard::enclose()`](crate::GameBoard::enclose())
    pub fn is_playable_area_confined(&self) -> bool {
        let Some((top_left, bottom_right)) = self.playable_area().bounds() else {
            return true;
        };

        top_left.x > 0
            && top_left.y > 0
            && bottom_right.x.saturating_add(1) < self.size.width
            && bottom_right.y.saturating_add(1) < self.size.height
    }

    /// Breadth first search for the shortest path from `from` to `to`, with generic bordering
    /// predicate.
    ///
    /// The path-shaped counterpart of [`flood_fill()`](Self::flood_fill()), and deliberately the
    /// same shape: both take the obstacle predicate, the board size and the [`Tessellation`] as
    /// arguments rather than reading them off `self`, so a caller is free to define "obstacle"
    /// however its rules require.
    ///
    /// Returns [`Some`] empty path when `from == to`, and [`None`] when either endpoint is
    /// off-board or `to` cannot be reached.
    pub fn flood_path<F>(
        from: Point2D, to: Point2D, is_obstacle: F, size: Size2D, tessellation: Tessellation,
    ) -> Option<Vec<Direction>>
    where
        F: Fn(Point2D) -> bool,
    {
        if !from.is_on_board(size) || !to.is_on_board(size) {
            return None;
        }

        if from == to {
            return Some(Vec::new());
        }

        // Unlike `flood_fill`, `from` is marked visited before the search rather than not at all.
        // A predecessor map whose root can be overwritten by a later visit describes a cycle, and
        // the unwind below would never reach `from`.
        let mut visited = BoardArea::new(size);
        visited.add_point(from);

        let mut came_from: HashMap<Point2D, (Direction, Point2D)> = HashMap::new();
        let mut to_inspect: VecDeque<Point2D> = VecDeque::new();
        to_inspect.push_back(from);

        while let Some(current_position) = to_inspect.pop_front() {
            for (direction, neighbor) in current_position.neighbors(tessellation, size)? {
                if visited.contains(neighbor) || is_obstacle(neighbor) {
                    continue;
                }

                visited.add_point(neighbor);
                came_from.insert(neighbor, (direction, current_position));

                if neighbor == to {
                    let mut path = Vec::new();
                    let mut position = to;

                    while position != from {
                        let (direction, previous) = came_from.get(&position)?;
                        path.push(*direction);
                        position = *previous;
                    }

                    path.reverse();
                    return Some(path);
                }

                to_inspect.push_back(neighbor);
            }
        }

        None
    }

    /// Corners in playable area.
    ///
    /// To push a box, the pusher has to stand on one side of it and the opposite side has to be
    /// free. A corner is a playable position where no direction offers both, so a box that gets
    /// there stays there. Only walls and the board edge are considered. Boxes and pushers can move
    /// away, so they never make a corner.
    ///
    /// How many walls that takes depends on the number of push axes through a tile. One wall per
    /// axis is needed, and the walls don't have to be next to each other:
    ///
    /// | Tile                              | Push axes | Walls needed                     |
    /// | --------------------------------- | --------- | -------------------------------- |
    /// | `Sokoban` and `Octoban` square    | 2         | 2                                |
    /// | `Hexoban` hexagon                 | 3         | 3                                |
    /// | `Trioban` triangle                | 3         | 2, each wall lies on two axes    |
    /// | `Octoban` octagon                 | 4         | 4                                |
    ///
    /// # Usage
    ///
    /// - Puzzle editors can highlight corners while a board is being designed.
    /// - Solvers can reject any push that leaves a box in a corner without a goal. Corners that
    ///   hold a goal are included here, because a box is just as stuck there. A solver has to
    ///   subtract [`goals_positions()`](Self::goals_positions()) before it treats a corner as a
    ///   deadlock, or it will reject valid solutions.
    /// - This doesn't apply to reverse solving mode. Pulling a box out of a corner is possible.
    ///
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/corners_in_playable_area.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/hexoban_corners.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/trioban_corners.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/octoban_corners.png)
    pub fn corners(&self) -> BoardArea {
        let mut retv = BoardArea::new(self.size);

        for pos in self.playable_area() {
            if self.is_corner(pos) {
                retv.add_point(pos);
            }
        }

        retv
    }

    /// Helper for [`GameBoard`](crate::GameBoard) scanners. Builds a [Boxbox] for the `maybe_id`-th
    /// box of a scan, tagged from `sokoban_plus`.
    pub fn build_box(
        maybe_id: usize, x: usize, y: usize, sokoban_plus: Option<&SokobanPlus>,
    ) -> Result<Boxbox, BoardSyntaxError> {
        let box_id = BoxID::try_from(maybe_id).map_err(|e| {
            BoardSyntaxError::new_with_source(BoardSyntaxErrorKind::TooManyBoxes, Some(e))
        })?;

        Ok(Boxbox {
            id: box_id,
            plus_id: sokoban_plus.and_then(|sp| sp.get_box_plus_id(box_id)),
            x,
            y,
        })
    }

    /// Helper for [`GameBoard`](crate::GameBoard) scanners. Builds a [Goal] for the `maybe_id`-th
    /// goal of a scan, tagged from `sokoban_plus`.
    pub fn build_goal(
        maybe_id: usize, x: usize, y: usize, sokoban_plus: Option<&SokobanPlus>,
    ) -> Result<Goal, BoardSyntaxError> {
        let goal_id = GoalID::try_from(maybe_id).map_err(|e| {
            BoardSyntaxError::new_with_source(BoardSyntaxErrorKind::TooManyGoals, Some(e))
        })?;

        Ok(Goal {
            id: goal_id,
            plus_id: sokoban_plus.and_then(|sp| sp.get_goal_plus_id(goal_id)),
            x,
            y,
        })
    }

    /// Helper for [`GameBoard`](crate::GameBoard) scanners. Builds a [Pusher] for the `maybe_id`-th
    /// pusher of a scan.
    pub fn build_pusher(maybe_id: usize, x: usize, y: usize) -> Result<Pusher, BoardSyntaxError> {
        let pusher_id = PusherID::try_from(maybe_id).map_err(|e| {
            BoardSyntaxError::new_with_source(BoardSyntaxErrorKind::TooManyPushers, Some(e))
        })?;
        Ok(Pusher {
            id: pusher_id,
            x,
            y,
        })
    }

    /// The part of [`significant_walls()`](Self::significant_walls()) that forms the board outline.
    ///
    /// These are the ones that touch [`outer_area()`](Self::outer_area()) or lie on the board edge.
    /// Gaps in the outline, where a significant wall is missing, are included and also count as
    /// outside. All others are [`inner_walls()`](Self::inner_walls()). In following board, `O` marks
    /// outer and `I` marks inner walls:
    ///
    /// ```text
    /// #########      OOOOOOOOO
    /// #@  #   #      O@  I   O
    /// #   #   #      O   I   O
    /// #     # #      O     I O
    /// #########      OOOOOOOOO
    /// ```
    ///
    /// In following images, tiles that are not greyed out are positions returned by this method.
    /// Notice the room at the top right of the first two images. No pusher can reach it and it
    /// isn't enclosed by the playable area, so it belongs to the outer area and walls facing it are
    /// outer.
    ///
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/outer_walls.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/hexoban_outer_walls.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/trioban_outer_walls.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/octoban_outer_walls.png)
    ///
    /// # Usage
    ///
    /// Renderers can draw a shadow around the outline of the board, and leave it out on walls
    /// inside of the board. A wall that sticks out from the outline into the board is an inner wall
    /// for that reason, even though it is connected to outer walls. Don't expect inner walls to be
    /// only free-standing blocks.
    pub fn outer_walls(&self) -> BoardArea {
        let significant_walls = self.significant_walls();
        let mut outside = self.outer_area();

        // A wall on the board edge faces the outside, but has no on-board outer area next to it.
        let faces = |pos: Point2D, outside: &BoardArea| -> bool {
            self.is_on_board_edge(pos)
                || pos
                    .touching(self.tessellation, self.size)
                    .any(|touching| outside.contains(touching))
        };

        // Significant walls include positions where a wall is missing. Those on the outline are
        // gaps that show the outside, so real walls behind them are still outer walls. Without
        // this, a floor column added next to a `Trioban` outline (which mirroring does) would turn
        // some walls of that outline into inner ones.
        let gaps: Vec<Point2D> = significant_walls
            .iter()
            .filter(|pos| !self.walls_positions.contains(*pos) && faces(*pos, &outside))
            .collect();
        outside.extend(gaps);

        let mut retv = BoardArea::new(self.size);
        retv.extend(significant_walls.iter().filter(|pos| faces(*pos, &outside)));
        retv
    }

    /// The part of [`significant_walls()`](Self::significant_walls()) that is not in
    /// [`outer_walls()`](Self::outer_walls()).
    ///
    /// These are free-standing blocks, and walls that stick out from the outline into the board.
    ///
    /// In following images, tiles that are not greyed out are positions returned by this method.
    ///
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/inner_walls.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/hexoban_inner_walls.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/trioban_inner_walls.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/octoban_inner_walls.png)
    pub fn inner_walls(&self) -> BoardArea {
        let mut retv = self.significant_walls();
        for pos in self.outer_walls() {
            retv.remove_point(pos);
        }
        retv
    }

    fn positions(&self) -> impl Iterator<Item = Point2D> {
        (0..self.size.size()).map(|idx| Point2D::new_from_idx(idx, &self.size))
    }

    fn is_on_board_edge(&self, pos: Point2D) -> bool {
        pos.x == 0
            || pos.y == 0
            || pos.x.saturating_add(1) == self.size.width
            || pos.y.saturating_add(1) == self.size.height
    }

    /// Is the given position a corner, ie. would a box placed there be stuck forever?
    fn is_corner(&self, at: Point2D) -> bool {
        // `neighbor()` returns `None` in two cases, and both have to count as blocked:
        //
        // - Off-board position. Neither a box nor a pusher can leave the board, and `flood_fill()`
        //   stops at the board edge for the same reason. Boards that are not closed therefore have
        //   corners along their edge.
        // - Direction that doesn't exist for a tile, ie. diagonals of `Octoban` squares. Nothing
        //   can be pushed that way. This is why squares and octagons need no separate handling.
        let is_free = |to: Direction| -> bool {
            at.neighbor(self.tessellation, to, self.size)
                .is_some_and(|pos| !self.walls_positions.contains(pos))
        };

        // Don't replace this with counting walls or looking for consecutive ones. `Hexoban` walls
        // at `Left`, `NorthEast` and `SouthEast` make a corner without touching each other, while
        // `Octoban` walls at `Left`, `NorthWest` and `Up` still leave one diagonal open.
        !self
            .tessellation
            .known_directions()
            .iter()
            .any(|direction| is_free(*direction) && is_free(direction.opposite()))
    }

    /// All non-playable positions that touch the [`playable_area()`](Self::playable_area()).
    ///
    /// Touching means sharing an edge or a vertex. Walls that share an edge keep pushers in, and
    /// walls that share only a vertex fill the outline where it bends. Position is included even if
    /// it holds no wall, which is how a missing wall is detected.
    ///
    /// In following image, tiles that are not greyed out are positions returned by this method.
    /// Notice how it also correctly detects a missing wall tile (circled in red).
    ///
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/significant_walls.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/hexoban_significant_walls.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/trioban_significant_walls.png)
    /// ![](https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/octoban_significant_walls.png)
    ///
    /// # Usage
    ///
    /// [`GameBoard::normalize()`](crate::GameBoard::normalize()) keeps these walls, builds the
    /// missing ones and removes all others. Counting vertices is not needed to keep pushers in, but
    /// without it normalized boards would have holes in the corners of their outline. In `Trioban`
    /// that includes the triangle on the opposite side of a vertex.
    pub fn significant_walls(&self) -> BoardArea {
        let playable_area = self.playable_area();
        let mut retv = BoardArea::new(self.size);

        for pos in &playable_area {
            retv.extend(
                pos.touching(self.tessellation, self.size)
                    .filter(|touching| !playable_area.contains(*touching)),
            );
        }

        retv
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use indoc::indoc;

    use super::*;
    use crate::{GameBoard, Tessellation};

    #[test]
    fn it_calculates_playable_areas() -> Result<(), BoardSyntaxError> {
        // Regression test on one big board, generated after visually inspecting that it works.
        // Individual edge cases have their own tests in submodules below.

        let src = indoc! {"#####   ###########
                           #@  ######       ##
                           #$  #   # . * $   #
                           #. *#$  ##        #
                           #####  $###  ######
                            ##  $ $  #      ##
                           ### # ##   # ######
                           #   # ##  ##### ..#
                           # $  $          ..#
                           ##### ### #@    .+#
                           #  ##     #########
                           #   ####  ##  ### #
                           ########  #   ### #
                           #    ###  ####### #
                           # ##              #
                           ###################"};

        let board = GameBoard::parsed(src, Tessellation::Sokoban)?;

        let expected_playable: HashSet<usize> = HashSet::from_iter([
            20, 21, 22, 39, 40, 41, 43, 44, 45, 58, 59, 60, 62, 63, 64, 81, 82, 83, 98, 99, 100,
            101, 102, 103, 104, 117, 119, 122, 123, 124, 134, 135, 136, 138, 141, 142, 148, 149,
            150, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 167, 168,
            169, 176, 180, 182, 183, 184, 185, 186, 187, 188, 195, 196, 197, 198, 199, 217, 218,
            226, 236, 237, 245, 248, 249, 250, 251, 255, 256, 264, 267, 270, 271, 272, 273, 274,
            275, 276, 277, 278, 279, 280, 281, 282, 283,
        ]);

        assert_eq!(
            HashSet::from_iter(
                StaticBoardAnalysis::new(
                    board.iter().map(|(_, t)| t),
                    board.size(),
                    board.tessellation(),
                    None
                )?
                .playable_area()
                .iter()
                .map(|p| p.idx(board.size()))
            ),
            expected_playable
        );

        let expected_walls: HashSet<usize> = HashSet::from_iter([
            0, 1, 2, 3, 4, 19, 23, 24, 25, 26, 27, 38, 42, 46, 57, 61, 65, 76, 77, 78, 79, 80, 84,
            85, 86, 97, 105, 106, 114, 115, 116, 118, 120, 121, 125, 128, 129, 130, 131, 132, 133,
            137, 139, 140, 143, 144, 145, 146, 147, 151, 152, 170, 171, 172, 173, 174, 175, 177,
            178, 179, 181, 189, 194, 200, 201, 202, 203, 204, 205, 206, 207, 208, 213, 214, 215,
            216, 219, 225, 227, 228, 229, 230, 231, 232, 233, 235, 238, 244, 246, 247, 252, 253,
            254, 257, 258, 259, 260, 261, 262, 263, 265, 266, 268, 269, 284, 285, 286, 287, 288,
            289, 290, 291, 292, 293, 294, 295, 296, 297, 298, 299, 300, 301, 302, 303,
        ]);
        assert_eq!(
            HashSet::from_iter(
                StaticBoardAnalysis::new(
                    board.iter().map(|(_, t)| t),
                    board.size(),
                    board.tessellation(),
                    None
                )?
                .significant_walls()
                .iter()
                .map(|p| p.idx(board.size()))
            ),
            expected_walls
        );

        Ok(())
    }

    #[test]
    fn it_calculates_hexoban_outer_cells() -> Result<(), BoardSyntaxError> {
        let src = indoc! {"-----------#-#-#---
                           ----------#-----#--
                           ---------#-$-.---#-
                           ----#-#-#---*---#--
                           ---#-#---$-.-$-#---
                           --#-@-.-*-.-.---#--
                           ---#---$---$-*-$-#-
                           ----#-#-#-#---.---#
                           -----------#-----#-
                           ------------#-#-#--"};

        let board = GameBoard::parsed(src, Tessellation::Hexoban)?;

        let expected: HashSet<usize> = HashSet::from_iter([
            0, 1, 2, 3, 4, 8, 9, 10, 11, 12, 17, 18, 19, 20, 21, 27, 28, 35, 36, 44, 53, 54, 63,
            72, 73, 74, 75, 76, 81, 82, 83, 84, 85, 89,
        ]);
        assert_eq!(
            HashSet::from_iter(
                StaticBoardAnalysis::new(
                    board.iter().map(|(_, t)| t),
                    board.size(),
                    board.tessellation(),
                    None
                )?
                .outer_area()
                .iter()
                .map(|p| p.idx(board.size()))
            ),
            expected
        );

        Ok(())
    }

    mod test_corners {
        use super::*;
        use crate::{MirrorAxis, Rotation};

        fn analyzed(board: &GameBoard) -> Result<StaticBoardAnalysis, BoardSyntaxError> {
            StaticBoardAnalysis::new(
                board.iter().map(|(_, tile)| tile),
                board.size(),
                board.tessellation(),
                None,
            )
        }

        /// Puts a pusher on `at`, surrounds it with every possible combination of walls and returns
        /// `(corners, combinations)` counts.
        fn count_corners(
            at: Point2D, tessellation: Tessellation,
        ) -> Result<(usize, u32), BoardSyntaxError> {
            let size = Size2D::new(7, 7);
            // `Trioban` reports each neighbor under two directions
            let neighbors: HashSet<Point2D> = at
                .neighbors(tessellation, size)
                .into_iter()
                .flatten()
                .map(|(_, pos)| pos)
                .collect();

            let combinations = 1_u32 << neighbors.len();
            let mut corners: usize = 0;

            for combination in 0..combinations {
                let mut tiles = vec![TileKind::Floor; size.size()];
                tiles[at.idx(size)] = TileKind::Pusher;
                for (bit, pos) in neighbors.iter().enumerate() {
                    if combination & (1_u32 << bit) != 0 {
                        tiles[pos.idx(size)] = TileKind::Wall;
                    }
                }

                let analysis =
                    StaticBoardAnalysis::new(tiles.into_iter(), size, tessellation, None)?;
                if analysis.corners().contains(at) {
                    corners += 1;
                }
            }

            Ok((corners, combinations))
        }

        /// Expected counts are worked out by hand. Two opposite neighbors can be walls in 4 ways
        /// and 3 of them block the axis, so `n` independent axes give `3^n` corners. `Trioban`
        /// triangle has 3 neighbors and any 2 of them are enough: 3 pairs and 1 triple.
        #[test]
        fn it_finds_corners_for_every_combination_of_walls() -> Result<(), BoardSyntaxError> {
            for (tessellation, at, expected) in [
                (Tessellation::Sokoban, (3_usize, 3_usize), (9, 16)),
                // even and odd rows are offset differently
                (Tessellation::Hexoban, (3, 2), (27, 64)),
                (Tessellation::Hexoban, (3, 3), (27, 64)),
                // triangle pointing down and up
                (Tessellation::Trioban, (3, 3), (4, 8)),
                (Tessellation::Trioban, (2, 3), (4, 8)),
                // octagon and square
                (Tessellation::Octoban, (3, 3), (81, 256)),
                (Tessellation::Octoban, (2, 3), (9, 16)),
            ] {
                assert_eq!(
                    count_corners(at.into(), tessellation)?,
                    expected,
                    "{tessellation:?} {at:?}"
                );
            }
            Ok(())
        }

        fn is_corner_with_walls_at(
            directions: &[Direction], tessellation: Tessellation,
        ) -> Result<bool, BoardSyntaxError> {
            let size = Size2D::new(7, 7);
            let at = Point2D::new(3, 3);
            let mut tiles = vec![TileKind::Floor; size.size()];
            tiles[at.idx(size)] = TileKind::Pusher;
            for direction in directions {
                if let Some(pos) = at.neighbor(tessellation, *direction, size) {
                    tiles[pos.idx(size)] = TileKind::Wall;
                }
            }
            Ok(StaticBoardAnalysis::new(tiles.into_iter(), size, tessellation, None)?
                .corners()
                .contains(at))
        }

        #[test]
        fn when_hexoban_walls_alternate_it_is_a_corner() -> Result<(), BoardSyntaxError> {
            for walls in [
                [Direction::Left, Direction::NorthEast, Direction::SouthEast],
                [Direction::Right, Direction::NorthWest, Direction::SouthWest],
            ] {
                assert!(is_corner_with_walls_at(&walls, Tessellation::Hexoban)?);
            }
            Ok(())
        }

        #[test]
        fn when_octoban_diagonal_is_open_it_is_not_a_corner() -> Result<(), BoardSyntaxError> {
            let mut walls = vec![Direction::Left, Direction::NorthWest, Direction::Up];
            assert!(!is_corner_with_walls_at(&walls, Tessellation::Octoban)?);

            walls.push(Direction::SouthWest);
            assert!(is_corner_with_walls_at(&walls, Tessellation::Octoban)?);
            Ok(())
        }

        #[test]
        fn board_edge_blocks_a_box() -> Result<(), BoardSyntaxError> {
            let size = Size2D::new(3, 3);
            let mut tiles = vec![TileKind::Floor; size.size()];
            tiles[4] = TileKind::Pusher;
            let corners =
                StaticBoardAnalysis::new(tiles.into_iter(), size, Tessellation::Sokoban, None)?
                    .corners();

            assert_eq!(
                Vec::from_iter(&corners),
                [(0_usize, 0_usize), (2, 0), (0, 2), (2, 2)].map(Point2D::from)
            );
            Ok(())
        }

        #[test]
        fn it_ignores_boxes_and_keeps_corners_with_goals() -> Result<(), BoardSyntaxError> {
            let board = GameBoard::parsed(
                indoc! {"
                    #####
                    #.$@#
                    #####"},
                Tessellation::Sokoban,
            )?;
            assert_eq!(
                Vec::from_iter(&analyzed(&board)?.corners()),
                [(1_usize, 1_usize), (3, 1)].map(Point2D::from)
            );
            Ok(())
        }

        #[test]
        fn when_there_is_no_pusher_there_are_no_corners() -> Result<(), BoardSyntaxError> {
            for text in ["", "###\n# #\n###"] {
                let board = GameBoard::parsed(text, Tessellation::Sokoban)?;
                assert!(analyzed(&board)?.corners().is_empty());
            }
            Ok(())
        }

        /// Marks all corners with goals. Goals move together with the board, so after a transform
        /// they have to match corners found from scratch.
        #[test]
        fn corners_follow_mirroring_and_rotation() -> Result<(), BoardSyntaxError> {
            let text = indoc! {"
                ##########
                #@  #    #
                #      # #
                #  #     #
                # ##  #  #
                #     ## #
                #  #     #
                ##########"};

            // `Hexoban` text uses two characters per tile, so build all boards from tiles
            let source = GameBoard::parsed(text, Tessellation::Sokoban)?;
            let tiles = Vec::from_iter(source.iter().map(|(_, tile)| tile));

            for tessellation in Tessellation::ALL {
                let mut board = GameBoard::parsed_from_tiles(
                    &tiles,
                    source.width(),
                    source.height(),
                    tessellation,
                )?;
                let corners = analyzed(&board)?.corners();
                assert!(!corners.is_empty(), "{tessellation:?}");
                for pos in &corners {
                    let at = (pos.x, pos.y);
                    board[at] = if board[at] == TileKind::Pusher {
                        TileKind::PusherOnGoal
                    } else {
                        TileKind::Goal
                    };
                }

                let mut mirrored = board.clone();
                mirrored.mirror(MirrorAxis::Horizontal);
                let mut flipped = board.clone();
                flipped.mirror(MirrorAxis::Vertical);
                let mut rotated = board.clone();
                rotated.rotate(Rotation::Clockwise);

                for transformed in [mirrored, flipped, rotated] {
                    let analysis = analyzed(&transformed)?;
                    assert_eq!(
                        &analysis.corners(),
                        analysis.goals_positions(),
                        "{tessellation:?}\n{}",
                        transformed.printed(true)
                    );
                }
            }
            Ok(())
        }
    }

    mod test_significant_walls {
        use super::*;

        fn analyzed(
            tiles: Vec<TileKind>, size: Size2D, tessellation: Tessellation,
        ) -> Result<StaticBoardAnalysis, BoardSyntaxError> {
            StaticBoardAnalysis::new(tiles.into_iter(), size, tessellation, None)
        }

        /// One playable position with walls everywhere else, so significant walls are exactly the
        /// positions that touch it.
        #[test]
        fn it_finds_everything_that_touches_a_single_position() -> Result<(), BoardSyntaxError> {
            let size = Size2D::new(7, 7);

            for (tessellation, at, expected) in [
                (Tessellation::Sokoban, (3_usize, 3_usize), 8_usize),
                (Tessellation::Hexoban, (3, 2), 6),
                (Tessellation::Hexoban, (3, 3), 6),
                // triangle pointing down and up
                (Tessellation::Trioban, (3, 3), 12),
                (Tessellation::Trioban, (2, 3), 12),
                // octagon and square
                (Tessellation::Octoban, (3, 3), 8),
                (Tessellation::Octoban, (2, 3), 4),
            ] {
                let mut tiles = vec![TileKind::Wall; size.size()];
                tiles[Point2D::from(at).idx(size)] = TileKind::Pusher;
                assert_eq!(
                    analyzed(tiles, size, tessellation)?
                        .significant_walls()
                        .len(),
                    expected,
                    "{tessellation:?} {at:?}"
                );
            }
            Ok(())
        }

        #[test]
        fn trioban_includes_triangles_that_share_only_a_vertex() -> Result<(), BoardSyntaxError> {
            let size = Size2D::new(7, 7);
            let mut tiles = vec![TileKind::Wall; size.size()];
            tiles[Point2D::new(3, 3).idx(size)] = TileKind::Pusher;
            let walls = analyzed(tiles, size, Tessellation::Trioban)?.significant_walls();

            // (3, 3) points down. These are straight across its left, right and bottom vertex.
            for pos in [(1_usize, 2_usize), (5, 2), (3, 4)] {
                assert!(walls.contains(pos.into()), "{pos:?}");
            }
            Ok(())
        }

        #[test]
        fn touching_is_symmetric() {
            let size = Size2D::new(6, 6);
            for tessellation in Tessellation::ALL {
                for from in (0..size.size()).map(|idx| Point2D::new_from_idx(idx, &size)) {
                    for to in from.touching(tessellation, size) {
                        assert_ne!(from, to);
                        assert!(
                            to.touching(tessellation, size).any(|pos| pos == from),
                            "{tessellation:?} {from} touches {to}, but not the other way around"
                        );
                    }
                }
            }
        }

        #[test]
        fn it_detects_a_missing_corner_wall() -> Result<(), BoardSyntaxError> {
            let board = GameBoard::parsed(
                indoc! {"
                    -###
                    #@-#
                    ####"},
                Tessellation::Sokoban,
            )?;
            let walls = analyzed(
                board.iter().map(|(_, tile)| tile).collect(),
                board.size(),
                board.tessellation(),
            )?
            .significant_walls();
            assert!(walls.contains(Point2D::new(0, 0)));
            Ok(())
        }

        /// (6, 5) shares edges with two significant walls and a vertex with floor at (5, 4), but no
        /// pusher can reach that floor.
        #[test]
        fn walls_next_to_unreachable_floor_are_not_significant() -> Result<(), BoardSyntaxError> {
            let board = GameBoard::parsed(
                indoc! {"
                    ########
                    ##-#-#-#
                    #--#---#
                    #-#@-#-#
                    ##--#-##
                    ###--#-#
                    ########"},
                Tessellation::Sokoban,
            )?;
            let analysis = analyzed(
                board.iter().map(|(_, tile)| tile).collect(),
                board.size(),
                board.tessellation(),
            )?;
            let playable = analysis.playable_area();
            let walls = analysis.significant_walls();

            assert!(!playable.contains(Point2D::new(5, 4)));
            assert!(!walls.contains(Point2D::new(6, 5)));
            Ok(())
        }
    }

    mod test_areas {
        use super::*;
        use crate::{MirrorAxis, Rotation};

        fn analyzed(
            text: &str, tessellation: Tessellation,
        ) -> Result<StaticBoardAnalysis, BoardSyntaxError> {
            // `Hexoban` text uses two characters per tile, so build all boards from tiles
            let source = GameBoard::parsed(text, Tessellation::Sokoban)?;
            StaticBoardAnalysis::new(
                source.iter().map(|(_, tile)| tile),
                source.size(),
                tessellation,
                None,
            )
        }

        const BLOCKS: &str = indoc! {"
            ###############
            #@  #         #
            #   #  #####  #
            #      #   #  #
            #  ### # # #  #
            #  ### #   #  #
            #  ### #####  #
            #             #
            ###############"};

        const THICK_OUTLINE: &str = indoc! {"
            ########
            ########
            ##@   ##
            ##    ##
            ##    ##
            ########
            ########"};

        const OPEN: &str = indoc! {"
            #   #
            # @ #
            #####"};

        #[test]
        fn enclosed_area_has_walls_and_floors() -> Result<(), BoardSyntaxError> {
            let analysis = analyzed(BLOCKS, Tessellation::Sokoban)?;
            let enclosed = analysis.enclosed_area();

            // middle of the solid block, and everything inside of the hollow one
            let mut expected = BoardArea::new(analysis.size());
            expected.add_point(Point2D::new(4, 5));
            for y in 3..=5 {
                for x in 8..=10 {
                    expected.add_point(Point2D::new(x, y));
                }
            }

            assert_eq!(enclosed, expected);
            assert!(analysis.walls_positions().contains(Point2D::new(9, 4)));
            assert!(!analysis.walls_positions().contains(Point2D::new(8, 3)));
            assert!(analysis.outer_area().is_empty());
            assert!(enclosed.is_disjoint(&analysis.playable_area()));
            Ok(())
        }

        #[test]
        fn walls_behind_the_outline_are_outer_area() -> Result<(), BoardSyntaxError> {
            let analysis = analyzed(THICK_OUTLINE, Tessellation::Sokoban)?;
            assert_eq!(analysis.outer_area().len(), 26);
            assert!(analysis.enclosed_area().is_empty());
            Ok(())
        }

        #[test]
        fn walls_that_stick_into_the_board_are_inner() -> Result<(), BoardSyntaxError> {
            let analysis = analyzed(BLOCKS, Tessellation::Sokoban)?;
            let inner = analysis.inner_walls();

            // connected to the top outer wall, which itself stays outer
            assert!(inner.contains(Point2D::new(4, 1)));
            assert!(inner.contains(Point2D::new(4, 2)));
            assert!(analysis.outer_walls().contains(Point2D::new(4, 0)));

            // 2 of those, 8 around the solid block and 16 around the hollow one
            assert_eq!(inner.len(), 26);
            assert_eq!(analysis.outer_walls().len(), 44);
            Ok(())
        }

        #[test]
        fn when_outline_is_thick_walls_facing_the_outside_are_outer() -> Result<(), BoardSyntaxError>
        {
            let analysis = analyzed(THICK_OUTLINE, Tessellation::Sokoban)?;
            assert_eq!(analysis.outer_walls(), analysis.significant_walls());
            assert!(analysis.inner_walls().is_empty());
            Ok(())
        }

        #[test]
        fn every_position_belongs_to_exactly_one_area() -> Result<(), BoardSyntaxError> {
            for tessellation in Tessellation::ALL {
                for text in [BLOCKS, THICK_OUTLINE, OPEN, "", "###\n# #\n###"] {
                    let analysis = analyzed(text, tessellation)?;
                    let areas = [
                        analysis.playable_area(),
                        analysis.outer_walls(),
                        analysis.inner_walls(),
                        analysis.outer_area(),
                        analysis.enclosed_area(),
                    ];
                    for pos in analysis.positions() {
                        assert_eq!(
                            areas.iter().filter(|area| area.contains(pos)).count(),
                            1,
                            "{tessellation:?} {pos}\n{text}"
                        );
                    }
                }
            }
            Ok(())
        }

        /// Marks walls of an area with goals on an otherwise empty board of the same size. That
        /// board transforms the same way, so its goals have to match the area found from scratch.
        ///
        /// Compares only positions that hold walls. Transforms can add floors around the board, and
        /// some of those are then detected as missing walls.
        #[test]
        fn walls_follow_mirroring_and_rotation() -> Result<(), BoardSyntaxError> {
            let source = GameBoard::parsed(BLOCKS, Tessellation::Sokoban)?;
            let tiles = Vec::from_iter(source.iter().map(|(_, tile)| tile));
            let size = source.size();
            let transforms: [fn(&mut GameBoard); 3] = [
                |board| board.mirror(MirrorAxis::Horizontal),
                |board| board.mirror(MirrorAxis::Vertical),
                |board| board.rotate(Rotation::Clockwise),
            ];
            let areas: [fn(&StaticBoardAnalysis) -> Option<BoardArea>; 3] = [
                |a| a.outer_walls().intersection(a.walls_positions()),
                |a| a.inner_walls().intersection(a.walls_positions()),
                |a| a.enclosed_area().intersection(a.walls_positions()),
            ];

            for tessellation in Tessellation::ALL {
                for area in areas {
                    let analysis =
                        StaticBoardAnalysis::new(tiles.iter().copied(), size, tessellation, None)?;
                    let mut marks = vec![TileKind::Floor; size.size()];
                    for pos in area(&analysis).into_iter().flatten() {
                        marks[pos.idx(size)] = TileKind::Goal;
                    }

                    for transform in transforms {
                        let mut board = GameBoard::parsed_from_tiles(
                            &tiles,
                            size.width,
                            size.height,
                            tessellation,
                        )?;
                        let mut marked = GameBoard::parsed_from_tiles(
                            &marks,
                            size.width,
                            size.height,
                            tessellation,
                        )?;
                        transform(&mut board);
                        transform(&mut marked);

                        let found = StaticBoardAnalysis::new(
                            board.iter().map(|(_, tile)| tile),
                            board.size(),
                            tessellation,
                            None,
                        )?;
                        let expected = BoardArea::from_points(
                            marked.size(),
                            marked
                                .iter()
                                .filter(|(_, tile)| tile.has_goal())
                                .map(|((x, y), _)| Point2D::new(x, y)),
                        );
                        assert_eq!(area(&found), Some(expected), "{tessellation:?}");
                    }
                }
            }
            Ok(())
        }

        #[test]
        fn when_one_dimension_is_zero_all_areas_are_empty() -> Result<(), BoardSyntaxError> {
            for size in [Size2D::new(3, 0), Size2D::new(0, 3)] {
                let analysis = StaticBoardAnalysis::new(
                    std::iter::empty(),
                    size,
                    Tessellation::Sokoban,
                    None,
                )?;
                assert!(analysis.outer_area().is_empty());
                assert!(analysis.enclosed_area().is_empty());
            }
            Ok(())
        }
    }

    #[test]
    fn when_number_of_tiles_does_not_match_size_it_errors() {
        let size = Size2D::new(3, 3);
        for count in [0_usize, 8, 10] {
            let result = StaticBoardAnalysis::new(
                std::iter::repeat_n(TileKind::Floor, count),
                size,
                Tessellation::Sokoban,
                None,
            );
            assert!(
                result.is_err_and(|e| {
                    matches!(
                        e.kind(),
                        BoardSyntaxErrorKind::InputSizeNotMatchedByDeclaredSize { input, .. }
                            if *input == count
                    )
                }),
                "{count}"
            );
        }
    }
}
