//! Maps provider error positions back to the editor buffer.

use std::ops::Range;

use super::statement_sections::{sections_in, StatementSection};

/// The SQL text sent for execution and where it starts in the editor buffer.
#[derive(Debug, Clone)]
pub(super) struct QueryOrigin {
    pub(super) sql: String,
    pub(super) is_script: bool,
    /// Byte offset of `sql` in the editor buffer.
    pub(super) start: usize,
    /// Whole statements of the editor inside `sql`, in execution order.
    pub(super) targets: Vec<StatementSection>,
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
            is_script: false,
            start,
            targets: Vec::new(),
            start_line: before.matches('\n').count(),
            start_column: last_line_chars(before),
        }
    }

    /// Remember which editor sections this text covers.
    pub(super) fn with_targets(mut self, sections: &[StatementSection]) -> Self {
        // The buffer keeps the separator that `sql` may leave out.
        self.targets = sections_in(sections, &(self.start..self.start + self.sql.len()));
        self
    }

    #[allow(clippy::wrong_self_convention)]
    pub(super) fn as_script(mut self) -> Self {
        self.is_script = true;
        self
    }

    /// 1-based editor line and column of a 1-based character `position` within `sql`.
    /// Parameter rewriting (`:name` → `$1`) can shift positions after the first placeholder.
    pub(super) fn line_column(&self, position: usize) -> Option<(usize, usize)> {
        let index = position.checked_sub(1)?;
        let byte = self
            .sql
            .char_indices()
            .nth(index)
            .map_or(self.sql.len(), |(byte, _)| byte);
        let before = &self.sql[..byte];
        let lines = before.matches('\n').count();
        let column = last_line_chars(before) + if lines == 0 { self.start_column } else { 0 };
        Some((self.start_line + lines + 1, column + 1))
    }

    pub(super) fn line_column_in_statement(
        &self,
        statement: &str,
        byte_offset: usize,
        position: usize,
    ) -> Option<(usize, usize)> {
        let index = position.checked_sub(1)?;
        let byte = statement
            .char_indices()
            .nth(index)
            .map_or(statement.len(), |(byte, _)| byte);
        let script_prefix = self.sql.get(..byte_offset)?;
        let statement_prefix = statement.get(..byte)?;
        let prefix_lines = script_prefix.matches('\n').count();
        let base_line = self.start_line + prefix_lines;
        let base_column = if prefix_lines == 0 {
            self.start_column + last_line_chars(script_prefix)
        } else {
            last_line_chars(script_prefix)
        };
        let local_lines = statement_prefix.matches('\n').count();
        let column = if local_lines == 0 {
            base_column + last_line_chars(statement_prefix)
        } else {
            last_line_chars(statement_prefix)
        };
        Some((base_line + local_lines + 1, column + 1))
    }
}

fn last_line_chars(text: &str) -> usize {
    text.rsplit('\n').next().map_or(0, |line| line.chars().count())
}

#[cfg(test)]
#[path = "tests/query_origin_tests.rs"]
mod tests;
