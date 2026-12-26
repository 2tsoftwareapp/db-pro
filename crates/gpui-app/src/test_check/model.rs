//! Domain model for a reusable, locally-saved parameterized assertion check ("Test Check",
//! Stitch screens 50-55): a named `$1`/`$2`-parameterized SQL statement plus a single-row,
//! single-column pass/fail assertion. Runtime bind values are never part of this model — only
//! the check's name, SQL text, declared parameter names/types, and assertion rule are ever
//! saved to disk.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use db_pro_core::domain::query::sql_parameters::{discover_sql_parameters_for_driver, ParameterKind};
use db_pro_core::domain::query::QueryParam;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ParamType {
    Text,
    Int64,
    Float64,
    Bool,
    DateTime,
}

impl ParamType {
    pub(crate) const ALL: [Self; 5] = [Self::Text, Self::Int64, Self::Float64, Self::Bool, Self::DateTime];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Int64 => "bigint",
            Self::Float64 => "double",
            Self::Bool => "bool",
            Self::DateTime => "date / timestamp",
        }
    }

    /// The next type in [`Self::ALL`], wrapping — used by the editor's type-cycling button.
    pub(crate) fn next(self) -> Self {
        let index = Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    /// Parses `raw` as this declared type, producing the value a run binds or compares with.
    /// Never persisted — only used for one run or one assertion check, then discarded.
    pub(crate) fn parse(self, raw: &str) -> Result<QueryParam, String> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err("Enter a value".to_owned());
        }
        match self {
            Self::Text => Ok(QueryParam::Text(raw.to_owned())),
            Self::Int64 => raw
                .parse::<i64>()
                .map(QueryParam::Int64)
                .map_err(|_| format!("'{raw}' is not a whole number")),
            Self::Float64 => raw
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .map(QueryParam::Float64)
                .ok_or_else(|| format!("'{raw}' is not a number")),
            Self::Bool => match raw.to_ascii_lowercase().as_str() {
                "true" | "t" | "1" => Ok(QueryParam::Bool(true)),
                "false" | "f" | "0" => Ok(QueryParam::Bool(false)),
                _ => Err(format!("'{raw}' is not true/false")),
            },
            Self::DateTime => {
                let valid = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").is_ok()
                    || chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S").is_ok()
                    || chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%dT%H:%M:%S").is_ok()
                    || chrono::DateTime::parse_from_rfc3339(raw).is_ok();
                if valid {
                    Ok(QueryParam::DateTime(raw.to_owned()))
                } else {
                    Err(format!("'{raw}' is not YYYY-MM-DD or an ISO timestamp"))
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum PassCondition {
    Equals,
    NotEquals,
    GreaterThan,
    LessThan,
}

impl PassCondition {
    pub(crate) const ALL: [Self; 4] = [Self::Equals, Self::NotEquals, Self::GreaterThan, Self::LessThan];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Equals => "equals",
            Self::NotEquals => "not equals",
            Self::GreaterThan => "greater than",
            Self::LessThan => "less than",
        }
    }

    pub(crate) fn next(self) -> Self {
        let index = Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    fn compare(self, ordering: std::cmp::Ordering) -> bool {
        use std::cmp::Ordering::{Equal, Greater, Less};
        match self {
            Self::Equals => ordering == Equal,
            Self::NotEquals => ordering != Equal,
            Self::GreaterThan => ordering == Greater,
            Self::LessThan => ordering == Less,
        }
    }

    /// `None` when `kind` and `self` cannot be compared at all (ordering a bool).
    pub(crate) fn evaluate(self, kind: ParamType, observed: &str, expected: &str) -> Option<bool> {
        match kind {
            ParamType::Int64 => Some(self.compare(observed.parse::<i64>().ok()?.cmp(&expected.parse::<i64>().ok()?))),
            ParamType::Float64 => Some(
                self.compare(
                    observed
                        .parse::<f64>()
                        .ok()?
                        .partial_cmp(&expected.parse::<f64>().ok()?)?,
                ),
            ),
            ParamType::Bool => {
                if matches!(self, Self::GreaterThan | Self::LessThan) {
                    return None;
                }
                let parse_bool = |raw: &str| match ParamType::Bool.parse(raw).ok()? {
                    QueryParam::Bool(value) => Some(value),
                    _ => None,
                };
                let a = parse_bool(observed)?;
                let b = parse_bool(expected)?;
                Some(if matches!(self, Self::Equals) { a == b } else { a != b })
            }
            ParamType::Text | ParamType::DateTime => Some(self.compare(observed.cmp(expected))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CheckParameter {
    /// `$1`, `$2`, … — the placeholder token this binds, in SQL order.
    pub(crate) token: String,
    pub(crate) name: String,
    pub(crate) param_type: ParamType,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Assertion {
    /// Case-insensitive match against the single returned column's name.
    pub(crate) expected_column: String,
    pub(crate) required_type: ParamType,
    pub(crate) condition: PassCondition,
    pub(crate) expected_value: String,
}

impl Default for Assertion {
    fn default() -> Self {
        Self {
            expected_column: String::new(),
            required_type: ParamType::Int64,
            condition: PassCondition::Equals,
            expected_value: "0".to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TestCheck {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) sql: String,
    pub(crate) parameters: Vec<CheckParameter>,
    pub(crate) assertion: Assertion,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

impl TestCheck {
    pub(crate) fn new(id: String, now: String) -> Self {
        Self {
            id,
            name: String::new(),
            sql: String::new(),
            parameters: Vec::new(),
            assertion: Assertion::default(),
            created_at: now.clone(),
            updated_at: now,
        }
    }

    /// Rescans `self.sql` for `$1`, `$2`, … placeholders (PostgreSQL numbered style — the only
    /// style Stitch screens 50-55 show) and reconciles `self.parameters` with what is found:
    /// an existing token keeps its name/type, a new token is appended as `text`, and a token no
    /// longer present is dropped. Called after every SQL edit.
    pub(crate) fn sync_parameters(&mut self) {
        let mut tokens: Vec<(u32, String)> = discover_sql_parameters_for_driver(&self.sql, "postgresql")
            .into_iter()
            .filter(|parameter| parameter.kind == ParameterKind::Numbered)
            .filter_map(|parameter| {
                let number: u32 = parameter.name.trim_start_matches('$').parse().ok()?;
                Some((number, parameter.name))
            })
            .collect();
        tokens.sort_by_key(|(number, _)| *number);
        tokens.dedup_by_key(|(number, _)| *number);

        let mut existing: HashMap<String, CheckParameter> = self
            .parameters
            .drain(..)
            .map(|parameter| (parameter.token.clone(), parameter))
            .collect();
        self.parameters = tokens
            .into_iter()
            .map(|(number, token)| {
                existing.remove(&token).unwrap_or_else(|| CheckParameter {
                    name: format!("param_{number}"),
                    param_type: ParamType::Text,
                    token,
                })
            })
            .collect();
    }
}

#[cfg(test)]
#[path = "tests/model_tests.rs"]
mod tests;
