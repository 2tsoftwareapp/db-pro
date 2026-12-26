//! History entries prepared for the table, search and inspector.

use std::{ops::Range, time::Duration};

use chrono::{DateTime, Local, NaiveDate};
use db_pro_core::domain::{
    connection::DriverType,
    history::QuerySource,
    sql_syntax::{tokenize_sql, SqlSyntaxDialect, SqlTokenKind},
};
use db_pro_protocol::{UiQueryHistoryEntry, UiQueryHistoryStatus};

use super::super::statement_sections::{format_elapsed, statement_sections};

/// Longest SQL the table shows of one entry; the column cuts it to its own width.
const CONCISE_CHARS: usize = 240;
/// Start of a script that the one-line form is built from.
const CONCISE_SOURCE_BYTES: usize = 4_096;

#[derive(Debug, Clone)]
pub(super) struct HistoryRow {
    pub(super) entry: UiQueryHistoryEntry,
    pub(super) started_at: Option<DateTime<Local>>,
    pub(super) concise: String,
    /// Lowercase text the search box looks in.
    haystack: String,
}

impl HistoryRow {
    pub(super) fn new(entry: UiQueryHistoryEntry, driver: &str) -> Self {
        let started_at = DateTime::parse_from_rfc3339(&entry.started_at)
            .ok()
            .map(|at| at.with_timezone(&Local));
        let haystack = [
            entry.sql.as_str(),
            &outcome_label(&entry),
            entry.error_summary.as_deref().unwrap_or_default(),
            source_label(entry.source),
        ]
        .join("\n")
        .to_lowercase();
        Self {
            concise: concise_sql(&entry.sql, driver),
            started_at,
            haystack,
            entry,
        }
    }
}

/// Positions of the rows that contain every word of `search`.
pub(super) fn matching_rows(rows: &[HistoryRow], search: &str) -> Vec<usize> {
    let search = search.to_lowercase();
    let words: Vec<_> = search.split_whitespace().collect();
    rows.iter()
        .enumerate()
        .filter(|(_, row)| words.iter().all(|word| row.haystack.contains(word)))
        .map(|(index, _)| index)
        .collect()
}

pub(super) fn outcome_label(entry: &UiQueryHistoryEntry) -> String {
    match entry.status {
        UiQueryHistoryStatus::Success => {
            let rows = entry.row_count.unwrap_or_default();
            format!("Succeeded · {rows} {}", if rows == 1 { "row" } else { "rows" })
        }
        UiQueryHistoryStatus::Failed => match &entry.error_code {
            Some(code) => format!("Error · {code}"),
            None => "Error".to_owned(),
        },
        UiQueryHistoryStatus::Cancelled => "Cancelled".to_owned(),
    }
}

pub(super) fn source_label(source: Option<QuerySource>) -> &'static str {
    match source {
        Some(QuerySource::Editor) => "User-run · Editor",
        Some(QuerySource::DataTools) => "User-run · Data Tools",
        Some(QuerySource::SavedTask) => "User-run · Saved task",
        Some(QuerySource::Agent) => "AI agent",
        Some(QuerySource::App) => "DB Pro",
        None => "Not recorded",
    }
}

/// `19:42:18` today, `12-21 19:42` this year, else the date alone.
pub(super) fn time_label(at: DateTime<Local>, today: NaiveDate) -> String {
    use chrono::Datelike as _;
    let date = at.date_naive();
    let format = if date == today {
        "%H:%M:%S"
    } else if date.year() == today.year() {
        "%m-%d %H:%M"
    } else {
        "%Y-%m-%d"
    };
    at.format(format).to_string()
}

pub(super) fn duration_label(entry: &UiQueryHistoryEntry) -> String {
    format_elapsed(Duration::from_millis(entry.duration_ms))
}

pub(super) fn count_label(shown: usize, loaded: usize, limit: usize) -> String {
    let noun = if loaded == 1 { "query" } else { "queries" };
    let total = if loaded >= limit {
        format!("latest {loaded}")
    } else {
        loaded.to_string()
    };
    if shown == loaded {
        format!("{total} user-run {noun}")
    } else {
        format!("{shown} of {total} user-run {noun}")
    }
}

/// The statement on one line, without comments; text inside quotes keeps its own spacing.
pub(super) fn concise_sql(sql: &str, driver: &str) -> String {
    let source = prefix(sql, CONCISE_SOURCE_BYTES);
    let mut line = String::new();
    for token in tokenize_sql(source, SqlSyntaxDialect::from_driver_name(driver)) {
        if matches!(token.kind, SqlTokenKind::Whitespace | SqlTokenKind::Comment) {
            if !line.is_empty() && !line.ends_with(' ') {
                line.push(' ');
            }
        } else {
            let text = &source[token.range.0..token.range.1];
            line.extend(text.chars().map(|c| if c.is_control() { ' ' } else { c }));
        }
    }
    let line = line.trim_end();
    // A script that is only comments, or starts with a very long one, still needs a name.
    let line = if line.is_empty() {
        source.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        line.to_owned()
    };
    match line.char_indices().nth(CONCISE_CHARS) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None if source.len() < sql.len() => format!("{line} …"),
        None => line,
    }
}

/// At most `max_bytes` of `text`, cut between characters.
pub(super) fn prefix(text: &str, max_bytes: usize) -> &str {
    let mut end = max_bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Whether secrets were replaced before the statement was saved, so it cannot run as it is.
pub(super) fn has_masked_secret(sql: &str) -> bool {
    sql.contains("***")
}

/// `buffer` with `sql` added after the statement at `cursor`, and the range to select.
///
/// The new text never lands inside a statement, and separators are added where the
/// neighbours would otherwise run together.
pub(super) fn insert_statement(
    buffer: &str,
    cursor: usize,
    sql: &str,
    driver: Option<DriverType>,
) -> (String, Range<usize>) {
    let sql = sql.trim();
    if buffer.trim().is_empty() {
        return (sql.to_owned(), 0..sql.len());
    }
    let sections = statement_sections(buffer, driver);
    let previous = sections.iter().rev().find(|section| section.range.start <= cursor);
    let (at, separator) = match previous {
        Some(section) => match end_after_separator(buffer, section.range.end, driver) {
            Some(end) => (end, ""),
            None => (section.range.end, separator_after(section.text())),
        },
        None if sections.is_empty() => (buffer.len(), ""),
        None => (0, ""),
    };
    let (before, after) = buffer.split_at(at);
    let gap = if before.is_empty() { "" } else { "\n\n" };
    let mut text = [before, separator, gap].concat();
    let start = text.len();
    text.push_str(sql);
    let end = text.len();
    if !after.trim().is_empty() {
        if !sql.ends_with(';') {
            text.push_str(separator_after(sql));
        }
        if !after.starts_with('\n') {
            text.push_str("\n\n");
        }
    }
    text.push_str(after);
    (text, start..end)
}

/// End of the separator that follows a statement, with the comment that shares its line.
fn end_after_separator(buffer: &str, statement_end: usize, driver: Option<DriverType>) -> Option<usize> {
    let rest = &buffer[statement_end..];
    let gap = rest.len() - rest.trim_start().len();
    let has_separator =
        rest[gap..].starts_with(';') || (driver == Some(DriverType::Oracle) && rest[gap..].starts_with('/'));
    if !has_separator {
        return None;
    }
    let end = statement_end + gap + 1;
    let line = buffer[end..].split('\n').next().unwrap_or_default();
    Some(if line.trim_start().starts_with("--") {
        end + line.len()
    } else {
        end
    })
}

/// A separator on the same line would disappear in a trailing line comment.
fn separator_after(statement: &str) -> &'static str {
    let last_line = statement.lines().next_back().unwrap_or_default();
    if last_line.contains("--") || last_line.contains('#') {
        "\n;"
    } else {
        ";"
    }
}

#[cfg(test)]
#[path = "tests/model_tests.rs"]
mod tests;
