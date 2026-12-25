use crate::server_changes::{validation, ServerSession, ServerTx};
use async_trait::async_trait;
use db_pro_core::domain::change_journal::{ChangeCommand, ChangeEvent};
use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionHandle, SslMode};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{CellValue, QueryParam};
use db_pro_core::domain::safety::effective_statement_keyword;
use db_pro_core::domain::schema::IntrospectResult;
use db_pro_core::ports::{DbConnector, ExecutionRevocation, SqlDialect};
use sqlx::mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions, MySqlSslMode};
use sqlx::{Column, Row as SqlxRow};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

// SQLx 0.9 requires an explicit audit for owned SQL. Caller-authored statements reach this
// connector through QueryService's safety-policy validation; data values stay in bind arguments.
use tokio::sync::RwLock;

use super::introspect::MySqlIntrospect;
use super::query_mapper::MySqlQueryMapper;

struct MySqlEntry {
    changes: ServerSession,
    pool: MySqlPool,
    max_rows: u64,
    query_timeout: Duration,
    /// `CONNECTION_ID()` of queries running on this handle. Cancel issues `KILL QUERY`.
    active_connections: Mutex<Vec<u64>>,
    /// Connection held from a successful `BEGIN` until `COMMIT` or `ROLLBACK`.
    open_session: crate::transaction_session::SessionSlot<sqlx::pool::PoolConnection<sqlx::MySql>>,
}

pub struct MySqlConnector {
    pub(crate) meta_path: Option<std::path::PathBuf>,
    pools: RwLock<HashMap<u64, MySqlEntry>>,
    next_id: AtomicU64,
}

impl MySqlConnector {
    pub fn new() -> Self {
        Self {
            meta_path: None,
            pools: RwLock::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    pub async fn get_pool(&self, handle: &ConnectionHandle) -> Option<MySqlPool> {
        self.pools.read().await.get(&handle.0).map(|entry| entry.pool.clone())
    }

    fn track_connection(&self, handle_id: u64, connection_id: u64) {
        let Ok(pools) = self.pools.try_read() else {
            return;
        };
        let Some(entry) = pools.get(&handle_id) else {
            return;
        };
        entry
            .active_connections
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(connection_id);
    }

    fn track_guard(&self, handle_id: u64, connection_id: u64) -> ActiveMySql<'_> {
        self.track_connection(handle_id, connection_id);
        ActiveMySql {
            connector: self,
            handle_id,
            connection_id,
        }
    }

    async fn execute_transaction_joined(
        &self,
        handle: &ConnectionHandle,
        mut lease: crate::transaction_session::SessionLease<sqlx::pool::PoolConnection<sqlx::MySql>>,
        statements: &[String],
        read_statements: &[bool],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, db_pro_core::ports::TransactionFailure> {
        use db_pro_core::ports::{TransactionFailure, TransactionFailureOutcome, TransactionFailurePhase};

        let max_rows = self
            .pools
            .read()
            .await
            .get(&handle.0)
            .map(|entry| entry.max_rows)
            .unwrap_or(1000);
        let result = {
            let conn = std::ops::DerefMut::deref_mut(lease.conn());
            let connection_id = match sqlx::query_scalar::<_, u64>("SELECT CONNECTION_ID()")
                .fetch_one(&mut *conn)
                .await
            {
                Ok(connection_id) => connection_id,
                Err(error) => {
                    return Err(TransactionFailure {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: 0,
                        outcome: TransactionFailureOutcome::LeftOpen,
                        results: Vec::new(),
                        error: DbError::QueryFailed(format!("MySQL connection id failed: {error}")),
                    });
                }
            };
            let _active = self.track_guard(handle.0, connection_id);
            let mut results = Vec::with_capacity(statements.len());
            let mut failure = None;
            for (index, (statement, is_read)) in statements.iter().zip(read_statements).enumerate() {
                if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
                    failure = Some(TransactionFailure {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: index,
                        outcome: TransactionFailureOutcome::LeftOpen,
                        results: std::mem::take(&mut results),
                        error: DbError::QueryCancelled,
                    });
                    break;
                }
                let started = std::time::Instant::now();
                let statement_result = if *is_read {
                    use futures_util::StreamExt;
                    let mut stream = sqlx::query(sqlx::AssertSqlSafe(statement.to_owned())).fetch(&mut *conn);
                    let mut rows = Vec::new();
                    let res = loop {
                        if rows.len() as u64 >= max_rows {
                            break MySqlQueryMapper::map_rows(rows);
                        }
                        match stream.next().await {
                            Some(Ok(row)) => rows.push(row),
                            Some(Err(error)) => {
                                break Err(DbError::QueryFailed(format!("MySQL statement {index} failed: {error}")));
                            }
                            None => break MySqlQueryMapper::map_rows(rows),
                        }
                    };
                    drop(stream);
                    match res {
                        Ok(mut query_result) => {
                            query_result.duration_ms = started.elapsed().as_millis() as u64;
                            Ok(db_pro_core::ports::TransactionStatementResult::Query(query_result))
                        }
                        Err(error) => Err(error),
                    }
                } else {
                    match sqlx::query(sqlx::AssertSqlSafe(statement.to_owned()))
                        .execute(&mut *conn)
                        .await
                    {
                        Ok(result) => Ok(db_pro_core::ports::TransactionStatementResult::Affected {
                            row_count: result.rows_affected(),
                            duration_ms: started.elapsed().as_millis() as u64,
                        }),
                        Err(error) => Err(DbError::QueryFailed(format!("MySQL statement {index} failed: {error}"))),
                    }
                };
                match statement_result {
                    Ok(result) => results.push(result),
                    Err(error) => {
                        failure = Some(TransactionFailure {
                            phase: TransactionFailurePhase::Statement,
                            statement_index: index,
                            outcome: TransactionFailureOutcome::LeftOpen,
                            results: std::mem::take(&mut results),
                            error,
                        });
                        break;
                    }
                }
            }
            match failure {
                Some(failure) => Err(failure),
                None => Ok(results),
            }
        };
        lease.succeed();
        result
    }

    async fn execute_parameterized_transaction_joined(
        &self,
        handle: &ConnectionHandle,
        mut lease: crate::transaction_session::SessionLease<sqlx::pool::PoolConnection<sqlx::MySql>>,
        timeout: Duration,
        targets: &[String],
        statements: &[db_pro_core::ports::ParameterizedTransactionStatement],
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, db_pro_core::ports::TransactionFailure> {
        use db_pro_core::ports::{TransactionFailureOutcome, TransactionStatementResult};

        // Until a savepoint boundary is confirmed, cancellation must close the
        // connection rather than let a later tab COMMIT persist partial writes.
        lease.discard_if_abandoned();
        let result = {
            let conn = std::ops::DerefMut::deref_mut(lease.conn());
            let connection_id = match sqlx::query_scalar::<_, u64>("SELECT CONNECTION_ID()")
                .fetch_one(&mut *conn)
                .await
            {
                Ok(connection_id) => connection_id,
                Err(error) => {
                    return Err(boundary_unknown(DbError::QueryFailed(format!(
                        "MySQL connection id failed: {error}"
                    ))));
                }
            };
            let _active = self.track_guard(handle.0, connection_id);
            let savepoint = crate::transaction_session::savepoint_name();
            if let Err(error) = mysql_text_execute(&mut *conn, &format!("SAVEPOINT {savepoint}")).await {
                return Err(boundary_unknown(DbError::QueryFailed(format!(
                    "MySQL SAVEPOINT failed: {error}"
                ))));
            }
            let validation = tokio::time::timeout(timeout, validate_mysql_atomic_targets(&mut *conn, targets)).await;
            let validation_error = match validation {
                Ok(Ok(())) => None,
                Ok(Err(error)) => Some(error),
                Err(_) => {
                    return Err(db_pro_core::ports::TransactionFailure {
                        phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                        statement_index: 0,
                        outcome: TransactionFailureOutcome::Unknown,
                        results: Vec::new(),
                        error: DbError::QueryTimeout {
                            timeout_ms: timeout.as_millis() as u64,
                        },
                    });
                }
            };
            if let Some(error) = validation_error {
                let cleanup = tokio::time::timeout(timeout, async {
                    mysql_text_execute(&mut *conn, &format!("ROLLBACK TO SAVEPOINT {savepoint}"))
                        .await
                        .map_err(|error| format!("savepoint rollback failed: {error}"))?;
                    mysql_text_execute(&mut *conn, &format!("RELEASE SAVEPOINT {savepoint}"))
                        .await
                        .map_err(|error| format!("savepoint release failed: {error}"))?;
                    Ok::<(), String>(())
                })
                .await;
                let failure = match cleanup {
                    Ok(Ok(())) => {
                        lease.allow_reuse();
                        db_pro_core::ports::TransactionFailure {
                            phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                            statement_index: 0,
                            outcome: TransactionFailureOutcome::LeftOpen,
                            results: Vec::new(),
                            error,
                        }
                    }
                    Ok(Err(cleanup_error)) => db_pro_core::ports::TransactionFailure {
                        phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                        statement_index: 0,
                        outcome: TransactionFailureOutcome::Unknown,
                        results: Vec::new(),
                        error: DbError::Internal(format!("{error}; {cleanup_error}; connection discarded")),
                    },
                    Err(_) => db_pro_core::ports::TransactionFailure {
                        phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                        statement_index: 0,
                        outcome: TransactionFailureOutcome::Unknown,
                        results: Vec::new(),
                        error: DbError::Internal(format!(
                            "{error}; savepoint cleanup timed out after {} ms; connection discarded",
                            timeout.as_millis()
                        )),
                    },
                };
                return Err(failure);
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
                    let mut args = sqlx::mysql::MySqlArguments::default();
                    super::query_mapper::bind_params(&statement.params, &mut args)?;
                    let affected = sqlx::query_with(sqlx::AssertSqlSafe(statement.sql.clone()), args)
                        .execute(&mut *conn)
                        .await
                        .map_err(|e| DbError::QueryFailed(format!("MySQL statement {index} failed: {e}")))?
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
                // A timed-out statement can still be running on the server. Give
                // rollback and release one bounded budget, including draining its response.
                let cleanup = tokio::time::timeout(timeout, async {
                    mysql_text_execute(&mut *conn, &format!("ROLLBACK TO SAVEPOINT {savepoint}"))
                        .await
                        .map_err(|error| format!("savepoint rollback failed: {error}"))?;
                    mysql_text_execute(&mut *conn, &format!("RELEASE SAVEPOINT {savepoint}"))
                        .await
                        .map_err(|error| format!("savepoint release failed: {error}"))?;
                    Ok::<(), String>(())
                })
                .await;
                let cleanup_error = match cleanup {
                    Ok(Ok(())) => {
                        lease.allow_reuse();
                        return Err(failure);
                    }
                    Ok(Err(error)) => error,
                    Err(_) => format!("savepoint cleanup timed out after {} ms", timeout.as_millis()),
                };
                failure.outcome = TransactionFailureOutcome::Unknown;
                failure.error = DbError::Internal(format!("{}; {cleanup_error}; connection discarded", failure.error));
                return Err(failure);
            }
            let release = tokio::time::timeout(
                timeout,
                mysql_text_execute(&mut *conn, &format!("RELEASE SAVEPOINT {savepoint}")),
            )
            .await;
            let release_error = match release {
                Ok(Ok(_)) => None,
                Ok(Err(error)) => Some(DbError::QueryFailed(format!("MySQL RELEASE SAVEPOINT failed: {error}"))),
                Err(_) => Some(DbError::QueryTimeout {
                    timeout_ms: timeout.as_millis() as u64,
                }),
            };
            if let Some(error) = release_error {
                let mut failure = left_open(statements.len(), results, error);
                failure.outcome = TransactionFailureOutcome::Unknown;
                return Err(failure);
            }
            Ok(results)
        };
        lease.allow_reuse();
        lease.succeed();
        result
    }

    async fn execute_transaction_inner(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, db_pro_core::ports::TransactionFailure> {
        if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
            return Err(db_pro_core::ports::TransactionFailure {
                phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: db_pro_core::ports::TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::QueryCancelled,
            });
        }
        if statements.len() != read_statements.len() {
            return Err(db_pro_core::ports::TransactionFailure {
                phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: db_pro_core::ports::TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::Validation("MySQL transaction statement metadata length mismatch".into()),
            });
        }

        let pools = self.pools.read().await;
        let entry = pools
            .get(&handle.0)
            .ok_or_else(|| db_pro_core::ports::TransactionFailure {
                phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: db_pro_core::ports::TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::ConnectionFailed("no MySQL pool for handle".into()),
            })?;
        entry.changes.batch(DriverType::Mysql, statements).map_err(validation)?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);

        let joined = match crate::transaction_session::checkout_if_held(session, || async {
            pool.acquire()
                .await
                .map_err(|error| DbError::ConnectionFailed(format!("MySQL acquire failed: {error}")))
        })
        .await
        {
            Ok(joined) => joined,
            Err(error) => {
                return Err(db_pro_core::ports::TransactionFailure {
                    phase: db_pro_core::ports::TransactionFailurePhase::Begin,
                    statement_index: 0,
                    outcome: db_pro_core::ports::TransactionFailureOutcome::NotStarted,
                    results: Vec::new(),
                    error,
                });
            }
        };
        if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
            return Err(db_pro_core::ports::TransactionFailure {
                phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: db_pro_core::ports::TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::QueryCancelled,
            });
        }
        if let Some(lease) = joined {
            return self
                .execute_transaction_joined(handle, lease, statements, read_statements, revocation)
                .await;
        }

        let mut tx = pool.begin().await.map_err(|e| db_pro_core::ports::TransactionFailure {
            phase: db_pro_core::ports::TransactionFailurePhase::Begin,
            statement_index: 0,
            outcome: db_pro_core::ports::TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: DbError::QueryFailed(format!("MySQL transaction begin failed: {}", e)),
        })?;
        let _active = match sqlx::query_scalar::<_, u64>("SELECT CONNECTION_ID()")
            .fetch_one(&mut *tx)
            .await
        {
            Ok(connection_id) => Some(self.track_guard(handle.0, connection_id)),
            Err(_) => None,
        };

        if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
            let rollback_failed = tx.rollback().await.is_err();
            return Err(db_pro_core::ports::TransactionFailure {
                phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: if rollback_failed {
                    db_pro_core::ports::TransactionFailureOutcome::Unknown
                } else {
                    db_pro_core::ports::TransactionFailureOutcome::RolledBack
                },
                results: Vec::new(),
                error: DbError::QueryCancelled,
            });
        }

        let mut results = Vec::with_capacity(statements.len());
        for (idx, (stmt, is_read)) in statements.iter().zip(read_statements).enumerate() {
            if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
                let rollback_failed = tx.rollback().await.is_err();
                return Err(db_pro_core::ports::TransactionFailure {
                    phase: db_pro_core::ports::TransactionFailurePhase::Statement,
                    statement_index: idx,
                    outcome: if rollback_failed {
                        db_pro_core::ports::TransactionFailureOutcome::Unknown
                    } else {
                        db_pro_core::ports::TransactionFailureOutcome::RolledBack
                    },
                    results,
                    error: DbError::QueryCancelled,
                });
            }
            db_pro_core::application::report_statement_started(idx);
            let started = std::time::Instant::now();
            if *is_read {
                match sqlx::query(sqlx::AssertSqlSafe(stmt.to_owned()))
                    .fetch_all(&mut *tx)
                    .await
                {
                    Ok(rows) => match MySqlQueryMapper::map_rows(rows) {
                        Ok(mut query_result) => {
                            query_result.duration_ms = started.elapsed().as_millis() as u64;
                            results.push(db_pro_core::ports::TransactionStatementResult::Query(query_result));
                        }
                        Err(e) => {
                            if let Err(rollback_error) = tx.rollback().await {
                                // cc-scan:allow LINE_TOO_LONG — literal must not wrap
                                tracing::warn!(statement_index = idx, error = %rollback_error, "MySQL rollback after row mapping error also failed");
                            }
                            return Err(db_pro_core::ports::TransactionFailure {
                                phase: db_pro_core::ports::TransactionFailurePhase::Statement,
                                statement_index: idx,
                                outcome: db_pro_core::ports::TransactionFailureOutcome::RolledBack,
                                results,
                                error: e,
                            });
                        }
                    },
                    Err(e) => {
                        if let Err(rollback_error) = tx.rollback().await {
                            // cc-scan:allow LINE_TOO_LONG — literal must not wrap
                            tracing::warn!(statement_index = idx, error = %rollback_error, "MySQL rollback after failed query also failed — transaction may still be open on the connection");
                        }
                        return Err(db_pro_core::ports::TransactionFailure {
                            phase: db_pro_core::ports::TransactionFailurePhase::Statement,
                            statement_index: idx,
                            outcome: db_pro_core::ports::TransactionFailureOutcome::RolledBack,
                            results,
                            error: DbError::QueryFailed(format!("MySQL statement {} failed: {}", idx, e)),
                        });
                    }
                }
            } else {
                match sqlx::query(sqlx::AssertSqlSafe(stmt.to_owned()))
                    .execute(&mut *tx)
                    .await
                {
                    Ok(result) => {
                        results.push(db_pro_core::ports::TransactionStatementResult::Affected {
                            row_count: result.rows_affected(),
                            duration_ms: started.elapsed().as_millis() as u64,
                        });
                    }
                    Err(e) => {
                        if let Err(rollback_error) = tx.rollback().await {
                            // cc-scan:allow LINE_TOO_LONG — literal must not wrap
                            tracing::warn!(statement_index = idx, error = %rollback_error, "MySQL rollback after failed statement also failed — transaction may still be open on the connection");
                        }
                        return Err(db_pro_core::ports::TransactionFailure {
                            phase: db_pro_core::ports::TransactionFailurePhase::Statement,
                            statement_index: idx,
                            outcome: db_pro_core::ports::TransactionFailureOutcome::RolledBack,
                            results,
                            error: DbError::QueryFailed(format!("MySQL statement {} failed: {}", idx, e)),
                        });
                    }
                }
            }
        }

        if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
            let rollback_failed = tx.rollback().await.is_err();
            return Err(db_pro_core::ports::TransactionFailure {
                phase: db_pro_core::ports::TransactionFailurePhase::Commit,
                statement_index: statements.len(),
                outcome: if rollback_failed {
                    db_pro_core::ports::TransactionFailureOutcome::Unknown
                } else {
                    db_pro_core::ports::TransactionFailureOutcome::RolledBack
                },
                results,
                error: DbError::QueryCancelled,
            });
        }

        tx.commit().await.map_err(|e| db_pro_core::ports::TransactionFailure {
            phase: db_pro_core::ports::TransactionFailurePhase::Commit,
            statement_index: statements.len(),
            outcome: db_pro_core::ports::TransactionFailureOutcome::Unknown,
            results: Vec::new(),
            error: DbError::QueryFailed(format!("MySQL commit failed: {}", e)),
        })?;

        Ok(results)
    }

    async fn query_inner(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
        max_rows_override: Option<u64>,
    ) -> Result<(db_pro_core::domain::query::QueryResult, Vec<String>), DbError> {
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        let pools = self.pools.read().await;
        let entry = pools
            .get(&handle.0)
            .ok_or_else(|| DbError::ConnectionFailed("no MySQL pool for handle".into()))?;
        let timeout = entry.query_timeout;
        let max_rows = max_rows_override.unwrap_or(entry.max_rows);
        entry.changes.read(DriverType::Mysql, sql)?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);

        let mut args = sqlx::mysql::MySqlArguments::default();
        super::query_mapper::bind_params(params, &mut args)?;

        let control = db_pro_core::domain::transaction_control::transaction_control(sql);
        let mut lease = crate::transaction_session::checkout(
            session,
            || async { pool.acquire().await.map_err(|error| acquire_error(&pool, error)) },
            control,
        )
        .await?;
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        let in_transaction = lease.was_held();
        let query_future = async {
            let conn = std::ops::DerefMut::deref_mut(lease.conn());
            let connection_id: u64 = sqlx::query_scalar("SELECT CONNECTION_ID()")
                .fetch_one(&mut *conn)
                .await
                .map_err(|error| uncommitted_error("MySQL connection id failed", error))?;
            let _active = self.track_guard(handle.0, connection_id);
            if let Some(revocation) = revocation.as_ref() {
                revocation.validate()?;
            }

            use futures_util::StreamExt;
            let mut stream = sqlx::query_with(sqlx::AssertSqlSafe(sql.to_owned()), args).fetch(&mut *conn);
            let mut rows = Vec::new();
            let mut stream_finished = false;
            let result = loop {
                if rows.len() as u64 >= max_rows {
                    break MySqlQueryMapper::map_rows(rows);
                }
                match stream.next().await {
                    Some(Ok(row)) => rows.push(row),
                    Some(Err(error)) => {
                        break Err(run_error("MySQL query failed", error, in_transaction, sql));
                    }
                    None => {
                        stream_finished = true;
                        break MySqlQueryMapper::map_rows(rows);
                    }
                }
            };
            drop(stream);
            let result = result?;
            let messages = if stream_finished {
                match sqlx::query_scalar::<_, u64>("SHOW COUNT(*) WARNINGS")
                    .fetch_one(&mut *conn)
                    .await
                {
                    Ok(count) if count > 0 => vec![format!("MySQL warning count: {count}")],
                    Ok(_) => Vec::new(),
                    Err(error) => vec![format!("MySQL warning count unavailable: {error}")],
                }
            } else {
                Vec::new()
            };
            Ok((result, messages))
        };
        let result = tokio::time::timeout(timeout, query_future)
            .await
            .map_err(|_| DbError::QueryTimeout {
                timeout_ms: timeout.as_millis() as u64,
            })?;
        lease.note_loss(&result);
        if result.is_ok() {
            lease.succeed();
        }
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
            .ok_or_else(|| DbError::ConnectionFailed("no MySQL pool for handle".into()))?;
        let timeout = entry.query_timeout;
        entry.changes.read(DriverType::Mysql, sql)?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);
        let mut args = sqlx::mysql::MySqlArguments::default();
        super::query_mapper::bind_params(params, &mut args)?;

        let control = db_pro_core::domain::transaction_control::transaction_control(sql);
        let mut lease = crate::transaction_session::checkout(
            session,
            || async { pool.acquire().await.map_err(|error| acquire_error(&pool, error)) },
            control,
        )
        .await?;
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        let in_transaction = lease.was_held();
        let exec_future = async {
            let conn = std::ops::DerefMut::deref_mut(lease.conn());
            let connection_id: u64 = sqlx::query_scalar("SELECT CONNECTION_ID()")
                .fetch_one(&mut *conn)
                .await
                .map_err(|error| uncommitted_error("MySQL connection id failed", error))?;
            let _active = self.track_guard(handle.0, connection_id);
            if let Some(revocation) = revocation.as_ref() {
                revocation.validate()?;
            }
            if control.is_some() && params.is_empty() {
                mysql_text_execute(&mut *conn, sql)
                    .await
                    .map(|result| result.rows_affected())
                    .map_err(|error| run_error("MySQL execute failed", error, in_transaction, sql))
            } else {
                sqlx::query_with(sqlx::AssertSqlSafe(sql.to_owned()), args)
                    .execute(&mut *conn)
                    .await
                    .map(|result| result.rows_affected())
                    .map_err(|error| run_error("MySQL execute failed", error, in_transaction, sql))
            }
        };
        let result = tokio::time::timeout(timeout, exec_future)
            .await
            .map_err(|_| DbError::QueryTimeout {
                timeout_ms: timeout.as_millis() as u64,
            })?;
        lease.note_loss(&result);
        if result.is_ok() {
            lease.succeed();
        }
        result
    }

    fn untrack_connection(&self, handle_id: u64, connection_id: u64) {
        let Ok(pools) = self.pools.try_read() else {
            return;
        };
        let Some(entry) = pools.get(&handle_id) else {
            return;
        };
        let mut active = entry
            .active_connections
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(index) = active.iter().position(|id| *id == connection_id) {
            active.swap_remove(index);
        }
    }
}

fn acquire_error(pool: &sqlx::MySqlPool, error: sqlx::Error) -> DbError {
    let message = format!("MySQL acquire failed: {error}");
    match crate::error::from_acquire(pool, error) {
        lost if lost.is_connection_lost() => lost,
        _ => DbError::QueryFailed(message),
    }
}

/// See [`crate::error::from_uncommitted`]; `context` keeps the message this connector always had.
fn uncommitted_error(context: &str, error: sqlx::Error) -> DbError {
    let message = format!("{context}: {error}");
    if crate::error::is_session_loss(&error) {
        DbError::ConnectionLost(message)
    } else {
        DbError::QueryFailed(message)
    }
}

/// Error of a statement that was sent. MySQL commits an open transaction before most
/// schema changes, so only plain data statements are known to end with their session.
fn run_error(context: &str, error: sqlx::Error, in_transaction: bool, sql: &str) -> DbError {
    const UNDONE_WITH_SESSION: [&str; 8] = [
        "SELECT",
        "INSERT",
        "UPDATE",
        "DELETE",
        "REPLACE",
        "WITH",
        "SAVEPOINT",
        "ROLLBACK",
    ];
    let keyword = effective_statement_keyword(sql, DriverType::Mysql);
    let undone = keyword.is_some_and(|keyword| {
        UNDONE_WITH_SESSION
            .iter()
            .any(|undone| keyword.eq_ignore_ascii_case(undone))
    });
    if in_transaction && undone {
        return uncommitted_error(context, error);
    }
    let message = format!("{context}: {error}");
    if crate::error::is_session_loss(&error) {
        DbError::ConnectionLostInFlight(message)
    } else {
        DbError::QueryFailed(message)
    }
}

/// Removes a `CONNECTION_ID()` when the statement future ends, including on error.
struct ActiveMySql<'a> {
    connector: &'a MySqlConnector,
    handle_id: u64,
    connection_id: u64,
}

impl Drop for ActiveMySql<'_> {
    fn drop(&mut self) {
        self.connector.untrack_connection(self.handle_id, self.connection_id);
    }
}

impl MySqlConnector {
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
            .ok_or_else(|| DbError::ConnectionFailed("no MySQL pool for handle".into()))?;
        entry.changes.read(DriverType::Mysql, sql)?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);

        let explain_sql = if analyze {
            format!("EXPLAIN ANALYZE {}", sql)
        } else {
            format!("EXPLAIN {}", sql)
        };
        let mut lease = crate::transaction_session::checkout(
            session,
            || async {
                pool.acquire()
                    .await
                    .map_err(|error| DbError::QueryFailed(format!("MySQL acquire failed: {error}")))
            },
            None,
        )
        .await?;
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        let mut args = sqlx::mysql::MySqlArguments::default();
        super::query_mapper::bind_params(params, &mut args)?;
        let rows = sqlx::query_with(sqlx::AssertSqlSafe(explain_sql), args)
            .fetch_all(std::ops::DerefMut::deref_mut(lease.conn()))
            .await
            .map_err(|e| DbError::QueryFailed(format!("MySQL EXPLAIN failed: {}", e)))?;
        lease.succeed();

        let json_rows: Vec<serde_json::Value> = rows
            .iter()
            .map(|row| {
                let mut map = serde_json::Map::new();
                for (i, col) in row.columns().iter().enumerate() {
                    let val: Option<String> = row.try_get(i).ok().flatten();
                    map.insert(
                        col.name().to_string(),
                        val.map(serde_json::Value::String).unwrap_or(serde_json::Value::Null),
                    );
                }
                serde_json::Value::Object(map)
            })
            .collect();

        Ok(serde_json::Value::Array(json_rows))
    }
}

impl Default for MySqlConnector {
    fn default() -> Self {
        Self::new()
    }
}

fn validate_mysql_engine(table: &str, engine: &str) -> Result<(), DbError> {
    if engine.eq_ignore_ascii_case("InnoDB") || engine.eq_ignore_ascii_case("NDB") {
        Ok(())
    } else {
        Err(DbError::Unsupported(format!(
            "MySQL target table {table} uses {engine}; atomic copy requires a transactional storage engine (InnoDB or NDB)"
        )))
    }
}

fn mysql_target_parts(table: &str) -> Result<(Option<&str>, &str, String), DbError> {
    let parts: Vec<&str> = table
        .split('.')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let (schema, table_name) = match parts.as_slice() {
        [table_name] => (None, *table_name),
        [schema, table_name] => (Some(*schema), *table_name),
        _ => return Err(DbError::Validation(format!("invalid MySQL table name: {table}"))),
    };
    let qualified = parts
        .iter()
        .map(|part| MySqlDialect.quote_identifier(part))
        .collect::<Vec<_>>()
        .join(".");
    Ok((schema, table_name, qualified))
}

fn mysql_engine_lookup(table: &str) -> Result<(String, Vec<QueryParam>), DbError> {
    let (schema, table_name, _) = mysql_target_parts(table)?;
    Ok(if let Some(schema) = schema {
        (
            "SELECT ENGINE FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?".into(),
            vec![
                QueryParam::Text(schema.to_owned()),
                QueryParam::Text(table_name.to_owned()),
            ],
        )
    } else {
        (
            "SELECT ENGINE FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ?".into(),
            vec![QueryParam::Text(table_name.to_owned())],
        )
    })
}

pub(crate) async fn validate_mysql_atomic_targets(
    conn: &mut sqlx::MySqlConnection,
    targets: &[String],
) -> Result<(), DbError> {
    for table in targets {
        let (_, _, qualified) = mysql_target_parts(table)?;
        // Opening the table holds its metadata lock until the transaction ends,
        // preventing a concurrent ALTER TABLE from changing the validated engine.
        sqlx::query(sqlx::AssertSqlSafe(format!("SELECT 1 FROM {qualified} LIMIT 0")))
            .execute(&mut *conn)
            .await
            .map_err(|error| DbError::QueryFailed(format!("MySQL target lock for {table} failed: {error}")))?;
        let (sql, params) = mysql_engine_lookup(table)?;
        let mut args = sqlx::mysql::MySqlArguments::default();
        super::query_mapper::bind_params(&params, &mut args)?;
        let row = sqlx::query_with(sqlx::AssertSqlSafe(sql), args)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|error| DbError::QueryFailed(format!("MySQL engine lookup for {table} failed: {error}")))?;
        let engine = row
            .and_then(|row| row.try_get::<Option<String>, _>(0).ok().flatten())
            .ok_or_else(|| {
                DbError::Unsupported(format!(
                    "MySQL target table {table} has no transactional storage engine"
                ))
            })?;
        validate_mysql_engine(table, &engine)?;
    }
    Ok(())
}

async fn open_pool(config: &ConnectionConfig, password: &str) -> Result<MySqlPool, DbError> {
    let ssl_mode = match config.ssl_mode {
        SslMode::Disable => MySqlSslMode::Disabled,
        SslMode::Require => MySqlSslMode::Required,
        SslMode::VerifyCa => MySqlSslMode::VerifyCa,
        SslMode::VerifyFull => MySqlSslMode::VerifyIdentity,
    };
    let options = MySqlConnectOptions::new()
        .host(&config.host)
        .port(config.port)
        .username(&config.username)
        .password(password)
        .database(&config.database)
        .ssl_mode(ssl_mode);
    MySqlPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options)
        .await
        .map_err(|error| DbError::ConnectionFailed(format!("MySQL connect failed: {error}")))
}

#[async_trait]
impl DbConnector for MySqlConnector {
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
            let result = changes.command(&mut ServerTx::My(&mut tx), cmd.clone()).await?;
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
        let pool = open_pool(config, password).await?;
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        self.pools.write().await.insert(
            id,
            MySqlEntry {
                changes: ServerSession::new(config, self.meta_path.as_deref())?,
                pool,
                max_rows: config.max_rows,
                query_timeout: Duration::from_millis(config.query_timeout_ms.max(100)),
                active_connections: Mutex::new(Vec::new()),
                open_session: crate::transaction_session::SessionSlot::default(),
            },
        );
        Ok(ConnectionHandle::new(id))
    }

    async fn disconnect(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        if let Some(entry) = self.pools.write().await.remove(&handle.0) {
            // Release open-transaction sessions before close: `Pool::close`
            // waits for checked-out connections, and the session map itself
            // holds them — awaiting first could never finish (#633).
            drop(entry.open_session);
            entry.pool.close().await;
        }
        Ok(())
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        open_pool(config, password).await?.close().await;
        Ok(())
    }

    async fn query(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
    ) -> Result<db_pro_core::domain::query::QueryResult, DbError> {
        self.query_inner(handle, sql, params, None, None)
            .await
            .map(|(result, _)| result)
    }

    async fn query_with_revocation(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<db_pro_core::domain::query::QueryResult, DbError> {
        self.query_inner(handle, sql, params, revocation, None)
            .await
            .map(|(result, _)| result)
    }

    async fn query_page(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        max_rows: Option<u64>,
    ) -> Result<db_pro_core::domain::query::QueryResultPage, DbError> {
        let limit = max_rows.filter(|limit| *limit > 0).unwrap_or(u64::MAX);
        let (mut result, messages) = self
            .query_inner(handle, sql, params, None, Some(limit.saturating_add(1)))
            .await?;
        let truncated = result.rows.len() as u64 > limit;
        result.rows.truncate(limit.min(usize::MAX as u64) as usize);
        result.row_count = result.rows.len() as u64;
        Ok(db_pro_core::domain::query::QueryResultPage {
            result,
            truncated,
            messages,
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
        let pools = self.pools.read().await;
        let Some(entry) = pools.get(&handle.0) else {
            return Err(DbError::ConnectionFailed("no MySQL pool for handle".into()));
        };
        let connection_ids = entry
            .active_connections
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let pool = entry.pool.clone();
        drop(pools);
        if connection_ids.is_empty() {
            return Ok(());
        }
        for connection_id in connection_ids {
            // KILL QUERY does not accept a placeholder.
            let statement = format!("KILL QUERY {connection_id}");
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .execute(&pool)
                .await
                .map_err(|error| DbError::QueryFailed(format!("MySQL cancel failed: {error}")))?;
        }
        Ok(())
    }

    async fn execute_batch(&self, handle: &ConnectionHandle, statements: &[String]) -> Result<u64, DbError> {
        let read_statements = vec![false; statements.len()];
        let results = self
            .execute_transaction(handle, statements, &read_statements)
            .await
            .map_err(|failure| failure.error)?;

        let mut total_affected: u64 = 0;
        for result in results {
            if let db_pro_core::ports::TransactionStatementResult::Affected { row_count, .. } = result {
                total_affected = total_affected.saturating_add(row_count);
            }
        }
        Ok(total_affected)
    }

    async fn execute_transaction(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, db_pro_core::ports::TransactionFailure> {
        self.execute_transaction_inner(handle, statements, read_statements, None)
            .await
    }

    async fn execute_transaction_with_revocation(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, db_pro_core::ports::TransactionFailure> {
        self.execute_transaction_inner(handle, statements, read_statements, revocation)
            .await
    }

    async fn execute_parameterized_transaction(
        &self,
        handle: &ConnectionHandle,
        statements: &[db_pro_core::ports::ParameterizedTransactionStatement],
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, db_pro_core::ports::TransactionFailure> {
        self.execute_parameterized_transaction_with_atomic_targets(handle, &[], statements)
            .await
    }

    async fn execute_parameterized_transaction_with_atomic_targets(
        &self,
        handle: &ConnectionHandle,
        targets: &[String],
        statements: &[db_pro_core::ports::ParameterizedTransactionStatement],
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, db_pro_core::ports::TransactionFailure> {
        use db_pro_core::ports::{
            TransactionFailure, TransactionFailureOutcome, TransactionFailurePhase, TransactionStatementResult,
        };

        let pools = self.pools.read().await;
        let entry = pools.get(&handle.0).ok_or_else(|| TransactionFailure {
            phase: TransactionFailurePhase::Validation,
            statement_index: 0,
            outcome: TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: DbError::ConnectionFailed("no MySQL pool for handle".into()),
        })?;
        let timeout = entry.query_timeout;
        let mut journal = entry.changes.grid(statements).map_err(validation)?;
        let pool = entry.pool.clone();
        let session = entry.open_session.clone();
        drop(pools);

        let joined = match crate::transaction_session::checkout_if_held(session, || async {
            pool.acquire()
                .await
                .map_err(|error| DbError::ConnectionFailed(format!("MySQL acquire failed: {error}")))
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
        if let Some(lease) = joined {
            return self
                .execute_parameterized_transaction_joined(handle, lease, timeout, targets, statements)
                .await;
        }

        let mut conn = pool.acquire().await.map_err(|error| TransactionFailure {
            phase: TransactionFailurePhase::Begin,
            statement_index: 0,
            outcome: TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: DbError::ConnectionFailed(format!("MySQL acquire failed: {error}")),
        })?;
        let begin = tokio::time::timeout(timeout, mysql_text_execute(&mut conn, "BEGIN")).await;
        if let Err(error) = match begin {
            Ok(result) => {
                result.map_err(|error| DbError::QueryFailed(format!("MySQL transaction begin failed: {error}")))
            }
            Err(_) => {
                conn.close_on_drop();
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Begin,
                    statement_index: 0,
                    outcome: TransactionFailureOutcome::Unknown,
                    results: Vec::new(),
                    error: DbError::QueryTimeout {
                        timeout_ms: timeout.as_millis() as u64,
                    },
                });
            }
        } {
            conn.close_on_drop();
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Begin,
                statement_index: 0,
                outcome: TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error,
            });
        }
        let _active = match sqlx::query_scalar::<_, u64>("SELECT CONNECTION_ID()")
            .fetch_one(&mut *conn)
            .await
        {
            Ok(connection_id) => Some(self.track_guard(handle.0, connection_id)),
            Err(_) => None,
        };

        let validation = tokio::time::timeout(timeout, validate_mysql_atomic_targets(&mut conn, targets)).await;
        let validation_error = match validation {
            Ok(Ok(())) => None,
            Ok(Err(error)) => Some(error),
            Err(_) => Some(DbError::QueryTimeout {
                timeout_ms: timeout.as_millis() as u64,
            }),
        };
        if let Some(error) = validation_error {
            let (error, outcome) = rollback_mysql_transaction(&mut conn, timeout, error).await;
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome,
                results: Vec::new(),
                error,
            });
        }

        let mut results = Vec::with_capacity(statements.len());
        for (index, statement) in statements.iter().enumerate() {
            let mut args = sqlx::mysql::MySqlArguments::default();
            if let Err(error) = super::query_mapper::bind_params(&statement.params, &mut args) {
                let (error, outcome) = rollback_mysql_transaction(&mut conn, timeout, error).await;
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Statement,
                    statement_index: index,
                    outcome,
                    results,
                    error,
                });
            }

            let execution = if let Some(journal) = journal.as_mut() {
                journal.execute(ServerTx::My(&mut conn), index, statement).await
            } else {
                sqlx::query_with(sqlx::AssertSqlSafe(statement.sql.clone()), args)
                    .execute(&mut *conn)
                    .await
                    .map(|result| result.rows_affected())
                    .map_err(crate::error::from_sqlx)
            };
            let affected = match execution {
                Ok(count) => count,
                Err(error) => {
                    let (error, outcome) = rollback_mysql_transaction(&mut conn, timeout, error).await;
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
                let (error, outcome) = rollback_mysql_transaction(&mut conn, timeout, error).await;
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
                let (error, outcome) = rollback_mysql_transaction(&mut conn, timeout, error).await;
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

        if let Err(error) = commit_mysql_transaction(&mut conn, timeout).await {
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

    async fn validate_atomic_write_target(&self, handle: &ConnectionHandle, table: &str) -> Result<(), DbError> {
        let (sql, params) = mysql_engine_lookup(table)?;
        let result = self.query(handle, &sql, &params).await?;
        let engine = match result.rows.first().and_then(|row| row.0.first()) {
            Some(CellValue::Text(engine)) => engine,
            Some(CellValue::Null) | None => {
                return Err(DbError::Unsupported(format!(
                    "MySQL target table {table} has no transactional storage engine"
                )));
            }
            Some(other) => {
                return Err(DbError::QueryFailed(format!(
                    "MySQL target table {table} returned an invalid storage engine: {other:?}"
                )));
            }
        };
        validate_mysql_engine(table, engine)
    }

    async fn introspect(&self, handle: &ConnectionHandle) -> Result<IntrospectResult, DbError> {
        let pool = self
            .get_pool(handle)
            .await
            .ok_or_else(|| DbError::ConnectionFailed("no MySQL pool for handle".into()))?;
        MySqlIntrospect::introspect(&pool).await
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
    fn dialect(&self, _handle: &ConnectionHandle) -> Result<Box<dyn db_pro_core::ports::SqlDialect>, DbError> {
        Ok(Box::new(MySqlDialect))
    }
}

pub(crate) struct MySqlDialect;
impl db_pro_core::ports::SqlDialect for MySqlDialect {
    fn placeholder(&self, _index: usize) -> String {
        "?".to_string()
    }
    fn quote_identifier(&self, name: &str) -> String {
        format!("`{}`", name.replace('`', "``"))
    }
    fn text_like(&self, column: &str, placeholder: &str) -> String {
        format!("CAST({column} AS CHAR) LIKE {placeholder}")
    }
}

/// MySQL rejects SAVEPOINT/BEGIN/COMMIT/ROLLBACK on the prepared protocol (ERROR 1295).
/// COM_QUERY via `raw_sql`. Concrete `Executor` on `&mut MySqlConnection` (no HRTB / async block).
fn mysql_text_execute<'c>(
    conn: &'c mut sqlx::MySqlConnection,
    sql: &'c str,
) -> futures_util::future::BoxFuture<'c, Result<sqlx::mysql::MySqlQueryResult, sqlx::Error>> {
    use sqlx::Executor;
    conn.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned())))
}

async fn rollback_mysql_transaction(
    conn: &mut sqlx::pool::PoolConnection<sqlx::MySql>,
    timeout: Duration,
    error: DbError,
) -> (DbError, db_pro_core::ports::TransactionFailureOutcome) {
    use db_pro_core::ports::TransactionFailureOutcome;

    match tokio::time::timeout(timeout, mysql_text_execute(conn, "ROLLBACK")).await {
        Ok(Ok(_)) => (error, TransactionFailureOutcome::RolledBack),
        Ok(Err(rollback_error)) => {
            conn.close_on_drop();
            (
                DbError::Internal(format!(
                    "{error}; rollback failed: {rollback_error}; connection discarded"
                )),
                TransactionFailureOutcome::Unknown,
            )
        }
        Err(_) => {
            conn.close_on_drop();
            (
                DbError::Internal(format!(
                    "{error}; rollback timed out after {} ms; connection discarded",
                    timeout.as_millis()
                )),
                TransactionFailureOutcome::Unknown,
            )
        }
    }
}

async fn commit_mysql_transaction(
    conn: &mut sqlx::pool::PoolConnection<sqlx::MySql>,
    timeout: Duration,
) -> Result<(), DbError> {
    match tokio::time::timeout(timeout, mysql_text_execute(conn, "COMMIT")).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(error)) => {
            conn.close_on_drop();
            Err(DbError::QueryFailed(format!("MySQL commit failed: {error}")))
        }
        Err(_) => {
            conn.close_on_drop();
            Err(DbError::QueryTimeout {
                timeout_ms: timeout.as_millis() as u64,
            })
        }
    }
}

fn left_open(
    statement_index: usize,
    results: Vec<db_pro_core::ports::TransactionStatementResult>,
    error: DbError,
) -> db_pro_core::ports::TransactionFailure {
    db_pro_core::ports::TransactionFailure {
        phase: db_pro_core::ports::TransactionFailurePhase::Statement,
        statement_index,
        outcome: db_pro_core::ports::TransactionFailureOutcome::LeftOpen,
        results,
        error,
    }
}

fn boundary_unknown(error: DbError) -> db_pro_core::ports::TransactionFailure {
    db_pro_core::ports::TransactionFailure {
        phase: db_pro_core::ports::TransactionFailurePhase::Begin,
        statement_index: 0,
        outcome: db_pro_core::ports::TransactionFailureOutcome::Unknown,
        results: Vec::new(),
        error,
    }
}

#[cfg(test)]
#[path = "tests/connector_tests.rs"]
mod tests;
