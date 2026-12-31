//! The last failed statement: what the engine said, where, and how to repair it.

use std::{ops::Range, time::Duration};

use db_pro_core::domain::{
    connection::DriverType,
    sql_error_fix::{suggest_error_fix, KnownSqlNames, SqlErrorReport, SqlFixSource},
    sql_syntax::{tokenize_sql, SqlSyntaxDialect, SqlTokenKind},
};

use gpui_kit::component::input::{Rope, RopeExt};

use super::{query_origin::QueryOrigin, statement_sections::executed_statements};

/// Error fields shared by the single-statement and the script events.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ReportedError {
    pub(super) code: String,
    pub(super) message: String,
    pub(super) position: Option<usize>,
    pub(super) sqlstate: Option<String>,
    pub(super) hint: Option<String>,
}

/// One replacement in the editor, valid only for the text that produced the error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EditorFix {
    pub(super) range: Range<usize>,
    pub(super) replacement: String,
    pub(super) source: SqlFixSource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StatementFailure {
    /// `§n` of the statement, when all of it was executed.
    pub(super) section: Option<usize>,
    pub(super) error: ReportedError,
    pub(super) sql: String,
    /// One-based editor line and column.
    pub(super) location: Option<(usize, usize)>,
    pub(super) elapsed: Duration,
    pub(super) fix: Option<EditorFix>,
    /// Absolute UTF-8 bytes, independent of whether a safe replacement exists.
    pub(super) diagnostic: Option<Range<usize>>,
    /// Editor text version the location and the fix belong to.
    pub(super) text_version: u64,
}

pub(super) struct FailureContext<'a> {
    pub(super) driver: DriverType,
    pub(super) origin: &'a QueryOrigin,
    pub(super) statement_index: usize,
    /// Text the engine received; parameters may have been rewritten in it.
    pub(super) executed_sql: &'a str,
    pub(super) elapsed: Duration,
    pub(super) text_version: u64,
}

impl StatementFailure {
    pub(super) fn new(context: &FailureContext<'_>, error: ReportedError, known: &KnownSqlNames) -> Self {
        let origin = context.origin;
        let (offset, sql) = if origin.is_script {
            executed_statements(&origin.sql, context.driver)
                .into_iter()
                .nth(context.statement_index)
                .unwrap_or_default()
        } else {
            (0, origin.sql.clone())
        };
        let location = error
            .position
            .and_then(|position| origin.line_column_in_statement(&sql, offset, position));
        // A rewritten parameter shifts every later position, so the server's
        // offset no longer points at the same name in the editor.
        let unchanged =
            context.executed_sql == origin.sql && origin.sql.get(offset..).is_some_and(|tail| tail.starts_with(&sql));
        let base = origin.start + offset;
        let diagnostic = unchanged
            .then(|| diagnostic_bytes(&sql, context.driver, &error))
            .flatten()
            .map(|range| base + range.start..base + range.end);
        let fix = unchanged
            .then(|| {
                suggest_error_fix(
                    &SqlErrorReport {
                        statement: &sql,
                        driver: context.driver,
                        position: error.position,
                        message: &error.message,
                        hint: error.hint.as_deref(),
                    },
                    known,
                )
            })
            .flatten()
            .map(|fix| EditorFix {
                range: base + fix.range.start..base + fix.range.end,
                replacement: fix.replacement,
                source: fix.source,
            });
        Self {
            section: origin
                .targets
                .get(context.statement_index)
                .map(|section| section.number),
            error,
            sql,
            location,
            elapsed: context.elapsed,
            fix,
            diagnostic,
            text_version: context.text_version,
        }
    }

    /// First line of the engine's message, without the category DB Pro adds.
    pub(super) fn title(&self) -> &str {
        let message = server_message(&self.error.message);
        message.lines().next().unwrap_or(message)
    }

    /// Everything after the first line, such as `DETAIL:` and `CONTEXT:`.
    pub(super) fn details(&self) -> Option<&str> {
        self.error
            .message
            .split_once('\n')
            .map(|(_, rest)| rest.trim())
            .filter(|rest| !rest.is_empty())
    }

    /// `SQLSTATE 42703 · Ln 3, Col 44`, with the app's code for engines without SQLSTATE.
    pub(super) fn reference(&self) -> String {
        let code = match &self.error.sqlstate {
            Some(sqlstate) => format!("SQLSTATE {sqlstate}"),
            None => self.error.code.clone(),
        };
        match self.location {
            Some((line, column)) => format!("{code} · Ln {line}, Col {column}"),
            None => code,
        }
    }

    pub(super) fn copy_text(&self) -> String {
        let mut text = format!("{} ({})", self.title(), self.reference());
        if let Some(details) = self.details() {
            text.push_str(&format!("\n{details}"));
        }
        if let Some(hint) = &self.error.hint {
            text.push_str(&format!("\nHINT: {hint}"));
        }
        text
    }

    pub(super) fn ai_prompt(&self, driver_name: &str) -> String {
        format!(
            "Fix this {driver_name} statement. Reply with the corrected statement and one sentence on what was wrong.\n\n```sql\n{}\n```\n\nError: {}",
            self.sql,
            self.copy_text()
        )
    }
}

/// Execution and provider errors can each wrap the same server message.
pub(super) fn server_message(mut message: &str) -> &str {
    while let Some(rest) = message
        .strip_prefix("query failed: ")
        .or_else(|| message.strip_prefix("query syntax error: "))
        .or_else(|| message.strip_prefix("QUERY_FAILED: "))
    {
        message = rest;
    }
    message
}

/// GPUI's DiagnosticSet uses RopeExt positions (Unicode scalars, including for emoji).
pub(super) fn editor_diagnostic_range(text: &Rope, bytes: Range<usize>) -> lsp_types::Range {
    lsp_types::Range::new(text.offset_to_position(bytes.start), text.offset_to_position(bytes.end))
}

fn reported_name(message: &str) -> Option<&str> {
    let line = message.lines().next()?;
    for prefix in ["no such table: ", "no such column: "] {
        if let Some((_, name)) = line.split_once(prefix) {
            return Some(name.trim());
        }
    }
    if let Some((_, rest)) = line.split_once("Unknown column '") {
        return rest.split_once('\'').map(|(name, _)| name);
    }
    if let Some((_, rest)) = line.split_once("Table '") {
        return rest.strip_suffix("' doesn't exist");
    }
    let before = line.strip_suffix(" does not exist")?;
    ["column ", "relation "]
        .into_iter()
        .find_map(|prefix| before.split_once(prefix).map(|(_, name)| name))
}

fn diagnostic_bytes(sql: &str, driver: DriverType, error: &ReportedError) -> Option<Range<usize>> {
    let position = match error.position {
        Some(pos) => Some(sql.char_indices().nth(pos.checked_sub(1)?)?.0),
        None => None,
    };
    let Some(path) = reported_name(&error.message) else {
        if matches!(error.sqlstate.as_deref(), Some("42703" | "42P01")) {
            return None;
        }
        // Preserve the single-character diagnostic for other positioned server errors.
        let start = position?;
        return Some(start..start + sql[start..].chars().next()?.len_utf8());
    };
    let unquote = |part: &str| part.trim_matches(['"', '`', '[', ']']).to_ascii_lowercase();
    let expected: Vec<_> = path.split('.').map(unquote).collect();
    let mut parts = Vec::new();
    let mut found = None;
    let mut path_start = 0;
    let mut after_dot = false;
    for token in tokenize_sql(sql, SqlSyntaxDialect::from_driver(driver)) {
        let (start, end) = token.range;
        let word = &sql[start..end];
        match token.kind {
            SqlTokenKind::Comment | SqlTokenKind::Whitespace => continue,
            SqlTokenKind::Identifier | SqlTokenKind::Keyword | SqlTokenKind::Type | SqlTokenKind::Function => {
                if !after_dot {
                    path_start = start;
                    parts.clear();
                }
                after_dot = false;
                parts.push(unquote(word));
                if !parts.ends_with(&expected) || position.is_some_and(|byte| !(path_start..end).contains(&byte)) {
                    continue;
                }
                if found.replace(start..end).is_some() {
                    return None;
                }
            }
            _ => after_dot = word == ".",
        }
    }
    found
}

/// Prompt behind a section's Logic button.
pub(super) fn explain_logic_prompt(driver_name: &str, sql: &str) -> String {
    format!(
        "Explain what this {driver_name} statement does, step by step: sources, joins, filters, grouping and ordering. Point out anything that could give a wrong result. Do not run it.\n\n```sql\n{sql}\n```"
    )
}

#[cfg(test)]
#[path = "tests/query_failure_tests.rs"]
mod tests;
