//! Global constants and constraints.

pub const MAX_BOXES_COUNT: u16 = 5000;
pub const MAX_PUSHERS_COUNT: u16 = 100;

pub const MAX_BOARD_WIDTH: u16 = 4096;
pub const MAX_BOARD_HEIGHT: u16 = MAX_BOARD_WIDTH;

#[allow(clippy::as_conversions)]
pub const MAX_BOARD_SIZE: usize = (MAX_BOARD_WIDTH as usize) * (MAX_BOARD_HEIGHT as usize);

const _: () = assert!(
    (MAX_BOARD_SIZE.ilog2() + 1_u32) <= usize::BITS,
    "sokoban-files can't compile if MAX_BOARD_SIZE can't fit into usize!"
);
