pub(crate) fn is_blank(line: &str) -> bool { line.chars().all(|c| c.is_whitespace()) }

#[inline(always)]
pub(crate) fn index_x(position: usize, width: usize) -> usize { position % width }

#[inline(always)]
pub(crate) fn index_y(position: usize, width: usize) -> usize { position / width }

pub(crate) fn index_1d(x: usize, y: usize, width: usize) -> Option<usize> {
    // y * width + x
    y.checked_mul(width)?.checked_add(x)
}
