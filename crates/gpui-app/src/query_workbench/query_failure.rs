//! The last failed statement: what the engine said, where, and how to repair it.

use std::{ops::Range, time::Duration};

use db_pro_core::domain::{
    connection::DriverType,
    sql_error_fix::{suggest_error_fix, KnownSqlNames, SqlErrorReport, SqlFixSource},
};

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
        let fix = (context.executed_sql == origin.sql)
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
            .map(|fix| {
                let base = origin.start + offset;
                EditorFix {
                    range: base + fix.range.start..base + fix.range.end,
                    replacement: fix.replacement,
                    source: fix.source,
                }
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
            text_version: context.text_version,
        }
    }

    /// First line of the engine's message, without the category DB Pro adds.
    pub(super) fn title(&self) -> &str {
        let message = self
            .error
            .message
            .strip_prefix("query syntax error: ")
            .or_else(|| self.error.message.strip_prefix("query failed: "))
            .unwrap_or(&self.error.message);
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

/// Prompt behind a section's Logic button.
pub(super) fn explain_logic_prompt(driver_name: &str, sql: &str) -> String {
    format!(
        "Explain what this {driver_name} statement does, step by step: sources, joins, filters, grouping and ordering. Point out anything that could give a wrong result. Do not run it.\n\n```sql\n{sql}\n```"
    )
}

#[cfg(test)]
#[path = "tests/query_failure_tests.rs"]
mod tests;
