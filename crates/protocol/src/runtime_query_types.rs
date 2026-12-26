//! Query/result-facing UI runtime models.

use crate::{UiRowCondition, UiTableDataSort};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiColumn {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
}

/// SQL context sent with a prediction request. Kept in the neutral protocol
/// crate so each UI framework can issue the same runtime command.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSqlContext {
    pub sql_before_cursor: String,
    pub sql_after_cursor: String,
    pub current_statement: String,
    pub active_schema: String,
    pub dialect: String,
    pub referenced_tables: Vec<String>,
    pub table_aliases: std::collections::HashMap<String, String>,
    pub relevant_columns: Vec<String>,
    pub fk_neighbors: Vec<String>,
    pub cte_names: Vec<String>,
}

impl AiSqlContext {
    /// A process-local deterministic fingerprint used for request deduplication.
    pub fn fingerprint(&self, document_version: u64, anchor: usize) -> u64 {
        use std::hash::{Hash, Hasher};

        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        document_version.hash(&mut hasher);
        anchor.hash(&mut hasher);
        self.sql_before_cursor.hash(&mut hasher);
        self.sql_after_cursor.hash(&mut hasher);
        self.current_statement.hash(&mut hasher);
        self.active_schema.hash(&mut hasher);
        self.dialect.hash(&mut hasher);
        self.referenced_tables.hash(&mut hasher);
        let mut aliases: Vec<_> = self.table_aliases.iter().collect();
        aliases.sort_unstable_by(|left, right| left.0.cmp(right.0).then_with(|| left.1.cmp(right.1)));
        aliases.hash(&mut hasher);
        self.relevant_columns.hash(&mut hasher);
        self.fk_neighbors.hash(&mut hasher);
        self.cte_names.hash(&mut hasher);
        hasher.finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiCell {
    Null,
    Boolean(bool),
    Number(String),
    Text(String),
    Json(String),
    Bytes(String),
}

/// Byte cap the runtime applies when mapping provider values into [`UiCell`] (#537).
///
/// Text and JSON keep a bounded prefix; bytea values keep half as many source
/// bytes because they cross the bridge hex-encoded.
pub const MAX_CELL_TEXT_BYTES: usize = 65_536;

impl UiCell {
    /// `true` when the runtime elided this value for transport.
    ///
    /// A truncated text/JSON value is a char-boundary prefix of at most
    /// [`MAX_CELL_TEXT_BYTES`] with a trailing `…`; a truncated bytea value is
    /// a hex render of that size, also ending in `…`. No untruncated runtime
    /// value can take this shape, so writes must never stage it back — doing so
    /// would replace the full value with its prefix. The check is deliberately
    /// conservative: a user-typed value that happens to be that large and ends
    /// in `…` is treated as truncated, which blocks the edit instead of risking
    /// silent data loss.
    pub fn is_truncated(&self) -> bool {
        match self {
            Self::Text(value) | Self::Json(value) => value.len() >= MAX_CELL_TEXT_BYTES && value.ends_with('…'),
            Self::Bytes(value) => value.len() > MAX_CELL_TEXT_BYTES && value.ends_with('…'),
            Self::Null | Self::Boolean(_) | Self::Number(_) => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiQueryResult {
    pub columns: Vec<UiColumn>,
    pub rows: Vec<Vec<UiCell>>,
    pub row_count: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiQueryError {
    pub code: String,
    pub message: String,
    pub position: Option<usize>,
    pub detail: Option<String>,
    pub hint: Option<String>,
    pub sqlstate: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiStatementOutput {
    pub statement_index: usize,
    pub result_set: Option<UiQueryResult>,
    pub affected_rows: Option<u64>,
    pub duration_ms: u64,
    pub message: Option<String>,
    pub error: Option<UiQueryError>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiQueryExecutionOutput {
    pub statements: Vec<UiStatementOutput>,
    pub total_duration_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiQueryHistoryStatus {
    Success,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiQueryHistoryEntry {
    pub id: String,
    pub sql: String,
    pub connection_id: Option<String>,
    pub schema: Option<String>,
    pub started_at: String,
    pub duration_ms: u64,
    pub status: UiQueryHistoryStatus,
    pub row_count: Option<u64>,
    pub affected_rows: Option<u64>,
    pub error_code: Option<String>,
    pub error_summary: Option<String>,
    /// `None` when the entry predates the recorded source.
    pub source: Option<db_pro_core::domain::history::QuerySource>,
}

/// Rows an export reads again from the database.
#[derive(Debug, Clone, PartialEq)]
pub enum UiExportSource {
    Query {
        sql: String,
        params: Vec<db_pro_core::domain::query::QueryParam>,
        schema: Option<String>,
    },
    Table {
        schema: String,
        table: String,
        condition: Option<UiRowCondition>,
        sorts: Vec<UiTableDataSort>,
    },
}

#[cfg(test)]
#[path = "tests/runtime_query_types_tests.rs"]
mod tests;
