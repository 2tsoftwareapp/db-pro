use crate::application::subset_clone_service::MaskedSubset;
use crate::domain::subset_clone::SubsetRequest;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::connection::{ConnectionConfig, ConnectionHandle};
use crate::domain::error::DbError;
use crate::domain::query::{QueryParam, QueryResult, QueryResultPage};
use crate::domain::schema::IntrospectResult;
use crate::domain::transaction_control::SessionTransaction;
use crate::ports::dialect::SqlDialect;
use crate::ports::row_sink::SharedRowSink;

#[derive(Debug)]
pub enum TransactionStatementResult {
    Query(QueryResult),
    Affected { row_count: u64, duration_ms: u64 },
}

#[derive(Debug, Clone)]
pub struct ParameterizedTransactionStatement {
    pub sql: String,
    pub params: Vec<QueryParam>,
    pub expect_affected_rows: bool,
    /// Optional upper bound used by row-identity mutations. Exceeding it is
    /// an invariant violation and must roll the transaction back.
    pub max_affected_rows: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionFailurePhase {
    Validation,
    Begin,
    Statement,
    Commit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionFailureOutcome {
    NotStarted,
    /// The transaction, or the operation's savepoint within a caller-owned transaction, was rolled back.
    RolledBack,
    Unknown,
    /// The statement failed on a transaction the caller already holds.
    /// Nothing was committed or rolled back, and the connection stays checked out.
    LeftOpen,
}

#[derive(Debug)]
pub struct TransactionFailure {
    pub phase: TransactionFailurePhase,
    /// The failed statement index for `Statement`; `statements.len()` is the
    /// transaction-level sentinel for validation, begin, and commit failures.
    pub statement_index: usize,
    pub outcome: TransactionFailureOutcome,
    pub results: Vec<TransactionStatementResult>,
    pub error: DbError,
}

/// Shared revocation ownership for work that may already have been handed to
/// a provider-specific execution queue. Cloning the token preserves ownership;
/// revoking any clone must make queued work fail closed before it reaches the
/// database engine.
#[derive(Debug, Clone, Default)]
pub struct ExecutionRevocation {
    revoked: Arc<AtomicBool>,
    validations: Arc<AtomicUsize>,
}

impl ExecutionRevocation {
    pub fn revoke(&self) {
        self.revoked.store(true, Ordering::SeqCst);
    }

    pub fn is_revoked(&self) -> bool {
        self.revoked.load(Ordering::SeqCst)
    }

    pub fn validate(&self) -> Result<(), DbError> {
        self.validations.fetch_add(1, Ordering::SeqCst);
        if self.is_revoked() {
            return Err(DbError::QueryCancelled);
        }
        Ok(())
    }

    pub fn validation_count(&self) -> usize {
        self.validations.load(Ordering::SeqCst)
    }

    fn transaction_failure(&self) -> TransactionFailure {
        TransactionFailure {
            phase: TransactionFailurePhase::Validation,
            statement_index: 0,
            outcome: TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: DbError::QueryCancelled,
        }
    }
}

#[cfg_attr(test, mockall::automock)]
// allow: DbError (carrying detailed String messages) exceeds clippy's result_large_err threshold,
// but this is the common trait port for all connectors — boxing the error would alter the port signature
// across the entire workspace just to appease a lint on a cold error path.
#[allow(clippy::result_large_err)]
#[async_trait]
pub trait DbConnector: Send + Sync {
    async fn change(
        &self,
        _handle: &ConnectionHandle,
        _command: crate::domain::change_journal::ChangeCommand,
    ) -> Result<crate::domain::change_journal::ChangeEvent, DbError> {
        Err(DbError::Unsupported(
            "Safe change journal is unavailable for this driver".into(),
        ))
    }

    async fn connect(&self, config: &ConnectionConfig, password: &str) -> Result<ConnectionHandle, DbError>;

    async fn disconnect(&self, handle: &ConnectionHandle) -> Result<(), DbError>;

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError>;

    async fn query(&self, handle: &ConnectionHandle, sql: &str, params: &[QueryParam]) -> Result<QueryResult, DbError>;

    async fn query_page(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        max_rows: Option<u64>,
    ) -> Result<QueryResultPage, DbError> {
        let mut result = self.query(handle, sql, params).await?;
        let truncated = max_rows.is_some_and(|limit| result.rows.len() as u64 > limit);
        if let Some(limit) = max_rows {
            result.rows.truncate(limit.min(usize::MAX as u64) as usize);
            result.row_count = result.rows.len() as u64;
        }
        Ok(QueryResultPage {
            result,
            truncated,
            messages: Vec::new(),
        })
    }

    /// Reads every row of one read-only query into `sink`, with no row cap.
    ///
    /// Revoking `revocation` stops this read and nothing else on the connection. Connectors that
    /// cannot stream fall back to loading the whole result first: they still enforce their query
    /// timeout, and they need memory for every row.
    async fn stream_query(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        sink: SharedRowSink,
        revocation: ExecutionRevocation,
    ) -> Result<(), DbError> {
        let page = self.query_page(handle, sql, params, None).await?;
        sink.begin(&page.result.columns)?;
        for row in &page.result.rows {
            revocation.validate()?;
            sink.row(row)?;
        }
        Ok(())
    }

    /// Query execution carrying caller-owned revocation. Connectors with an
    /// internal queue must override this and validate the token where the work
    /// actually starts, not only before enqueueing it.
    async fn query_with_revocation(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<QueryResult, DbError> {
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        self.query(handle, sql, params).await
    }

    async fn execute(&self, handle: &ConnectionHandle, sql: &str, params: &[QueryParam]) -> Result<u64, DbError>;

    /// Write execution carrying caller-owned revocation. See
    /// [`DbConnector::query_with_revocation`].
    async fn execute_with_revocation(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<u64, DbError> {
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        self.execute(handle, sql, params).await
    }

    /// Cancel the query currently executing for this connection.
    ///
    /// Providers that cannot safely identify and interrupt the active query
    /// must return `DbError::Unsupported` instead of claiming cancellation.
    async fn cancel(&self, handle: &ConnectionHandle) -> Result<(), DbError>;

    /// Cancel only backends that belong to caller-owned revocable execution.
    /// Providers without per-backend ownership may conservatively fall back to
    /// their connection-wide cancel implementation.
    async fn cancel_revocable(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        self.cancel(handle).await
    }

    /// State of the transaction the active query session holds. Asked after a
    /// failure, so the editor shows what the server says instead of guessing.
    async fn session_transaction(&self, _handle: &ConnectionHandle) -> Result<SessionTransaction, DbError> {
        Ok(SessionTransaction::Unknown)
    }

    /// Execute multiple SQL statements atomically inside a single transaction.
    /// If any statement fails, all changes are rolled back.
    async fn execute_batch(&self, handle: &ConnectionHandle, statements: &[String]) -> Result<u64, DbError>;

    /// Execute read and write statements on one transaction. Implementations
    /// must report whether rollback was confirmed before returning
    /// `TransactionFailure`. A commit failure has an unknown final outcome.
    async fn execute_transaction(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure>;

    /// Transaction execution carrying caller-owned revocation. Provider queues
    /// must validate the token at the execution boundary before the first
    /// statement reaches the engine.
    async fn execute_transaction_with_revocation(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        if let Some(revocation) = revocation.as_ref() {
            if revocation.is_revoked() {
                return Err(revocation.transaction_failure());
            }
        }
        self.execute_transaction(handle, statements, read_statements).await
    }

    /// Execute parameterized write statements atomically. Implementations must
    /// rollback when a statement fails or when an expected mutation affects no
    /// rows, and must retain the statement index in the failure.
    async fn execute_parameterized_transaction(
        &self,
        handle: &ConnectionHandle,
        statements: &[ParameterizedTransactionStatement],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        let _ = (handle, statements);
        Err(TransactionFailure {
            phase: TransactionFailurePhase::Validation,
            statement_index: 0,
            outcome: TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: DbError::Unsupported("parameterized transactions are not supported by this connector".into()),
        })
    }

    /// Execute parameterized writes while validating all target tables on the
    /// transaction connection. Providers with mutable storage-engine metadata
    /// must hold the corresponding metadata locks until commit or savepoint release.
    async fn execute_parameterized_transaction_with_atomic_targets(
        &self,
        handle: &ConnectionHandle,
        targets: &[String],
        statements: &[ParameterizedTransactionStatement],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        let _ = targets;
        self.execute_parameterized_transaction(handle, statements).await
    }

    /// Verify that a target table can participate in an atomic write batch.
    /// Providers with nontransactional storage engines must reject unsupported
    /// targets instead of reporting a successful rollback.
    async fn validate_atomic_write_target(&self, _handle: &ConnectionHandle, _table: &str) -> Result<(), DbError> {
        Ok(())
    }

    async fn extract_subset(
        &self,
        _handle: &ConnectionHandle,
        _request: SubsetRequest,
    ) -> Result<MaskedSubset, DbError> {
        Err(DbError::Validation("subset clone requires SQLite or PostgreSQL".into()))
    }

    async fn introspect(&self, handle: &ConnectionHandle) -> Result<IntrospectResult, DbError>;

    async fn explain(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        analyze: bool,
    ) -> Result<serde_json::Value, DbError>;

    async fn explain_with_revocation(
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
        self.explain(handle, sql, params, analyze).await
    }

    fn dialect(&self, handle: &ConnectionHandle) -> Result<Box<dyn SqlDialect>, DbError>;
}

#[async_trait]
impl<T: DbConnector + ?Sized> DbConnector for Arc<T> {
    async fn change(
        &self,
        handle: &ConnectionHandle,
        command: crate::domain::change_journal::ChangeCommand,
    ) -> Result<crate::domain::change_journal::ChangeEvent, DbError> {
        self.as_ref().change(handle, command).await
    }

    async fn connect(&self, config: &ConnectionConfig, password: &str) -> Result<ConnectionHandle, DbError> {
        self.as_ref().connect(config, password).await
    }

    async fn disconnect(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        self.as_ref().disconnect(handle).await
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        self.as_ref().test_connection(config, password).await
    }

    async fn query(&self, handle: &ConnectionHandle, sql: &str, params: &[QueryParam]) -> Result<QueryResult, DbError> {
        self.as_ref().query(handle, sql, params).await
    }

    async fn stream_query(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        sink: SharedRowSink,
        revocation: ExecutionRevocation,
    ) -> Result<(), DbError> {
        self.as_ref().stream_query(handle, sql, params, sink, revocation).await
    }

    async fn query_with_revocation(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<QueryResult, DbError> {
        self.as_ref()
            .query_with_revocation(handle, sql, params, revocation)
            .await
    }

    async fn execute(&self, handle: &ConnectionHandle, sql: &str, params: &[QueryParam]) -> Result<u64, DbError> {
        self.as_ref().execute(handle, sql, params).await
    }

    async fn execute_with_revocation(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<u64, DbError> {
        self.as_ref()
            .execute_with_revocation(handle, sql, params, revocation)
            .await
    }

    async fn cancel(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        self.as_ref().cancel(handle).await
    }

    async fn cancel_revocable(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        self.as_ref().cancel_revocable(handle).await
    }

    async fn session_transaction(&self, handle: &ConnectionHandle) -> Result<SessionTransaction, DbError> {
        self.as_ref().session_transaction(handle).await
    }

    async fn execute_batch(&self, handle: &ConnectionHandle, statements: &[String]) -> Result<u64, DbError> {
        self.as_ref().execute_batch(handle, statements).await
    }

    async fn execute_transaction(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        self.as_ref()
            .execute_transaction(handle, statements, read_statements)
            .await
    }

    async fn execute_transaction_with_revocation(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        self.as_ref()
            .execute_transaction_with_revocation(handle, statements, read_statements, revocation)
            .await
    }

    async fn execute_parameterized_transaction(
        &self,
        handle: &ConnectionHandle,
        statements: &[ParameterizedTransactionStatement],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        self.as_ref()
            .execute_parameterized_transaction(handle, statements)
            .await
    }

    async fn execute_parameterized_transaction_with_atomic_targets(
        &self,
        handle: &ConnectionHandle,
        targets: &[String],
        statements: &[ParameterizedTransactionStatement],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        self.as_ref()
            .execute_parameterized_transaction_with_atomic_targets(handle, targets, statements)
            .await
    }

    async fn validate_atomic_write_target(&self, handle: &ConnectionHandle, table: &str) -> Result<(), DbError> {
        self.as_ref().validate_atomic_write_target(handle, table).await
    }

    async fn extract_subset(&self, handle: &ConnectionHandle, request: SubsetRequest) -> Result<MaskedSubset, DbError> {
        self.as_ref().extract_subset(handle, request).await
    }

    async fn introspect(&self, handle: &ConnectionHandle) -> Result<IntrospectResult, DbError> {
        self.as_ref().introspect(handle).await
    }

    async fn explain(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        analyze: bool,
    ) -> Result<serde_json::Value, DbError> {
        self.as_ref().explain(handle, sql, params, analyze).await
    }

    async fn explain_with_revocation(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        analyze: bool,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<serde_json::Value, DbError> {
        self.as_ref()
            .explain_with_revocation(handle, sql, params, analyze, revocation)
            .await
    }

    fn dialect(&self, handle: &ConnectionHandle) -> Result<Box<dyn SqlDialect>, DbError> {
        self.as_ref().dialect(handle)
    }
}
