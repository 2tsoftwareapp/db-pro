use crate::server_changes::{validation, ServerSession, ServerTx};
use async_trait::async_trait;
use db_pro_core::application::subset_clone_service::MaskedSubset;
use db_pro_core::domain::change_journal::{ChangeCommand, ChangeEvent};
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionHandle, DriverType};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{QueryParam, QueryResult};
use db_pro_core::domain::schema::IntrospectResult;
use db_pro_core::domain::subset_clone::SubsetRequest;
use db_pro_core::domain::transaction_control::{self, SessionTransaction, TransactionControl};
use db_pro_core::ports::{
    DbConnector, ExecutionRevocation, ParameterizedTransactionStatement, SqlDialect, TransactionFailure,
    TransactionFailureOutcome, TransactionFailurePhase, TransactionStatementResult,
};
use sqlx::{Connection as _, Executor as _, PgPool, SqlSafeStr as _};
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// SQLx 0.9 requires an explicit audit for owned SQL. Caller-authored statements reach this
// connector through QueryService's safety-policy validation; data values stay in bind arguments.
use tokio::sync::RwLock;

/// One desktop connection should not open the driver's default pool (10) against
/// a large server, and introspection already runs its catalog reads together.
const PG_POOL_MAX_CONNECTIONS: u32 = 5;

/// How long the editor may wait to learn the transaction state after a failure.
const TRANSACTION_PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// `in_failed_sql_transaction`: only a rollback is accepted.
const FAILED_TRANSACTION_SQLSTATE: &str = "25P02";

type PgLease = crate::transaction_session::SessionLease<sqlx::pool::PoolConnection<sqlx::Postgres>>;

pub(crate) struct PostgresDialect;
impl SqlDialect for PostgresDialect {
    fn placeholder(&self, index: usize) -> String {
        format!("${index}")
    }
    fn quote_identifier(&self, name: &str) -> String {
        let escaped = name.replace('"', "\"\"");
        format!("\"{escaped}\"")
    }

    fn text_ilike(&self, column: &str, placeholder: &str) -> Option<String> {
        Some(format!("CAST({column} AS TEXT) ILIKE {placeholder} ESCAPE '\\'"))
    }

    /// Values without a native bind form (enums, inet, ranges, domains) and all
    /// temporal values are sent as text and cast by the server. That keeps the
    /// column's own operators, and reads a time without a zone the way psql does.
    fn filter_operand(&self, placeholder: &str, data_type: &str, param: QueryParam) -> (String, QueryParam) {
        let text = match param {
            QueryParam::Text(text) | QueryParam::DateTime(text) | QueryParam::Time(text) => text,
            // NaN and Infinity have no native numeric bind form either.
            QueryParam::Decimal(text) if super::query_mapper::is_special_decimal(&text) => text,
            param => return (placeholder.to_owned(), param),
        };
        let operand = super::type_cast::text_cast(placeholder, data_type).unwrap_or_else(|| placeholder.to_owned());
        (operand, QueryParam::Text(text))
    }

    fn update_value_matches(&self, column: &str, placeholder: &str, data_type: &str) -> String {
        if data_type.eq_ignore_ascii_case("json") || data_type.eq_ignore_ascii_case("jsonb") {
            format!("({column})::jsonb = ({placeholder})::jsonb")
        } else {
            format!("{column} = {}", super::type_cast::edit_operand(placeholder, data_type))
        }
    }

    fn update_value_expression(&self, placeholder: &str, data_type: &str) -> String {
        let cast = if data_type.eq_ignore_ascii_case("json") {
            "json"
        } else if data_type.eq_ignore_ascii_case("jsonb") {
            "jsonb"
        } else {
            return super::type_cast::edit_operand(placeholder, data_type);
        };
        format!("({placeholder})::{cast}")
    }
}

pub struct PoolEntry {
    changes: ServerSession,
    pub pool: PgPool,
    pub query_timeout: std::time::Duration,
    pub max_rows: u64,
    readonly: bool,
    /// Backends currently executing a query on this handle. Editor cancel and
    /// agent revocation each target only their own backends from an independent
    /// control connection.
    active_backends: Arc<Mutex<Vec<ActiveBackendPid>>>,
    /// Connection held from a successful `BEGIN` until `COMMIT` or `ROLLBACK`.
    open_session: crate::transaction_session::SessionSlot<sqlx::pool::PoolConnection<sqlx::Postgres>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ActiveBackendPid {
    operation_id: u64,
    pid: i32,
    terminate_on_cancel: bool,
}

fn cancel_backend_candidates(mut pids: Vec<ActiveBackendPid>, revocable_only: bool) -> Vec<ActiveBackendPid> {
    // Ownership is explicit: the editor Cancel button must not terminate a
    // hidden agent backend, and agent Stop must not terminate the user's editor query.
    pids.retain(|pid| pid.terminate_on_cancel == revocable_only);
    pids
}

/// Removes a backend pid when the query future ends, including on error.
struct ActiveBackend {
    active_backends: Arc<Mutex<Vec<ActiveBackendPid>>>,
    operation_id: u64,
}

impl Drop for ActiveBackend {
    fn drop(&mut self) {
        let mut pids = self.active_backends.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(index) = pids
            .iter()
            .position(|backend| backend.operation_id == self.operation_id)
        {
            pids.swap_remove(index);
        }
    }
}

pub struct PostgresConnector {
    pub(crate) meta_path: Option<std::path::PathBuf>,
    pools: RwLock<HashMap<u64, PoolEntry>>,
    next_id: AtomicU64,
    next_backend_operation_id: AtomicU64,
}

pub(crate) async fn with_query_timeout<T, F>(timeout: Duration, future: F) -> Result<T, DbError>
where
    F: Future<Output = Result<T, DbError>>,
{
    tokio::time::timeout(timeout, future)
        .await
        .map_err(|_| DbError::QueryTimeout {
            timeout_ms: timeout.as_millis() as u64,
        })?
}

/// Everything but `COMMIT` in an open transaction is undone when its session ends.
/// Outside one, the server may have finished the statement by itself.
fn undone_with_session(in_transaction: bool, control: Option<TransactionControl>) -> bool {
    in_transaction && control != Some(TransactionControl::Commit)
}

fn run_error(error: sqlx::Error, in_transaction: bool, control: Option<TransactionControl>) -> DbError {
    if undone_with_session(in_transaction, control) {
        crate::error::from_uncommitted(error)
    } else {
        crate::error::from_in_flight(error)
    }
}

/// Columns of a query, prepared with the types its arguments are encoded in.
pub(super) async fn describe_typed_query(
    conn: &mut sqlx::PgConnection,
    sql: &str,
    param_types: &[sqlx::postgres::PgTypeInfo],
) -> Result<Vec<db_pro_core::domain::query::ColumnMeta>, DbError> {
    conn.prepare_with(sqlx::AssertSqlSafe(sql.to_owned()).into_sql_str(), param_types)
        .await
        .map_err(crate::error::from_uncommitted)?;
    let describe = conn
        .describe(sqlx::AssertSqlSafe(sql.to_owned()).into_sql_str())
        .await
        .map_err(crate::error::from_uncommitted)?;
    Ok(super::query_mapper::columns_from_describe(&describe))
}

/// Prepare metadata with the encoded argument types before starting a bounded
/// stream, so returning capped rows never waits to describe an unused tail.
async fn fetch_typed_query(
    conn: &mut sqlx::PgConnection,
    sql: &str,
    pg_args: sqlx::postgres::PgArguments,
    param_types: &[sqlx::postgres::PgTypeInfo],
    max_rows: u64,
) -> Result<QueryResult, DbError> {
    let columns = describe_typed_query(conn, sql, param_types).await?;
    use futures_util::StreamExt;
    let mut stream = sqlx::query_with(sqlx::AssertSqlSafe(sql.to_owned()), pg_args).fetch(&mut *conn);
    let mut result_rows = Vec::with_capacity(max_rows.min(1024) as usize);
    while (result_rows.len() as u64) < max_rows {
        let pg_row = match stream.next().await {
            Some(Ok(row)) => row,
            Some(Err(e)) => return Err(crate::error::from_in_flight(e)),
            None => break,
        };
        let row = super::query_mapper::map_row(&pg_row, &columns)?;
        result_rows.push(row);
    }

    let row_count = result_rows.len() as u64;
    Ok(QueryResult {
        columns,
        rows: result_rows,
        row_count,
        duration_ms: 0,
    })
}

impl Default for PostgresConnector {
    fn default() -> Self {
        Self::new()
    }
}

impl PostgresConnector {
    pub fn new() -> Self {
        Self {
            meta_path: None,
            pools: RwLock::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            next_backend_operation_id: AtomicU64::new(1),
        }
    }

    pub async fn get_pool(&self, handle: &ConnectionHandle) -> Option<PgPool> {
        let pools = self.pools.read().await;
        pools.get(&handle.0).map(|entry| entry.pool.clone())
    }

    async fn track_backend(&self, handle_id: u64, pid: i32, terminate_on_cancel: bool) -> Option<ActiveBackend> {
        let pools = self.pools.read().await;
        let entry = pools.get(&handle_id)?;
        let active_backends = Arc::clone(&entry.active_backends);
        let operation_id = self.next_backend_operation_id.fetch_add(1, Ordering::SeqCst);
        active_backends
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(ActiveBackendPid {
                operation_id,
                pid,
                terminate_on_cancel,
            });
        drop(pools);
        Some(ActiveBackend {
            active_backends,
            operation_id,
        })
    }

    /// Install this run's search path and publish its backend for cancel.
    /// An autocommit run arms the lease: a dropped future must close the
    /// connection instead of pooling the session-wide path.
    ///
    /// A failed transaction refuses everything but a rollback, the backend pid
    /// lookup included, so a rollback on a held session goes out on its own.
    /// `COMMIT` keeps the lookup: PostgreSQL answers `COMMIT` in a failed
    /// transaction by rolling back without an error, which must not look like a commit.
    async fn begin_scoped_run(
        &self,
        handle_id: u64,
        lease: &mut PgLease,
        sql: &str,
        terminate_on_cancel: bool,
    ) -> Result<(Option<String>, Option<ActiveBackend>), DbError> {
        let in_transaction = lease.was_held();
        if in_transaction && transaction_control::recovers_failed_transaction(sql) {
            return Ok((None, None));
        }
        let prepared = async {
            let conn = std::ops::DerefMut::deref_mut(lease.conn());
            let backend_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
                .fetch_one(&mut *conn)
                .await
                .map_err(crate::error::from_uncommitted)?;
            let previous = if transaction_control::manages_transaction_only(sql) {
                None
            } else {
                super::search_path::push_session_search_path(conn, in_transaction).await?
            };
            Ok((backend_pid, previous))
        }
        .await;
        lease.note_loss(&prepared);
        let (backend_pid, previous) = prepared?;
        let active = self.track_backend(handle_id, backend_pid, terminate_on_cancel).await;
        if previous.is_some() && !in_transaction {
            lease.discard_if_abandoned();
        }
        Ok((previous, active))
    }

    /// Restore the previous search path, then combine it with the run's outcome.
    async fn finish_scoped_run<T>(
        lease: &mut PgLease,
        previous: Option<String>,
        in_transaction: bool,
        result: Result<T, DbError>,
    ) -> Result<T, DbError> {
        lease.note_loss(&result);
        let restored = {
            let conn = std::ops::DerefMut::deref_mut(lease.conn());
            super::search_path::pop_session_search_path(conn, previous, in_transaction).await
        };
        lease.note_loss(&restored);
        let combined = match (result, restored) {
            (result, Ok(())) => {
                lease.allow_reuse();
                result
            }
            // The server confirmed the statement before the session ended, and
            // autocommit made it final. The connection is closed, not reused.
            (Ok(value), Err(error)) if error.is_connection_lost() && !in_transaction => Ok(value),
            (result, restored) => super::search_path::combine(result, restored),
        };
        if combined.is_ok() {
            lease.succeed();
        }
        combined
    }

    async fn execute_batch_joined(
        &self,
        handle: &ConnectionHandle,
        lease: &mut PgLease,
        timeout: Duration,
        statements: &[String],
    ) -> Result<u64, DbError> {
        let in_transaction = lease.was_held();
        let result = {
            let conn = std::ops::DerefMut::deref_mut(lease.conn());
            let backend_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
                .fetch_one(&mut *conn)
                .await
                .map_err(crate::error::from_uncommitted)?;
            let _active = self.track_backend(handle.0, backend_pid, false).await;
            let previous = super::search_path::push_session_search_path(conn, in_transaction).await?;
            let deadline = std::time::Instant::now() + timeout;
            let mut total_affected: u64 = 0;
            let mut ran = Ok(());
            for statement in statements {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    ran = Err(DbError::QueryTimeout {
                        timeout_ms: timeout.as_millis() as u64,
                    });
                    break;
                }
                match tokio::time::timeout(
                    remaining,
                    sqlx::query(sqlx::AssertSqlSafe(statement.to_owned())).execute(&mut *conn),
                )
                .await
                {
                    Ok(Ok(result)) => match total_affected.checked_add(result.rows_affected()) {
                        Some(total) => total_affected = total,
                        None => {
                            ran = Err(DbError::Internal("batch affected-row count overflow".into()));
                            break;
                        }
                    },
                    Ok(Err(error)) => {
                        ran = Err(crate::error::from_uncommitted(error));
                        break;
                    }
                    Err(_) => {
                        ran = Err(DbError::QueryTimeout {
                            timeout_ms: timeout.as_millis() as u64,
                        });
                        break;
                    }
                }
            }
            let restored = super::search_path::pop_session_search_path(conn, previous, in_transaction).await;
            match ran {
                Ok(()) => super::search_path::combine(Ok(total_affected), restored),
                Err(error) => Err(error),
            }
        };
        // Keep the caller's transaction. A failed statement leaves it open.
        lease.succeed();
        result
    }

    async fn execute_parameterized_transaction_joined(
        &self,
        handle: &ConnectionHandle,
        lease: &mut PgLease,
        timeout: Duration,
        statements: &[ParameterizedTransactionStatement],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        let in_transaction = lease.was_held();
        let result = {
            let conn = std::ops::DerefMut::deref_mut(lease.conn());
            let backend_pid = match sqlx::query_scalar::<_, i32>("SELECT pg_backend_pid()")
                .fetch_one(&mut *conn)
                .await
            {
                Ok(pid) => pid,
                Err(error) => return Err(boundary_left_open(crate::error::from_uncommitted(error))),
            };
            let _active = self.track_backend(handle.0, backend_pid, false).await;
            let previous = match super::search_path::push_session_search_path(conn, in_transaction).await {
                Ok(previous) => previous,
                Err(error) => return Err(boundary_left_open(error)),
            };
            let savepoint = crate::transaction_session::savepoint_name();
            if let Err(error) = sqlx::query(sqlx::AssertSqlSafe(format!("SAVEPOINT {savepoint}")))
                .execute(&mut *conn)
                .await
            {
                let _ = super::search_path::pop_session_search_path(conn, previous, in_transaction).await;
                return Err(boundary_left_open(crate::error::from_uncommitted(error)));
            }
            let deadline = std::time::Instant::now() + timeout;
            let mut results = Vec::with_capacity(statements.len());
            let mut failure = None;
            for (index, statement) in statements.iter().enumerate() {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    failure = Some(left_open(
                        index,
                        std::mem::take(&mut results),
                        DbError::QueryTimeout {
                            timeout_ms: timeout.as_millis() as u64,
                        },
                    ));
                    break;
                }
                let execution = tokio::time::timeout(remaining, async {
                    let mut args = sqlx::postgres::PgArguments::default();
                    super::query_mapper::bind_params(&statement.params, &mut args)?;
                    let affected = sqlx::query_with(sqlx::AssertSqlSafe(statement.sql.clone()), args)
                        .execute(&mut *conn)
                        .await
                        .map_err(crate::error::from_uncommitted)?
                        .rows_affected();
                    Ok::<u64, DbError>(affected)
                })
                .await;
                let affected = match execution {
                    Ok(Ok(affected)) => affected,
                    Ok(Err(error)) => {
                        failure = Some(left_open(index, std::mem::take(&mut results), error));
                        break;
                    }
                    Err(_) => {
                        failure = Some(left_open(
                            index,
                            std::mem::take(&mut results),
                            DbError::QueryTimeout {
                                timeout_ms: timeout.as_millis() as u64,
                            },
                        ));
                        break;
                    }
                };
                if statement.expect_affected_rows && affected == 0 {
                    let error = DbError::Conflict("table mutation affected no rows".into());
                    failure = Some(left_open(index, std::mem::take(&mut results), error));
                    break;
                }
                if statement.max_affected_rows.is_some_and(|maximum| affected > maximum) {
                    let error = DbError::Internal(format!(
                        "table mutation affected {affected} rows; expected at most {}",
                        statement.max_affected_rows.unwrap_or_default()
                    ));
                    failure = Some(left_open(index, std::mem::take(&mut results), error));
                    break;
                }
                results.push(TransactionStatementResult::Affected {
                    row_count: affected,
                    duration_ms: 0,
                });
            }
            if let Some(mut failure) = failure {
                let rollback = sqlx::query(sqlx::AssertSqlSafe(format!("ROLLBACK TO SAVEPOINT {savepoint}")))
                    .execute(&mut *conn)
                    .await
                    .map_err(crate::error::from_uncommitted);
                let _ = super::search_path::pop_session_search_path(conn, previous, in_transaction).await;
                if let Err(rollback_error) = rollback {
                    // Undoing the savepoint is the only thing that keeps the caller's
                    // outer transaction usable after a failed statement. When that undo
                    // cannot be confirmed, neither outcome may be claimed and the
                    // connection must not stay in the tab's slot as if it could.
                    failure.outcome = TransactionFailureOutcome::Unknown;
                    failure.error = DbError::Internal(format!(
                        "{}; savepoint rollback failed: {rollback_error}",
                        failure.error
                    ));
                    lease.discard_if_abandoned();
                    return Err(failure);
                }
                return Err(failure);
            }
            if let Err(error) = sqlx::query(sqlx::AssertSqlSafe(format!("RELEASE SAVEPOINT {savepoint}")))
                .execute(&mut *conn)
                .await
            {
                let _ = super::search_path::pop_session_search_path(conn, previous, in_transaction).await;
                return Err(left_open(
                    statements.len(),
                    results,
                    crate::error::from_uncommitted(error),
                ));
            }
            let restored = super::search_path::pop_session_search_path(conn, previous, in_transaction).await;
            match restored {
                Ok(()) => Ok(results),
                Err(error) => Err(left_open(statements.len(), results, error)),
            }
        };
        lease.succeed();
        result
    }

    // allow: transaction execution carries timeout, row cap, statement metadata, pinned lease, and revocation as separate inputs.
    #[allow(clippy::too_many_arguments)]
    async fn execute_transaction_joined(
        &self,
        handle: &ConnectionHandle,
        lease: &mut PgLease,
        timeout: Duration,
        max_rows: u64,
        statements: &[String],
        read_statements: &[bool],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        let in_transaction = lease.was_held();
        let result = {
            let conn = std::ops::DerefMut::deref_mut(lease.conn());
            let backend_pid = match sqlx::query_scalar::<_, i32>("SELECT pg_backend_pid()")
                .fetch_one(&mut *conn)
                .await
            {
                Ok(pid) => pid,
                Err(error) => return Err(left_open(0, Vec::new(), crate::error::from_uncommitted(error))),
            };
            let _active = self.track_backend(handle.0, backend_pid, revocation.is_some()).await;
            if revocation
                .as_ref()
                .is_some_and(|revocation| revocation.validate().is_err())
            {
                return Err(left_open(0, Vec::new(), DbError::QueryCancelled));
            }
            let previous = match super::search_path::push_session_search_path(conn, in_transaction).await {
                Ok(previous) => previous,
                Err(error) => return Err(left_open(0, Vec::new(), error)),
            };
            let deadline = std::time::Instant::now() + timeout;
            let mut results = Vec::with_capacity(statements.len());
            let mut ran = Ok(());
            for (index, (statement, is_read)) in statements.iter().zip(read_statements).enumerate() {
                if revocation
                    .as_ref()
                    .is_some_and(|revocation| revocation.validate().is_err())
                {
                    ran = Err(left_open(index, std::mem::take(&mut results), DbError::QueryCancelled));
                    break;
                }
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    ran = Err(left_open(
                        index,
                        std::mem::take(&mut results),
                        DbError::QueryTimeout {
                            timeout_ms: timeout.as_millis() as u64,
                        },
                    ));
                    break;
                }
                let started = std::time::Instant::now();
                db_pro_core::application::report_statement_started(index);
                let statement_result = match tokio::time::timeout(remaining, async {
                    if *is_read {
                        let describe = conn
                            .describe(sqlx::AssertSqlSafe(statement.to_owned()).into_sql_str())
                            .await
                            .map_err(crate::error::from_uncommitted)?;
                        let columns = super::query_mapper::columns_from_describe(&describe);
                        use futures_util::StreamExt;
                        let mut stream = sqlx::query(sqlx::AssertSqlSafe(statement.to_owned())).fetch(&mut *conn);
                        let mut rows = Vec::new();
                        while (rows.len() as u64) < max_rows {
                            let row = match stream.next().await {
                                Some(Ok(row)) => row,
                                Some(Err(error)) => return Err(crate::error::from_uncommitted(error)),
                                None => break,
                            };
                            rows.push(super::query_mapper::map_row(&row, &columns)?);
                        }
                        Ok(TransactionStatementResult::Query(QueryResult {
                            row_count: rows.len() as u64,
                            columns,
                            rows,
                            duration_ms: started.elapsed().as_millis() as u64,
                        }))
                    } else {
                        let affected = sqlx::query(sqlx::AssertSqlSafe(statement.to_owned()))
                            .execute(&mut *conn)
                            .await
                            .map_err(crate::error::from_uncommitted)?
                            .rows_affected();
                        Ok(TransactionStatementResult::Affected {
                            row_count: affected,
                            duration_ms: started.elapsed().as_millis() as u64,
                        })
                    }
                })
                .await
                {
                    Ok(result) => result,
                    Err(_) => Err(DbError::QueryTimeout {
                        timeout_ms: timeout.as_millis() as u64,
                    }),
                };
                match statement_result {
                    Ok(result) => results.push(result),
                    Err(error) => {
                        ran = Err(left_open(index, std::mem::take(&mut results), error));
                        break;
                    }
                }
            }
            let restored = super::search_path::pop_session_search_path(conn, previous, in_transaction).await;
            match (ran, restored) {
                (Ok(()), Ok(())) => Ok(results),
                (Err(failure), _) => Err(failure),
                (Ok(_), Err(error)) => Err(left_open(statements.len(), results, error)),
            }
        };
        lease.succeed();
        result
    }

    async fn execute_inner(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<u64, DbError> {
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        let pools = self.pools.read().await;
        let entry = pools
            .get(&handle.0)
            .ok_or_else(|| DbError::ConnectionFailed("handle not found".into()))?;
        let timeout = entry.query_timeout;
        entry.changes.read(DriverType::Postgres, sql)?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);

        let control = transaction_control::transaction_control(sql);
        let future = async {
            let mut pg_args = sqlx::postgres::PgArguments::default();
            super::query_mapper::bind_params(params, &mut pg_args)?;

            // Check out one connection so cancel can target this backend. A pool
            // execute would hide the pid, and Stop would report success while the
            // statement kept running. An open transaction reuses the BEGIN connection.
            let mut lease = crate::transaction_session::checkout(
                session,
                || async {
                    pool.acquire()
                        .await
                        .map_err(|error| crate::error::from_acquire(&pool, error))
                },
                control,
            )
            .await?;
            let in_transaction = lease.was_held();
            let (previous, _active) = self
                .begin_scoped_run(handle.0, &mut lease, sql, revocation.is_some())
                .await?;
            if let Some(revocation) = revocation.as_ref() {
                // Publish the backend before validating again. Once this check passes,
                // any later cancellation snapshot is guaranteed to contain the pid.
                revocation.validate()?;
            };
            let executed = {
                let conn = std::ops::DerefMut::deref_mut(lease.conn());
                sqlx::query_with(sqlx::AssertSqlSafe(sql.to_owned()), pg_args)
                    .execute(&mut *conn)
                    .await
                    .map(|result| result.rows_affected())
                    .map_err(|error| run_error(error, in_transaction, control))
            };
            Self::finish_scoped_run(&mut lease, previous, in_transaction, executed).await
        };

        with_query_timeout(timeout, future).await
    }

    async fn execute_transaction_inner(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        if revocation
            .as_ref()
            .is_some_and(|revocation| revocation.validate().is_err())
        {
            return Err(revocation_transaction_failure(
                TransactionFailurePhase::Validation,
                0,
                TransactionFailureOutcome::NotStarted,
                Vec::new(),
            ));
        }
        if statements.len() != read_statements.len() {
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::Internal("transaction statement metadata length mismatch".into()),
            });
        }

        let pools = self.pools.read().await;
        let entry = pools.get(&handle.0).ok_or_else(|| TransactionFailure {
            phase: TransactionFailurePhase::Validation,
            statement_index: 0,
            outcome: TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: DbError::ConnectionFailed("handle not found".into()),
        })?;
        let timeout = entry.query_timeout;
        let max_rows = entry.max_rows;
        // cc-scan:allow DUPLICATE_BLOCK — coincidental boilerplate, not a real clone
        entry
            .changes
            .batch(DriverType::Postgres, statements)
            .map_err(validation)?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);

        let joined = match crate::transaction_session::checkout_if_held(session, || async {
            pool.acquire()
                .await
                .map_err(|error| crate::error::from_acquire(&pool, error))
        })
        .await
        {
            Ok(joined) => joined,
            Err(error) => {
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Begin,
                    statement_index: 0,
                    outcome: TransactionFailureOutcome::NotStarted,
                    results: Vec::new(),
                    error,
                });
            }
        };
        if let Some(mut lease) = joined {
            let ran = self
                .execute_transaction_joined(
                    handle,
                    &mut lease,
                    timeout,
                    max_rows,
                    statements,
                    read_statements,
                    revocation.clone(),
                )
                .await;
            return ran.map_err(|failure| settle_joined_loss(&mut lease, failure));
        }

        let deadline = std::time::Instant::now() + timeout;
        let mut tx = match with_query_timeout(timeout, async {
            pool.begin()
                .await
                .map_err(|error| crate::error::from_acquire(&pool, error))
        })
        .await
        {
            Ok(tx) => tx,
            Err(error) => {
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Begin,
                    statement_index: 0,
                    outcome: TransactionFailureOutcome::NotStarted,
                    results: Vec::new(),
                    error,
                });
            }
        };
        let mut results = Vec::with_capacity(statements.len());
        let _active_backend = match sqlx::query_scalar::<_, i32>("SELECT pg_backend_pid()")
            .fetch_one(&mut *tx)
            .await
        {
            Ok(pid) => self.track_backend(handle.0, pid, revocation.is_some()).await,
            Err(_) => None,
        };
        if revocation
            .as_ref()
            .is_some_and(|revocation| revocation.validate().is_err())
        {
            let outcome = match tx.rollback().await.map_err(crate::error::from_sqlx) {
                Ok(()) => TransactionFailureOutcome::RolledBack,
                Err(_) => TransactionFailureOutcome::Unknown,
            };
            return Err(revocation_transaction_failure(
                TransactionFailurePhase::Begin,
                0,
                outcome,
                Vec::new(),
            ));
        }
        if let Err(error) = super::search_path::set_local_search_path(&mut tx).await {
            let _ = tx.rollback().await;
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Begin,
                statement_index: 0,
                outcome: TransactionFailureOutcome::RolledBack,
                results: Vec::new(),
                error,
            });
        }

        for (index, (statement, is_read)) in statements.iter().zip(read_statements).enumerate() {
            if revocation
                .as_ref()
                .is_some_and(|revocation| revocation.validate().is_err())
            {
                let outcome = match tx.rollback().await.map_err(crate::error::from_sqlx) {
                    Ok(()) => TransactionFailureOutcome::RolledBack,
                    Err(_) => TransactionFailureOutcome::Unknown,
                };
                return Err(revocation_transaction_failure(
                    TransactionFailurePhase::Statement,
                    index,
                    outcome,
                    std::mem::take(&mut results),
                ));
            }
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                let error = DbError::QueryTimeout {
                    timeout_ms: timeout.as_millis() as u64,
                };
                let (error, outcome) = match tx.rollback().await.map_err(crate::error::from_sqlx) {
                    Ok(()) => (error, TransactionFailureOutcome::RolledBack),
                    Err(rollback_error) => (
                        DbError::Internal(format!(
                            "transaction timed out: {error}; rollback failed: {rollback_error}"
                        )),
                        TransactionFailureOutcome::Unknown,
                    ),
                };
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Statement,
                    statement_index: index,
                    outcome,
                    results,
                    error,
                });
            }

            let started = std::time::Instant::now();
            db_pro_core::application::report_statement_started(index);
            let statement_result: Result<TransactionStatementResult, DbError> =
                match tokio::time::timeout(remaining, async {
                    if *is_read {
                        let describe = tx
                            .describe(sqlx::AssertSqlSafe(statement.to_owned()).into_sql_str())
                            .await
                            .map_err(crate::error::from_uncommitted)?;
                        let columns = super::query_mapper::columns_from_describe(&describe);
                        use futures_util::StreamExt;
                        let mut stream = sqlx::query(sqlx::AssertSqlSafe(statement.to_owned())).fetch(&mut *tx);
                        let mut rows = Vec::new();
                        while (rows.len() as u64) < max_rows {
                            let row = match stream.next().await {
                                Some(Ok(row)) => row,
                                Some(Err(error)) => return Err(crate::error::from_uncommitted(error)),
                                None => break,
                            };
                            rows.push(super::query_mapper::map_row(&row, &columns)?);
                        }
                        Ok(TransactionStatementResult::Query(QueryResult {
                            row_count: rows.len() as u64,
                            columns,
                            rows,
                            duration_ms: started.elapsed().as_millis() as u64,
                        }))
                    } else {
                        let affected = sqlx::query(sqlx::AssertSqlSafe(statement.to_owned()))
                            .execute(&mut *tx)
                            .await
                            .map_err(crate::error::from_uncommitted)?
                            .rows_affected();
                        Ok(TransactionStatementResult::Affected {
                            row_count: affected,
                            duration_ms: started.elapsed().as_millis() as u64,
                        })
                    }
                })
                .await
                {
                    Ok(result) => result,
                    Err(_) => Err(DbError::QueryTimeout {
                        timeout_ms: timeout.as_millis() as u64,
                    }),
                };
            match statement_result {
                Ok(result) => results.push(result),
                Err(error) => {
                    let (error, outcome) = match tx.rollback().await.map_err(crate::error::from_sqlx) {
                        Ok(()) => (error, TransactionFailureOutcome::RolledBack),
                        // `COMMIT` was never sent, so the server drops the work with the session.
                        Err(_) if error.is_connection_lost() => (error, TransactionFailureOutcome::RolledBack),
                        Err(rollback_error) => (
                            DbError::Internal(format!("statement failed: {error}; rollback failed: {rollback_error}")),
                            TransactionFailureOutcome::Unknown,
                        ),
                    };
                    return Err(TransactionFailure {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: index,
                        outcome,
                        results,
                        error,
                    });
                }
            }
        }

        if revocation
            .as_ref()
            .is_some_and(|revocation| revocation.validate().is_err())
        {
            let outcome = match tx.rollback().await.map_err(crate::error::from_sqlx) {
                Ok(()) => TransactionFailureOutcome::RolledBack,
                Err(_) => TransactionFailureOutcome::Unknown,
            };
            return Err(revocation_transaction_failure(
                TransactionFailurePhase::Commit,
                statements.len(),
                outcome,
                results,
            ));
        }

        // Do not cancel COMMIT at the client deadline: cancellation would make the
        // commit outcome unknown and could not safely be reported as a rollback.
        if let Err(error) = tx.commit().await.map_err(crate::error::from_in_flight) {
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Commit,
                statement_index: statements.len(),
                outcome: TransactionFailureOutcome::Unknown,
                results,
                error,
            });
        }
        Ok(results)
    }

    pub async fn query_timeout(&self, handle: &ConnectionHandle) -> Result<Duration, DbError> {
        let pools = self.pools.read().await;
        pools
            .get(&handle.0)
            .map(|entry| entry.query_timeout)
            .ok_or_else(|| DbError::ConnectionFailed("no pool for handle".into()))
    }
}

impl PostgresConnector {
    async fn query_inner(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
        max_rows_override: Option<u64>,
    ) -> Result<QueryResult, DbError> {
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        let pools = self.pools.read().await;
        let entry = pools
            .get(&handle.0)
            .ok_or_else(|| DbError::ConnectionFailed("handle not found".into()))?;
        let timeout = entry.query_timeout;
        let max_rows = max_rows_override.unwrap_or(entry.max_rows);
        let readonly = entry.readonly;
        entry.changes.read(DriverType::Postgres, sql)?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);

        let control = transaction_control::transaction_control(sql);
        let revocable = revocation.is_some();
        let future = async {
            let mut pg_args = sqlx::postgres::PgArguments::default();
            let param_types = super::query_mapper::bind_params_with_types(params, &mut pg_args)?;

            // One connection for typed prepare + describe + fetch so cancel targets this backend.
            // An open transaction reuses the connection `BEGIN` checked out.
            let mut lease = crate::transaction_session::checkout(
                session,
                || async {
                    pool.acquire()
                        .await
                        .map_err(|error| crate::error::from_acquire(&pool, error))
                },
                control,
            )
            .await?;
            let in_transaction = lease.was_held();
            let (previous, _active) = self.begin_scoped_run(handle.0, &mut lease, sql, revocable).await?;
            if let Some(revocation) = revocation.as_ref() {
                revocation.validate()?;
            }
            let queried = {
                let conn = std::ops::DerefMut::deref_mut(lease.conn());
                if readonly && in_transaction {
                    // Preserve the caller's transaction while enforcing the
                    // read boundary on the already-held connection.
                    sqlx::query("SET TRANSACTION READ ONLY")
                        .execute(&mut *conn)
                        .await
                        .map_err(crate::error::from_sqlx)?;
                    fetch_typed_query(conn, sql, pg_args, &param_types, max_rows).await
                } else if readonly {
                    // Each read owns a READ ONLY transaction. Rolling it back also
                    // removes session defaults changed by SELECT set_config(...).
                    let mut tx = sqlx::Connection::begin_with(conn, "BEGIN READ ONLY")
                        .await
                        .map_err(crate::error::from_sqlx)?;
                    let result = fetch_typed_query(&mut tx, sql, pg_args, &param_types, max_rows).await;
                    let rolled_back = tx.rollback().await.map_err(crate::error::from_sqlx);
                    super::search_path::combine(result, rolled_back)
                } else {
                    fetch_typed_query(conn, sql, pg_args, &param_types, max_rows).await
                }
            };
            let queried = queried.map_err(|error| match error {
                DbError::ConnectionLostInFlight(message) if undone_with_session(in_transaction, control) => {
                    DbError::ConnectionLost(message)
                }
                error => error,
            });
            Self::finish_scoped_run(&mut lease, previous, in_transaction, queried).await
        };

        with_query_timeout(timeout, future).await
    }

    async fn explain_inner(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        analyze: bool,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<serde_json::Value, DbError> {
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        let pools = self.pools.read().await;
        let entry = pools
            .get(&handle.0)
            .ok_or_else(|| DbError::ConnectionFailed("handle not found".into()))?;
        let timeout = entry.query_timeout;
        entry.changes.read(DriverType::Postgres, sql)?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);

        // Quote- and dollar-quote-aware. A `;` inside a literal is not a second statement.
        if db_pro_core::domain::safety::split_statements(sql).len() > 1 {
            return Err(DbError::QueryFailed("multi-statement execution is disabled".into()));
        }

        if !analyze && super::advisor::requested() {
            return with_query_timeout(timeout, super::advisor::explain(&pool, sql)).await;
        }
        let explain_sql = if analyze {
            format!("EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {sql}")
        } else {
            format!("EXPLAIN (FORMAT JSON) {sql}")
        };
        let revocable = revocation.is_some();
        with_query_timeout(timeout, async {
            let mut lease = crate::transaction_session::checkout(
                session,
                || async {
                    pool.acquire()
                        .await
                        .map_err(|error| crate::error::from_acquire(&pool, error))
                },
                None,
            )
            .await?;
            let in_transaction = lease.was_held();
            let mut pg_args = sqlx::postgres::PgArguments::default();
            super::query_mapper::bind_params(params, &mut pg_args)?;
            let (previous, _active) = self.begin_scoped_run(handle.0, &mut lease, sql, revocable).await?;
            if let Some(revocation) = revocation.as_ref() {
                revocation.validate()?;
            }
            let explained = {
                let conn = std::ops::DerefMut::deref_mut(lease.conn());
                sqlx::query_as_with(sqlx::AssertSqlSafe(explain_sql), pg_args)
                    .fetch_one(&mut *conn)
                    .await
                    .map(|(row,): (serde_json::Value,)| row)
                    .map_err(crate::error::from_in_flight)
            };
            Self::finish_scoped_run(&mut lease, previous, in_transaction, explained).await
        })
        .await
    }

    async fn cancel_matching(&self, handle: &ConnectionHandle, revocable_only: bool) -> Result<(), DbError> {
        let pools = self.pools.read().await;
        let entry = pools
            .get(&handle.0)
            .ok_or_else(|| DbError::ConnectionFailed("handle not found".into()))?;
        let pids = entry
            .active_backends
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let pids = cancel_backend_candidates(pids, revocable_only);
        let active_backends = Arc::clone(&entry.active_backends);
        let pool = entry.pool.clone();
        let cancel_timeout = entry
            .query_timeout
            .min(Duration::from_secs(5))
            .max(Duration::from_secs(1));
        drop(pools);
        // Nothing matching is running. The UI cancel button still has to succeed.
        if pids.is_empty() {
            return Ok(());
        }
        // Cancellation must not wait behind the saturated query pool: a destructive
        // statement can hold every pooled connection while Stop waits to signal it.
        // `pg_cancel_backend`/`pg_terminate_backend` only need a same-role control
        // session, so open a short-lived connection from the pool's connect options.
        with_query_timeout(cancel_timeout, async {
            let connect_options = pool.connect_options();
            let mut control_connection = sqlx::postgres::PgConnection::connect_with(&connect_options)
                .await
                .map_err(crate::error::from_sqlx)?;
            let mut refused: Vec<i32> = Vec::new();
            for pid in pids {
                // The first snapshot is only a hint while the control connection is
                // being established. Revalidate the exact operation identity before
                // signalling so a finished/reused pooled backend is not terminated.
                let still_owned = active_backends
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .contains(&pid);
                if !still_owned {
                    continue;
                }
                // `pg_cancel_backend` returns false when the backend already exited or the role
                // lacks `pg_signal_backend` — execute() would hide that and report success while
                // the statement kept running (#481).
                let statement = if pid.terminate_on_cancel {
                    // A revocable agent statement must not start after cancellation raced
                    // its first poll: terminating the backend applies even while it is idle.
                    "SELECT pg_terminate_backend($1)"
                } else {
                    "SELECT pg_cancel_backend($1)"
                };
                let cancelled: bool = sqlx::query_scalar(statement)
                    .bind(pid.pid)
                    .fetch_one(&mut control_connection)
                    .await
                    .map_err(crate::error::from_sqlx)?;
                if !cancelled {
                    refused.push(pid.pid);
                }
            }
            cancel_failures(refused)
        })
        .await
    }
}

#[async_trait]
impl DbConnector for PostgresConnector {
    async fn change(&self, handle: &ConnectionHandle, cmd: ChangeCommand) -> Result<ChangeEvent, DbError> {
        let pools = self.pools.read().await;
        let entry = pools
            .get(&handle.0)
            .ok_or_else(|| DbError::ConnectionFailed("Connection closed".into()))?;
        let changes = entry.changes.clone();
        let timeout = entry.query_timeout;
        let pool = entry.pool.clone();
        drop(pools);
        tokio::time::timeout(timeout, async {
            let mut tx = pool.begin().await.map_err(crate::error::from_sqlx)?;
            let result = changes.command(&mut ServerTx::Pg(&mut tx), cmd.clone()).await?;
            if matches!(cmd, ChangeCommand::Undo(_) | ChangeCommand::ConfirmWrite { .. }) {
                tx.commit().await.map_err(crate::error::from_sqlx)?;
                changes.committed(&cmd, result)
            } else {
                tx.rollback().await.map_err(crate::error::from_sqlx)?;
                Ok(result)
            }
        })
        .await
        .map_err(|_| DbError::QueryTimeout {
            timeout_ms: timeout.as_millis() as u64,
        })?
    }

    async fn connect(&self, config: &ConnectionConfig, password: &str) -> Result<ConnectionHandle, DbError> {
        let options = super::connection_string::build_options(config, password)?;
        let timeout = Duration::from_millis(config.query_timeout_ms.clamp(1_000, 5_000));
        let pool = with_query_timeout(timeout, async {
            sqlx::postgres::PgPoolOptions::new()
                .max_connections(PG_POOL_MAX_CONNECTIONS)
                .acquire_timeout(timeout)
                .connect_with(options)
                .await
                .map_err(crate::error::from_sqlx)
        })
        .await?;

        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let entry = PoolEntry {
            changes: ServerSession::new(config, self.meta_path.as_deref())?,
            pool,
            query_timeout: std::time::Duration::from_millis(config.query_timeout_ms),
            max_rows: config.max_rows,
            readonly: config.readonly || config.is_production(),
            active_backends: Arc::new(Mutex::new(Vec::new())),
            open_session: crate::transaction_session::SessionSlot::default(),
        };
        self.pools.write().await.insert(id, entry);
        Ok(ConnectionHandle::new(id))
    }

    async fn disconnect(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        let entry = self.pools.write().await.remove(&handle.0);
        if let Some(entry) = entry {
            // `open_session` holds checked-out pool connections for tabs with an
            // open transaction, and `Pool::close` waits for every checked-out
            // connection to be returned. Awaiting close while the map is still
            // alive inside `entry` would wait on connections the map itself is
            // holding — disconnect could never finish (#633). Releasing the
            // slot first returns/discards them so close can complete.
            drop(entry.open_session);
            entry.pool.close().await;
        }
        Ok(())
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        let options = super::connection_string::build_options(config, password)?;
        let timeout = Duration::from_millis(config.query_timeout_ms.clamp(1_000, 5_000));
        let pool = with_query_timeout(timeout, async {
            sqlx::postgres::PgPoolOptions::new()
                .max_connections(PG_POOL_MAX_CONNECTIONS)
                .acquire_timeout(timeout)
                .connect_with(options)
                .await
                .map_err(crate::error::from_sqlx)
        })
        .await?;
        let result = with_query_timeout(timeout, async {
            sqlx::query("SELECT 1")
                .execute(&pool)
                .await
                .map_err(crate::error::from_sqlx)
                .map(|_| ())
        })
        .await;
        pool.close().await;
        result
    }

    async fn query(&self, handle: &ConnectionHandle, sql: &str, params: &[QueryParam]) -> Result<QueryResult, DbError> {
        self.query_inner(handle, sql, params, None, None).await
    }

    async fn query_with_revocation(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<QueryResult, DbError> {
        self.query_inner(handle, sql, params, revocation, None).await
    }

    async fn stream_query(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        sink: db_pro_core::ports::SharedRowSink,
        revocation: ExecutionRevocation,
    ) -> Result<(), DbError> {
        let (options, timeout) = {
            let pools = self.pools.read().await;
            let entry = pools
                .get(&handle.0)
                .ok_or_else(|| DbError::ConnectionFailed("handle not found".into()))?;
            entry.changes.read(DriverType::Postgres, sql)?;
            (entry.pool.connect_options(), entry.query_timeout)
        };
        super::stream::stream_rows(&options, sql, params, &sink, timeout, &revocation).await
    }

    async fn query_page(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        max_rows: Option<u64>,
    ) -> Result<db_pro_core::domain::query::QueryResultPage, DbError> {
        let limit = max_rows.filter(|limit| *limit > 0).unwrap_or(u64::MAX);
        let mut result = self
            .query_inner(handle, sql, params, None, Some(limit.saturating_add(1)))
            .await?;
        let truncated = result.rows.len() as u64 > limit;
        result.rows.truncate(limit.min(usize::MAX as u64) as usize);
        result.row_count = result.rows.len() as u64;
        Ok(db_pro_core::domain::query::QueryResultPage {
            result,
            truncated,
            messages: Vec::new(),
        })
    }

    async fn execute(&self, handle: &ConnectionHandle, sql: &str, params: &[QueryParam]) -> Result<u64, DbError> {
        self.execute_inner(handle, sql, params, None).await
    }

    async fn execute_with_revocation(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<u64, DbError> {
        self.execute_inner(handle, sql, params, revocation).await
    }

    async fn cancel(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        // `terminate_on_cancel=false` also means editor-owned. Once agent backends
        // are marked revocable, a connection-wide editor cancel must leave them alone.
        self.cancel_matching(handle, false).await
    }

    async fn cancel_revocable(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        self.cancel_matching(handle, true).await
    }

    // cc-scan:allow LONG_FUNCTION — linear pipeline — one cohesive pass
    async fn session_transaction(&self, handle: &ConnectionHandle) -> Result<SessionTransaction, DbError> {
        let pools = self.pools.read().await;
        let entry = pools
            .get(&handle.0)
            .ok_or_else(|| DbError::ConnectionFailed("handle not found".into()))?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);
        let held = crate::transaction_session::checkout_if_held(session, || async {
            pool.acquire()
                .await
                .map_err(|error| crate::error::from_acquire(&pool, error))
        })
        .await?;
        let Some(mut lease) = held else {
            return Ok(SessionTransaction::NotOpen);
        };
        // Dropping `SELECT 1` mid-flight, by this timeout or because the caller dropped this
        // future, can leave the protocol stream desynchronized: a wedged connection must never
        // go back to the held session.
        lease.discard_if_abandoned();
        let probe = {
            let conn = std::ops::DerefMut::deref_mut(lease.conn());
            tokio::time::timeout(TRANSACTION_PROBE_TIMEOUT, sqlx::query("SELECT 1").execute(&mut *conn)).await
        };
        let Ok(probe) = probe else {
            return Ok(SessionTransaction::Unknown);
        };
        lease.allow_reuse();
        let state = match probe {
            Ok(_) => Ok(SessionTransaction::Open),
            Err(error) => match crate::error::from_uncommitted(error) {
                error if error.sqlstate() == Some(FAILED_TRANSACTION_SQLSTATE) => Ok(SessionTransaction::Failed),
                error => Err(error),
            },
        };
        lease.note_loss(&state);
        state
    }

    async fn execute_batch(&self, handle: &ConnectionHandle, statements: &[String]) -> Result<u64, DbError> {
        let pools = self.pools.read().await;
        let entry = pools
            .get(&handle.0)
            .ok_or_else(|| DbError::ConnectionFailed("handle not found".into()))?;
        let timeout = entry.query_timeout;
        entry.changes.batch(DriverType::Postgres, statements)?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);

        if let Some(lease) = crate::transaction_session::checkout_if_held(session, || async {
            pool.acquire()
                .await
                .map_err(|error| crate::error::from_acquire(&pool, error))
        })
        .await?
        {
            let mut lease = lease;
            let ran = self.execute_batch_joined(handle, &mut lease, timeout, statements).await;
            lease.note_loss(&ran);
            return ran;
        }

        let deadline = std::time::Instant::now() + timeout;
        let mut tx = with_query_timeout(timeout, async { pool.begin().await.map_err(crate::error::from_sqlx) }).await?;
        // Schema apply has no query tab, so this connection is not the editor pin.
        // Publish the backend before the statements so Stop can cancel the one running.
        let _batch_backend = match sqlx::query_scalar::<_, i32>("SELECT pg_backend_pid()")
            .fetch_one(&mut *tx)
            .await
        {
            Ok(pid) => self.track_backend(handle.0, pid, false).await,
            Err(_) => None,
        };
        if let Err(error) = super::search_path::set_local_search_path(&mut tx).await {
            let _ = tx.rollback().await;
            return Err(error);
        }
        let mut total_affected: u64 = 0;

        for statement in statements {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                let timeout_error = DbError::QueryTimeout {
                    timeout_ms: timeout.as_millis() as u64,
                };
                return Err(rollback_batch(tx, "batch timed out: ", timeout_error).await);
            }

            let result = match tokio::time::timeout(remaining, async {
                sqlx::query(sqlx::AssertSqlSafe(statement.to_owned()))
                    .execute(&mut *tx)
                    .await
                    .map_err(crate::error::from_sqlx)
            })
            .await
            {
                Ok(result) => result,
                Err(_) => Err(DbError::QueryTimeout {
                    timeout_ms: timeout.as_millis() as u64,
                }),
            };

            let affected = match result {
                Ok(result) => result.rows_affected(),
                Err(error) => return Err(rollback_batch(tx, "batch statement failed: ", error).await),
            };
            total_affected = match total_affected.checked_add(affected) {
                Some(total_affected) => total_affected,
                None => {
                    let error = DbError::Internal("batch affected-row count overflow".into());
                    return Err(rollback_batch(tx, "", error).await);
                }
            };
        }

        // Do not cancel COMMIT at the client deadline: the commit outcome would be
        // unknown and cannot safely be reported as a rollback.
        tx.commit().await.map_err(crate::error::from_sqlx)?;
        Ok(total_affected)
    }

    async fn execute_transaction(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        self.execute_transaction_inner(handle, statements, read_statements, None)
            .await
    }

    async fn execute_transaction_with_revocation(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        self.execute_transaction_inner(handle, statements, read_statements, revocation)
            .await
    }

    async fn execute_parameterized_transaction(
        &self,
        handle: &ConnectionHandle,
        statements: &[ParameterizedTransactionStatement],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        let pools = self.pools.read().await;
        let entry = pools.get(&handle.0).ok_or_else(|| TransactionFailure {
            phase: TransactionFailurePhase::Validation,
            statement_index: 0,
            outcome: TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: DbError::ConnectionFailed("handle not found".into()),
        })?;
        let timeout = entry.query_timeout;
        let mut journal = entry.changes.grid(statements).map_err(validation)?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);

        let joined = match crate::transaction_session::checkout_if_held(session, || async {
            pool.acquire()
                .await
                .map_err(|error| crate::error::from_acquire(&pool, error))
        })
        .await
        {
            Ok(joined) => joined,
            Err(error) => {
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Begin,
                    statement_index: 0,
                    outcome: TransactionFailureOutcome::NotStarted,
                    results: Vec::new(),
                    error,
                });
            }
        };
        if let Some(mut lease) = joined {
            let ran = self
                .execute_parameterized_transaction_joined(handle, &mut lease, timeout, statements)
                .await;
            return ran.map_err(|failure| settle_joined_loss(&mut lease, failure));
        }

        let deadline = std::time::Instant::now() + timeout;
        let mut tx =
            match with_query_timeout(timeout, async { pool.begin().await.map_err(crate::error::from_sqlx) }).await {
                Ok(tx) => tx,
                Err(error) => {
                    return Err(TransactionFailure {
                        phase: TransactionFailurePhase::Begin,
                        statement_index: 0,
                        outcome: TransactionFailureOutcome::NotStarted,
                        results: Vec::new(),
                        error,
                    });
                }
            };
        let mut results = Vec::with_capacity(statements.len());
        let _active_backend = match sqlx::query_scalar::<_, i32>("SELECT pg_backend_pid()")
            .fetch_one(&mut *tx)
            .await
        {
            Ok(pid) => self.track_backend(handle.0, pid, false).await,
            Err(_) => None,
        };
        if let Err(error) = super::search_path::set_local_search_path(&mut tx).await {
            let _ = tx.rollback().await;
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Begin,
                statement_index: 0,
                outcome: TransactionFailureOutcome::RolledBack,
                results: Vec::new(),
                error,
            });
        }
        for (index, statement) in statements.iter().enumerate() {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            let execution = tokio::time::timeout(remaining, async {
                if let Some(journal) = journal.as_mut() {
                    return journal.execute(ServerTx::Pg(&mut tx), index, statement).await;
                }
                let mut args = sqlx::postgres::PgArguments::default();
                super::query_mapper::bind_params(&statement.params, &mut args)?;
                let affected = sqlx::query_with(sqlx::AssertSqlSafe(statement.sql.clone()), args)
                    .execute(&mut *tx)
                    .await
                    .map_err(crate::error::from_sqlx)?
                    .rows_affected();
                Ok::<u64, DbError>(affected)
            })
            .await;
            let affected = match execution {
                Ok(Ok(affected)) => affected,
                Ok(Err(error)) => {
                    let (error, outcome) = match tx.rollback().await.map_err(crate::error::from_sqlx) {
                        Ok(()) => (error, TransactionFailureOutcome::RolledBack),
                        Err(rollback_error) => (
                            DbError::Internal(format!("statement failed: {error}; rollback failed: {rollback_error}")),
                            TransactionFailureOutcome::Unknown,
                        ),
                    };
                    return Err(TransactionFailure {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: index,
                        outcome,
                        results,
                        error,
                    });
                }
                Err(_) => {
                    let error = DbError::QueryTimeout {
                        timeout_ms: timeout.as_millis() as u64,
                    };
                    let (error, outcome) = match tx.rollback().await.map_err(crate::error::from_sqlx) {
                        Ok(()) => (error, TransactionFailureOutcome::RolledBack),
                        Err(rollback_error) => (
                            DbError::Internal(format!(
                                "transaction timed out: {error}; rollback failed: {rollback_error}"
                            )),
                            TransactionFailureOutcome::Unknown,
                        ),
                    };
                    return Err(TransactionFailure {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: index,
                        outcome,
                        results,
                        error,
                    });
                }
            };
            if statement.expect_affected_rows && affected == 0 {
                let error = DbError::Conflict("table mutation affected no rows".into());
                let (error, outcome) = match tx.rollback().await.map_err(crate::error::from_sqlx) {
                    Ok(()) => (error, TransactionFailureOutcome::RolledBack),
                    Err(rollback_error) => (
                        DbError::Internal(format!("mutation affected no rows; rollback failed: {rollback_error}")),
                        TransactionFailureOutcome::Unknown,
                    ),
                };
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Statement,
                    statement_index: index,
                    outcome,
                    results,
                    error,
                });
            }
            if statement.max_affected_rows.is_some_and(|maximum| affected > maximum) {
                let error = DbError::Internal(format!(
                    "table mutation affected {affected} rows; expected at most {}",
                    statement.max_affected_rows.unwrap_or_default()
                ));
                let (error, outcome) = match tx.rollback().await.map_err(crate::error::from_sqlx) {
                    Ok(()) => (error, TransactionFailureOutcome::RolledBack),
                    Err(rollback_error) => (
                        DbError::Internal(format!(
                            "mutation invariant failed: {error}; rollback failed: {rollback_error}"
                        )),
                        TransactionFailureOutcome::Unknown,
                    ),
                };
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Statement,
                    statement_index: index,
                    outcome,
                    results,
                    error,
                });
            }
            results.push(TransactionStatementResult::Affected {
                row_count: affected,
                duration_ms: 0,
            });
        }
        if let Err(error) = tx.commit().await.map_err(crate::error::from_sqlx) {
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Commit,
                statement_index: statements.len(),
                outcome: TransactionFailureOutcome::Unknown,
                results,
                error,
            });
        }
        if let Some(journal) = journal {
            if let Err(error) = journal.persist().await {
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Commit,
                    statement_index: statements.len(),
                    outcome: TransactionFailureOutcome::Unknown,
                    results,
                    error,
                });
            }
        }
        Ok(results)
    }

    async fn extract_subset(&self, handle: &ConnectionHandle, request: SubsetRequest) -> Result<MaskedSubset, DbError> {
        let pool = self
            .get_pool(handle)
            .await
            .ok_or_else(|| DbError::ConnectionFailed("handle not found".into()))?;
        let timeout = self.query_timeout(handle).await?;
        with_query_timeout(timeout, async {
            let catalog = super::introspect::run_introspection(&pool).await?;
            let mut service = db_pro_core::application::subset_clone_service::SubsetCloneService::new(
                catalog,
                db_pro_core::domain::connection::DriverType::Postgres,
                request,
            )?;
            let mut tx = pool.begin().await.map_err(crate::error::from_sqlx)?;
            sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
                .execute(&mut *tx)
                .await
                .map_err(crate::error::from_sqlx)?;
            while let Some((sql, params)) = service.next_query()? {
                let mut args = sqlx::postgres::PgArguments::default();
                let types = super::query_mapper::bind_params_with_types(&params, &mut args)?;
                let cap = db_pro_core::domain::subset_clone::MAX_ROWS as u64 + 1;
                service.accept(fetch_typed_query(&mut tx, &sql, args, &types, cap).await?)?;
            }
            tx.commit().await.map_err(crate::error::from_sqlx)?;
            service.finish()
        })
        .await
    }

    async fn introspect(&self, handle: &ConnectionHandle) -> Result<IntrospectResult, DbError> {
        let pools = self.pools.read().await;
        let entry = pools
            .get(&handle.0)
            .ok_or_else(|| DbError::ConnectionFailed("handle not found".into()))?;
        let timeout = entry.query_timeout;
        let pool = entry.pool.clone();
        drop(pools);

        with_query_timeout(timeout, super::introspect::run_introspection(&pool)).await
    }

    async fn explain(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        analyze: bool,
    ) -> Result<serde_json::Value, DbError> {
        self.explain_inner(handle, sql, params, analyze, None).await
    }

    async fn explain_with_revocation(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        analyze: bool,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<serde_json::Value, DbError> {
        self.explain_inner(handle, sql, params, analyze, revocation).await
    }

    fn dialect(&self, _handle: &ConnectionHandle) -> Result<Box<dyn SqlDialect>, DbError> {
        Ok(Box::new(PostgresDialect))
    }
}

impl PostgresConnector {
    pub async fn get_object_dependencies(
        &self,
        handle: &ConnectionHandle,
        schema: &str,
        object_name: &str,
    ) -> Result<Vec<db_pro_core::domain::cross_connection::ObjectDependency>, DbError> {
        let pool = self
            .get_pool(handle)
            .await
            .ok_or_else(|| DbError::ConnectionFailed("no pool for handle".into()))?;
        let timeout = self.query_timeout(handle).await?;
        with_query_timeout(
            timeout,
            super::cross_connection::get_object_dependencies(&pool, schema, object_name),
        )
        .await
    }

    pub async fn list_partitions(
        &self,
        handle: &ConnectionHandle,
    ) -> Result<Vec<db_pro_core::domain::cross_connection::PartitionInfo>, DbError> {
        let pool = self
            .get_pool(handle)
            .await
            .ok_or_else(|| DbError::ConnectionFailed("no pool for handle".into()))?;
        let timeout = self.query_timeout(handle).await?;
        with_query_timeout(timeout, super::cross_connection::list_partitions(&pool)).await
    }

    pub async fn list_tablespaces(
        &self,
        handle: &ConnectionHandle,
    ) -> Result<Vec<db_pro_core::domain::cross_connection::TablespaceInfo>, DbError> {
        let pool = self
            .get_pool(handle)
            .await
            .ok_or_else(|| DbError::ConnectionFailed("no pool for handle".into()))?;
        let timeout = self.query_timeout(handle).await?;
        with_query_timeout(timeout, super::cross_connection::list_tablespaces(&pool)).await
    }

    pub async fn rename_schema_object(
        &self,
        handle: &ConnectionHandle,
        object_type: &str,
        schema: &str,
        old_name: &str,
        new_name: &str,
    ) -> Result<(), DbError> {
        let pool = self
            .get_pool(handle)
            .await
            .ok_or_else(|| DbError::ConnectionFailed("no pool for handle".into()))?;
        let timeout = self.query_timeout(handle).await?;
        with_query_timeout(
            timeout,
            super::cross_connection::rename_schema_object(&pool, object_type, schema, old_name, new_name),
        )
        .await
    }
}

/// The transaction a joined run belonged to ends with its session, so nothing is left open.
fn settle_joined_loss(lease: &mut PgLease, mut failure: TransactionFailure) -> TransactionFailure {
    lease.note_loss_error(&failure.error);
    if failure.error.is_connection_lost() {
        failure.outcome = TransactionFailureOutcome::RolledBack;
    }
    failure
}

/// Rolls back a failed batch; when the rollback itself fails the error reports
/// both failures because the caller cannot assume either outcome happened.
/// `prefix` is the failure context ("batch timed out: ", "batch statement
/// failed: ") or empty.
fn left_open(statement_index: usize, results: Vec<TransactionStatementResult>, error: DbError) -> TransactionFailure {
    TransactionFailure {
        phase: TransactionFailurePhase::Statement,
        statement_index,
        outcome: TransactionFailureOutcome::LeftOpen,
        results,
        error,
    }
}

/// A joined run that failed before its first statement. `TableMutationExecution` rewrites a
/// `Statement` index onto the grid row it came from, so boundary failures must not claim one.
fn boundary_left_open(error: DbError) -> TransactionFailure {
    TransactionFailure {
        phase: TransactionFailurePhase::Begin,
        statement_index: 0,
        outcome: TransactionFailureOutcome::LeftOpen,
        results: Vec::new(),
        error,
    }
}

async fn rollback_batch(tx: sqlx::Transaction<'_, sqlx::Postgres>, prefix: &str, error: DbError) -> DbError {
    match tx.rollback().await.map_err(crate::error::from_sqlx) {
        Ok(()) => error,
        Err(rollback_error) => DbError::Internal(format!("{prefix}{error}; rollback failed: {rollback_error}")),
    }
}

fn revocation_transaction_failure(
    phase: TransactionFailurePhase,
    statement_index: usize,
    outcome: TransactionFailureOutcome,
    results: Vec<TransactionStatementResult>,
) -> TransactionFailure {
    TransactionFailure {
        phase,
        statement_index,
        outcome,
        results,
        error: DbError::QueryCancelled,
    }
}
/// Backend PIDs whose `pg_cancel_backend` call returned false, folded into one error so Stop
/// names every statement it could not interrupt (#481). An empty list stays `Ok`.
fn cancel_failures(refused: Vec<i32>) -> Result<(), DbError> {
    if refused.is_empty() {
        return Ok(());
    }
    let pids: Vec<String> = refused.iter().map(i32::to_string).collect();
    Err(DbError::Internal(format!(
        "could not cancel backend(s) {}",
        pids.join(", ")
    )))
}

#[cfg(test)]
#[path = "tests/connector_tests.rs"]
mod tests;
