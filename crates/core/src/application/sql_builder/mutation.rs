use crate::domain::error::DbError;
use crate::domain::query::{CellValue, QueryParam};
use crate::ports::SqlDialect;

use super::{qualify, PlaceholderWriter};

pub fn build_insert(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    columns: &[String],
    values: &[CellValue],
) -> Result<(String, Vec<QueryParam>), DbError> {
    build_typed_insert(dialect, &qualify(dialect, schema, table), columns, &[], values)
}

/// `data_types` lets the dialect cast a value whose type has no bind form; it may be empty.
pub fn build_typed_insert(
    dialect: &dyn SqlDialect,
    target: &str,
    columns: &[String],
    data_types: &[String],
    values: &[CellValue],
) -> Result<(String, Vec<QueryParam>), DbError> {
    if !data_types.is_empty() && data_types.len() != columns.len() {
        return Err(DbError::Validation(format!(
            "column type count ({}) does not match insert column count ({})",
            data_types.len(),
            columns.len()
        )));
    }
    if columns.len() != values.len() {
        return Err(DbError::Validation(format!(
            "column count ({}) does not match value count ({})",
            columns.len(),
            values.len()
        )));
    }
    if columns.is_empty() {
        return Err(DbError::Validation("insert requires at least one column".into()));
    }
    let column_list = columns
        .iter()
        .map(|column| dialect.quote_identifier(column))
        .collect::<Vec<_>>()
        .join(", ");
    let mut placeholders = PlaceholderWriter::new(dialect);
    let mut params = Vec::with_capacity(values.len());
    let value_list = values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let data_type = data_types.get(index).map_or("", String::as_str);
            written_value(&mut placeholders, &mut params, value, data_type)
        })
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!("INSERT INTO {target} ({column_list}) VALUES ({value_list})");
    Ok((sql, params))
}

/// The SQL for one value being written, binding it when it has to be bound.
///
/// A NULL for a typed column is spelled out. Bound, it has to carry some type, and
/// PostgreSQL refuses a text NULL for a numeric or date column.
fn written_value(
    placeholders: &mut PlaceholderWriter<'_>,
    params: &mut Vec<QueryParam>,
    value: &CellValue,
    data_type: &str,
) -> String {
    if matches!(value, CellValue::Null) && !data_type.is_empty() {
        return "NULL".to_owned();
    }
    params.push(super::cell_to_param(value));
    let placeholder = placeholders.next();
    placeholders.dialect().update_value_expression(&placeholder, data_type)
}

pub fn build_update(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    columns: &[String],
    values: &[CellValue],
    pk_columns: &[String],
    pk_values: &[CellValue],
) -> Result<(String, Vec<QueryParam>), DbError> {
    build_update_inner(dialect, schema, table, columns, values, None, pk_columns, pk_values)
}

// allow: each slice is a positional SQL clause group; bundling them would hide the parameter order.
#[allow(clippy::too_many_arguments)]
pub fn build_update_with_original(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    columns: &[String],
    values: &[CellValue],
    original_values: &[CellValue],
    data_types: &[String],
    pk_columns: &[String],
    pk_values: &[CellValue],
) -> Result<(String, Vec<QueryParam>), DbError> {
    if data_types.len() != columns.len() {
        return Err(DbError::Validation(format!(
            "column type count ({}) does not match update column count ({})",
            data_types.len(),
            columns.len()
        )));
    }
    build_update_inner(
        dialect,
        schema,
        table,
        columns,
        values,
        Some((original_values, data_types)),
        pk_columns,
        pk_values,
    )
}

// allow: inputs map directly to UPDATE SET, expected-value WHERE, and primary-key WHERE groups.
#[allow(clippy::too_many_arguments)]
fn build_update_inner(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    columns: &[String],
    values: &[CellValue],
    original: Option<(&[CellValue], &[String])>,
    pk_columns: &[String],
    pk_values: &[CellValue],
) -> Result<(String, Vec<QueryParam>), DbError> {
    validate_parallel_values(columns, values, "update")?;
    validate_primary_key(pk_columns, pk_values)?;
    if let Some((original_values, _)) = original {
        validate_parallel_values(columns, original_values, "optimistic update")?;
    }

    let mut placeholders = PlaceholderWriter::new(dialect);
    let data_types = original.map(|(_, data_types)| data_types);
    let mut params = Vec::with_capacity(values.len() + pk_values.len());
    let set_parts = columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let data_type = data_types.map_or("", |types| types[index].as_str());
            let expression = written_value(&mut placeholders, &mut params, &values[index], data_type);
            format!("{} = {expression}", dialect.quote_identifier(column))
        })
        .collect::<Vec<_>>();
    let pk_where = pk_columns
        .iter()
        .map(|column| format!("{} = {}", dialect.quote_identifier(column), placeholders.next()))
        .collect::<Vec<_>>();
    let mut original_where = Vec::new();
    let mut original_params = Vec::new();
    if let Some((original_values, data_types)) = original {
        for ((column, value), data_type) in columns.iter().zip(original_values).zip(data_types) {
            let quoted_column = dialect.quote_identifier(column);
            if matches!(value, CellValue::Null) {
                original_where.push(format!("{quoted_column} IS NULL"));
            } else {
                let placeholder = placeholders.next();
                original_where.push(dialect.update_value_matches(&quoted_column, &placeholder, data_type));
                original_params.push(super::cell_to_param(value));
            }
        }
    }
    let mut where_parts = pk_where;
    where_parts.extend(original_where);
    let target = qualify(dialect, schema, table);
    let sql = format!(
        "UPDATE {target} SET {} WHERE {}",
        set_parts.join(", "),
        where_parts.join(" AND ")
    );

    params.extend(pk_values.iter().map(super::cell_to_param));
    params.extend(original_params);
    Ok((sql, params))
}

pub fn build_delete(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    pk_columns: &[String],
    pk_values: &[CellValue],
) -> Result<(String, Vec<QueryParam>), DbError> {
    validate_primary_key(pk_columns, pk_values)?;
    let mut placeholders = PlaceholderWriter::new(dialect);
    let pk_where = pk_columns
        .iter()
        .map(|column| format!("{} = {}", dialect.quote_identifier(column), placeholders.next()))
        .collect::<Vec<_>>();
    let target = qualify(dialect, schema, table);
    let sql = format!("DELETE FROM {target} WHERE {}", pk_where.join(" AND "));
    let params = pk_values.iter().map(super::cell_to_param).collect();
    Ok((sql, params))
}

/// Selects at most one row using the provider's pagination syntax.
pub fn build_select_by_pk(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    pk_columns: &[String],
    pk_values: &[CellValue],
) -> Result<(String, Vec<QueryParam>), DbError> {
    validate_primary_key(pk_columns, pk_values)?;
    let mut placeholders = PlaceholderWriter::new(dialect);
    let pk_where = pk_columns
        .iter()
        .map(|column| format!("{} = {}", dialect.quote_identifier(column), placeholders.next()))
        .collect::<Vec<_>>();
    let order_by = if dialect.pagination_requires_order_by() {
        let columns = pk_columns
            .iter()
            .map(|column| dialect.quote_identifier(column))
            .collect::<Vec<_>>()
            .join(", ");
        format!(" ORDER BY {columns}")
    } else {
        String::new()
    };
    let pagination = dialect.pagination_clause("1", "0");
    let target = qualify(dialect, schema, table);
    let sql = format!(
        "SELECT * FROM {target} WHERE {}{order_by}{pagination}",
        pk_where.join(" AND ")
    );
    let params = pk_values.iter().map(super::cell_to_param).collect();
    Ok((sql, params))
}

fn validate_parallel_values(columns: &[String], values: &[CellValue], operation: &str) -> Result<(), DbError> {
    if columns.len() != values.len() {
        return Err(DbError::Validation(format!(
            "column count ({}) does not match value count ({})",
            columns.len(),
            values.len()
        )));
    }
    if columns.is_empty() {
        return Err(DbError::Validation(format!("{operation} requires at least one column")));
    }
    Ok(())
}

fn validate_primary_key(pk_columns: &[String], pk_values: &[CellValue]) -> Result<(), DbError> {
    if pk_columns.is_empty() || pk_columns.len() != pk_values.len() {
        return Err(DbError::Validation(format!(
            "pk column count ({}) does not match pk value count ({})",
            pk_columns.len(),
            pk_values.len()
        )));
    }
    Ok(())
}
