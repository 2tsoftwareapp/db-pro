use super::schema_session::OracleSessionConnection;
use async_trait::async_trait;
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionHandle, SslMode};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{QueryParam, QueryResult};
use db_pro_core::domain::schema::IntrospectResult;
use db_pro_core::ports::{
    DbConnector, ParameterizedTransactionStatement, SqlDialect, TransactionFailure, TransactionStatementResult,
};
use oracle_rs::{Config, Connection, Statement};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::{Mutex, RwLock};

pub(crate) struct OracleDialect;

impl SqlDialect for OracleDialect {
    fn placeholder(&self, index: usize) -> String {
        format!(":{index}")
    }

    fn quote_identifier(&self, name: &str) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }

    fn text_like(&self, column: &str, placeholder: &str) -> String {
        format!("TO_CHAR({column}) LIKE {placeholder} ESCAPE '\\'")
    }

    fn pagination_clause(&self, limit_placeholder: &str, offset_placeholder: &str) -> String {
        format!(" OFFSET {offset_placeholder} ROWS FETCH NEXT {limit_placeholder} ROWS ONLY")
    }

    fn pagination_values(&self, limit: i64, offset: i64) -> [i64; 2] {
        [offset, limit]
    }

    fn update_value_matches(&self, column: &str, placeholder: &str, data_type: &str) -> String {
        let kind = data_type.to_ascii_uppercase();
        if kind.contains("NCLOB") {
            format!("DBMS_LOB.COMPARE({column}, TO_NCLOB({placeholder})) = 0")
        } else if kind.contains("CLOB") {
            format!("DBMS_LOB.COMPARE({column}, TO_CLOB({placeholder})) = 0")
        } else if kind.contains("BLOB") {
            format!("DBMS_LOB.COMPARE({column}, TO_BLOB({placeholder})) = 0")
        } else if kind == "JSON" {
            format!("JSON_EQUAL({column}, {placeholder})")
        } else {
            format!("{column} = {placeholder}")
        }
    }
}

#[cfg(test)]
#[path = "tests/connector_tests.rs"]
mod tests;

pub struct OracleConnector {
    connections: RwLock<HashMap<u64, OracleSession>>,
    next_id: AtomicU64,
}

#[derive(Clone)]
pub(super) struct OracleSession {
    pub(super) connection: std::sync::Arc<Mutex<OracleSessionConnection>>,
    pub(super) timeout: Duration,
    max_rows: u64,
}

impl Default for OracleConnector {
    fn default() -> Self {
        Self::new()
    }
}

impl OracleConnector {
    pub fn new() -> Self {
        Self {
            connections: RwLock::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    async fn open(config: &ConnectionConfig, password: &str) -> Result<Connection, DbError> {
        if config.host.trim().is_empty() || config.database.trim().is_empty() {
            return Err(DbError::Validation("Oracle host and service name are required".into()));
        }
        let mut oracle_config = Config::new(
            config.host.clone(),
            config.port,
            config.database.clone(),
            config.username.clone(),
            password,
        );
        oracle_config.connect_timeout = Duration::from_millis(config.query_timeout_ms);
        if config.ssl_mode != SslMode::Disable {
            if config.ssl_root_cert_path.is_some()
                || config.ssl_client_cert_path.is_some()
                || config.ssl_client_key_path.is_some()
            {
                return Err(DbError::Unsupported(
                    "Oracle custom CA/client certificates require wallet support".into(),
                ));
            }
            // oracle-rs builds its rustls config from the process-wide provider, and this binary
            // links both `ring` and `aws-lc-rs`, so rustls cannot pick a default and panics. That panic
            // killed the connect task and left the UI on "Connecting" forever. `Err` only means a
            // provider is already installed, which is what we need.
            let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
            oracle_config = oracle_config
                .with_tls()
                .map_err(|error| DbError::SslError(format!("Oracle TLS setup failed: {error}")))?;
        }
        match tokio::time::timeout(
            Duration::from_millis(config.query_timeout_ms),
            Connection::connect_with_config(oracle_config),
        )
        .await
        {
            Err(_) => Err(DbError::ConnectionTimeout("Oracle connection timed out".into())),
            Ok(Ok(connection)) => Ok(connection),
            Ok(Err(error)) => Err(DbError::ConnectionFailed(format!("Oracle connection failed: {error}"))),
        }
    }

    pub(super) async fn connection(&self, handle: &ConnectionHandle) -> Result<OracleSession, DbError> {
        self.connections
            .read()
            .await
            .get(&handle.0)
            .cloned()
            .ok_or_else(|| DbError::ConnectionFailed("Oracle connection handle not found".into()))
    }

    pub(super) async fn discard(&self, handle: &ConnectionHandle) {
        self.connections.write().await.remove(&handle.0);
    }

    pub(super) async fn discard_and_close(
        &self,
        handle: &ConnectionHandle,
        connection: &mut OracleSessionConnection,
        timeout: Duration,
    ) {
        self.discard(handle).await;
        // The handle is already unusable; closing is best-effort after an unknown outcome.
        let _ = tokio::time::timeout(timeout, connection.connection.close()).await;
    }

    async fn finish_dml_query(
        &self,
        handle: &ConnectionHandle,
        connection: &mut OracleSessionConnection,
        timeout: Duration,
        result: Result<QueryResult, DbError>,
    ) -> Result<QueryResult, DbError> {
        match result {
            Ok(query_result) => match tokio::time::timeout(timeout, connection.connection.commit()).await {
                Ok(Ok(())) => Ok(query_result),
                Ok(Err(error)) => {
                    self.discard_and_close(handle, connection, timeout).await;
                    Err(DbError::Internal(format!(
                        "Oracle DML commit outcome is unknown: {error}; connection discarded, reconnect before retrying"
                    )))
                }
                Err(_) => {
                    self.discard_and_close(handle, connection, timeout).await;
                    Err(DbError::Internal(format!(
                        "Oracle DML commit timed out after {} ms; outcome is unknown, connection discarded",
                        timeout.as_millis()
                    )))
                }
            },
            Err(query_error) => match tokio::time::timeout(timeout, connection.connection.rollback()).await {
                Ok(Ok(())) => Err(query_error),
                Ok(Err(rollback_error)) => {
                    self.discard_and_close(handle, connection, timeout).await;
                    Err(DbError::Internal(format!(
                        "Oracle DML failed ({query_error}); rollback failed ({rollback_error}); \
                         outcome unknown, connection discarded"
                    )))
                }
                Err(_) => {
                    self.discard_and_close(handle, connection, timeout).await;
                    Err(DbError::Internal(format!(
                        "Oracle DML failed ({query_error}); rollback timed out after {} ms; \
                         outcome unknown, connection discarded",
                        timeout.as_millis()
                    )))
                }
            },
        }
    }
}

#[async_trait]
impl DbConnector for OracleConnector {
    async fn connect(&self, config: &ConnectionConfig, password: &str) -> Result<ConnectionHandle, DbError> {
        if config.readonly {
            return Err(DbError::Unsupported(
                "Oracle read-only sessions are not enabled until server-side enforcement is implemented".into(),
            ));
        }
        let connection = Self::open(config, password).await?;
        let timeout = Duration::from_millis(config.query_timeout_ms);
        let connection = OracleSessionConnection::new(connection, timeout).await?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.connections.write().await.insert(
            id,
            OracleSession {
                connection: std::sync::Arc::new(Mutex::new(connection)),
                timeout,
                max_rows: config.max_rows,
            },
        );
        Ok(ConnectionHandle::new(id))
    }

    async fn disconnect(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        if let Some(session) = self.connections.write().await.remove(&handle.0) {
            session
                .connection
                .lock()
                .await
                .connection
                .close()
                .await
                .map_err(|error| DbError::ConnectionFailed(format!("Oracle disconnect failed: {error}")))?;
        }
        Ok(())
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        Self::open(config, password)
            .await?
            .close()
            .await
            .map_err(|error| DbError::ConnectionFailed(format!("Oracle connection test cleanup failed: {error}")))
    }

    async fn query(&self, handle: &ConnectionHandle, sql: &str, params: &[QueryParam]) -> Result<QueryResult, DbError> {
        let session = self.connection(handle).await?;
        let mut connection = session.connection.lock().await;
        let requested_schema = db_pro_core::application::active_query_schema();
        let is_dml = Statement::new(sql).is_dml();
        let result = super::query::execute(
            &mut connection,
            requested_schema.as_deref(),
            sql,
            params,
            session.timeout,
            session.max_rows,
        )
        .await;
        if is_dml {
            self.finish_dml_query(handle, &mut connection, session.timeout, result)
                .await
        } else {
            result
        }
    }

    async fn query_page(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        max_rows: Option<u64>,
    ) -> Result<db_pro_core::domain::query::QueryResultPage, DbError> {
        let session = self.connection(handle).await?;
        let max_rows = max_rows.filter(|limit| *limit > 0).unwrap_or(u64::MAX);
        let mut connection = session.connection.lock().await;
        let requested_schema = db_pro_core::application::active_query_schema();
        super::query::execute_page(
            &mut connection,
            requested_schema.as_deref(),
            sql,
            params,
            session.timeout,
            max_rows,
        )
        .await
    }

    async fn execute(&self, _handle: &ConnectionHandle, _sql: &str, _params: &[QueryParam]) -> Result<u64, DbError> {
        Err(DbError::Unsupported(
            "Oracle data mutations are not enabled until transaction semantics are verified".into(),
        ))
    }

    async fn execute_parameterized_transaction(
        &self,
        handle: &ConnectionHandle,
        statements: &[ParameterizedTransactionStatement],
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        super::transaction::execute(self, handle, statements).await
    }

    async fn cancel(&self, _handle: &ConnectionHandle) -> Result<(), DbError> {
        Err(DbError::Unsupported(
            "Oracle query cancellation is not implemented".into(),
        ))
    }

    async fn execute_batch(&self, _handle: &ConnectionHandle, _statements: &[String]) -> Result<u64, DbError> {
        Err(DbError::Unsupported(
            "Oracle multi-statement execution is not enabled".into(),
        ))
    }

    async fn execute_transaction(
        &self,
        _handle: &ConnectionHandle,
        _statements: &[String],
        _read_statements: &[bool],
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, TransactionFailure> {
        Err(TransactionFailure {
            phase: db_pro_core::ports::TransactionFailurePhase::Validation,
            statement_index: 0,
            outcome: db_pro_core::ports::TransactionFailureOutcome::NotStarted,
            results: Vec::new(),
            error: DbError::Unsupported(
                "Oracle transactions are not enabled until rollback behavior is verified".into(),
            ),
        })
    }

    async fn introspect(&self, handle: &ConnectionHandle) -> Result<IntrospectResult, DbError> {
        super::schema::introspect(self, handle).await
    }

    async fn explain(
        &self,
        _handle: &ConnectionHandle,
        _sql: &str,
        _params: &[QueryParam],
        _analyze: bool,
    ) -> Result<serde_json::Value, DbError> {
        Err(DbError::Unsupported("Oracle explain is not implemented".into()))
    }

    fn dialect(&self, _handle: &ConnectionHandle) -> Result<Box<dyn SqlDialect>, DbError> {
        Ok(Box::new(OracleDialect))
    }
}
