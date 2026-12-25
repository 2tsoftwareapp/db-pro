//! Boolean row conditions for the data grid's WHERE box.
//!
//! The tree is built from an already parsed filter, never from raw SQL: every
//! identifier is quoted by the dialect and every value is a bind parameter.

use crate::domain::error::DbError;
use crate::domain::query::{CellValue, QueryParam};
use crate::ports::SqlDialect;

use super::read::{build_count_where, build_order, build_select_where, RowWindow};
use super::{cell_to_param, qualify, PlaceholderWriter, SortClause};

/// Nesting beyond this is refused instead of risking a stack overflow.
const MAX_CONDITION_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareOp {
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
}

impl CompareOp {
    fn sql(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Neq => "<>",
            Self::Lt => "<",
            Self::Lte => "<=",
            Self::Gt => ">",
            Self::Gte => ">=",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConditionColumn {
    pub name: String,
    pub data_type: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RowCondition {
    Compare {
        column: ConditionColumn,
        op: CompareOp,
        value: CellValue,
    },
    InList {
        column: ConditionColumn,
        values: Vec<CellValue>,
    },
    /// `pattern` is a LIKE pattern as typed, with `\` as the escape character.
    Like {
        column: ConditionColumn,
        pattern: String,
        case_insensitive: bool,
    },
    IsNull(ConditionColumn),
    All(Vec<RowCondition>),
    Any(Vec<RowCondition>),
    Not(Box<RowCondition>),
}

pub fn build_select_matching(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    condition: Option<&RowCondition>,
    sorts: &[SortClause],
    window: RowWindow,
) -> Result<(String, Vec<QueryParam>), DbError> {
    let where_parts = build_condition_where(dialect, condition)?;
    build_select_where(dialect, &qualify(dialect, schema, table), where_parts, sorts, window)
}

/// Every matching row, with no page.
pub fn build_select_all(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    condition: Option<&RowCondition>,
    sorts: &[SortClause],
) -> Result<(String, Vec<QueryParam>), DbError> {
    let (where_clause, params) = build_condition_where(dialect, condition)?;
    let target = qualify(dialect, schema, table);
    let order = build_order(dialect, sorts);
    Ok((format!("SELECT * FROM {target}{where_clause}{order}"), params))
}

pub fn build_count_matching(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    condition: Option<&RowCondition>,
) -> Result<(String, Vec<QueryParam>), DbError> {
    let where_parts = build_condition_where(dialect, condition)?;
    Ok(build_count_where(dialect, schema, table, where_parts))
}

fn build_condition_where(
    dialect: &dyn SqlDialect,
    condition: Option<&RowCondition>,
) -> Result<(String, Vec<QueryParam>), DbError> {
    let Some(condition) = condition else {
        return Ok((String::new(), Vec::new()));
    };
    let mut writer = ConditionWriter {
        dialect,
        placeholders: PlaceholderWriter::new(dialect),
        params: Vec::new(),
    };
    let sql = writer.write(condition, 0)?;
    Ok((format!(" WHERE {sql}"), writer.params))
}

struct ConditionWriter<'a> {
    dialect: &'a dyn SqlDialect,
    placeholders: PlaceholderWriter<'a>,
    params: Vec<QueryParam>,
}

impl ConditionWriter<'_> {
    fn write(&mut self, condition: &RowCondition, depth: usize) -> Result<String, DbError> {
        if depth > MAX_CONDITION_DEPTH {
            return Err(DbError::Validation("the filter is nested too deeply".into()));
        }
        match condition {
            RowCondition::Compare { column, op, value } => {
                let operand = self.bind(column, value)?;
                Ok(format!("{} {} {operand}", self.quoted(column), op.sql()))
            }
            RowCondition::InList { column, values } => {
                if values.is_empty() {
                    return Err(DbError::Validation("IN needs at least one value".into()));
                }
                let operands = values
                    .iter()
                    .map(|value| self.bind(column, value))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(format!("{} IN ({})", self.quoted(column), operands.join(", ")))
            }
            RowCondition::Like {
                column,
                pattern,
                case_insensitive,
            } => self.write_like(column, pattern, *case_insensitive),
            RowCondition::IsNull(column) => Ok(format!("{} IS NULL", self.quoted(column))),
            RowCondition::All(parts) => self.join(parts, " AND ", depth),
            RowCondition::Any(parts) => self.join(parts, " OR ", depth),
            RowCondition::Not(inner) => Ok(format!("NOT ({})", self.write(inner, depth + 1)?)),
        }
    }

    fn write_like(
        &mut self,
        column: &ConditionColumn,
        pattern: &str,
        case_insensitive: bool,
    ) -> Result<String, DbError> {
        let quoted = self.quoted(column);
        let placeholder = self.placeholders.next();
        let sql = if case_insensitive {
            self.dialect
                .text_ilike(&quoted, &placeholder)
                .ok_or_else(|| DbError::Validation("this database does not support ILIKE".into()))?
        } else {
            self.dialect.text_like(&quoted, &placeholder)
        };
        self.params.push(QueryParam::Text(pattern.to_owned()));
        Ok(sql)
    }

    fn join(&mut self, parts: &[RowCondition], separator: &str, depth: usize) -> Result<String, DbError> {
        if parts.is_empty() {
            return Err(DbError::Validation("the filter has an empty group".into()));
        }
        let parts = parts
            .iter()
            .map(|part| {
                let sql = self.write(part, depth + 1)?;
                Ok(match part {
                    RowCondition::All(_) | RowCondition::Any(_) => format!("({sql})"),
                    _ => sql,
                })
            })
            .collect::<Result<Vec<_>, DbError>>()?;
        Ok(parts.join(separator))
    }

    fn bind(&mut self, column: &ConditionColumn, value: &CellValue) -> Result<String, DbError> {
        if matches!(value, CellValue::Null) {
            return Err(DbError::Validation(format!(
                "compare {} with IS NULL or IS NOT NULL",
                column.name
            )));
        }
        let placeholder = self.placeholders.next();
        let (operand, param) = self
            .dialect
            .filter_operand(&placeholder, &column.data_type, cell_to_param(value));
        self.params.push(param);
        Ok(operand)
    }

    fn quoted(&self, column: &ConditionColumn) -> String {
        self.dialect.quote_identifier(&column.name)
    }
}

#[cfg(test)]
#[path = "../tests/sql_condition_tests.rs"]
mod tests;
