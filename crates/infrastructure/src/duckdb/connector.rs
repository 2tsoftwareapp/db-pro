use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::driver::ensure_driver;
use super::value_format::{format_date, format_interval, format_time, format_timestamp, type_name};
use async_trait::async_trait;
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionHandle};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{CellValue, ColumnMeta, QueryParam, QueryResult, Row};
use db_pro_core::domain::schema::{Column as SchemaColumn, IntrospectResult, PrimaryKey, Schema, Table, View};
use db_pro_core::ports::{
    DbConnector, SqlDialect, TransactionFailure, TransactionFailureOutcome, TransactionFailurePhase,
    TransactionStatementResult,
};
use duckdb::core::LogicalTypeId;
use duckdb::types::Value as DuckValue;
use duckdb::{params_from_iter, Connection};

pub(super) struct DuckDbDialect;
impl SqlDialect for DuckDbDialect {
    fn placeholder(&self, _index: usize) -> String {
        "?".to_owned()
    }
    fn quote_identifier(&self, name: &str) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

struct ActiveConnection {
    conn: Arc<Mutex<Connection>>,
    interrupt: Arc<duckdb::InterruptHandle>,
    cancel: Arc<CancelState>,
}

/// DuckDB drops an interrupt that arrives before the statement starts. `cancel` records the
/// request while an operation is queued or running so that the operation can honor it on start.
#[derive(Default)]
struct CancelState {
    in_flight: AtomicUsize,
    requested: AtomicBool,
}

/// Counts one operation as in flight for its whole life, including when the task panics.
struct InFlight(Arc<CancelState>);

impl InFlight {
    fn begin(state: &Arc<CancelState>) -> Self {
        state.in_flight.fetch_add(1, Ordering::SeqCst);
        Self(Arc::clone(state))
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.in_flight.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct DuckDbConnector {
    connections: std::sync::RwLock<HashMap<u64, ActiveConnection>>,
    next_id: AtomicU64,
}

impl Default for DuckDbConnector {
    fn default() -> Self {
        Self::new()
    }
}

impl DuckDbConnector {
    pub fn new() -> Self {
        Self {
            connections: std::sync::RwLock::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    fn get(&self, handle: &ConnectionHandle) -> Result<Arc<Mutex<Connection>>, DbError> {
        self.connections
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&handle.0)
            .map(|active| active.conn.clone())
            .ok_or_else(|| DbError::ConnectionFailed(format!("unknown DuckDB connection handle {}", handle.0)))
    }

    fn get_interrupt(
        &self,
        handle: &ConnectionHandle,
    ) -> Result<(Arc<duckdb::InterruptHandle>, Arc<CancelState>), DbError> {
        self.connections
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&handle.0)
            .map(|active| (active.interrupt.clone(), active.cancel.clone()))
            .ok_or_else(|| DbError::ConnectionFailed(format!("unknown DuckDB connection handle {}", handle.0)))
    }

    /// Runs a blocking DuckDB operation off the async runtime's worker threads.
    async fn with_conn<F, T>(&self, handle: &ConnectionHandle, f: F) -> Result<T, DbError>
    where
        F: FnOnce(&Connection) -> Result<T, DbError> + Send + 'static,
        T: Send + 'static,
    {
        let conn = self.get(handle)?;
        let (_, cancel) = self.get_interrupt(handle)?;
        // Counted before the task is queued, so a cancel arriving before it starts is seen.
        let in_flight = InFlight::begin(&cancel);
        tokio::task::spawn_blocking(move || {
            let _in_flight = in_flight;
            let guard = conn.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if cancel.requested.swap(false, Ordering::SeqCst) {
                return Err(DbError::DataFailed("query cancelled before it started".to_owned()));
            }
            let outcome = f(&guard);
            // A cancel aimed at this operation is spent, so it must not poison the next one.
            cancel.requested.store(false, Ordering::SeqCst);
            outcome
        })
        .await
        .map_err(|error| DbError::ConnectionFailed(format!("DuckDB task panicked: {error}")))?
    }
}

/// Rejected before the driver is fetched, so a blank form never starts a download.
fn require_database(database: &str) -> Result<(), DbError> {
    if database.trim().is_empty() {
        return Err(DbError::ConnectionFailed(
            "DuckDB database path is empty; choose a file or select in-memory explicitly".into(),
        ));
    }
    Ok(())
}

/// `":memory:"`/`"memory:"` opens an in-memory session; anything else is a file path.
fn open_connection(database: &str) -> Result<Connection, DbError> {
    let database = database.trim();
    if database.eq_ignore_ascii_case(":memory:") || database.eq_ignore_ascii_case("memory:") {
        return Connection::open_in_memory().map_err(|error| DbError::ConnectionFailed(format!("{error}")));
    }
    Connection::open(database).map_err(|error| DbError::ConnectionFailed(format!("{error}")))
}

fn query_param_to_value(param: &QueryParam) -> DuckValue {
    match param {
        QueryParam::Null => DuckValue::Null,
        QueryParam::Bool(value) => DuckValue::Boolean(*value),
        QueryParam::Int64(value) => DuckValue::BigInt(*value),
        QueryParam::Float64(value) => DuckValue::Double(*value),
        QueryParam::Decimal(value)
        | QueryParam::Text(value)
        | QueryParam::Uuid(value)
        | QueryParam::DateTime(value)
        | QueryParam::Time(value)
        | QueryParam::Interval(value)
        | QueryParam::Inet(value) => DuckValue::Text(value.clone()),
        QueryParam::Bytes(value) => DuckValue::Blob(value.clone()),
        QueryParam::Json(value) => DuckValue::Text(value.to_string()),
    }
}

fn duck_value_to_cell(value: DuckValue) -> CellValue {
    match value {
        DuckValue::Null => CellValue::Null,
        DuckValue::Boolean(value) => CellValue::Bool(value),
        DuckValue::TinyInt(v) => CellValue::Int64(v.into()),
        DuckValue::SmallInt(v) => CellValue::Int64(v.into()),
        DuckValue::Int(v) => CellValue::Int64(v.into()),
        DuckValue::BigInt(v) => CellValue::Int64(v),
        DuckValue::HugeInt(v) => CellValue::Text(v.to_string()),
        DuckValue::UTinyInt(v) => CellValue::Int64(v.into()),
        DuckValue::USmallInt(v) => CellValue::Int64(v.into()),
        DuckValue::UInt(v) => CellValue::Int64(v.into()),
        DuckValue::UBigInt(v) => i64::try_from(v)
            .map(CellValue::Int64)
            .unwrap_or_else(|_| CellValue::Text(v.to_string())),
        DuckValue::UHugeInt(v) => CellValue::Text(v.to_string()),
        DuckValue::Float(v) => CellValue::Float64(v.into()),
        DuckValue::Double(v) => CellValue::Float64(v),
        DuckValue::Decimal(v) => CellValue::Decimal(v.to_string()),
        DuckValue::Timestamp(unit, raw) => CellValue::Timestamp(format_timestamp(unit, raw)),
        DuckValue::Text(v) => CellValue::Text(v),
        DuckValue::Blob(v) => CellValue::Bytes(v),
        DuckValue::Geometry(v) => CellValue::Bytes(v),
        DuckValue::Date32(days) => CellValue::Date(format_date(days)),
        DuckValue::Time64(unit, raw) => CellValue::Time(format_time(unit, raw)),
        DuckValue::Interval { months, days, nanos } => CellValue::Interval(format_interval(months, days, nanos)),
        DuckValue::List(_)
        | DuckValue::Enum(_)
        | DuckValue::Struct(_)
        | DuckValue::Array(_)
        | DuckValue::Map(_)
        | DuckValue::Union(_) => CellValue::Text(format!("{value:?}")),
        // `duckdb::types::Value` is `#[non_exhaustive]`; any future variant falls back to Text.
        _ => CellValue::Text(format!("{value:?}")),
    }
}

fn run_query(conn: &Connection, sql: &str, params: &[QueryParam]) -> Result<QueryResult, DbError> {
    let started = std::time::Instant::now();
    let mut statement = conn
        .prepare(sql)
        .map_err(|error| DbError::QuerySyntax(format!("{error}")))?;
    let bind_values: Vec<DuckValue> = params.iter().map(query_param_to_value).collect();
    let mut rows_handle = statement
        .query(params_from_iter(bind_values))
        .map_err(|error| DbError::QueryFailed(format!("{error}")))?;
    let (column_names, column_types): (Vec<String>, Vec<(String, bool)>) = rows_handle
        .as_ref()
        .map(|stmt| {
            let names = stmt.column_names();
            let types = (0..names.len())
                .map(|index| {
                    let logical_type = stmt.column_logical_type(index);
                    let is_timestamptz = logical_type.id() == LogicalTypeId::TimestampTZ;
                    (type_name(&logical_type), is_timestamptz)
                })
                .collect();
            (names, types)
        })
        .unwrap_or_default();

    let mut rows = Vec::new();
    while let Some(row) = rows_handle
        .next()
        .map_err(|error| DbError::QueryFailed(format!("{error}")))?
    {
        let mut cells = Vec::with_capacity(column_names.len());
        for (index, (_, is_timestamptz)) in column_types.iter().enumerate() {
            let value: DuckValue = row
                .get(index)
                .map_err(|error| DbError::QueryFailed(format!("{error}")))?;
            let mut cell = duck_value_to_cell(value);
            // DuckDB hands TIMESTAMPTZ over as a UTC instant; say so rather than show it as local.
            if let CellValue::Timestamp(text) = &mut cell {
                if *is_timestamptz {
                    text.push_str("+00");
                }
            }
            cells.push(cell);
        }
        rows.push(Row(cells));
    }

    let columns = column_names
        .into_iter()
        .zip(column_types)
        .map(|(name, (data_type, _))| ColumnMeta {
            name,
            data_type,
            nullable: true,
        })
        .collect();
    let row_count = rows.len() as u64;
    Ok(QueryResult {
        columns,
        rows,
        row_count,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

fn transaction_not_started(statement_count: usize, error: DbError) -> TransactionFailure {
    TransactionFailure {
        phase: TransactionFailurePhase::Begin,
        statement_index: statement_count,
        outcome: TransactionFailureOutcome::NotStarted,
        results: Vec::new(),
        error,
    }
}

fn rollback_outcome(conn: &Connection) -> TransactionFailureOutcome {
    match conn.execute_batch("ROLLBACK") {
        Ok(()) => TransactionFailureOutcome::RolledBack,
        Err(_) => TransactionFailureOutcome::Unknown,
    }
}

/// DuckDB ends the transaction itself when COMMIT fails, so the follow-up
/// ROLLBACK reports that none is active. Nothing was persisted in that case.
/// (`Connection::is_autocommit` cannot tell: it always returns `true` here.)
fn commit_failure_outcome(conn: &Connection) -> TransactionFailureOutcome {
    match conn.execute_batch("ROLLBACK") {
        Ok(()) => TransactionFailureOutcome::RolledBack,
        Err(error) if error.to_string().contains("no transaction is active") => TransactionFailureOutcome::RolledBack,
        Err(_) => TransactionFailureOutcome::Unknown,
    }
}

// allow: `TransactionFailure` carries the partial results by design of the port.
#[allow(clippy::result_large_err)]
fn run_transaction(
    conn: &Connection,
    statements: &[String],
    read_statements: &[bool],
) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
    conn.execute_batch("BEGIN TRANSACTION")
        .map_err(|error| transaction_not_started(statements.len(), DbError::DataFailed(format!("{error}"))))?;
    let mut results = Vec::with_capacity(statements.len());
    for (index, sql) in statements.iter().enumerate() {
        let outcome = if read_statements.get(index).copied().unwrap_or(false) {
            run_query(conn, sql, &[]).map(TransactionStatementResult::Query)
        } else {
            let started = std::time::Instant::now();
            conn.execute(sql, [])
                .map(|affected| TransactionStatementResult::Affected {
                    row_count: affected as u64,
                    duration_ms: started.elapsed().as_millis() as u64,
                })
                .map_err(|error| DbError::DataFailed(format!("{error}")))
        };
        match outcome {
            Ok(result) => results.push(result),
            Err(error) => {
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Statement,
                    statement_index: index,
                    outcome: rollback_outcome(conn),
                    results,
                    error,
                })
            }
        }
    }
    if let Err(error) = conn.execute_batch("COMMIT") {
        return Err(TransactionFailure {
            phase: TransactionFailurePhase::Commit,
            statement_index: statements.len(),
            outcome: commit_failure_outcome(conn),
            results,
            error: DbError::DataFailed(format!("{error}")),
        });
    }
    Ok(results)
}

fn introspect_schemas(conn: &Connection) -> Result<Vec<Schema>, DbError> {
    let mut stmt = conn
        .prepare("SELECT schema_name FROM duckdb_schemas() WHERE NOT internal AND schema_name != 'pg_catalog'")
        .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))?;
    stmt.query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))?
        .map(|row| row.map(|name| Schema { name }))
        .collect::<Result<_, _>>()
        .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))
}

fn introspect_tables(conn: &Connection) -> Result<Vec<Table>, DbError> {
    let mut stmt = conn
        .prepare("SELECT schema_name, table_name, estimated_size FROM duckdb_tables() WHERE NOT internal")
        .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))?;
    stmt.query_map([], |row| {
        Ok(Table {
            schema: row.get::<_, String>(0)?,
            name: row.get::<_, String>(1)?,
            row_count: row.get::<_, Option<i64>>(2)?.map(|n| n.max(0) as u64),
        })
    })
    .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))?
    .collect::<Result<_, _>>()
    .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))
}

fn introspect_views(conn: &Connection) -> Result<Vec<View>, DbError> {
    let mut stmt = conn
        .prepare("SELECT schema_name, view_name, sql FROM duckdb_views() WHERE NOT internal")
        .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))?;
    stmt.query_map([], |row| {
        Ok(View {
            schema: row.get::<_, String>(0)?,
            name: row.get::<_, String>(1)?,
            definition: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            kind: Default::default(),
        })
    })
    .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))?
    .collect::<Result<_, _>>()
    .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))
}

fn introspect_columns(conn: &Connection) -> Result<Vec<SchemaColumn>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT schema_name, table_name, column_name, column_index, data_type, is_nullable, column_default \
             FROM duckdb_columns() WHERE NOT internal ORDER BY table_name, column_index",
        )
        .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))?;
    stmt.query_map([], |row| {
        Ok(SchemaColumn {
            schema: row.get(0)?,
            table_name: row.get(1)?,
            name: row.get(2)?,
            ordinal: row.get::<_, i64>(3)? as usize,
            data_type: row.get(4)?,
            nullable: row.get(5)?,
            default: row.get(6)?,
            is_primary_key: false,
            is_unique: false,
            ..Default::default()
        })
    })
    .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))?
    .collect::<Result<_, _>>()
    .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))
}

fn introspect_primary_keys(conn: &Connection) -> Result<Vec<PrimaryKey>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT schema_name, table_name, constraint_name, array_to_string(constraint_column_names, ',') \
             FROM duckdb_constraints() WHERE constraint_type = 'PRIMARY KEY'",
        )
        .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))?;
    stmt.query_map([], |row| {
        let joined_columns: String = row.get::<_, Option<String>>(3)?.unwrap_or_default();
        Ok(PrimaryKey {
            schema: row.get::<_, String>(0)?,
            table_name: row.get::<_, String>(1)?,
            constraint_name: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            columns: joined_columns
                .split(',')
                .filter(|c| !c.is_empty())
                .map(str::to_owned)
                .collect(),
        })
    })
    .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))?
    .collect::<Result<_, _>>()
    .map_err(|error| DbError::IntrospectionFailed(format!("{error}")))
}

#[async_trait]
impl DbConnector for DuckDbConnector {
    async fn connect(&self, config: &ConnectionConfig, _password: &str) -> Result<ConnectionHandle, DbError> {
        require_database(&config.database)?;
        ensure_driver().await?;
        let database = config.database.clone();
        let conn = tokio::task::spawn_blocking(move || open_connection(&database))
            .await
            .map_err(|error| DbError::ConnectionFailed(format!("DuckDB task panicked: {error}")))??;
        let interrupt = conn.interrupt_handle();
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        self.connections
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                id,
                ActiveConnection {
                    conn: Arc::new(Mutex::new(conn)),
                    interrupt,
                    cancel: Arc::default(),
                },
            );
        Ok(ConnectionHandle::new(id))
    }

    async fn disconnect(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        self.connections
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&handle.0);
        Ok(())
    }

    async fn test_connection(&self, config: &ConnectionConfig, _password: &str) -> Result<(), DbError> {
        require_database(&config.database)?;
        ensure_driver().await?;
        let database = config.database.clone();
        tokio::task::spawn_blocking(move || {
            let conn = open_connection(&database)?;
            conn.execute("SELECT 1", [])
                .map_err(|error| DbError::ConnectionFailed(format!("{error}")))?;
            Ok(())
        })
        .await
        .map_err(|error| DbError::ConnectionFailed(format!("DuckDB task panicked: {error}")))?
    }

    async fn query(&self, handle: &ConnectionHandle, sql: &str, params: &[QueryParam]) -> Result<QueryResult, DbError> {
        let sql = sql.to_owned();
        let params = params.to_vec();
        self.with_conn(handle, move |conn| run_query(conn, &sql, &params)).await
    }

    async fn execute(&self, handle: &ConnectionHandle, sql: &str, params: &[QueryParam]) -> Result<u64, DbError> {
        let sql = sql.to_owned();
        let bind_values: Vec<DuckValue> = params.iter().map(query_param_to_value).collect();
        self.with_conn(handle, move |conn| {
            conn.execute(&sql, params_from_iter(bind_values))
                .map(|affected| affected as u64)
                .map_err(|error| DbError::DataFailed(format!("{error}")))
        })
        .await
    }

    async fn cancel(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        let (interrupt, cancel) = self.get_interrupt(handle)?;
        // Only while something is in flight: a cancel on an idle connection must not hit a later query.
        if cancel.in_flight.load(Ordering::SeqCst) > 0 {
            cancel.requested.store(true, Ordering::SeqCst);
        }
        interrupt.interrupt();
        Ok(())
    }

    async fn execute_batch(&self, handle: &ConnectionHandle, statements: &[String]) -> Result<u64, DbError> {
        let statements = statements.to_vec();
        self.with_conn(handle, move |conn| {
            let mut affected = 0u64;
            conn.execute_batch("BEGIN TRANSACTION")
                .map_err(|error| DbError::DataFailed(format!("{error}")))?;
            for statement in &statements {
                match conn.execute(statement, []) {
                    Ok(rows) => affected += rows as u64,
                    Err(error) => {
                        let _ = conn.execute_batch("ROLLBACK");
                        return Err(DbError::DataFailed(format!("{error}")));
                    }
                }
            }
            conn.execute_batch("COMMIT")
                .map_err(|error| DbError::DataFailed(format!("{error}")))?;
            Ok(affected)
        })
        .await
    }

    async fn execute_transaction(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        let statement_count = statements.len();
        // Resolved up front so a missing handle is reported as never started.
        self.get(handle)
            .map_err(|error| transaction_not_started(statement_count, error))?;
        let statements = statements.to_vec();
        let read_statements = read_statements.to_vec();
        self.with_conn(handle, move |conn| {
            Ok(run_transaction(conn, &statements, &read_statements))
        })
        .await
        // Only a panicked task gets here, so what reached the database is unknown.
        .map_err(|error| TransactionFailure {
            phase: TransactionFailurePhase::Statement,
            statement_index: statement_count,
            outcome: TransactionFailureOutcome::Unknown,
            results: Vec::new(),
            error,
        })?
    }

    async fn introspect(&self, handle: &ConnectionHandle) -> Result<IntrospectResult, DbError> {
        self.with_conn(handle, |conn| {
            let mut result = IntrospectResult::empty();
            result.schemas = introspect_schemas(conn)?;
            result.tables = introspect_tables(conn)?;
            result.views = introspect_views(conn)?;
            result.columns = introspect_columns(conn)?;
            result.primary_keys = introspect_primary_keys(conn)?;
            Ok(result)
        })
        .await
    }

    async fn explain(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        analyze: bool,
    ) -> Result<serde_json::Value, DbError> {
        let prefix = if analyze { "EXPLAIN ANALYZE " } else { "EXPLAIN " };
        let explain_sql = format!("{prefix}{sql}");
        let params = params.to_vec();
        let result = self
            .with_conn(handle, move |conn| run_query(conn, &explain_sql, &params))
            .await?;
        let lines: Vec<String> = result
            .rows
            .iter()
            .filter_map(|row| row.0.last())
            .map(|cell| match cell {
                CellValue::Text(text) => text.clone(),
                other => format!("{other:?}"),
            })
            .collect();
        Ok(serde_json::json!({ "plan": lines }))
    }

    fn dialect(&self, _handle: &ConnectionHandle) -> Result<Box<dyn SqlDialect>, DbError> {
        Ok(Box::new(DuckDbDialect))
    }
}

#[cfg(test)]
#[path = "tests/connector_tests.rs"]
mod tests;
