//! What an AI provider is told when it suggests values for new or changed rows.

use serde::{Deserialize, Serialize};

/// One column of the table, as far as a value for it depends on it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableFillColumn {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub allowed_values: Vec<String>,
    /// `schema.table(column)` when the column is a foreign key.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub references: Option<String>,
}

/// A request for `rows` rows holding a value for every column in `columns`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableFillRequest {
    pub driver: String,
    pub table: String,
    pub rows: usize,
    pub columns: Vec<TableFillColumn>,
    /// CHECK constraints of the table, as the database prints them.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub checks: Vec<String>,
    /// Values the person already typed for the same row.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub given: Vec<(String, String)>,
    /// Loaded rows; present only when the person chose to send them.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub examples: Vec<Vec<(String, String)>>,
    /// What the person asked for in their own words.
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub instructions: String,
}
