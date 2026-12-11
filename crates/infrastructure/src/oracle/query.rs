use super::schema_session::OracleSessionConnection;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{CellValue, ColumnMeta, QueryParam, QueryResult, Row};
use oracle_rs::{QueryResult as OracleQueryResult, Value};
use std::time::{Duration, Instant};

pub(crate) async fn execute(
    connection: &mut OracleSessionConnection,
    schema: Option<&str>,
    sql: &str,
    params: &[QueryParam],
    timeout: Duration,
    max_rows: u64,
) -> Result<QueryResult, DbError> {
    let started = Instant::now();
    let oracle_result = fetch_rows(connection, schema, sql, params, timeout, max_rows).await?;
    map_result(oracle_result, started)
}

pub(crate) async fn execute_page(
    connection: &mut OracleSessionConnection,
    schema: Option<&str>,
    sql: &str,
    params: &[QueryParam],
    timeout: Duration,
    max_rows: u64,
) -> Result<db_pro_core::domain::query::QueryResultPage, DbError> {
    let started = Instant::now();
    let mut oracle_result = fetch_rows(connection, schema, sql, params, timeout, max_rows.saturating_add(1)).await?;
    let truncated = oracle_result.has_more_rows || oracle_result.rows.len() as u64 > max_rows;
    oracle_result.rows.truncate(max_rows.min(usize::MAX as u64) as usize);
    let result = map_result(oracle_result, started)?;
    Ok(db_pro_core::domain::query::QueryResultPage {
        result,
        truncated,
        messages: Vec::new(),
    })
}

async fn fetch_rows(
    connection: &mut OracleSessionConnection,
    schema: Option<&str>,
    sql: &str,
    params: &[QueryParam],
    timeout: Duration,
    max_rows: u64,
) -> Result<OracleQueryResult, DbError> {
    let restore_schema = connection.select_query_schema(schema, timeout).await?;
    let query_result = fetch_pages(connection, sql, params, timeout, max_rows).await;
    let restore_result = if restore_schema {
        connection.restore_default_schema(timeout).await
    } else {
        Ok(())
    };
    match (query_result, restore_result) {
        (Ok(result), Ok(())) => Ok(result),
        (Err(query_error), Ok(())) => Err(query_error),
        (Ok(_), Err(restore_error)) => Err(DbError::QueryFailed(format!(
            "Oracle query completed but the connection schema could not be restored: {restore_error}"
        ))),
        (Err(query_error), Err(restore_error)) => Err(DbError::QueryFailed(format!(
            "Oracle query failed ({query_error}) and the connection schema could not be restored: {restore_error}"
        ))),
    }
}

async fn fetch_pages(
    connection: &OracleSessionConnection,
    sql: &str,
    params: &[QueryParam],
    timeout: Duration,
    max_rows: u64,
) -> Result<OracleQueryResult, DbError> {
    let mut result = tokio::time::timeout(timeout, connection.connection.execute(sql, &bind_values(params)))
        .await
        .map_err(|_| DbError::QueryTimeout {
            timeout_ms: timeout.as_millis() as u64,
        })?
        .map_err(|error| DbError::QueryFailed(format!("Oracle query failed: {error}")))?;
    while result.has_more_rows && (result.rows.len() as u64) < max_rows {
        let remaining = max_rows - result.rows.len() as u64;
        let page = tokio::time::timeout(
            timeout,
            connection.connection.fetch_more_after(
                result.cursor_id,
                &result.columns,
                remaining.min(1000) as u32,
                result.rows.last(),
            ),
        )
        .await
        .map_err(|_| DbError::QueryTimeout {
            timeout_ms: timeout.as_millis() as u64,
        })?
        .map_err(|error| DbError::QueryFailed(format!("Oracle fetch failed: {error}")))?;
        result.has_more_rows = page.has_more_rows;
        result.rows.extend(page.rows);
    }
    if result.has_more_rows {
        connection
            .connection
            .release_cursor_and_invalidate(result.cursor_id)
            .await;
    }
    Ok(result)
}

fn map_result(result: OracleQueryResult, started: Instant) -> Result<QueryResult, DbError> {
    let row_count = if result.columns.is_empty() {
        result.rows_affected
    } else {
        result.rows.len() as u64
    };
    let columns = result
        .columns
        .iter()
        .map(|column| ColumnMeta {
            name: column.name.clone(),
            data_type: format!("{:?}", column.oracle_type),
            nullable: column.nullable,
        })
        .collect();
    let rows = result
        .rows
        .into_iter()
        .map(|row| {
            Ok(Row(row
                .into_values()
                .into_iter()
                .zip(&result.columns)
                .map(|(value, column)| cell(value, &format!("{:?}", column.oracle_type)))
                .collect::<Result<Vec<_>, _>>()?))
        })
        .collect::<Result<Vec<_>, DbError>>()?;
    Ok(QueryResult {
        row_count,
        columns,
        rows,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

pub(super) fn bind_values(params: &[QueryParam]) -> Vec<Value> {
    params
        .iter()
        .map(|param| match param {
            QueryParam::Null => Value::Null,
            QueryParam::Bool(value) => Value::Boolean(*value),
            QueryParam::Int64(value) => Value::Integer(*value),
            QueryParam::Float64(value) => Value::Float(*value),
            QueryParam::Bytes(value) => Value::Bytes(value.clone()),
            QueryParam::Decimal(value) => Value::Number(oracle_rs::types::OracleNumber::new(value.clone())),
            QueryParam::Text(value)
            | QueryParam::Uuid(value)
            | QueryParam::DateTime(value)
            | QueryParam::Time(value)
            | QueryParam::Interval(value)
            | QueryParam::Inet(value) => Value::String(value.clone()),
            QueryParam::Json(value) => Value::String(value.to_string()),
        })
        .collect()
}

fn cell(value: Value, oracle_type: &str) -> Result<CellValue, DbError> {
    match value {
        Value::Null => Ok(CellValue::Null),
        Value::Boolean(value) => Ok(CellValue::Bool(value)),
        Value::Integer(value) => Ok(CellValue::Int64(value)),
        Value::Float(value) => Ok(CellValue::Float64(value)),
        Value::Number(value) => Ok(CellValue::Decimal(value.as_str().to_owned())),
        Value::Bytes(value) => Ok(CellValue::Bytes(value)),
        Value::Json(value) => Ok(CellValue::Json(value)),
        Value::Date(value) => Ok(CellValue::DateTime(format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            value.year, value.month, value.day, value.hour, value.minute, value.second
        ))),
        Value::Timestamp(value) => Ok(CellValue::Timestamp(format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:06}",
            value.year, value.month, value.day, value.hour, value.minute, value.second, value.microsecond
        ))),
        Value::String(value) if oracle_type.contains("Number") => Ok(value
            .parse::<i64>()
            .map(CellValue::Int64)
            .unwrap_or_else(|_| CellValue::Decimal(value))),
        Value::String(value) => Ok(CellValue::Text(value)),
        other => Err(DbError::Unsupported(format!(
            "Oracle value type is not supported: {other:?}"
        ))),
    }
}

#[cfg(test)]
#[path = "tests/query_tests.rs"]
mod tests;
