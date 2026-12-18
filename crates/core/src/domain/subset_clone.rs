//! A reusable selection. Credentials, the project salt and output paths stay out of recipes.
use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::connection::ConnectionId;
use super::error::DbError;
use super::masking::CloneMask;
use crate::application::sql_builder::{SortClause, TableFilter};

pub const MAX_ROWS: usize = 50_000;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubsetCloneRecipe {
    #[serde(default)]
    pub schema: Option<String>,
    pub root: String,
    pub limit: u32,
    #[serde(default)]
    pub filters: Vec<TableFilter>,
    #[serde(default)]
    pub order_by: Vec<SortClause>,
    #[serde(default)]
    pub child_depth: u8,
    /// Table → column → override. Absent columns use automatic detection.
    #[serde(default)]
    pub masks: BTreeMap<String, BTreeMap<String, CloneMask>>,
}

impl SubsetCloneRecipe {
    pub fn new(root: impl Into<String>, limit: u32) -> Self {
        Self {
            schema: None,
            root: root.into(),
            limit,
            filters: vec![],
            order_by: vec![],
            child_depth: 0,
            masks: BTreeMap::new(),
        }
    }

    pub fn validate(&self) -> Result<(), DbError> {
        if self.root.trim().is_empty() || !(1..=MAX_ROWS).contains(&(self.limit as usize)) {
            return Err(DbError::Validation(format!(
                "expected a root table and limit between 1 and {MAX_ROWS}"
            )));
        }
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, DbError> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(recipe_error)
    }

    /// YAML 1.2 block mapping with one JSON flow value per line.
    pub fn to_yaml(&self) -> Result<String, DbError> {
        self.validate()?;
        let fields = serde_json::to_value(self).map_err(recipe_error)?;
        let mut yaml = String::from("---\n");
        for (key, value) in fields
            .as_object()
            .ok_or_else(|| DbError::Internal("expected recipe mapping".into()))?
        {
            yaml.push_str(&format!("{key}: {value}\n"));
        }
        Ok(yaml)
    }

    pub fn parse(input: &str) -> Result<Self, DbError> {
        let recipe: Self = if input.trim_start().starts_with('{') {
            serde_json::from_str(input).map_err(recipe_error)?
        } else {
            serde_json::from_value(parse_mapping(input)?).map_err(recipe_error)?
        };
        recipe.validate()?;
        Ok(recipe)
    }
}

fn recipe_error(error: serde_json::Error) -> DbError {
    DbError::Validation(format!(
        "invalid clone recipe at line {}, column {}",
        error.line(),
        error.column()
    ))
}

fn parse_mapping(input: &str) -> Result<Value, DbError> {
    let mut fields = serde_json::Map::new();
    for line in input.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || (line == "---" && fields.is_empty()) {
            continue;
        }
        let (key, raw) = line
            .split_once(':')
            .ok_or_else(|| DbError::Validation("expected YAML key and flow value".into()))?;
        let raw = raw.trim();
        let value = match serde_json::from_str(raw) {
            Ok(value) => value,
            Err(_) if !raw.is_empty() && raw.chars().all(|c| c.is_alphanumeric() || c == '_') => {
                Value::String(raw.into())
            }
            Err(error) => return Err(recipe_error(error)),
        };
        if fields.insert(key.trim().into(), value).is_some() {
            return Err(DbError::Validation("duplicate recipe field".into()));
        }
    }
    Ok(Value::Object(fields))
}

pub enum SubsetTarget {
    Sqlite(PathBuf),
    SqlDump(PathBuf),
}

pub struct SubsetRequest {
    pub recipe: SubsetCloneRecipe,
    pub project_salt: String,
}

pub struct SubsetCloneCommand {
    pub request_id: u64,
    pub connection_id: ConnectionId,
    pub request: SubsetRequest,
    pub target: SubsetTarget,
}

#[derive(Debug)]
pub struct CloneReport {
    pub rows: usize,
    pub tables: usize,
    pub has_cycles: bool,
}

#[derive(Debug)]
pub struct SubsetCloneEvent {
    pub request_id: u64,
    pub outcome: Result<CloneReport, DbError>,
}

#[cfg(test)]
#[path = "tests/subset_clone_tests.rs"]
mod tests;
