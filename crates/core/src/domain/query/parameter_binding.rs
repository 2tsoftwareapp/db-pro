//! Typed parameter values and their binding, shared by the query editor and saved tasks (#662).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::sql_parameters::{discover_sql_parameters_for_driver, placeholder_style_for_driver, prepare_bound_sql};
use super::QueryParam;
use crate::domain::connection::DriverType;
use crate::domain::safety::split_statements_for_driver;

/// How the text typed for a parameter is bound.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParameterValueKind {
    Number,
    Date,
    Null,
    /// An intentional `''`: a blank `Text` value means "not filled in".
    Empty,
    /// Also the fallback for a kind this build does not know, so that a file written by a newer
    /// build still loads: its value is kept and bound as plain text. `serde(other)` must come last.
    #[default]
    #[serde(other)]
    Text,
}

impl ParameterValueKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Number => "Number",
            Self::Date => "Date",
            Self::Null => "NULL",
            Self::Empty => "Empty text",
        }
    }

    /// The kind after this one, for a button that cycles through them.
    pub fn next(self) -> Self {
        match self {
            Self::Text => Self::Number,
            Self::Number => Self::Date,
            Self::Date => Self::Null,
            Self::Null => Self::Empty,
            Self::Empty => Self::Text,
        }
    }

    /// Whether the kind binds the typed text at all.
    pub fn takes_value(self) -> bool {
        !matches!(self, Self::Null | Self::Empty)
    }

    pub fn bind(self, name: &str, value: String) -> Result<QueryParam, String> {
        match self {
            Self::Text => Ok(QueryParam::Text(value)),
            Self::Null => Ok(QueryParam::Null),
            Self::Empty => Ok(QueryParam::Text(String::new())),
            Self::Number => bind_number(name, value.trim()),
            Self::Date => chrono::NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d")
                .map(|_| QueryParam::DateTime(value.trim().to_owned()))
                .map_err(|_| format!("{name} needs a date as YYYY-MM-DD.")),
        }
    }
}

/// A kept value for one SQL placeholder, such as `:tenant` or `$1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParameterDefault {
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub kind: ParameterValueKind,
}

/// Anything that is not an `i64` stays in its written form, so that no digit is lost to `f64`.
fn bind_number(name: &str, value: &str) -> Result<QueryParam, String> {
    if let Ok(integer) = value.parse::<i64>() {
        return Ok(QueryParam::Int64(integer));
    }
    let digits = value.strip_prefix('-').unwrap_or(value);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    let decimal = [whole, fraction]
        .iter()
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    if decimal {
        Ok(QueryParam::Decimal(value.to_owned()))
    } else {
        Err(format!("{name} needs a plain number such as 42 or -1.5."))
    }
}

/// Rewrites `sql` for `driver_name` and binds one value per placeholder.
///
/// SQL without placeholders is returned as written. A missing value is an error,
/// except for a NULL or empty-text parameter, which needs none.
pub fn bind_sql_parameters(
    sql: &str,
    driver_name: &str,
    driver: DriverType,
    values: &HashMap<String, String>,
    kinds: &HashMap<String, ParameterValueKind>,
) -> Result<(String, Vec<QueryParam>), String> {
    if discover_sql_parameters_for_driver(sql, driver_name).is_empty() {
        return Ok((sql.to_owned(), Vec::new()));
    }
    if split_statements_for_driver(sql, driver).len() != 1 {
        return Err("Parameterized scripts are not supported yet. Run one SQL statement at a time.".to_owned());
    }
    let mut values = values.clone();
    for (name, kind) in kinds {
        if !kind.takes_value() {
            values.entry(name.clone()).or_default();
        }
    }
    let prepared = prepare_bound_sql(sql, &values, placeholder_style_for_driver(driver_name))
        .map_err(|name| format!("Enter a value for {name} before running the query."))?;
    let params = prepared
        .names
        .iter()
        .zip(prepared.values)
        .map(|(name, value)| kinds.get(name).copied().unwrap_or_default().bind(name, value))
        .collect::<Result<_, _>>()?;
    Ok((prepared.sql, params))
}

#[cfg(test)]
#[path = "tests/parameter_binding_tests.rs"]
mod tests;
