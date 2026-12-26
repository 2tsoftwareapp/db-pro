use std::sync::Arc;

use crate::domain::connection::{ConnectionHandle, ConnectionId, DriverType};
use crate::domain::error::{DbError, CONNECTION_LOST_IN_FLIGHT_CODE};
use crate::domain::history::{QueryHistory, QueryHistoryStatus, SavedQuery, SavedQueryFolder};
use crate::domain::query::{QueryParam, QueryResult, QueryResultPage};
use crate::domain::run_config::RunConfig;
use crate::domain::safety::{
    classify_statement_safety_for_driver, validate_against_policy_for_driver, ConnectionSafetyPolicy, StatementSafety,
};
use crate::domain::transaction_control::SessionTransaction;
use crate::ports::{
    ConnectionRepository, DbConnector, ExecutionRevocation, IntrospectionCache, NewQueryHistory,
    QueryHistoryRepository, RunConfigRepository, SavedQueryRepository, TransactionFailureOutcome,
    TransactionFailurePhase, TransactionStatementResult,
};

use super::registry::ConnectionRegistry;
use super::sql_policy::{reject_multi_statement, split_statements_for_driver};
use multi_query_execution::MultiQueryExecution;
use query_classification::{classify_statement, StatementClass};

#[path = "query_service/multi_query_execution.rs"]
mod multi_query_execution;
#[path = "query_service/query_classification.rs"]
mod query_classification;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementResultKind {
    ResultSet,
    Command,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiQueryError {
    pub code: String,
    pub message: String,
    pub position: Option<usize>,
    pub detail: Option<String>,
    pub hint: Option<String>,
    pub sqlstate: Option<String>,
    pub was_cancelled: bool,
}

impl MultiQueryError {
    fn message(message: impl Into<String>) -> Self {
        Self {
            code: "QUERY_FAILED".to_owned(),
            message: message.into(),
            position: None,
            detail: None,
            hint: None,
            sqlstate: None,
            was_cancelled: false,
        }
    }

    /// Whether the database could not prove commit or rollback for this failure.
    pub fn final_outcome_unknown(&self) -> bool {
        self.code == "TRANSACTION_FINAL_OUTCOME_UNKNOWN" || self.code == CONNECTION_LOST_IN_FLIGHT_CODE
    }
}

impl From<DbError> for MultiQueryError {
    fn from(error: DbError) -> Self {
        let was_cancelled = matches!(&error, DbError::QueryCancelled);
        Self {
            code: error.code().to_owned(),
            message: error.to_string(),
            position: error.position(),
            detail: None,
            hint: error.hint().map(str::to_owned),
            sqlstate: error.sqlstate().map(str::to_owned),
            was_cancelled,
        }
    }
}

#[derive(Debug)]
pub struct MultiQueryResult {
    pub results: Vec<QueryResult>,
    /// Explicitly identifies each result in `results`. A command can have no
    /// columns, but result shape must not be inferred from that representation
    /// detail by downstream adapters.
    pub result_kinds: Vec<StatementResultKind>,
    pub total_duration_ms: u64,
    /// If execution failed, this holds the relevant index and structured error.
    /// The transaction-level sentinel is `statements.len()`; the message
    /// distinguishes confirmed rollback from an unknown final outcome.
    pub error: Option<(usize, MultiQueryError)>,
}

pub struct QueryService {
    connector: Box<dyn DbConnector>,
    history: Box<dyn QueryHistoryRepository>,
    saved_queries: Box<dyn SavedQueryRepository>,
    run_configs: Box<dyn RunConfigRepository>,
    registry: Arc<ConnectionRegistry>,
    connections: Box<dyn ConnectionRepository>,
    introspection_cache: Option<Box<dyn IntrospectionCache>>,
}

impl QueryService {
    pub fn new(
        connector: Box<dyn DbConnector>,
        history: Box<dyn QueryHistoryRepository>,
        saved_queries: Box<dyn SavedQueryRepository>,
        run_configs: Box<dyn RunConfigRepository>,
        registry: Arc<ConnectionRegistry>,
        connections: Box<dyn ConnectionRepository>,
    ) -> Self {
        Self {
            connector,
            history,
            saved_queries,
            run_configs,
            registry,
            connections,
            introspection_cache: None,
        }
    }

    pub fn with_introspection_cache(mut self, cache: Box<dyn IntrospectionCache>) -> Self {
        self.introspection_cache = Some(cache);
        self
    }

    async fn invalidate_schema_cache(&self, connection_id: &ConnectionId) {
        let Some(cache) = self.introspection_cache.as_ref() else {
            return;
        };
        if let Err(error) = cache.invalidate(connection_id).await {
            tracing::warn!("failed to invalidate schema cache after query DDL: {error}");
        }
    }

    /// The connection's driver — statement splitting must lex `'…'` strings the
    /// way the target engine does, so gates agree with the server (#477).
    async fn driver_for(&self, connection_id: &ConnectionId) -> Result<DriverType, DbError> {
        Ok(self
            .connections
            .get_config(connection_id)
            .await?
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} not found")))?
            .driver)
    }

    async fn invalidate_schema_cache_if_ddl(&self, connection_id: &ConnectionId, sql: &str, driver: DriverType) {
        if matches!(
            classify_statement_safety_for_driver(sql, driver),
            Some(StatementSafety::Ddl)
        ) {
            self.invalidate_schema_cache(connection_id).await;
        }
    }

    /// Build the safety policy for a connection based on its persisted config.
    async fn safety_policy_for(&self, connection_id: &ConnectionId) -> Result<ConnectionSafetyPolicy, DbError> {
        let config = self
            .connections
            .get_config(connection_id)
            .await?
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} not found")))?;
        if config.readonly {
            Ok(ConnectionSafetyPolicy::read_only())
        } else {
            Ok(ConnectionSafetyPolicy::full_access())
        }
    }

    pub async fn execute(
        &self,
        connection_id: &ConnectionId,
        sql: &str,
        params: &[QueryParam],
        database: Option<&str>,
        schema: Option<&str>,
    ) -> Result<QueryResult, DbError> {
        let max_rows = self
            .connections
            .get_config(connection_id)
            .await?
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} not found")))?
            .max_rows;
        self.execute_page(connection_id, sql, params, database, schema, Some(max_rows))
            .await
            .map(|page| page.result)
    }

    pub async fn execute_page(
        &self,
        connection_id: &ConnectionId,
        sql: &str,
        params: &[QueryParam],
        database: Option<&str>,
        schema: Option<&str>,
        max_rows: Option<u64>,
    ) -> Result<QueryResultPage, DbError> {
        let driver = self.driver_for(connection_id).await?;
        reject_multi_statement(sql, driver)?;

        let handle = self
            .registry
            .get(connection_id)
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} is not active")))?;

        // Enforce safety policy (readonly, etc.)
        let policy = self.safety_policy_for(connection_id).await?;
        validate_against_policy_for_driver(sql, &policy, driver).map_err(DbError::QueryFailed)?;

        let started = std::time::Instant::now();
        let row_limit = max_rows.filter(|_| {
            matches!(
                classify_statement_safety_for_driver(sql, driver),
                Some(StatementSafety::Read)
            )
        });
        let outcome =
            super::query_schema::with_query_schema(schema, self.connector.query_page(&handle, sql, params, row_limit))
                .await;
        let page = match outcome {
            Ok(mut page) => {
                if page.result.duration_ms == 0 {
                    // Not every connector times its own reads.
                    page.result.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                }
                if let Err(error) = page.result.validate() {
                    // #600: an invalid result set is still a failed run worth keeping.
                    let failed = failed_history_result(started.elapsed());
                    self.record_history(NewQueryHistory {
                        connection_id,
                        sql,
                        result: Some(&failed),
                        status: QueryHistoryStatus::Failed,
                        database: database.map(str::to_owned),
                        schema: schema.map(str::to_owned),
                        error_message: Some(error.to_string()),
                        sqlstate: None,
                        source: None,
                    })
                    .await;
                    return Err(DbError::QueryFailed(error));
                }
                page
            }
            Err(error) => {
                let failed = failed_history_result(started.elapsed());
                self.record_history(NewQueryHistory {
                    connection_id,
                    sql,
                    result: Some(&failed),
                    status: failure_status(matches!(&error, DbError::QueryCancelled), false),
                    database: database.map(str::to_owned),
                    schema: schema.map(str::to_owned),
                    error_message: Some(error.to_string()),
                    sqlstate: error.sqlstate().map(str::to_owned),
                    source: None,
                })
                .await;
                return Err(error);
            }
        };
        self.invalidate_schema_cache_if_ddl(connection_id, sql, driver).await;
        self.record_history(NewQueryHistory {
            connection_id,
            sql,
            result: Some(&page.result),
            status: QueryHistoryStatus::Success,
            database: database.map(str::to_owned),
            schema: schema.map(str::to_owned),
            error_message: None,
            sqlstate: None,
            source: None,
        })
        .await;

        Ok(page)
    }

    /// Cancel the query currently running on a connection.
    pub async fn cancel(&self, connection_id: &ConnectionId) -> Result<(), DbError> {
        let handle = self
            .registry
            .get(connection_id)
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} is not active")))?;
        self.connector.cancel(&handle).await
    }

    /// State of the transaction the active query session holds.
    pub async fn session_transaction(&self, connection_id: &ConnectionId) -> Result<SessionTransaction, DbError> {
        let handle = self
            .registry
            .get(connection_id)
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} is not active")))?;
        self.connector.session_transaction(&handle).await
    }

    /// Cancel only caller-owned revocable backends when the provider can
    /// distinguish them from the user's ordinary editor queries.
    pub async fn cancel_revocable(&self, connection_id: &ConnectionId) -> Result<(), DbError> {
        let handle = self
            .registry
            .get(connection_id)
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} is not active")))?;
        self.connector.cancel_revocable(&handle).await
    }

    pub async fn execute_multi(
        &self,
        connection_id: &ConnectionId,
        sql: &str,
        database: Option<&str>,
        schema: Option<&str>,
    ) -> Result<MultiQueryResult, DbError> {
        self.execute_multi_with_expected_handle(connection_id, sql, database, schema, None, None)
            .await
    }

    pub async fn execute_multi_with_expected_handle(
        &self,
        connection_id: &ConnectionId,
        sql: &str,
        database: Option<&str>,
        schema: Option<&str>,
        expected_handle: Option<ConnectionHandle>,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<MultiQueryResult, DbError> {
        let handle = self
            .registry
            .get(connection_id)
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} is not active")))?;
        if expected_handle.is_some_and(|expected| expected != handle) {
            return Err(DbError::ConnectionFailed(format!(
                "connection {connection_id} target changed before execution"
            )));
        }
        let driver = self.driver_for(connection_id).await?;
        let policy = self.safety_policy_for(connection_id).await?;
        let statements = split_statements_for_driver(sql, driver);
        if statements.is_empty() {
            return Err(DbError::QueryFailed("empty SQL statement".into()));
        }

        let query_statements = statements
            .iter()
            .map(|statement| matches!(classify_statement(statement, driver), StatementClass::Read))
            .collect::<Vec<_>>();
        let has_mutation = statements.iter().any(|statement| {
            !matches!(
                classify_statement_safety_for_driver(statement, driver),
                Some(StatementSafety::Read)
            )
        });
        let has_schema_change = statements.iter().any(|statement| {
            matches!(
                classify_statement_safety_for_driver(statement, driver),
                Some(StatementSafety::Ddl)
            )
        });
        let execution = MultiQueryExecution {
            service: self,
            connection_id,
            handle: &handle,
            policy: &policy,
            driver,
            statements: &statements,
            query_statements: &query_statements,
            has_schema_change,
            started_at: std::time::Instant::now(),
            revocation,
        };

        // A batch refused before it runs must not reach the database and must not
        // leave a history row: nothing happened, so there is nothing to remember.
        if statements.len() > 1 && has_mutation {
            if let Some(error) = execution.validate_transactional_batch() {
                return Ok(MultiQueryResult {
                    results: Vec::new(),
                    result_kinds: Vec::new(),
                    total_duration_ms: execution.elapsed_ms(),
                    error: Some(error),
                });
            }
        }

        let mut result = super::query_schema::with_query_schema(schema, async {
            if statements.len() > 1 && has_mutation {
                execution.execute_transactional().await
            } else {
                execution.execute_sequential().await
            }
        })
        .await;
        result.total_duration_ms = execution.elapsed_ms();

        // #600: failed scripts go to history too, and a successful multi-statement run records
        // the whole script's duration and row total rather than the first statement's metrics.
        if let Some((_, failure)) = result.error.as_ref() {
            let failed = failed_history_result(execution.started_at.elapsed());
            self.record_history(NewQueryHistory {
                connection_id,
                sql,
                result: Some(&failed),
                status: failure_status(failure.was_cancelled, failure.final_outcome_unknown()),
                database: database.map(str::to_owned),
                schema: schema.map(str::to_owned),
                error_message: Some(failure.message.clone()),
                sqlstate: failure.sqlstate.clone(),
                source: None,
            })
            .await;
            return Ok(result);
        }

        if statements.len() == 1 && has_schema_change {
            self.invalidate_schema_cache(connection_id).await;
        }
        let script_result = script_history_result(&result);
        self.record_history(NewQueryHistory {
            connection_id,
            sql,
            result: Some(&script_result),
            status: QueryHistoryStatus::Success,
            database: database.map(str::to_owned),
            schema: schema.map(str::to_owned),
            error_message: None,
            sqlstate: None,
            source: None,
        })
        .await;

        Ok(result)
    }

    pub async fn explain(
        &self,
        connection_id: &ConnectionId,
        sql: &str,
        params: &[QueryParam],
        analyze: bool,
        schema: Option<&str>,
    ) -> Result<serde_json::Value, DbError> {
        self.explain_with_expected_handle(connection_id, sql, params, analyze, schema, None, None)
            .await
    }

    // allow: SQL shape, analyze mode, schema, pinned target, and revocation are separate execution inputs;
    // a one-use parameter object would hide the call-site contract without reducing the data passed.
    #[allow(clippy::too_many_arguments)]
    pub async fn explain_with_expected_handle(
        &self,
        connection_id: &ConnectionId,
        sql: &str,
        params: &[QueryParam],
        analyze: bool,
        schema: Option<&str>,
        expected_handle: Option<ConnectionHandle>,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<serde_json::Value, DbError> {
        let driver = self.driver_for(connection_id).await?;
        reject_multi_statement(sql, driver)?;

        let handle = self
            .registry
            .get(connection_id)
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} is not active")))?;
        if expected_handle.is_some_and(|expected| expected != handle) {
            return Err(DbError::ConnectionFailed(format!(
                "connection {connection_id} target changed before execution"
            )));
        }

        let policy = self.safety_policy_for(connection_id).await?;
        // EXPLAIN ANALYZE executes the statement — classify through the wrapped form.
        let policy_sql = if analyze {
            format!("EXPLAIN ANALYZE {sql}")
        } else {
            sql.to_owned()
        };
        validate_against_policy_for_driver(&policy_sql, &policy, driver).map_err(DbError::QueryFailed)?;

        super::query_schema::with_query_schema(schema, async {
            if revocation.is_some() {
                self.connector
                    .explain_with_revocation(&handle, sql, params, analyze, revocation)
                    .await
            } else {
                self.connector.explain(&handle, sql, params, analyze).await
            }
        })
        .await
    }

    pub async fn get_history(&self, connection_id: &ConnectionId, limit: u32) -> Result<Vec<QueryHistory>, DbError> {
        self.history.list(connection_id, limit).await
    }

    pub async fn save_query(
        &self,
        connection_id: &ConnectionId,
        name: &str,
        sql: &str,
        folder: Option<&str>,
    ) -> Result<SavedQuery, DbError> {
        self.save_query_with_id(connection_id, None, name, sql, folder).await
    }

    pub async fn save_query_with_id(
        &self,
        connection_id: &ConnectionId,
        saved_query_id: Option<uuid::Uuid>,
        name: &str,
        sql: &str,
        folder: Option<&str>,
    ) -> Result<SavedQuery, DbError> {
        let existing = if let Some(id) = saved_query_id {
            Some(
                self.saved_queries
                    .list(connection_id)
                    .await?
                    .into_iter()
                    .find(|query| query.id == id)
                    .ok_or_else(|| DbError::NotFound(format!("saved query not found: {id}")))?,
            )
        } else {
            None
        };
        let query = SavedQuery {
            id: existing.as_ref().map_or_else(uuid::Uuid::new_v4, |query| query.id),
            connection_id: *connection_id,
            name: name.to_string(),
            sql: sql.to_string(),
            folder: folder.map(String::from),
            created_at: existing.map_or_else(chrono::Utc::now, |query| query.created_at),
        };
        self.saved_queries.save(&query).await?;
        Ok(query)
    }

    pub async fn list_saved_queries(&self, connection_id: &ConnectionId) -> Result<Vec<SavedQuery>, DbError> {
        self.saved_queries.list(connection_id).await
    }

    pub async fn delete_saved_query(&self, id: &uuid::Uuid) -> Result<(), DbError> {
        self.saved_queries.delete(id).await
    }

    pub async fn rename_saved_query(&self, id: &uuid::Uuid, new_name: &str) -> Result<(), DbError> {
        self.saved_queries.rename(id, new_name).await
    }

    pub async fn create_folder(&self, connection_id: &ConnectionId, name: &str) -> Result<SavedQueryFolder, DbError> {
        let folder = SavedQueryFolder {
            id: uuid::Uuid::new_v4(),
            connection_id: *connection_id,
            name: name.to_string(),
            created_at: chrono::Utc::now(),
        };
        self.saved_queries.create_folder(&folder).await?;
        Ok(folder)
    }

    pub async fn list_folders(&self, connection_id: &ConnectionId) -> Result<Vec<SavedQueryFolder>, DbError> {
        self.saved_queries.list_folders(connection_id).await
    }

    pub async fn delete_folder(&self, id: &uuid::Uuid) -> Result<(), DbError> {
        self.saved_queries.delete_folder(id).await
    }

    pub async fn save_run_config(
        &self,
        connection_id: &ConnectionId,
        name: &str,
        sql: &str,
        timeout_ms: u64,
        max_rows: u64,
    ) -> Result<RunConfig, DbError> {
        let config = RunConfig {
            id: uuid::Uuid::new_v4(),
            connection_id: *connection_id,
            name: name.to_string(),
            sql: sql.to_string(),
            timeout_ms,
            max_rows,
            created_at: chrono::Utc::now(),
        };
        self.run_configs.save(&config).await?;
        Ok(config)
    }

    pub async fn list_run_configs(&self, connection_id: &ConnectionId) -> Result<Vec<RunConfig>, DbError> {
        self.run_configs.list(connection_id).await
    }

    pub async fn delete_run_config(&self, id: &uuid::Uuid) -> Result<(), DbError> {
        self.run_configs.delete(id).await
    }
}

fn format_transaction_failure(
    phase: TransactionFailurePhase,
    outcome: TransactionFailureOutcome,
    error: &DbError,
) -> String {
    match (phase, outcome) {
        (_, TransactionFailureOutcome::RolledBack) if error.is_connection_lost() => {
            format!("the session ended before COMMIT, so the database kept nothing: {error}")
        }
        (TransactionFailurePhase::Statement, TransactionFailureOutcome::RolledBack) => {
            format!("transaction rolled back: {error}")
        }
        (TransactionFailurePhase::Statement, TransactionFailureOutcome::LeftOpen) => {
            format!("statement failed; the open transaction is still held: {error}")
        }
        (TransactionFailurePhase::Begin, TransactionFailureOutcome::LeftOpen) => {
            format!("nothing ran; the open transaction is still held: {error}")
        }
        (_, TransactionFailureOutcome::NotStarted) => format!("transaction did not start: {error}"),
        _ => format!("transaction failed; final outcome is unknown: {error}"),
    }
}

/// Message for a multi-statement batch that carries its own transaction control (#147).
///
/// It names the verb and the reason, and it states the two ways out, because the user's next
/// action depends on knowing that the batch — not the verb — is what is refused here.
fn transaction_control_rejection(verb: &str) -> String {
    format!(
        "`{verb}` is not allowed inside a multi-statement batch: the batch runs in one transaction, so `{verb}` \
         would end that transaction and leave the statements before it committed. Remove the transaction control, \
         or run each statement separately."
    )
}

fn transaction_result_to_query_result(
    result: TransactionStatementResult,
) -> Result<(StatementResultKind, QueryResult), DbError> {
    let (kind, query_result) = match result {
        TransactionStatementResult::Query(query) => (StatementResultKind::ResultSet, query),
        TransactionStatementResult::Affected { row_count, duration_ms } => (
            StatementResultKind::Command,
            QueryResult {
                columns: Vec::new(),
                rows: Vec::new(),
                row_count,
                duration_ms,
            },
        ),
    };
    query_result.validate().map_err(DbError::QueryFailed)?;
    Ok((kind, query_result))
}

impl QueryService {
    /// Persist one history entry, masking credentials (#599) and never failing the query.
    async fn record_history(&self, entry: NewQueryHistory<'_>) {
        let NewQueryHistory {
            connection_id,
            sql,
            result,
            status,
            database,
            schema,
            error_message,
            sqlstate,
            source,
        } = entry;
        let redacted_sql = history_sql(sql);
        let error_message = error_message.map(|message| crate::domain::audit::redact_secrets(&message).0);
        let entry = NewQueryHistory {
            connection_id,
            sql: &redacted_sql,
            result,
            status,
            database,
            schema,
            error_message,
            sqlstate,
            source: source.or_else(|| super::active_query_run().map(|run| run.source())),
        };
        if let Err(error) = self.history.save(entry).await {
            tracing::warn!("failed to save query history: {error}");
        }
    }

    /// Record a statement the caller stopped waiting for after a cancel request.
    pub async fn record_abandoned(
        &self,
        connection_id: &ConnectionId,
        sql: &str,
        schema: Option<&str>,
        elapsed: std::time::Duration,
    ) {
        let result = failed_history_result(elapsed);
        self.record_history(NewQueryHistory {
            connection_id,
            sql,
            result: Some(&result),
            status: QueryHistoryStatus::Cancelled,
            database: None,
            schema: schema.map(str::to_owned),
            error_message: Some("The database did not confirm that the statement stopped.".to_owned()),
            sqlstate: None,
            source: None,
        })
        .await;
    }
}

/// A failure counts as cancelled when the user asked to stop, however the engine worded it.
/// An unknown commit outcome stays a failure, because it needs a check by the user.
fn failure_status(was_cancelled: bool, outcome_unknown: bool) -> QueryHistoryStatus {
    let cancel_requested = super::active_query_run().is_some_and(|run| run.is_cancel_requested());
    if was_cancelled || (cancel_requested && !outcome_unknown) {
        QueryHistoryStatus::Cancelled
    } else {
        QueryHistoryStatus::Failed
    }
}

/// Synthetic result describing a failed statement: zero rows, real elapsed time (#600).
fn failed_history_result(elapsed: std::time::Duration) -> QueryResult {
    QueryResult {
        columns: Vec::new(),
        rows: Vec::new(),
        row_count: 0,
        duration_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
    }
}

/// Whole-script metrics for history: summed duration and row count (#600).
fn script_history_result(result: &MultiQueryResult) -> QueryResult {
    QueryResult {
        columns: Vec::new(),
        rows: Vec::new(),
        row_count: result.results.iter().map(|result| result.row_count).sum(),
        duration_ms: result.total_duration_ms,
    }
}

/// SQL stored in query history, with credentials masked (#599).
///
/// `ALTER ROLE … PASSWORD 'x'`, `USER MAPPING … OPTIONS (password 'x')`,
/// `CREATE SUBSCRIPTION … CONNECTION 'host=… password=x'` and `dblink_connect('…password=x…')` all
/// reach the meta store otherwise, where they are visible in History and travel with backups.
/// Statements without secrets are returned unchanged so history stays recognisable.
fn history_sql(sql: &str) -> String {
    let (redacted, _) = crate::domain::audit::redact_secrets(sql);
    redacted
}

#[cfg(test)]
pub(crate) fn history_sql_for_test(sql: &str) -> String {
    history_sql(sql)
}

#[cfg(test)]
#[path = "tests/query_service_tests.rs"]
mod tests;
