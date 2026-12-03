use super::connector::OracleConnector;
use super::query::bind_values;
use super::schema_session::OracleSessionConnection;
use super::transaction_failure::{FailureContext, failure};
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::ports::{
    ParameterizedTransactionStatement, TransactionFailure, TransactionFailureOutcome, TransactionFailurePhase,
    TransactionStatementResult,
};
use std::time::{Duration, Instant};

pub(super) async fn execute(
    connector: &OracleConnector,
    handle: &ConnectionHandle,
    statements: &[ParameterizedTransactionStatement],
) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
    if statements.is_empty() {
        return Ok(Vec::new());
    }
    let session = connector.connection(handle).await.map_err(|error| {
        failure(
            TransactionFailurePhase::Validation,
            0,
            TransactionFailureOutcome::NotStarted,
            Vec::new(),
            error,
        )
    })?;
    let mut connection = session.connection.lock().await;
    let deadline = Instant::now() + session.timeout;
    let mut results = Vec::with_capacity(statements.len());

    for (index, statement) in statements.iter().enumerate() {
        let started = Instant::now();
        let remaining = deadline.saturating_duration_since(started);
        let affected = match execute_statement(&connection, statement, remaining).await {
            Ok(affected) => affected,
            Err(StatementError::Failed(error)) => {
                return Err(abort(
                    connector,
                    handle,
                    &mut connection,
                    session.timeout,
                    Abort {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: index,
                        results,
                        error,
                        outcome_unknown: false,
                    },
                )
                .await);
            }
            Err(StatementError::TimedOut(error)) => {
                return Err(abort(
                    connector,
                    handle,
                    &mut connection,
                    session.timeout,
                    Abort {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: index,
                        results,
                        error,
                        outcome_unknown: true,
                    },
                )
                .await);
            }
        };
        if let Some(error) = affected_rows_error(statement, affected) {
            return Err(abort(
                connector,
                handle,
                &mut connection,
                session.timeout,
                Abort {
                    phase: TransactionFailurePhase::Statement,
                    statement_index: index,
                    results,
                    error,
                    outcome_unknown: false,
                },
            )
            .await);
        }
        results.push(TransactionStatementResult::Affected {
            row_count: affected,
            duration_ms: started.elapsed().as_millis() as u64,
        });
    }

    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(abort(
            connector,
            handle,
            &mut connection,
            session.timeout,
            Abort {
                phase: TransactionFailurePhase::Commit,
                statement_index: statements.len(),
                results,
                error: DbError::QueryTimeout {
                    timeout_ms: session.timeout.as_millis() as u64,
                },
                outcome_unknown: false,
            },
        )
        .await);
    }
    match tokio::time::timeout(remaining, connection.connection.commit()).await {
        Ok(Ok(())) => Ok(results),
        Ok(Err(error)) => Err(abort(
            connector,
            handle,
            &mut connection,
            session.timeout,
            Abort {
                phase: TransactionFailurePhase::Commit,
                statement_index: statements.len(),
                results,
                error: DbError::QueryFailed(format!("Oracle transaction commit failed: {error}")),
                outcome_unknown: true,
            },
        )
        .await),
        Err(_) => Err(abort(
            connector,
            handle,
            &mut connection,
            session.timeout,
            Abort {
                phase: TransactionFailurePhase::Commit,
                statement_index: statements.len(),
                results,
                error: DbError::QueryTimeout {
                    timeout_ms: session.timeout.as_millis() as u64,
                },
                outcome_unknown: true,
            },
        )
        .await),
    }
}

enum StatementError {
    Failed(DbError),
    TimedOut(DbError),
}

async fn execute_statement(
    connection: &OracleSessionConnection,
    statement: &ParameterizedTransactionStatement,
    timeout: Duration,
) -> Result<u64, StatementError> {
    if timeout.is_zero() {
        return Err(StatementError::Failed(DbError::QueryTimeout { timeout_ms: 0 }));
    }
    match tokio::time::timeout(
        timeout,
        connection
            .connection
            .execute(&statement.sql, &bind_values(&statement.params)),
    )
    .await
    {
        Ok(Ok(result)) => Ok(result.rows_affected),
        Ok(Err(error)) => Err(StatementError::Failed(DbError::QueryFailed(format!(
            "Oracle transaction statement failed: {error}"
        )))),
        Err(_) => Err(StatementError::TimedOut(DbError::QueryTimeout {
            timeout_ms: timeout.as_millis() as u64,
        })),
    }
}

fn affected_rows_error(statement: &ParameterizedTransactionStatement, affected: u64) -> Option<DbError> {
    if statement.expect_affected_rows && affected == 0 {
        return Some(DbError::Conflict("table mutation affected no rows".into()));
    }
    if let Some(maximum) = statement.max_affected_rows {
        if affected > maximum {
            return Some(DbError::Internal(format!(
                "table mutation affected {affected} rows; expected at most {maximum}"
            )));
        }
    }
    None
}

struct Abort {
    phase: TransactionFailurePhase,
    statement_index: usize,
    results: Vec<TransactionStatementResult>,
    error: DbError,
    outcome_unknown: bool,
}

async fn abort(
    connector: &OracleConnector,
    handle: &ConnectionHandle,
    connection: &mut OracleSessionConnection,
    timeout: Duration,
    abort: Abort,
) -> TransactionFailure {
    let mut failure = FailureContext::new(connector, handle, connection, timeout);
    if abort.outcome_unknown {
        failure
            .unknown(abort.phase, abort.statement_index, abort.results, abort.error)
            .await
    } else {
        failure
            .rollback(abort.phase, abort.statement_index, abort.results, abort.error)
            .await
    }
}
