use crate::Direction;

/// Single step of a pusher.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Step {
    Move(Direction),
    PushOrPull(Direction),
    Jump(Direction),
    PusherChange(Direction),
}

impl Step {
    /// Direction of this step.
    ///
    /// Consecutive [`PusherChange`](Self::PusherChange) steps are a path from the active pusher to
    /// the next one. No pusher moves along it.
    pub fn direction(&self) -> Direction {
        match *self {
            Step::Move(direction)
            | Step::PushOrPull(direction)
            | Step::PusherChange(direction)
            | Step::Jump(direction) => direction,
        }
    }
}
