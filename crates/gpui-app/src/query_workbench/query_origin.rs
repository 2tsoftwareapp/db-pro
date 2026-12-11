//! Maps provider error positions back to the editor buffer.

use std::ops::Range;

/// The SQL text sent for execution and where it starts in the editor buffer.
#[derive(Debug, Clone)]
pub(super) struct QueryOrigin {
    pub(super) sql: String,
    start_line: usize,
    start_column: usize,
}

impl QueryOrigin {
    /// `range` is a byte range of `buffer`. Surrounding whitespace is trimmed so
    /// positions count from the first executed character.
    pub(super) fn from_buffer(buffer: &str, range: Range<usize>) -> Self {
        let text = &buffer[range.clone()];
        let start = range.start + (text.len() - text.trim_start().len());
        let before = &buffer[..start];
        Self {
            sql: text.trim().to_owned(),
            start_line: before.matches('\n').count(),
            start_column: last_line_chars(before),
        }
    }

    /// 1-based editor line and column of a 1-based character `position` within `sql`.
    /// Parameter rewriting (`:name` → `$1`) can shift positions after the first placeholder.
    pub(super) fn line_column(&self, position: usize) -> Option<(usize, usize)> {
        let index = position.checked_sub(1)?;
        let byte = self.sql.char_indices().nth(index).map_or(self.sql.len(), |(byte, _)| byte);
        let before = &self.sql[..byte];
        let lines = before.matches('\n').count();
        let column = last_line_chars(before) + if lines == 0 { self.start_column } else { 0 };
        Some((self.start_line + lines + 1, column + 1))
    }
}

fn last_line_chars(text: &str) -> usize {
    text.rsplit('\n').next().map_or(0, |line| line.chars().count())
}

#[cfg(test)]
#[path = "tests/query_origin_tests.rs"]
mod tests;
