use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{connection::ConnectionId, error::DbError, masking::MaskingProfile, query::QueryParam};
use crate::ports::SqlDialect;

pub type RowImage = BTreeMap<String, QueryParam>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
    Insert,
    Update,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangeJournalEntry {
    pub id: Uuid,
    pub connection_id: ConnectionId,
    pub schema: String,
    pub table_name: String,
    pub primary_key_json: RowImage,
    pub operation: Operation,
    pub before_image_json: Option<RowImage>,
    pub after_image_json: Option<RowImage>,
    pub executed_sql: String,
    pub timestamp_utc: DateTime<Utc>,
    pub transaction_id: Uuid,
    pub undone_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct JournalPolicy {
    pub max_entries: u32,
    pub max_days: u32,
    pub excluded_tables: Vec<String>,
    pub row_threshold: u32,
    pub exclude_sensitive: bool,
}

impl Default for JournalPolicy {
    fn default() -> Self {
        Self {
            max_entries: 1000,
            max_days: 30,
            excluded_tables: vec![],
            row_threshold: 100,
            exclude_sensitive: false,
        }
    }
}

impl JournalPolicy {
    pub fn from_tags(tags: &[String]) -> Result<Self, DbError> {
        let mut policy = Self::default();
        for tag in tags {
            if tag.trim() == "journal:exclude-masked" {
                policy.exclude_sensitive = true;
                continue;
            }
            let Some((key, value)) = tag.trim().split_once('=') else {
                continue;
            };
            let number = || {
                value
                    .parse()
                    .map_err(|_| DbError::Validation(format!("Invalid {key} limit")))
            };
            match key {
                "journal:max-entries" => policy.max_entries = number()?,
                "journal:max-days" => policy.max_days = number()?,
                "guard:max-rows" => policy.row_threshold = number()?,
                "journal:exclude" if !value.trim().is_empty() => policy.excluded_tables.push(value.trim().to_owned()),
                "journal:exclude" => return Err(DbError::Validation("Missing journal exclusion table".into())),
                _ => {}
            }
        }
        Ok(policy)
    }

    pub fn exclude_masked(&mut self, profile: &MaskingProfile) {
        if !profile.columns.is_empty() {
            self.excluded_tables.push(profile.table.clone());
        }
    }

    pub fn captures_columns(&self, columns: &[String]) -> bool {
        !self.exclude_sensitive || super::masking::suggest_sensitive_columns(columns).is_empty()
    }

    pub fn captures(&self, schema: &str, table: &str) -> bool {
        self.max_entries > 0
            && self.max_days > 0
            && !self
                .excluded_tables
                .iter()
                .any(|name| name.eq_ignore_ascii_case(table) || name.eq_ignore_ascii_case(&format!("{schema}.{table}")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditFormat {
    Csv,
    Json,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeCommand {
    List,
    PreviewUndo(Uuid),
    Undo(Uuid),
    Export(AuditFormat),
    Unlock,
    Lock,
    PreviewWrite(String),
    ConfirmWrite { preview: Uuid, table: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ChangeEvent {
    Entries(Vec<ChangeJournalEntry>),
    UndoPlan {
        id: Uuid,
        sql: String,
    },
    Exported(String),
    LockChanged(Option<DateTime<Utc>>),
    WritePreview {
        preview: Uuid,
        rows: u64,
        table: String,
        require_name: bool,
    },
    Executed(u64),
}

impl ChangeJournalEntry {
    /// Call only after locking and matching the current row against the complete after-image.
    pub fn inverse(&self, dialect: &dyn SqlDialect) -> Result<(String, Vec<QueryParam>), DbError> {
        if self.undone_at.is_some() || self.primary_key_json.is_empty() {
            return Err(DbError::Conflict("Already undone or missing primary key".into()));
        }
        let target = crate::application::sql_builder::qualify(dialect, &self.schema, &self.table_name);
        let mut params = Vec::new();
        let mut bind = |value: &QueryParam| {
            params.push(value.clone());
            dialect.placeholder(params.len())
        };
        let quote = |name: &String| dialect.quote_identifier(name);
        let action = match (self.operation, &self.before_image_json, &self.after_image_json) {
            (Operation::Insert, None, Some(_)) => format!("DELETE FROM {target}"),
            (Operation::Delete, Some(row), None) => {
                let columns = row.keys().map(quote).collect::<Vec<_>>().join(", ");
                let values = row.values().map(bind).collect::<Vec<_>>().join(", ");
                return Ok((format!("INSERT INTO {target} ({columns}) VALUES ({values})"), params));
            }
            (Operation::Update, Some(row), Some(_)) => {
                let sets = row
                    .iter()
                    .map(|(name, value)| format!("{} = {}", quote(name), bind(value)))
                    .collect::<Vec<_>>();
                format!("UPDATE {target} SET {}", sets.join(", "))
            }
            _ => return Err(DbError::Validation("Incomplete change journal images".into())),
        };
        let predicate = self
            .primary_key_json
            .iter()
            .map(|(name, value)| format!("{} = {}", quote(name), bind(value)))
            .collect::<Vec<_>>();
        Ok((format!("{action} WHERE {}", predicate.join(" AND ")), params))
    }
}

pub fn export(entries: &[ChangeJournalEntry], format: AuditFormat) -> Result<String, DbError> {
    let error = |err: serde_json::Error| DbError::Internal(err.to_string());
    if format == AuditFormat::Json {
        return serde_json::to_string_pretty(entries).map_err(error);
    }
    let mut writer = csv::Writer::from_writer(Vec::new());
    let mut record = |fields: Vec<String>| {
        writer
            .write_record(fields)
            .map_err(|e| DbError::Internal(e.to_string()))
    };
    record("id connection_id schema table_name primary_key_json operation before_image_json after_image_json executed_sql timestamp_utc transaction_id undone_at".split_whitespace().map(String::from).collect())?;
    for entry in entries {
        record(vec![
            entry.id.to_string(),
            entry.connection_id.to_string(),
            csv_text(&entry.schema),
            csv_text(&entry.table_name),
            serde_json::to_string(&entry.primary_key_json).map_err(error)?,
            format!("{:?}", entry.operation),
            serde_json::to_string(&entry.before_image_json).map_err(error)?,
            serde_json::to_string(&entry.after_image_json).map_err(error)?,
            csv_text(&entry.executed_sql),
            entry.timestamp_utc.to_rfc3339(),
            entry.transaction_id.to_string(),
            entry.undone_at.map(|time| time.to_rfc3339()).unwrap_or_default(),
        ])?;
    }
    let bytes = writer.into_inner().map_err(|e| DbError::Internal(e.to_string()))?;
    String::from_utf8(bytes).map_err(|e| DbError::Internal(e.to_string()))
}

fn csv_text(value: &str) -> String {
    if value.trim_start().starts_with(['=', '+', '-', '@']) {
        format!("'{value}")
    } else {
        value.to_owned()
    }
}

#[cfg(test)]
#[path = "tests/change_journal_tests.rs"]
mod tests;
