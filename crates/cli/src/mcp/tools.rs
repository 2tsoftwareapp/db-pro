use std::future::Future;
use std::time::Duration;

use db_pro_core::domain::safety::{classify_statement_safety_for_driver, StatementSafety};
use db_pro_runtime::{DbErrorDto, DbProRuntime, QueryApi, TableSummary};
use serde_json::{json, Value};

use super::protocol::ToolDef;

pub fn definitions() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "list_schemas",
            description: "List every schema on the connection.",
            input_schema: json!({"type": "object", "properties": {}}),
        },
        ToolDef {
            name: "describe_table",
            description: "Describe a table's columns, primary key, and foreign keys.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "schema": {"type": "string"},
                    "table": {"type": "string"},
                },
                "required": ["schema", "table"],
            }),
        },
        ToolDef {
            name: "explain_query",
            description: "Return the database's query plan for a SQL statement, without running it.",
            input_schema: json!({
                "type": "object",
                "properties": {"sql": {"type": "string"}},
                "required": ["sql"],
            }),
        },
        ToolDef {
            name: "run_readonly_query",
            description: "Run a read-only SQL statement and return its rows. Any statement that is not a \
                           plain read (INSERT/UPDATE/DELETE/DDL/...) is rejected.",
            input_schema: json!({
                "type": "object",
                "properties": {"sql": {"type": "string"}},
                "required": ["sql"],
            }),
        },
    ]
}

/// What to audit-log for a tool call: a short description of what it ran, independent of
/// whether it succeeded.
pub fn audit_detail(tool: &str, arguments: &Value) -> String {
    match tool {
        "describe_table" => format!(
            "{}.{}",
            arguments.get("schema").and_then(Value::as_str).unwrap_or(""),
            arguments.get("table").and_then(Value::as_str).unwrap_or("")
        ),
        "explain_query" | "run_readonly_query" => arguments.get("sql").and_then(Value::as_str).unwrap_or("").to_owned(),
        _ => String::new(),
    }
}

pub async fn dispatch(
    app: &DbProRuntime,
    connection_id: &str,
    driver: db_pro_core::domain::connection::DriverType,
    tool: &str,
    arguments: &Value,
    timeout: Duration,
    max_rows: u64,
) -> Result<Value, String> {
    match tool {
        "list_schemas" => list_schemas(app, connection_id).await,
        "describe_table" => describe_table(app, connection_id, arguments).await,
        "explain_query" => explain_query(app, connection_id, arguments, timeout).await,
        "run_readonly_query" => run_readonly_query(app, connection_id, driver, arguments, timeout, max_rows).await,
        other => Err(format!("unknown tool \"{other}\"")),
    }
}

fn required_str<'a>(arguments: &'a Value, field: &str) -> Result<&'a str, String> {
    arguments
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("missing required argument \"{field}\""))
}

fn dto_message(error: DbErrorDto) -> String {
    error.message
}

/// The gate `run_readonly_query` enforces unconditionally: only a plain read may run.
fn is_plain_read(sql: &str, driver: db_pro_core::domain::connection::DriverType) -> bool {
    matches!(
        classify_statement_safety_for_driver(sql, driver),
        Some(StatementSafety::Read)
    )
}

async fn list_schemas(app: &DbProRuntime, connection_id: &str) -> Result<Value, String> {
    let summary = app
        .schema_api()
        .introspect_summary(connection_id, false)
        .await
        .map_err(dto_message)?;
    Ok(json!({"schemas": summary.schemas}))
}

async fn describe_table(app: &DbProRuntime, connection_id: &str, arguments: &Value) -> Result<Value, String> {
    let schema = required_str(arguments, "schema")?;
    let table = required_str(arguments, "table")?;
    let summary = app
        .schema_api()
        .introspect_summary(connection_id, false)
        .await
        .map_err(dto_message)?;
    let found = summary
        .table_details
        .into_iter()
        .find(|candidate| candidate.schema == schema && candidate.name == table)
        .ok_or_else(|| format!("no table \"{schema}.{table}\" was found"))?;
    Ok(table_description(&found))
}

fn table_description(table: &TableSummary) -> Value {
    json!({
        "schema": table.schema,
        "table": table.name,
        "row_count": table.row_count,
        "columns": table.columns.iter().map(|column| json!({
            "name": column.name,
            "data_type": column.data_type,
            "nullable": column.nullable,
        })).collect::<Vec<_>>(),
        "primary_key": table.columns.iter()
            .filter(|column| column.is_primary_key)
            .map(|column| &column.name)
            .collect::<Vec<_>>(),
        "foreign_keys": table.foreign_keys.iter().map(|key| json!({
            "columns": key.from_columns,
            "references_schema": key.to_schema,
            "references_table": key.to_table,
            "references_columns": key.to_columns,
        })).collect::<Vec<_>>(),
    })
}

async fn explain_query(
    app: &DbProRuntime,
    connection_id: &str,
    arguments: &Value,
    timeout: Duration,
) -> Result<Value, String> {
    let sql = required_str(arguments, "sql")?;
    // `analyze: false`: a plan only, never executed, so this is safe for any statement shape.
    // The service rejects multi-statement input before it reaches the driver.
    let query_api = app.query_api();
    let plan = query_api.explain(connection_id, sql, &[], false, None);
    within(&query_api, connection_id, timeout, plan).await
}

/// How long a cancelled statement gets to stop before the timeout is reported anyway.
const CANCEL_SETTLE_TIME: Duration = Duration::from_secs(2);

/// Bounds a driver call by the server's `--timeout-ms`, cancelling the statement on expiry:
/// only dropping the future would leave it running on the database.
async fn within<T>(
    query_api: &QueryApi,
    connection_id: &str,
    timeout: Duration,
    call: impl Future<Output = Result<T, DbErrorDto>>,
) -> Result<T, String> {
    tokio::pin!(call);
    if let Ok(result) = tokio::time::timeout(timeout, &mut call).await {
        return result.map_err(dto_message);
    }
    let timed_out = format!("query timed out after {}ms", timeout.as_millis());
    if let Err(error) = query_api.cancel(connection_id).await {
        return Err(format!(
            "{timed_out}; it could not be cancelled and may still be running: {}",
            error.message
        ));
    }
    // Let the driver unwind; its result no longer matters.
    let _ = tokio::time::timeout(CANCEL_SETTLE_TIME, call).await;
    Err(timed_out)
}

async fn run_readonly_query(
    app: &DbProRuntime,
    connection_id: &str,
    driver: db_pro_core::domain::connection::DriverType,
    arguments: &Value,
    timeout: Duration,
    max_rows: u64,
) -> Result<Value, String> {
    let sql = required_str(arguments, "sql")?;
    if !is_plain_read(sql, driver) {
        return Err("only a read statement (SELECT, SHOW, EXPLAIN, ...) may run through run_readonly_query".to_owned());
    }
    let query_api = app.query_api();
    let execution = query_api.execute_page_with_params(connection_id, sql, &[], None, None, Some(max_rows));
    let page = within(&query_api, connection_id, timeout, execution).await?;
    Ok(json!({
        "columns": page.result.columns.iter().map(|column| &column.name).collect::<Vec<_>>(),
        "row_count": page.result.row_count,
        "truncated": page.truncated,
        "rows": page.result.rows,
    }))
}

#[cfg(test)]
#[path = "../tests/mcp_tools_tests.rs"]
mod tests;
