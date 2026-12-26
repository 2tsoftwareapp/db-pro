use db_pro_core::application::subset_clone_service::MaskedSubset;
use db_pro_core::application::{active_query_progress, QueryProgress};
use db_pro_core::domain::subset_clone::SubsetRequest;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{QueryParam, QueryResult, Row};
use db_pro_core::domain::schema::IntrospectResult;
use db_pro_core::domain::transaction_control::SessionTransaction;
use db_pro_core::ports::{
    ExecutionRevocation, ParameterizedTransactionStatement, SharedRowSink, TransactionFailure,
    TransactionFailureOutcome, TransactionFailurePhase, TransactionStatementResult,
};
use tokio::sync::oneshot;
use tracing;

use super::query_mapper::{
    extract_columns_with_declared, map_row_to_cells, refine_inferred_column_types, to_rusqlite_params,
};

mod changes;
mod dispatch;
mod stream;
pub(crate) use changes::Session;
use db_pro_core::domain::change_journal::{ChangeCommand, ChangeEvent};

fn set_revocation_progress_handler(
    conn: &mut rusqlite::Connection,
    revocation: Option<&ExecutionRevocation>,
) -> Result<bool, DbError> {
    if let Some(revocation) = revocation {
        let revocation = revocation.clone();
        conn.progress_handler(32, Some(move || revocation.is_revoked()))
            .map_err(crate::error::from_rusqlite)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn clear_revocation_progress_handler(conn: &mut rusqlite::Connection) -> Result<(), DbError> {
    conn.progress_handler(0, None::<fn() -> bool>)
        .map_err(crate::error::from_rusqlite)
}

fn map_revoked_sqlite_error<T>(
    result: Result<T, DbError>,
    revocation: Option<&ExecutionRevocation>,
) -> Result<T, DbError> {
    match result {
        Err(error) if revocation.as_ref().is_some_and(|revocation| revocation.is_revoked()) => {
            let _ = error;
            Err(DbError::QueryCancelled)
        }
        result => result,
    }
}

// ---------------------------------------------------------------------------
// Command enum – every variant carries a oneshot responder
// ---------------------------------------------------------------------------

pub enum SqliteCommand {
    Change {
        command: ChangeCommand,
        responder: oneshot::Sender<Result<ChangeEvent, DbError>>,
    },
    Execute {
        sql: String,
        params: Vec<QueryParam>,
        max_rows: u64,
        responder: oneshot::Sender<Result<QueryResult, DbError>>,
    },
    Stream {
        sql: String,
        params: Vec<QueryParam>,
        sink: SharedRowSink,
        /// Counts delivered rows, so the waiting side can tell a long read from a stuck one.
        delivered: Arc<AtomicU64>,
        responder: oneshot::Sender<Result<(), DbError>>,
    },
    Interrupt {
        responder: oneshot::Sender<Result<(), DbError>>,
    },
    ExtractSubset {
        request: Box<SubsetRequest>,
        responder: oneshot::Sender<Result<MaskedSubset, DbError>>,
    },
    Introspect {
        responder: oneshot::Sender<Result<IntrospectResult, DbError>>,
    },
    SessionTransaction {
        responder: oneshot::Sender<Result<SessionTransaction, DbError>>,
    },
    Explain {
        sql: String,
        params: Vec<QueryParam>,
        responder: oneshot::Sender<Result<serde_json::Value, DbError>>,
    },
    RawQuery {
        sql: String,
        params: Vec<String>,
        responder: oneshot::Sender<Result<Vec<Vec<String>>, DbError>>,
    },
    ExecuteStatement {
        sql: String,
        responder: oneshot::Sender<Result<usize, DbError>>,
    },
    ExecuteStatementParam {
        sql: String,
        params: Vec<QueryParam>,
        responder: oneshot::Sender<Result<usize, DbError>>,
    },
    ExecuteBatch {
        statements: Vec<String>,
        responder: oneshot::Sender<Result<u64, DbError>>,
    },
    ExecuteTransaction {
        statements: Vec<String>,
        read_statements: Vec<bool>,
        max_rows: u64,
        progress: Option<QueryProgress>,
        responder: oneshot::Sender<Result<Vec<TransactionStatementResult>, TransactionFailure>>,
    },
    ExecuteParameterizedTransaction {
        statements: Vec<ParameterizedTransactionStatement>,
        responder: oneshot::Sender<Result<Vec<TransactionStatementResult>, TransactionFailure>>,
    },
    /// Test-only command that panics inside the dispatch loop so tests can
    /// verify the panic guard keeps the actor alive (#494).
    #[cfg(test)]
    Poison {
        responder: oneshot::Sender<Result<(), DbError>>,
    },
    /// Test-only command that reports when the actor starts it and then blocks
    /// until released. It gives queue-cancellation tests a deterministic
    /// happens-before edge without timing sleeps.
    #[cfg(test)]
    BlockingGate {
        entered: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
        responder: oneshot::Sender<Result<(), DbError>>,
    },
    Shutdown,
}

/// A queued command together with the cancellation epoch that owned it when
/// the caller submitted it. Commands stamped before a cancellation are stale
/// and must never reach SQLite after that cancellation is acknowledged.
struct SqliteWorkItem {
    command: SqliteCommand,
    epoch: u64,
    revocation: Option<ExecutionRevocation>,
}

impl SqliteCommand {
    fn is_control(&self) -> bool {
        matches!(self, Self::Interrupt { .. } | Self::Shutdown)
    }

    fn respond_cancelled(self, caller_transaction_open: bool) {
        let outcome = if caller_transaction_open {
            TransactionFailureOutcome::LeftOpen
        } else {
            TransactionFailureOutcome::NotStarted
        };
        let failure = || TransactionFailure {
            phase: TransactionFailurePhase::Validation,
            statement_index: 0,
            outcome,
            results: Vec::new(),
            error: DbError::QueryCancelled,
        };
        match self {
            Self::Change { responder, .. } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
            Self::Execute { responder, .. } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
            Self::Stream { responder, .. } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
            Self::Interrupt { .. } | Self::Shutdown => {}
            Self::ExtractSubset { responder, .. } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
            Self::Introspect { responder } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
            Self::SessionTransaction { responder } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
            Self::Explain { responder, .. } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
            Self::RawQuery { responder, .. } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
            Self::ExecuteStatement { responder, .. } | Self::ExecuteStatementParam { responder, .. } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
            Self::ExecuteBatch { responder, .. } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
            Self::ExecuteTransaction { responder, .. } | Self::ExecuteParameterizedTransaction { responder, .. } => {
                let _ = responder.send(Err(failure()));
            }
            #[cfg(test)]
            Self::Poison { responder } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
            #[cfg(test)]
            Self::BlockingGate { responder, .. } => {
                let _ = responder.send(Err(DbError::QueryCancelled));
            }
        }
    }

    fn respond_error(self, error: DbError) {
        match self {
            Self::Change { responder, .. } => {
                let _ = responder.send(Err(error));
            }
            Self::Execute { responder, .. } => {
                let _ = responder.send(Err(error));
            }
            Self::Stream { responder, .. } => {
                let _ = responder.send(Err(error));
            }
            Self::ExtractSubset { responder, .. } => {
                let _ = responder.send(Err(error));
            }
            Self::Introspect { responder } => {
                let _ = responder.send(Err(error));
            }
            Self::Explain { responder, .. } => {
                let _ = responder.send(Err(error));
            }
            Self::RawQuery { responder, .. } => {
                let _ = responder.send(Err(error));
            }
            Self::ExecuteStatement { responder, .. } | Self::ExecuteStatementParam { responder, .. } => {
                let _ = responder.send(Err(error));
            }
            Self::ExecuteBatch { responder, .. } => {
                let _ = responder.send(Err(error));
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// SqliteHandle – cheap-to-clone, async-facing handle
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct SqliteHandle {
    sender: mpsc::Sender<SqliteWorkItem>,
    interrupt_handle: Arc<rusqlite::InterruptHandle>,
    cancellation_epoch: Arc<AtomicU64>,
}

impl SqliteHandle {
    pub(crate) async fn change(&self, command: ChangeCommand, timeout: u64) -> Result<ChangeEvent, DbError> {
        let (responder, rx) = oneshot::channel();
        self.sender
            .send(self.work_item(SqliteCommand::Change { command, responder }))
            .map_err(|_| DbError::ConnectionFailed("SQLite actor stopped".into()))?;
        self.await_result(rx, timeout).await
    }

    fn work_item(&self, command: SqliteCommand) -> SqliteWorkItem {
        self.work_item_with_revocation(command, None)
    }

    fn work_item_with_revocation(
        &self,
        command: SqliteCommand,
        revocation: Option<ExecutionRevocation>,
    ) -> SqliteWorkItem {
        SqliteWorkItem {
            command,
            epoch: self.cancellation_epoch.load(Ordering::SeqCst),
            revocation,
        }
    }

    /// Execute a parameterised query, returning a full `QueryResult`.
    pub async fn execute(
        &self,
        sql: String,
        params: Vec<QueryParam>,
        max_rows: u64,
        timeout_ms: u64,
    ) -> Result<QueryResult, DbError> {
        self.execute_with_revocation(sql, params, max_rows, timeout_ms, None)
            .await
    }

    pub async fn execute_with_revocation(
        &self,
        sql: String,
        params: Vec<QueryParam>,
        max_rows: u64,
        timeout_ms: u64,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<QueryResult, DbError> {
        let (tx, rx) = oneshot::channel();
        let cmd = self.work_item_with_revocation(
            SqliteCommand::Execute {
                sql,
                params,
                max_rows,
                responder: tx,
            },
            revocation,
        );
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(cmd);
        })
        .await
        .map_err(|e| DbError::Internal(format!("spawn_blocking join error: {e}")))?;
        self.await_result(rx, timeout_ms).await
    }

    /// Interrupt the active SQLite VM and wait until the actor has processed
    /// the interrupt command. The acknowledgement is the recovery boundary:
    /// callers must not report cancellation before the actor is ready again.
    pub async fn cancel(&self, timeout_ms: u64) -> Result<(), DbError> {
        self.cancellation_epoch.fetch_add(1, Ordering::SeqCst);
        self.interrupt_handle.interrupt();
        let (tx, rx) = oneshot::channel();
        let cmd = self.work_item(SqliteCommand::Interrupt { responder: tx });
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(cmd);
        })
        .await
        .map_err(|e| DbError::Internal(format!("spawn_blocking join error: {e}")))?;

        match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(error)) => Err(DbError::Internal(format!("cancel acknowledgement failed: {error}"))),
            Err(_) => Err(DbError::Internal(
                "SQLite actor did not acknowledge query cancellation".into(),
            )),
        }
    }

    pub(super) async fn extract_subset(
        &self,
        request: SubsetRequest,
        timeout_ms: u64,
    ) -> Result<MaskedSubset, DbError> {
        let (tx, rx) = oneshot::channel();
        let cmd = self.work_item(SqliteCommand::ExtractSubset {
            request: Box::new(request),
            responder: tx,
        });
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || sender.send(cmd))
            .await
            .map_err(|e| DbError::Internal(e.to_string()))?
            .map_err(|_| DbError::ConnectionFailed("SQLite actor stopped".into()))?;
        self.await_result(rx, timeout_ms).await
    }

    /// Whether the one connection has a transaction open. SQLite never refuses
    /// statements after a failure: it either keeps the transaction or rolls it back.
    pub async fn session_transaction(&self, timeout_ms: u64) -> Result<SessionTransaction, DbError> {
        let (tx, rx) = oneshot::channel();
        self.sender
            .send(self.work_item(SqliteCommand::SessionTransaction { responder: tx }))
            .map_err(|_| DbError::ConnectionFailed("SQLite actor stopped".into()))?;
        self.await_result(rx, timeout_ms).await
    }

    /// Run full schema introspection.
    pub async fn introspect(&self, timeout_ms: u64) -> Result<IntrospectResult, DbError> {
        let (tx, rx) = oneshot::channel();
        let cmd = self.work_item(SqliteCommand::Introspect { responder: tx });
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(cmd);
        })
        .await
        .map_err(|e| DbError::Internal(format!("spawn_blocking join error: {e}")))?;
        self.await_result(rx, timeout_ms).await
    }

    /// Return an `EXPLAIN QUERY PLAN` result as JSON.
    pub async fn explain(
        &self,
        sql: String,
        params: Vec<QueryParam>,
        timeout_ms: u64,
    ) -> Result<serde_json::Value, DbError> {
        self.explain_with_revocation(sql, params, timeout_ms, None).await
    }

    /// Return an `EXPLAIN QUERY PLAN` result unless its execution owner was revoked while queued.
    pub async fn explain_with_revocation(
        &self,
        sql: String,
        params: Vec<QueryParam>,
        timeout_ms: u64,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<serde_json::Value, DbError> {
        let (tx, rx) = oneshot::channel();
        let cmd = self.work_item_with_revocation(
            SqliteCommand::Explain {
                sql,
                params,
                responder: tx,
            },
            revocation,
        );
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(cmd);
        })
        .await
        .map_err(|e| DbError::Internal(format!("spawn_blocking join error: {e}")))?;
        self.await_result(rx, timeout_ms).await
    }

    /// Execute a raw SQL string with already-stringified params (for meta CRUD).
    pub async fn raw_query(&self, sql: String, params: Vec<String>) -> Result<Vec<Vec<String>>, DbError> {
        let (tx, rx) = oneshot::channel();
        let cmd = self.work_item(SqliteCommand::RawQuery {
            sql,
            params,
            responder: tx,
        });
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(cmd);
        })
        .await
        .map_err(|e| DbError::Internal(format!("spawn_blocking join error: {e}")))?;
        rx.await
            .map_err(|e| DbError::Internal(format!("oneshot recv error: {e}")))?
    }

    /// Execute a statement (INSERT / UPDATE / DELETE) and return rows affected.
    pub async fn execute_statement(&self, sql: String) -> Result<usize, DbError> {
        let (tx, rx) = oneshot::channel();
        let cmd = self.work_item(SqliteCommand::ExecuteStatement { sql, responder: tx });
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(cmd);
        })
        .await
        .map_err(|e| DbError::Internal(format!("spawn_blocking join error: {e}")))?;
        rx.await
            .map_err(|e| DbError::Internal(format!("oneshot recv error: {e}")))?
    }

    /// Execute a parameterized metadata statement and return rows affected.
    pub async fn execute_param(&self, sql: String, params: Vec<QueryParam>) -> Result<usize, DbError> {
        let (tx, rx) = oneshot::channel();
        let cmd = self.work_item(SqliteCommand::ExecuteStatementParam {
            sql,
            params,
            responder: tx,
        });
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(cmd);
        })
        .await
        .map_err(|e| DbError::Internal(format!("spawn_blocking join error: {e}")))?;
        rx.await
            .map_err(|e| DbError::Internal(format!("oneshot recv error: {e}")))?
    }

    /// Execute a parameterized database statement with a bounded timeout.
    pub async fn execute_param_with_timeout(
        &self,
        sql: String,
        params: Vec<QueryParam>,
        timeout_ms: u64,
    ) -> Result<usize, DbError> {
        self.execute_param_with_timeout_and_revocation(sql, params, timeout_ms, None)
            .await
    }

    pub async fn execute_param_with_timeout_and_revocation(
        &self,
        sql: String,
        params: Vec<QueryParam>,
        timeout_ms: u64,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<usize, DbError> {
        let (tx, rx) = oneshot::channel();
        let cmd = self.work_item_with_revocation(
            SqliteCommand::ExecuteStatementParam {
                sql,
                params,
                responder: tx,
            },
            revocation,
        );
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(cmd);
        })
        .await
        .map_err(|e| DbError::Internal(format!("spawn_blocking join error: {e}")))?;
        self.await_result(rx, timeout_ms).await
    }

    /// Execute multiple statements atomically inside a transaction.
    // cc-scan:allow DEEP_NESTING — nesting mirrors structure depth
    pub async fn execute_batch(&self, statements: Vec<String>, timeout_ms: u64) -> Result<u64, DbError> {
        let (tx, mut rx) = oneshot::channel();
        let cmd = self.work_item(SqliteCommand::ExecuteBatch {
            statements,
            responder: tx,
        });
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(cmd);
        })
        .await
        .map_err(|e| DbError::Internal(format!("spawn_blocking join error: {e}")))?;
        match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), &mut rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(error)) => Err(DbError::Internal(format!("oneshot recv error: {error}"))),
            Err(_) => {
                self.interrupt_handle.interrupt();
                // The actor owns the SQLite transaction. Keep the receiver alive
                // until it has handled the interrupt and rolled back, otherwise a
                // following command can race the still-open transaction.
                match rx.await {
                    Ok(Ok(_)) => Err(DbError::QueryTimeout { timeout_ms }),
                    Ok(Err(error)) => {
                        if matches!(&error, DbError::Internal(message) if message.contains("rollback failed")) {
                            Err(error)
                        } else {
                            Err(DbError::QueryTimeout { timeout_ms })
                        }
                    }
                    Err(error) => Err(DbError::Internal(format!(
                        "oneshot recv error after interrupt: {error}"
                    ))),
                }
            }
        }
    }

    // allow: TransactionFailure carries phase/statement_index/results and is large; this is
    // the public error contract of sqlite actor — boxing would alter the API signature just to appease the lint.
    #[allow(clippy::result_large_err)]
    pub async fn execute_transaction(
        &self,
        statements: Vec<String>,
        read_statements: Vec<bool>,
        max_rows: u64,
        timeout_ms: u64,
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        self.execute_transaction_with_revocation(statements, read_statements, max_rows, timeout_ms, None)
            .await
    }

    // allow: TransactionFailure carries phase/statement_index/results and is large; this is
    // the public error contract of sqlite actor — boxing would alter the API signature just to appease the lint.
    #[allow(clippy::result_large_err)]
    pub async fn execute_transaction_with_revocation(
        &self,
        statements: Vec<String>,
        read_statements: Vec<bool>,
        max_rows: u64,
        timeout_ms: u64,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        let (tx, mut rx) = oneshot::channel();
        let cmd = self.work_item_with_revocation(
            SqliteCommand::ExecuteTransaction {
                statements,
                read_statements,
                max_rows,
                // The actor runs on its own thread, where the task scope is gone.
                progress: active_query_progress(),
                responder: tx,
            },
            revocation,
        );
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(cmd);
        })
        .await
        .map_err(|e| TransactionFailure {
            phase: TransactionFailurePhase::Validation,
            statement_index: 0,
            // cc-scan:allow DUPLICATE_BLOCK — coincidental boilerplate, not a real clone
            outcome: TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: DbError::Internal(format!("spawn_blocking join error: {e}")),
        })?;
        match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), &mut rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(error)) => Err(TransactionFailure {
                phase: TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::Internal(format!("oneshot recv error: {error}")),
            }),
            Err(_) => {
                self.interrupt_handle.interrupt();
                // Keep the receiver alive and wait for the actor to finish its
                // explicit rollback. Returning immediately would violate the
                // DbConnector transaction contract and could race the next command.
                match rx.await {
                    Ok(Ok(_)) => Err(TransactionFailure {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: 0,
                        outcome: TransactionFailureOutcome::Unknown,
                        results: Vec::new(),
                        error: DbError::QueryTimeout { timeout_ms },
                    }),
                    Ok(Err(mut failure)) => {
                        if !matches!(&failure.error, DbError::Internal(message) if message.contains("rollback failed"))
                        {
                            failure.error = DbError::QueryTimeout { timeout_ms };
                        }
                        Err(failure)
                    }
                    Err(error) => Err(TransactionFailure {
                        phase: TransactionFailurePhase::Validation,
                        statement_index: 0,
                        outcome: TransactionFailureOutcome::Unknown,
                        results: Vec::new(),
                        error: DbError::Internal(format!("oneshot recv error after interrupt: {error}")),
                    }),
                }
            }
        }
    }

    // allow: TransactionFailure returns full per-statement context (phase, index,
    // results) — the large error type is part of the public actor contract, not accidental design.
    #[allow(clippy::result_large_err)]
    pub async fn execute_parameterized_transaction(
        &self,
        statements: Vec<ParameterizedTransactionStatement>,
        timeout_ms: u64,
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        let (tx, mut rx) = oneshot::channel();
        let cmd = self.work_item(SqliteCommand::ExecuteParameterizedTransaction {
            statements,
            responder: tx,
        });
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(cmd);
        })
        .await
        .map_err(|error| TransactionFailure {
            phase: TransactionFailurePhase::Validation,
            statement_index: 0,
            outcome: TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: DbError::Internal(format!("spawn_blocking join error: {error}")),
        })?;
        match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), &mut rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(error)) => Err(TransactionFailure {
                phase: TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::Internal(format!("oneshot recv error: {error}")),
            }),
            Err(_) => {
                self.interrupt_handle.interrupt();
                match rx.await {
                    Ok(Ok(_)) => Err(TransactionFailure {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: 0,
                        outcome: TransactionFailureOutcome::Unknown,
                        results: Vec::new(),
                        error: DbError::QueryTimeout { timeout_ms },
                    }),
                    Ok(Err(failure)) => Err(failure),
                    Err(error) => Err(TransactionFailure {
                        phase: TransactionFailurePhase::Validation,
                        statement_index: 0,
                        outcome: TransactionFailureOutcome::Unknown,
                        results: Vec::new(),
                        error: DbError::Internal(format!("oneshot recv error after interrupt: {error}")),
                    }),
                }
            }
        }
    }

    async fn await_result<T>(
        &self,
        mut receiver: oneshot::Receiver<Result<T, DbError>>,
        timeout_ms: u64,
    ) -> Result<T, DbError> {
        match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), &mut receiver).await {
            Ok(Ok(result)) => result,
            Ok(Err(error)) => Err(DbError::Internal(format!("oneshot recv error: {error}"))),
            Err(_) => {
                self.interrupt_handle.interrupt();
                // Wait for the actor to finish the interrupted command so the
                // connection is idle before the caller issues another query.
                let _ = receiver.await;
                Err(DbError::QueryTimeout { timeout_ms })
            }
        }
    }

    /// Tell the actor thread to shut down.
    pub async fn shutdown(&self) {
        self.cancellation_epoch.fetch_add(1, Ordering::SeqCst);
        self.interrupt_handle.interrupt();
        let sender = self.sender.clone();
        let shutdown = self.work_item(SqliteCommand::Shutdown);
        let _ = tokio::task::spawn_blocking(move || {
            let _ = sender.send(shutdown);
        })
        .await;
    }
}

// ---------------------------------------------------------------------------
// SqliteActor – owns the connection on a dedicated std::thread
// ---------------------------------------------------------------------------

/// Open `db_path` under `mode`.
fn open_connection(db_path: &str, mode: SqliteOpenMode) -> Result<rusqlite::Connection, DbError> {
    match mode {
        SqliteOpenMode::Memory => rusqlite::Connection::open_in_memory().map_err(crate::error::from_rusqlite),
        SqliteOpenMode::Existing => {
            if !std::path::Path::new(db_path).exists() {
                return Err(DbError::ConnectionFailed(format!(
                    "SQLite database file does not exist: {db_path}"
                )));
            }
            rusqlite::Connection::open_with_flags(
                db_path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_URI,
            )
            .map_err(crate::error::from_rusqlite)
        }
        SqliteOpenMode::ReadOnly => {
            if !std::path::Path::new(db_path).exists() {
                return Err(DbError::ConnectionFailed(format!(
                    "SQLite database file does not exist: {db_path}"
                )));
            }
            rusqlite::Connection::open_with_flags(
                db_path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
            )
            .map_err(crate::error::from_rusqlite)
        }
        SqliteOpenMode::CreateIfMissing => rusqlite::Connection::open(db_path).map_err(crate::error::from_rusqlite),
    }
}

pub struct SqliteActor {
    session: Session,
    conn: rusqlite::Connection,
}

/// How a database file may be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqliteOpenMode {
    /// Open an existing file and fail when it does not exist (`test_connection`
    /// and every connection the user did not explicitly ask to create).
    Existing,
    /// Create the file when it is missing (the user chose "create new").
    CreateIfMissing,
    /// `:memory:` — never touches the filesystem.
    Memory,
    /// Open an existing file with `SQLITE_OPEN_READ_ONLY`: the engine itself
    /// rejects every write, including ones the statement classifier cannot see.
    ReadOnly,
}

impl SqliteActor {
    /// Open (or create) the database at `db_path`, spawn the actor thread,
    /// and return a clonable handle for sending commands.
    ///
    /// Kept for the internal meta store, which owns its file and must create it.
    pub fn spawn(db_path: &str) -> Result<SqliteHandle, DbError> {
        Self::spawn_with_mode(db_path, SqliteOpenMode::CreateIfMissing)
    }

    /// Open a user database, refusing to invent a file for a mistyped path (#597).
    ///
    /// `rusqlite::Connection::open` sets `SQLITE_OPEN_CREATE`, so a one-character
    /// typo in the path produced an empty database, reported "Test connection
    /// succeeded", and showed an empty explorer — indistinguishable from a lost
    /// database, with a stray `.db` left on disk.
    pub fn spawn_with_mode(db_path: &str, mode: SqliteOpenMode) -> Result<SqliteHandle, DbError> {
        Self::spawn_session(db_path, mode, Session::default())
    }

    pub(crate) fn spawn_session(
        db_path: &str,
        mode: SqliteOpenMode,
        session: Session,
    ) -> Result<SqliteHandle, DbError> {
        let conn = open_connection(db_path, mode)?;
        // Two connections to the same database file would otherwise hit
        // SQLITE_BUSY immediately; wait up to 10s for a competing lock (#493).
        conn.busy_timeout(std::time::Duration::from_secs(10))
            .map_err(crate::error::from_rusqlite)?;
        let interrupt_handle = Arc::new(conn.get_interrupt_handle());
        let cancellation_epoch = Arc::new(AtomicU64::new(0));
        let actor_epoch = Arc::clone(&cancellation_epoch);

        let (sender, receiver) = mpsc::channel();

        std::thread::spawn(move || {
            Self { conn, session }.run(receiver, actor_epoch);
        });

        Ok(SqliteHandle {
            sender,
            interrupt_handle,
            cancellation_epoch,
        })
    }

    // -- main loop ----------------------------------------------------------

    fn run(mut self, receiver: mpsc::Receiver<SqliteWorkItem>, cancellation_epoch: Arc<AtomicU64>) {
        for item in receiver {
            let SqliteWorkItem {
                command,
                epoch,
                revocation,
            } = item;
            let revoked = revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked);
            if !command.is_control() && (revoked || epoch != cancellation_epoch.load(Ordering::SeqCst)) {
                command.respond_cancelled(!self.conn.is_autocommit());
                continue;
            }
            if !self.dispatch_command(command, revocation) {
                break;
            }
        }
        tracing::info!("sqlite actor thread exiting");
    }

    /// Dispatch one work item. Returns false when shutting down or when hook cleanup makes reuse unsafe.
    fn dispatch_command(&mut self, command: SqliteCommand, revocation: Option<ExecutionRevocation>) -> bool {
        match command {
            SqliteCommand::Interrupt { responder } => {
                let _ = responder.send(Ok(()));
                true
            }
            SqliteCommand::ExecuteTransaction {
                statements,
                read_statements,
                max_rows,
                progress,
                responder,
            } => {
                let transaction_revocation = revocation.clone();
                let (result, keep_running) =
                    dispatch_transaction_guarded(self, statements.len(), revocation.as_ref(), |actor| {
                        actor.handle_execute_transaction(
                            &statements,
                            &read_statements,
                            max_rows,
                            transaction_revocation,
                            progress.as_ref(),
                        )
                    });
                let _ = responder.send(result);
                keep_running
            }
            SqliteCommand::ExecuteParameterizedTransaction { statements, responder } => {
                let (result, keep_running) = dispatch_transaction_guarded(self, statements.len(), None, |actor| {
                    actor.handle_execute_parameterized_transaction(&statements)
                });
                let _ = responder.send(result);
                keep_running
            }
            SqliteCommand::Shutdown => {
                tracing::info!("sqlite actor received shutdown command");
                false
            }
            operation => self.dispatch_operation(operation, revocation),
        }
    }

    // -- handlers -----------------------------------------------------------

    // allow: actor handler returns TransactionFailure with results collected before the failure;
    // preserving Result by value allows callers to read directly without an extra Box indirection.
    #[allow(clippy::result_large_err)]
    fn handle_execute_parameterized_transaction(
        &self,
        statements: &[ParameterizedTransactionStatement],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        self.session
            .check_batch(statements.len())
            .map_err(crate::server_changes::validation)?;
        let tx = self.conn.unchecked_transaction().map_err(|error| TransactionFailure {
            phase: TransactionFailurePhase::Begin,
            statement_index: 0,
            outcome: TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: crate::error::from_rusqlite(error),
        })?;
        let mut entries = Vec::new();
        let mut results = Vec::with_capacity(statements.len());
        for (index, statement) in statements.iter().enumerate() {
            let params = to_rusqlite_params(&statement.params);
            let refs: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|param| param.as_ref()).collect();
            let result = self.session.observe(&tx, &statement.sql, &mut entries, || {
                tx.execute(&statement.sql, refs.as_slice())
                    .map(|affected| (affected as u64, Instant::now()))
                    .map_err(crate::error::from_rusqlite)
            });
            let affected = match result {
                Ok((affected, _)) => affected,
                Err(error) => {
                    let (error, outcome) = match tx.rollback().err().map(crate::error::from_rusqlite) {
                        Some(rollback_error) => (
                            DbError::Internal(format!("statement failed: {error}; rollback failed: {rollback_error}")),
                            TransactionFailureOutcome::Unknown,
                        ),
                        None => (error, TransactionFailureOutcome::RolledBack),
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
                let (error, outcome) = match tx.rollback().err().map(crate::error::from_rusqlite) {
                    Some(rollback_error) => (
                        DbError::Internal(format!("mutation affected no rows; rollback failed: {rollback_error}")),
                        TransactionFailureOutcome::Unknown,
                    ),
                    None => (error, TransactionFailureOutcome::RolledBack),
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
                let (error, outcome) = match tx.rollback().err().map(crate::error::from_rusqlite) {
                    Some(rollback_error) => (
                        DbError::Internal(format!(
                            "mutation invariant failed: {error}; rollback failed: {rollback_error}"
                        )),
                        TransactionFailureOutcome::Unknown,
                    ),
                    None => (error, TransactionFailureOutcome::RolledBack),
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
        if let Err(error) = tx.commit() {
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Commit,
                statement_index: statements.len(),
                outcome: TransactionFailureOutcome::Unknown,
                results,
                error: crate::error::from_rusqlite(error),
            });
        }
        if let Err(error) = self.session.save(&entries) {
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

    fn interrupted_rollback_result(
        error: DbError,
        rollback_error: Option<rusqlite::Error>,
        interrupt_ended_active_transaction: bool,
    ) -> (DbError, TransactionFailureOutcome) {
        match rollback_error {
            // SQLite can end the transaction itself when an interrupt aborts the
            // active write VM. That is confirmed non-commit only when the wrapper
            // transaction was still active before the interrupted statement; a
            // script-controlled COMMIT can produce the same rollback error after
            // it already committed user writes and must remain Unknown.
            Some(rollback_error)
                if interrupt_ended_active_transaction
                    && rollback_error.to_string().contains("no transaction is active") =>
            {
                (error, TransactionFailureOutcome::RolledBack)
            }
            Some(rollback_error) => (
                DbError::Internal(format!(
                    "statement failed: {error}; rollback failed: {}",
                    crate::error::from_rusqlite(rollback_error)
                )),
                TransactionFailureOutcome::Unknown,
            ),
            None => (error, TransactionFailureOutcome::RolledBack),
        }
    }

    fn clear_revocation_progress_handler(&mut self) -> Result<(), DbError> {
        clear_revocation_progress_handler(&mut self.conn)
    }

    // allow: TransactionFailure must carry per-statement results + outcome; moving the large
    // error struct occurs only on the error path and is outside the execution hot path.
    #[allow(clippy::result_large_err)]
    fn handle_execute_transaction(
        &mut self,
        statements: &[String],
        read_statements: &[bool],
        max_rows: u64,
        revocation: Option<ExecutionRevocation>,
        progress: Option<&QueryProgress>,
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        if statements.len() != read_statements.len() {
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::Internal("transaction statement metadata length mismatch".into()),
            });
        }

        // A caller-owned transaction is never this operation's to roll back. Even
        // when revocation is already visible at dequeue time, the accurate outcome
        // is LeftOpen rather than NotStarted/Unknown.
        if !self.conn.is_autocommit() {
            return self.execute_on_open_sqlite_transaction(
                statements,
                read_statements,
                max_rows,
                revocation,
                progress,
            );
        }

        if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::QueryCancelled,
            });
        }

        let tx = self.conn.unchecked_transaction().map_err(|error| TransactionFailure {
            phase: TransactionFailurePhase::Begin,
            statement_index: 0,
            outcome: TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: crate::error::from_rusqlite(error),
        })?;
        let mut entries = Vec::new();
        let mut results = Vec::with_capacity(statements.len());

        for (index, (statement, is_read)) in statements.iter().zip(read_statements).enumerate() {
            if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
                // rusqlite 0.43 requires `&mut Connection` to change hooks, so the
                // transaction borrow must end before the cancellation hook is cleared.
                let rollback_error = tx.rollback().err().map(crate::error::from_rusqlite);
                let cleanup_error = self.clear_revocation_progress_handler().err();
                let (error, outcome) = match (cleanup_error, rollback_error) {
                    (Some(cleanup), Some(rollback)) => (
                        DbError::Internal(format!(
                            "execution revoked; clearing cancellation handler failed: {cleanup}; rollback failed: {rollback}"
                        )),
                        TransactionFailureOutcome::Unknown,
                    ),
                    (Some(cleanup), None) => (
                        DbError::Internal(format!(
                            "execution revoked and rolled back, but clearing cancellation handler failed: {cleanup}"
                        )),
                        TransactionFailureOutcome::RolledBack,
                    ),
                    (None, Some(rollback_error)) => (
                        DbError::Internal(format!("execution revoked; rollback failed: {rollback_error}")),
                        TransactionFailureOutcome::Unknown,
                    ),
                    (None, None) => (DbError::QueryCancelled, TransactionFailureOutcome::RolledBack),
                };
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Statement,
                    statement_index: index,
                    outcome,
                    results,
                    error,
                });
            }
            let transaction_active_before_statement = !tx.is_autocommit();
            if let Some(progress) = progress {
                progress(index);
            }
            let started = Instant::now();
            let result = self.session.observe(&tx, statement, &mut entries, || {
                if *is_read {
                    query_transaction(&tx, statement, max_rows, started)
                } else {
                    tx.execute_batch(statement)
                        .map(|_| TransactionStatementResult::Affected {
                            row_count: tx.changes(),
                            duration_ms: started.elapsed().as_millis() as u64,
                        })
                        .map_err(crate::error::from_rusqlite)
                }
            });

            match result {
                Ok(result) => results.push(result),
                Err(error) => {
                    let interrupted = matches!(error, DbError::QueryCancelled);
                    let rollback_error = tx.rollback().err();
                    if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
                        if let Err(cleanup_error) = self.clear_revocation_progress_handler() {
                            return Err(TransactionFailure {
                                phase: TransactionFailurePhase::Statement,
                                statement_index: index,
                                outcome: TransactionFailureOutcome::Unknown,
                                results,
                                error: DbError::Internal(format!(
                                    "{error}; clearing cancellation handler failed: {cleanup_error}"
                                )),
                            });
                        }
                    }
                    let (error, outcome) = Self::interrupted_rollback_result(
                        error,
                        rollback_error,
                        interrupted && transaction_active_before_statement,
                    );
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

        if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
            let rollback_error = tx.rollback().err().map(crate::error::from_rusqlite);
            let cleanup_error = self.clear_revocation_progress_handler().err();
            let (error, outcome) = match (cleanup_error, rollback_error) {
                (Some(cleanup), Some(rollback)) => (
                    DbError::Internal(format!(
                        "execution revoked before commit; clearing cancellation handler failed: {cleanup}; rollback failed: {rollback}"
                    )),
                    TransactionFailureOutcome::Unknown,
                ),
                (Some(cleanup), None) => (
                    DbError::Internal(format!(
                        "execution revoked and rolled back before commit, but clearing cancellation handler failed: {cleanup}"
                    )),
                    TransactionFailureOutcome::RolledBack,
                ),
                (None, Some(rollback_error)) => (
                    DbError::Internal(format!(
                        "execution revoked before commit; rollback failed: {rollback_error}"
                    )),
                    TransactionFailureOutcome::Unknown,
                ),
                (None, None) => (DbError::QueryCancelled, TransactionFailureOutcome::RolledBack),
            };
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Commit,
                statement_index: statements.len(),
                outcome,
                results,
                error,
            });
        }

        if let Err(error) = tx.commit() {
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Commit,
                statement_index: statements.len(),
                outcome: TransactionFailureOutcome::Unknown,
                results,
                error: crate::error::from_rusqlite(error),
            });
        }
        if let Err(error) = self.session.save(&entries) {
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

    #[allow(clippy::result_large_err)]
    fn execute_on_open_sqlite_transaction(
        &self,
        statements: &[String],
        read_statements: &[bool],
        max_rows: u64,
        revocation: Option<ExecutionRevocation>,
        progress: Option<&QueryProgress>,
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        let mut results = Vec::with_capacity(statements.len());
        for (index, (statement, is_read)) in statements.iter().zip(read_statements).enumerate() {
            if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Statement,
                    statement_index: index,
                    outcome: TransactionFailureOutcome::LeftOpen,
                    results,
                    error: DbError::QueryCancelled,
                });
            }
            if let Some(progress) = progress {
                progress(index);
            }
            let started = Instant::now();
            let result = if *is_read {
                query_transaction(&self.conn, statement, max_rows, started)
            } else {
                self.conn
                    .execute_batch(statement)
                    .map(|_| TransactionStatementResult::Affected {
                        row_count: self.conn.changes(),
                        duration_ms: started.elapsed().as_millis() as u64,
                    })
                    .map_err(crate::error::from_rusqlite)
            };
            match result {
                Ok(result) => results.push(result),
                Err(error) => {
                    // SQLite may abort and roll back the caller-owned transaction
                    // itself after an interrupted write. Trust the connection state
                    // instead of claiming that transaction is still held open.
                    let outcome = if self.conn.is_autocommit() {
                        TransactionFailureOutcome::RolledBack
                    } else {
                        TransactionFailureOutcome::LeftOpen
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
        Ok(results)
    }

    fn handle_execute(&self, sql: &str, params: &[QueryParam], max_rows: u64) -> Result<QueryResult, DbError> {
        let start = Instant::now();

        let mut stmt = self.conn.prepare(sql).map_err(crate::error::from_rusqlite)?;

        let (mut columns, declared) = extract_columns_with_declared(&stmt);

        let rusqlite_params = to_rusqlite_params(params);
        let param_refs: Vec<&dyn rusqlite::types::ToSql> = rusqlite_params.iter().map(|p| p.as_ref()).collect();

        let mut rows = Vec::new();
        let mut raw_rows = stmt.query(param_refs.as_slice()).map_err(crate::error::from_rusqlite)?;

        while let Some(row) = raw_rows.next().map_err(crate::error::from_rusqlite)? {
            if rows.len() as u64 >= max_rows {
                break;
            }
            let cells = map_row_to_cells(row)?;
            rows.push(Row(cells));
        }
        refine_inferred_column_types(&mut columns, &declared, &rows);

        let row_count = rows.len() as u64;
        let duration_ms = start.elapsed().as_millis() as u64;

        Ok(QueryResult {
            columns,
            rows,
            row_count,
            duration_ms,
        })
    }

    fn handle_introspect(&self) -> Result<IntrospectResult, DbError> {
        super::introspect::run_introspection(&self.conn)
    }

    fn handle_explain(&self, sql: &str, params: &[QueryParam]) -> Result<serde_json::Value, DbError> {
        let explain_sql = format!("EXPLAIN QUERY PLAN {sql}");
        let mut stmt = self.conn.prepare(&explain_sql).map_err(crate::error::from_rusqlite)?;

        let col_names: Vec<String> = stmt.column_names().map(str::to_owned).collect();

        let rusqlite_params = to_rusqlite_params(params);
        let param_refs: Vec<&dyn rusqlite::types::ToSql> = rusqlite_params.iter().map(|param| param.as_ref()).collect();
        let mut raw_rows = stmt.query(param_refs.as_slice()).map_err(crate::error::from_rusqlite)?;

        let mut result = Vec::new();
        while let Some(row) = raw_rows.next().map_err(crate::error::from_rusqlite)? {
            let mut map = serde_json::Map::new();
            for (i, col_name) in col_names.iter().enumerate() {
                let value = row.get_ref(i).map_err(crate::error::from_rusqlite)?;
                let json_val = match value {
                    rusqlite::types::ValueRef::Null => serde_json::Value::Null,
                    rusqlite::types::ValueRef::Integer(v) => serde_json::json!(v),
                    rusqlite::types::ValueRef::Real(v) => serde_json::json!(v),
                    rusqlite::types::ValueRef::Text(v) => {
                        serde_json::json!(String::from_utf8_lossy(v))
                    }
                    rusqlite::types::ValueRef::Blob(v) => {
                        serde_json::json!(v.iter().collect::<Vec<_>>())
                    }
                };
                map.insert(col_name.clone(), json_val);
            }
            result.push(serde_json::Value::Object(map));
        }

        Ok(serde_json::Value::Array(result))
    }

    fn handle_raw_query(&self, sql: &str, params: &[String]) -> Result<Vec<Vec<String>>, DbError> {
        let mut stmt = self.conn.prepare(sql).map_err(crate::error::from_rusqlite)?;

        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();

        let col_count = stmt.column_count();

        let mut raw_rows = stmt.query(param_refs.as_slice()).map_err(crate::error::from_rusqlite)?;
        let mut result = Vec::new();

        while let Some(row) = raw_rows.next().map_err(crate::error::from_rusqlite)? {
            let mut row_strings = Vec::with_capacity(col_count);
            for i in 0..col_count {
                let value = row.get_ref(i).map_err(crate::error::from_rusqlite)?;
                let s = match value {
                    rusqlite::types::ValueRef::Null => String::new(),
                    rusqlite::types::ValueRef::Integer(v) => v.to_string(),
                    rusqlite::types::ValueRef::Real(v) => v.to_string(),
                    rusqlite::types::ValueRef::Text(v) => String::from_utf8_lossy(v).to_string(),
                    rusqlite::types::ValueRef::Blob(v) => {
                        format!("<blob {} bytes>", v.len())
                    }
                };
                row_strings.push(s);
            }
            result.push(row_strings);
        }

        Ok(result)
    }

    fn handle_execute_statement(&self, sql: &str) -> Result<usize, DbError> {
        self.conn.execute_batch(sql).map_err(crate::error::from_rusqlite)?;
        // Note: changes() reflects only the last statement in the batch.
        Ok(self.conn.changes() as usize)
    }

    fn handle_execute_statement_param(&self, sql: &str, params: &[QueryParam]) -> Result<usize, DbError> {
        let mut stmt = self.conn.prepare(sql).map_err(crate::error::from_rusqlite)?;
        let rusqlite_params = to_rusqlite_params(params);
        let param_refs: Vec<&dyn rusqlite::types::ToSql> = rusqlite_params.iter().map(|p| p.as_ref()).collect();
        let affected = stmt
            .execute(param_refs.as_slice())
            .map_err(crate::error::from_rusqlite)?;
        Ok(affected)
    }

    // cc-scan:allow DEEP_NESTING — nesting mirrors structure depth
    fn handle_execute_batch(&self, statements: &[String]) -> Result<u64, DbError> {
        // Transaction-control statements inside a batch would escape the
        // wrapping transaction (a `COMMIT` commits it early, and the outer
        // rollback then has nothing left to undo), so reject them outright
        // before opening it (#359).
        for stmt_sql in statements {
            for statement in expand_batch_units(stmt_sql) {
                if let Some(verb) = db_pro_core::domain::safety::transaction_control_verb_for_driver(
                    &statement,
                    db_pro_core::domain::connection::DriverType::SQLite,
                ) {
                    return Err(DbError::Internal(format!(
                        "batch refused: {verb} cannot run inside an atomic batch"
                    )));
                }
            }
        }
        self.session.check_batch(statements.len())?;
        let tx = self.conn.unchecked_transaction().map_err(crate::error::from_rusqlite)?;
        let mut entries = vec![];
        let mut total: u64 = 0;
        for stmt_sql in statements {
            let affected = match self
                .session
                .observe(&tx, stmt_sql, &mut entries, || execute_batch_units(&tx, stmt_sql))
            {
                Ok(affected) => affected,
                Err(error) => {
                    let rollback_error = tx.rollback().err().map(crate::error::from_rusqlite);
                    return match rollback_error {
                        Some(rollback_error) => Err(DbError::Internal(format!(
                            "batch statement failed: {error}; rollback failed: {rollback_error}"
                        ))),
                        None => Err(error),
                    };
                }
            };
            total = match total.checked_add(affected) {
                Some(total) => total,
                None => {
                    let error = DbError::Internal("batch affected-row count overflow".into());
                    let rollback_error = tx.rollback().err().map(crate::error::from_rusqlite);
                    return match rollback_error {
                        Some(rollback_error) => {
                            Err(DbError::Internal(format!("{error}; rollback failed: {rollback_error}")))
                        }
                        None => Err(error),
                    };
                }
            };
        }
        tx.commit().map_err(crate::error::from_rusqlite)?;
        self.session.save(&entries)?;
        Ok(total)
    }
}

/// One script string, expanded into what SQLite can execute in one call.
///
/// `rusqlite::execute_batch` prepares statements one at a time, so it stops at
/// the first `;` of a `BEGIN … END` trigger body and reports the delimiter as
/// the start of a new statement (#586). The block-aware splitter already knows
/// where those delimiters are, so a trigger is handed over as its inner
/// statements and then its `BEGIN … END` tail, which completes the body. A
/// string without a body is returned unchanged.
fn expand_batch_units(statement: &str) -> Vec<String> {
    // The shared splitter knows that a `BEGIN … END` trigger body is one
    // statement (#586); splitting there produced a stray `END` unit that the
    // transaction-control guard then refused.
    db_pro_core::domain::safety::split_statements_for_driver(
        statement,
        db_pro_core::domain::connection::DriverType::SQLite,
    )
}

/// Run every unit of `statement` on `tx`, accumulating affected rows.
fn execute_batch_units(tx: &rusqlite::Connection, statement: &str) -> Result<u64, DbError> {
    let mut total: u64 = 0;
    for unit in expand_batch_units(statement) {
        tx.execute_batch(&unit).map_err(crate::error::from_rusqlite)?;
        total = total.saturating_add(tx.changes());
    }
    Ok(total)
}

// ---------------------------------------------------------------------------
// Panic guards for actor command handlers (#494)
// ---------------------------------------------------------------------------

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    let payload = match payload.downcast::<&str>() {
        Ok(message) => return (*message).to_string(),
        Err(payload) => payload,
    };
    match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(_) => "unknown panic payload".to_string(),
    }
}

/// Run a handler that yields `Result<T, DbError>` under `catch_unwind`. A
/// panic is converted into `DbError::Internal` carrying the panic message so
/// the caller gets context instead of a bare dropped-oneshot error.
fn dispatch_guarded<T>(
    actor: &SqliteActor,
    handler: impl FnOnce(&SqliteActor) -> Result<T, DbError>,
) -> Result<T, DbError> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler(actor))) {
        Ok(result) => result,
        Err(payload) => {
            let message = panic_message(payload);
            tracing::error!(message, "sqlite actor handler panicked");
            Err(DbError::Internal(format!("sqlite actor handler panicked: {message}")))
        }
    }
}

/// Same guard for handlers yielding `Result<_, TransactionFailure>`. A panic
/// mid-transaction leaves the transaction state indeterminate, so the outcome
/// is reported as `Unknown`.
#[allow(clippy::result_large_err)]
fn dispatch_transaction_guarded(
    actor: &mut SqliteActor,
    statement_count: usize,
    revocation: Option<&ExecutionRevocation>,
    handler: impl FnOnce(&mut SqliteActor) -> Result<Vec<TransactionStatementResult>, TransactionFailure>,
) -> (Result<Vec<TransactionStatementResult>, TransactionFailure>, bool) {
    let active = match set_revocation_progress_handler(&mut actor.conn, revocation) {
        Ok(active) => active,
        Err(error) => {
            return (
                Err(TransactionFailure {
                    phase: TransactionFailurePhase::Validation,
                    statement_index: 0,
                    outcome: TransactionFailureOutcome::NotStarted,
                    results: Vec::new(),
                    error,
                }),
                true,
            )
        }
    };
    let result = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler(actor))) {
        Ok(result) => result,
        Err(payload) => {
            let message = panic_message(payload);
            tracing::error!(message, "sqlite actor transaction handler panicked");
            Err(TransactionFailure {
                phase: TransactionFailurePhase::Validation,
                statement_index: statement_count,
                outcome: TransactionFailureOutcome::Unknown,
                results: Vec::new(),
                error: DbError::Internal(format!("sqlite actor handler panicked: {message}")),
            })
        }
    };
    if active {
        if let Err(error) = clear_revocation_progress_handler(&mut actor.conn) {
            return (
                Err(TransactionFailure {
                    phase: TransactionFailurePhase::Commit,
                    statement_index: statement_count,
                    outcome: TransactionFailureOutcome::Unknown,
                    results: Vec::new(),
                    error: DbError::Internal(format!(
                        "{error}; SQLite actor stopped after revocation handler cleanup failed"
                    )),
                }),
                false,
            );
        }
    }
    (result, true)
}

fn query_transaction(
    tx: &rusqlite::Connection,
    sql: &str,
    max_rows: u64,
    started: Instant,
) -> Result<TransactionStatementResult, DbError> {
    let mut stmt = tx.prepare(sql).map_err(crate::error::from_rusqlite)?;
    let (mut columns, declared) = extract_columns_with_declared(&stmt);
    let mut rows = Vec::new();
    let mut raw_rows = stmt.query([]).map_err(crate::error::from_rusqlite)?;
    while (rows.len() as u64) < max_rows {
        let row = match raw_rows.next().map_err(crate::error::from_rusqlite)? {
            Some(row) => row,
            None => break,
        };
        rows.push(Row(map_row_to_cells(row)?));
    }
    refine_inferred_column_types(&mut columns, &declared, &rows);
    Ok(TransactionStatementResult::Query(QueryResult {
        columns,
        row_count: rows.len() as u64,
        rows,
        duration_ms: started.elapsed().as_millis() as u64,
    }))
}

#[cfg(test)]
#[path = "tests/actor_tests.rs"]
mod tests;
