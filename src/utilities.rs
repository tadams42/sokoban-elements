pub(crate) fn is_blank(line: &str) -> bool { line.chars().all(|c| c.is_whitespace()) }
