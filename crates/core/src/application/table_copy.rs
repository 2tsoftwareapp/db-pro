//! Copy typed rows between two open connections and render a CSV or JSON preview.

use crate::domain::query::{CellValue, QueryParam, QueryResult, Row};
use crate::domain::transfer::TransferConflictPolicy;
use crate::ports::ParameterizedTransactionStatement;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyFormat {
    Csv,
    Json,
}

impl CopyFormat {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "csv" => Ok(Self::Csv),
            "json" => Ok(Self::Json),
            _ => Err("choose CSV or JSON".into()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TableCopyRequest {
    pub source_connection_id: String,
    pub target_connection_id: String,
    pub tables: Vec<String>,
    pub format: CopyFormat,
    pub conflict: TransferConflictPolicy,
    /// Empty means `SELECT *`.
    pub columns: Vec<String>,
    /// Explicit unique key columns used to detect and resolve conflicts.
    pub key_columns: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableCopyOutput {
    pub source_connection_id: String,
    pub target_connection_id: String,
    pub tables: Vec<String>,
    pub format: CopyFormat,
    pub conflict: TransferConflictPolicy,
    pub body: String,
    pub rows_written: u64,
    pub rows_skipped: u64,
}

/// Reads the chosen tables through already-open connections and writes the rows
/// that survive the conflict policy. The full target write set must be atomic.
/// Implementations must roll back the entire batch when a statement fails or
/// its affected-row guard is violated.
pub trait TableCopyConnector: Send + Sync {
    fn quote(&self, connection_id: &str, identifier: &str) -> Result<String, String>;
    fn placeholder(&self, connection_id: &str, index: usize) -> Result<String, String>;
    fn query(&self, connection_id: &str, sql: &str, params: &[QueryParam]) -> Result<QueryResult, String>;
    fn validate_atomic_write_target(&self, _connection_id: &str, _table: &str) -> Result<(), String> {
        Ok(())
    }
    fn execute_transaction(
        &self,
        connection_id: &str,
        statements: Vec<ParameterizedTransactionStatement>,
    ) -> Result<(), String>;

    /// Execute the write set while the provider validates every target on the
    /// same connection and holds any required metadata locks until completion.
    fn execute_transaction_with_atomic_targets(
        &self,
        connection_id: &str,
        targets: Vec<String>,
        statements: Vec<ParameterizedTransactionStatement>,
    ) -> Result<(), String> {
        let _ = targets;
        self.execute_transaction(connection_id, statements)
    }
}

struct TablePlan {
    columns: Vec<String>,
    written: Vec<Vec<String>>,
    skipped: u64,
    statements: Vec<ParameterizedTransactionStatement>,
}

struct PlannedWrite {
    row: Row,
    replace_existing: bool,
}

struct ConflictContext<'a> {
    connector: &'a dyn TableCopyConnector,
    source_id: &'a str,
    target_id: &'a str,
    table: &'a str,
    key_columns: &'a [String],
}

pub fn copy_tables(connector: &dyn TableCopyConnector, request: &TableCopyRequest) -> Result<TableCopyOutput, String> {
    let source_id = request.source_connection_id.trim();
    let target_id = request.target_connection_id.trim();
    if source_id.is_empty() || target_id.is_empty() {
        return Err("choose a source connection and a target connection".into());
    }
    let tables: Vec<&str> = request
        .tables
        .iter()
        .map(|table| table.trim())
        .filter(|table| !table.is_empty())
        .collect();
    if tables.is_empty() {
        return Err("choose at least one table".into());
    }
    let requested_columns: Vec<String> = request
        .columns
        .iter()
        .map(|column| column.trim().to_owned())
        .filter(|column| !column.is_empty())
        .collect();
    let key_columns = normalize_key_columns(&request.key_columns)?;
    for table in &tables {
        connector.validate_atomic_write_target(target_id, table)?;
    }

    let mut plans = Vec::new();
    for table in &tables {
        plans.push(plan_table(
            connector,
            source_id,
            target_id,
            table,
            &requested_columns,
            &key_columns,
            request.conflict,
        )?);
    }
    let mut statements = Vec::new();
    for plan in &mut plans {
        statements.append(&mut plan.statements);
    }
    if !statements.is_empty() {
        let targets = tables.iter().map(|table| (*table).to_owned()).collect();
        connector.execute_transaction_with_atomic_targets(target_id, targets, statements)?;
    }

    let body = plans
        .iter()
        .map(|plan| match request.format {
            CopyFormat::Csv => render_csv(&plan.columns, &plan.written),
            CopyFormat::Json => render_json(&plan.columns, &plan.written),
        })
        .collect::<String>();
    let rows_written = plans.iter().map(|plan| plan.written.len() as u64).sum();
    let rows_skipped = plans.iter().map(|plan| plan.skipped).sum();
    Ok(TableCopyOutput {
        source_connection_id: source_id.to_owned(),
        target_connection_id: target_id.to_owned(),
        tables: tables.into_iter().map(str::to_owned).collect(),
        format: request.format,
        conflict: request.conflict,
        body,
        rows_written,
        rows_skipped,
    })
}

fn normalize_key_columns(columns: &[String]) -> Result<Vec<String>, String> {
    if columns.iter().all(|column| column.trim().is_empty()) {
        return Err("choose at least one conflict key column".into());
    }
    let mut normalized = Vec::new();
    for column in columns {
        let column = column.trim();
        if column.is_empty() {
            return Err("conflict key columns cannot contain empty names".into());
        }
        if normalized.iter().any(|existing| existing == column) {
            return Err(format!("duplicate conflict key column {column}"));
        }
        normalized.push(column.to_owned());
    }
    Ok(normalized)
}

fn plan_table(
    connector: &dyn TableCopyConnector,
    source_id: &str,
    target_id: &str,
    table: &str,
    requested_columns: &[String],
    key_columns: &[String],
    conflict: TransferConflictPolicy,
) -> Result<TablePlan, String> {
    let source_sql = select_sql(connector, source_id, table, requested_columns)?;
    let source = connector.query(source_id, &source_sql, &[])?;
    source
        .validate()
        .map_err(|error| format!("source read failed: {error}"))?;
    let columns = if requested_columns.is_empty() {
        source
            .columns
            .iter()
            .map(|column| column.name.clone())
            .collect::<Vec<_>>()
    } else {
        requested_columns.to_vec()
    };
    let key_indices = resolve_key_indices(&columns, key_columns)?;

    let context = ConflictContext {
        connector,
        source_id,
        target_id,
        table,
        key_columns,
    };
    let (written_rows, skipped) = apply_conflict(source.rows, &key_indices, conflict, &context)?;
    let statements = write_statements(connector, target_id, table, &columns, &key_indices, &written_rows)?;
    let written = written_rows
        .iter()
        .map(|write| write.row.0.iter().map(cell_text).collect())
        .collect();
    Ok(TablePlan {
        columns,
        written,
        skipped,
        statements,
    })
}

fn resolve_key_indices(columns: &[String], key_columns: &[String]) -> Result<Vec<usize>, String> {
    key_columns
        .iter()
        .map(|key| {
            columns
                .iter()
                .position(|column| column == key)
                .ok_or_else(|| format!("conflict key column {key} is not selected for copy"))
        })
        .collect()
}

fn apply_conflict(
    rows: Vec<Row>,
    key_indices: &[usize],
    conflict: TransferConflictPolicy,
    context: &ConflictContext<'_>,
) -> Result<(Vec<PlannedWrite>, u64), String> {
    let mut written = Vec::new();
    let mut skipped = 0u64;
    for (index, row) in rows.into_iter().enumerate() {
        let key =
            row_key(&row, key_indices).map_err(|error| format!("source row {index} conflict key failed: {error}"))?;
        if key.iter().any(|value| matches!(value, CellValue::Null)) {
            return Err(format!("source row {index} has NULL in its conflict key"));
        }
        let source_matches = count_key_matches(context, context.source_id, &key)
            .map_err(|error| format!("source row {index} conflict key lookup failed: {error}"))?;
        if source_matches > 1 {
            return Err(format!("duplicate source conflict key {}", format_key(&key)));
        }
        let target_matches = count_key_matches(context, context.target_id, &key)
            .map_err(|error| format!("source row {index} target conflict lookup failed: {error}"))?;
        if target_matches > 1 {
            return Err(format!(
                "target conflict key {} matches {target_matches} rows; expected at most one",
                format_key(&key)
            ));
        }
        let replace_existing = target_matches == 1;
        if replace_existing {
            match conflict {
                TransferConflictPolicy::Abort => {
                    return Err(format!("conflict on key {}", format_key(&key)));
                }
                TransferConflictPolicy::Skip => {
                    skipped += 1;
                    continue;
                }
                TransferConflictPolicy::Replace => {}
            }
        }
        written.push(PlannedWrite { row, replace_existing });
    }
    Ok((written, skipped))
}

fn count_key_matches(context: &ConflictContext<'_>, connection_id: &str, key: &[CellValue]) -> Result<u64, String> {
    let qualified_table = qualified_name(context.connector, connection_id, context.table)?;
    let predicates = context
        .key_columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let placeholder = context.connector.placeholder(connection_id, index + 1)?;
            Ok(format!(
                "{} = {placeholder}",
                context.connector.quote(connection_id, column)?
            ))
        })
        .collect::<Result<Vec<_>, String>>()?
        .join(" AND ");
    let params = key.iter().map(cell_to_param).collect::<Vec<_>>();
    let result = context.connector.query(
        connection_id,
        &format!("SELECT COUNT(*) FROM {qualified_table} WHERE {predicates}"),
        &params,
    )?;
    result
        .validate()
        .map_err(|error| format!("conflict lookup failed: {error}"))?;
    match result.rows.first().and_then(|row| row.0.first()) {
        Some(CellValue::Int64(count)) if *count >= 0 => Ok(*count as u64),
        Some(CellValue::Decimal(count)) => count
            .parse::<u64>()
            .map_err(|_| format!("invalid conflict lookup count: {count}")),
        _ => Err("conflict lookup did not return a non-negative count".into()),
    }
}

fn write_statements(
    connector: &dyn TableCopyConnector,
    target_id: &str,
    table: &str,
    columns: &[String],
    key_indices: &[usize],
    written: &[PlannedWrite],
) -> Result<Vec<ParameterizedTransactionStatement>, String> {
    let qualified_table = qualified_name(connector, target_id, table)?;
    let mut statements = Vec::new();
    let column_sql = columns
        .iter()
        .map(|column| connector.quote(target_id, column))
        .collect::<Result<Vec<_>, _>>()?
        .join(", ");
    let insert_placeholders = (1..=columns.len())
        .map(|index| connector.placeholder(target_id, index))
        .collect::<Result<Vec<_>, _>>()?
        .join(", ");
    // Conflict keys locate the existing row; keep its identity (including
    // collation-equivalent key values) and any columns not selected for copy.
    let value_indices: Vec<usize> = (0..columns.len())
        .filter(|index| !key_indices.contains(index))
        .collect();
    let assignments = value_indices
        .iter()
        .enumerate()
        .map(|(index, column_index)| {
            Ok(format!(
                "{} = {}",
                connector.quote(target_id, &columns[*column_index])?,
                connector.placeholder(target_id, index + 1)?
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let assignments = if assignments.is_empty() {
        let key = connector.quote(target_id, &columns[key_indices[0]])?;
        format!("{key} = {key}")
    } else {
        assignments.join(", ")
    };
    let update_predicate = key_indices
        .iter()
        .enumerate()
        .map(|(index, column_index)| {
            Ok(format!(
                "{} = {}",
                connector.quote(target_id, &columns[*column_index])?,
                connector.placeholder(target_id, value_indices.len() + index + 1)?
            ))
        })
        .collect::<Result<Vec<_>, String>>()?
        .join(" AND ");

    for write in written {
        let statement = if write.replace_existing {
            let key = row_key(&write.row, key_indices)?;
            let mut params: Vec<QueryParam> = value_indices
                .iter()
                .map(|index| cell_to_param(&write.row.0[*index]))
                .collect();
            params.extend(key.iter().map(cell_to_param));
            ParameterizedTransactionStatement {
                sql: format!("UPDATE {qualified_table} SET {assignments} WHERE {update_predicate}"),
                params,
                expect_affected_rows: true,
                max_affected_rows: Some(1),
            }
        } else {
            ParameterizedTransactionStatement {
                sql: format!("INSERT INTO {qualified_table} ({column_sql}) VALUES ({insert_placeholders})"),
                params: write.row.0.iter().map(cell_to_param).collect(),
                expect_affected_rows: true,
                max_affected_rows: None,
            }
        };
        statements.push(statement);
    }
    Ok(statements)
}

fn select_sql(
    connector: &dyn TableCopyConnector,
    connection_id: &str,
    table: &str,
    columns: &[String],
) -> Result<String, String> {
    let qualified = qualified_name(connector, connection_id, table)?;
    if columns.is_empty() {
        return Ok(format!("SELECT * FROM {qualified}"));
    }
    let column_sql = columns
        .iter()
        .map(|column| connector.quote(connection_id, column))
        .collect::<Result<Vec<_>, _>>()?
        .join(", ");
    Ok(format!("SELECT {column_sql} FROM {qualified}"))
}

fn qualified_name(connector: &dyn TableCopyConnector, connection_id: &str, table: &str) -> Result<String, String> {
    let parts: Vec<&str> = table
        .split('.')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        return Err("choose at least one table".into());
    }
    parts
        .into_iter()
        .map(|part| connector.quote(connection_id, part))
        .collect::<Result<Vec<_>, _>>()
        .map(|quoted| quoted.join("."))
}

fn row_key(row: &Row, indices: &[usize]) -> Result<Vec<CellValue>, String> {
    indices
        .iter()
        .map(|index| {
            row.0
                .get(*index)
                .cloned()
                .ok_or_else(|| "row is missing a conflict key value".to_owned())
        })
        .collect()
}

fn format_key(key: &[CellValue]) -> String {
    key.iter().map(cell_text).collect::<Vec<_>>().join(" | ")
}

fn cell_to_param(cell: &CellValue) -> QueryParam {
    match cell {
        CellValue::Null => QueryParam::Null,
        CellValue::Bool(value) => QueryParam::Bool(*value),
        CellValue::Int64(value) => QueryParam::Int64(*value),
        CellValue::Float64(value) => QueryParam::Float64(*value),
        CellValue::Decimal(value) => QueryParam::Decimal(value.clone()),
        CellValue::Text(value) => QueryParam::Text(value.clone()),
        CellValue::Bytes(value) => QueryParam::Bytes(value.clone()),
        CellValue::Uuid(value) => QueryParam::Uuid(value.clone()),
        CellValue::DateTime(value) => QueryParam::DateTime(value.clone()),
        CellValue::Timestamp(value) | CellValue::TimestampTz(value) => QueryParam::DateTime(value.clone()),
        CellValue::TimeTz(value) | CellValue::Time(value) => QueryParam::Time(value.clone()),
        CellValue::Date(value) => QueryParam::DateTime(value.clone()),
        CellValue::Interval(value) => QueryParam::Interval(value.clone()),
        CellValue::Inet(value) => QueryParam::Inet(value.clone()),
        CellValue::Json(value) => QueryParam::Json(value.clone()),
    }
}

fn cell_text(cell: &CellValue) -> String {
    match cell {
        CellValue::Null => String::new(),
        CellValue::Bool(value) => value.to_string(),
        CellValue::Int64(value) => value.to_string(),
        CellValue::Float64(value) => value.to_string(),
        CellValue::Decimal(value)
        | CellValue::Text(value)
        | CellValue::Uuid(value)
        | CellValue::DateTime(value)
        | CellValue::Timestamp(value)
        | CellValue::TimestampTz(value)
        | CellValue::TimeTz(value)
        | CellValue::Date(value)
        | CellValue::Time(value)
        | CellValue::Interval(value)
        | CellValue::Inet(value) => value.clone(),
        CellValue::Bytes(value) => String::from_utf8_lossy(value).into_owned(),
        CellValue::Json(value) => value.to_string(),
    }
}

fn render_csv(columns: &[String], rows: &[Vec<String>]) -> String {
    let mut out = columns
        .iter()
        .map(|column| csv_cell(column))
        .collect::<Vec<_>>()
        .join(",");
    out.push('\n');
    for row in rows {
        out.push_str(&row.iter().map(|cell| csv_cell(cell)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

fn csv_cell(value: &str) -> String {
    if value.contains([',', '"', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn render_json(columns: &[String], rows: &[Vec<String>]) -> String {
    let mut objects = Vec::new();
    for row in rows {
        let fields = columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let value = row.get(index).map(String::as_str).unwrap_or("");
                format!("\"{}\":\"{}\"", json_escape(column), json_escape(value))
            })
            .collect::<Vec<_>>()
            .join(",");
        objects.push(format!("{{{fields}}}"));
    }
    format!("[{}]", objects.join(","))
}

fn json_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
#[path = "tests/table_copy_tests.rs"]
mod tests;
