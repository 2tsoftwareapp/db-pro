use async_trait::async_trait;
use db_pro_core::application::subset_clone_service::MaskedSubset;
use db_pro_core::domain::capabilities::DatabaseCapabilities;
use db_pro_core::domain::connection::ConnectionConfig;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::subset_clone::SubsetRequest;
use db_pro_core::ports::{
    DbConnector, DocumentConnectionConfig, DocumentConnector, DocumentNamespace, DocumentRecord, DocumentUpdateOutcome,
    ExecutionRevocation, FindDocuments, ProviderFactory, UpdateDocument,
};
use std::collections::HashMap;
use std::sync::Arc;

use crate::duckdb::connector::DuckDbConnector;
use crate::mongodb::connector::MongoDbConnector;
use crate::mysql::connector::MySqlConnector;
use crate::oracle::connector::OracleConnector;
use crate::postgres::connector::PostgresConnector;
use crate::sqlite::connector::SQLiteConnector;
use crate::sqlserver::connector::SqlServerConnector;

// ---------------------------------------------------------------------------
// Provider factories — one per driver, registered at startup
// ---------------------------------------------------------------------------

struct PostgresFactory(Option<std::path::PathBuf>);
#[async_trait]
impl ProviderFactory for PostgresFactory {
    fn driver(&self) -> db_pro_core::domain::connection::DriverType {
        db_pro_core::domain::connection::DriverType::Postgres
    }

    fn capabilities(&self, _config: &ConnectionConfig) -> DatabaseCapabilities {
        DatabaseCapabilities::postgres()
    }

    fn build(&self) -> Box<dyn DbConnector> {
        let mut connector = PostgresConnector::new();
        connector.meta_path = self.0.clone();
        Box::new(connector)
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        PostgresConnector::new().test_connection(config, password).await
    }
}

struct SqliteFactory(Option<std::path::PathBuf>);
#[async_trait]
impl ProviderFactory for SqliteFactory {
    fn driver(&self) -> db_pro_core::domain::connection::DriverType {
        db_pro_core::domain::connection::DriverType::SQLite
    }

    fn capabilities(&self, _config: &ConnectionConfig) -> DatabaseCapabilities {
        DatabaseCapabilities::sqlite()
    }

    fn build(&self) -> Box<dyn DbConnector> {
        let mut connector = SQLiteConnector::new();
        connector.meta_path = self.0.clone();
        Box::new(connector)
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        SQLiteConnector::new().test_connection(config, password).await
    }
}

struct DuckDbFactory;
#[async_trait]
impl ProviderFactory for DuckDbFactory {
    fn driver(&self) -> db_pro_core::domain::connection::DriverType {
        db_pro_core::domain::connection::DriverType::DuckDb
    }

    fn capabilities(&self, _config: &ConnectionConfig) -> DatabaseCapabilities {
        DatabaseCapabilities::duckdb()
    }

    fn build(&self) -> Box<dyn DbConnector> {
        Box::new(DuckDbConnector::new())
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        DuckDbConnector::new().test_connection(config, password).await
    }
}

struct MySqlFactory(Option<std::path::PathBuf>);
#[async_trait]
impl ProviderFactory for MySqlFactory {
    fn driver(&self) -> db_pro_core::domain::connection::DriverType {
        db_pro_core::domain::connection::DriverType::Mysql
    }

    fn capabilities(&self, _config: &ConnectionConfig) -> DatabaseCapabilities {
        DatabaseCapabilities::mysql()
    }

    fn build(&self) -> Box<dyn DbConnector> {
        let mut connector = MySqlConnector::new();
        connector.meta_path = self.0.clone();
        Box::new(connector)
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        MySqlConnector::new().test_connection(config, password).await
    }
}

struct SqlServerFactory;
#[async_trait]
impl ProviderFactory for SqlServerFactory {
    fn driver(&self) -> db_pro_core::domain::connection::DriverType {
        db_pro_core::domain::connection::DriverType::SqlServer
    }

    fn capabilities(&self, _config: &ConnectionConfig) -> DatabaseCapabilities {
        DatabaseCapabilities::sql_server()
    }

    fn build(&self) -> Box<dyn DbConnector> {
        Box::new(SqlServerConnector::new())
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        SqlServerConnector::new().test_connection(config, password).await
    }
}

struct OracleFactory;
#[async_trait]
impl ProviderFactory for OracleFactory {
    fn driver(&self) -> db_pro_core::domain::connection::DriverType {
        db_pro_core::domain::connection::DriverType::Oracle
    }

    fn capabilities(&self, _config: &ConnectionConfig) -> DatabaseCapabilities {
        DatabaseCapabilities::oracle()
    }

    fn build(&self) -> Box<dyn DbConnector> {
        Box::new(OracleConnector::new())
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        OracleConnector::new().test_connection(config, password).await
    }
}

// ---------------------------------------------------------------------------
// CompositeConnector — dispatches via registered factories
// ---------------------------------------------------------------------------

/// A single connection handle and the connector (built by its factory)
/// that owns it. The connector is wrapped in `Arc` so we can clone it
/// and drop the lock before awaiting — `RwLockWriteGuard` is not `Send`.
/// `tunnel` keeps the SSH forwarding process alive for the connection's
/// lifetime; dropping the handle kills the child process (#400).
struct ActiveConnection {
    connector: ActiveProvider,
    inner_handle: db_pro_core::domain::connection::ConnectionHandle,
    driver: db_pro_core::domain::connection::DriverType,
    /// Held only for its `Drop` — kills the forwarding child process.
    tunnel: Option<crate::ssh::SshTunnelHandle>,
}

enum ActiveProvider {
    Sql(Arc<dyn DbConnector>),
    Document(Arc<dyn DocumentConnector>),
}

pub struct CompositeConnector {
    factories: HashMap<db_pro_core::domain::connection::DriverType, Box<dyn ProviderFactory>>,
    mongo: Arc<MongoDbConnector>,
    connections: std::sync::RwLock<HashMap<u64, ActiveConnection>>,
    next_id: std::sync::atomic::AtomicU64,
}

impl CompositeConnector {
    pub fn with_journal(mut self, path: std::path::PathBuf) -> Self {
        self.register_factory(Box::new(PostgresFactory(Some(path.clone()))));
        self.register_factory(Box::new(MySqlFactory(Some(path.clone()))));
        self.register_factory(Box::new(SqliteFactory(Some(path))));
        self
    }

    pub fn new() -> Self {
        let mut factories: HashMap<db_pro_core::domain::connection::DriverType, Box<dyn ProviderFactory>> =
            HashMap::new();
        factories.insert(
            db_pro_core::domain::connection::DriverType::Postgres,
            Box::new(PostgresFactory(None)),
        );
        factories.insert(
            db_pro_core::domain::connection::DriverType::SQLite,
            Box::new(SqliteFactory(None)),
        );
        factories.insert(
            db_pro_core::domain::connection::DriverType::Mysql,
            Box::new(MySqlFactory(None)),
        );
        factories.insert(
            db_pro_core::domain::connection::DriverType::SqlServer,
            Box::new(SqlServerFactory),
        );
        factories.insert(
            db_pro_core::domain::connection::DriverType::Oracle,
            Box::new(OracleFactory),
        );
        factories.insert(
            db_pro_core::domain::connection::DriverType::DuckDb,
            Box::new(DuckDbFactory),
        );

        Self {
            factories,
            mongo: Arc::new(MongoDbConnector::new()),
            connections: std::sync::RwLock::new(HashMap::new()),
            next_id: std::sync::atomic::AtomicU64::new(1),
        }
    }

    /// Register a new provider factory. Returns the previous factory for
    /// the same driver, if any — so a caller that registers a stub for
    /// testing can restore the original afterwards.
    pub fn register_factory(&mut self, factory: Box<dyn ProviderFactory>) -> Option<Box<dyn ProviderFactory>> {
        self.factories.insert(factory.driver(), factory)
    }

    /// The capabilities advertised for the given connection config.
    /// Branches on capability, not driver type: `composite.capabilities(config)`.
    pub fn capabilities(&self, config: &ConnectionConfig) -> DatabaseCapabilities {
        self.factories
            .get(&config.driver)
            .map(|factory| factory.capabilities(config))
            .unwrap_or_else(|| DatabaseCapabilities::for_driver(config.driver))
    }

    pub fn postgres_connector(&self) -> Arc<PostgresConnector> {
        Arc::new(PostgresConnector::new())
    }

    pub fn inner_postgres_handle(
        &self,
        composite_handle: &db_pro_core::domain::connection::ConnectionHandle,
    ) -> Result<db_pro_core::domain::connection::ConnectionHandle, DbError> {
        let guard = self.connections.read().unwrap_or_else(|e| e.into_inner());
        let conn = guard
            .get(&composite_handle.0)
            .ok_or_else(|| DbError::ConnectionFailed(format!("unknown connection handle {}", composite_handle.0)))?;
        if conn.driver != db_pro_core::domain::connection::DriverType::Postgres {
            return Err(DbError::Validation("connection is not PostgreSQL".into()));
        }
        Ok(conn.inner_handle)
    }

    pub async fn test_ssh_tunnel(
        &self,
        config: &db_pro_core::domain::connection::SshTunnelConfig,
    ) -> Result<(), DbError> {
        use crate::ssh::{SshTunnel, SshTunnelConfig};
        let tunnel_config = SshTunnelConfig {
            host: config.host.clone(),
            port: config.port,
            user: config.user.clone(),
            private_key_path: config.private_key_path.clone(),
            password: config.password.clone(),
        };
        SshTunnel::test(&tunnel_config).await
    }

    /// Clone the connector and inner handle for a connection, so we can
    /// drop the lock before calling an async method — `RwLockWriteGuard`
    /// is not `Send` and cannot be held across an `.await`.
    fn clone_connection(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
    ) -> Result<(Arc<dyn DbConnector>, db_pro_core::domain::connection::ConnectionHandle), DbError> {
        let guard = self.connections.read().unwrap_or_else(|e| e.into_inner());
        let conn = guard
            .get(&handle.0)
            .ok_or_else(|| DbError::ConnectionFailed(format!("unknown connection handle {}", handle.0)))?;
        match &conn.connector {
            ActiveProvider::Sql(connector) => Ok((Arc::clone(connector), conn.inner_handle)),
            ActiveProvider::Document(_) => Err(DbError::Unsupported(
                "MongoDB connection does not support SQL operations".into(),
            )),
        }
    }

    fn clone_document_connection(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
    ) -> Result<
        (
            Arc<dyn DocumentConnector>,
            db_pro_core::domain::connection::ConnectionHandle,
        ),
        DbError,
    > {
        let guard = self.connections.read().unwrap_or_else(|e| e.into_inner());
        let conn = guard
            .get(&handle.0)
            .ok_or_else(|| DbError::ConnectionFailed(format!("unknown connection handle {}", handle.0)))?;
        match &conn.connector {
            ActiveProvider::Document(connector) => Ok((Arc::clone(connector), conn.inner_handle)),
            ActiveProvider::Sql(_) => Err(DbError::Unsupported(
                "SQL connection does not support document operations".into(),
            )),
        }
    }
    /// Establish the SSH tunnel leg before any DB traffic when the config asks
    /// for one (#400). Returns the rewritten config (host → 127.0.0.1, port →
    /// tunnel local port) plus the tunnel handle that must stay alive while
    /// the connection is in use.
    async fn effective_config(
        config: &ConnectionConfig,
    ) -> Result<(ConnectionConfig, Option<crate::ssh::SshTunnelHandle>), DbError> {
        let Some(ssh) = config.ssh_tunnel.as_ref() else {
            return Ok((config.clone(), None));
        };
        let tunnel_config = crate::ssh::SshTunnelConfig {
            host: ssh.host.clone(),
            port: ssh.port,
            user: ssh.user.clone(),
            private_key_path: ssh.private_key_path.clone(),
            password: ssh.password.clone(),
        };
        let tunnel = crate::ssh::SshTunnel::start(&tunnel_config, &config.host, config.port)
            .await
            .map_err(|error| DbError::ConnectionFailed(format!("SSH tunnel to {} failed: {error}", ssh.host)))?;
        let mut effective = config.clone();
        effective.host = "127.0.0.1".to_owned();
        effective.port = tunnel.local_port();
        Ok((effective, Some(tunnel)))
    }
}

impl Default for CompositeConnector {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl DbConnector for CompositeConnector {
    async fn change(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        command: db_pro_core::domain::change_journal::ChangeCommand,
    ) -> Result<db_pro_core::domain::change_journal::ChangeEvent, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.change(&inner, command).await
    }

    async fn connect(
        &self,
        config: &ConnectionConfig,
        password: &str,
    ) -> Result<db_pro_core::domain::connection::ConnectionHandle, DbError> {
        use db_pro_core::domain::connection::DriverType;
        if config.is_production()
            && !matches!(
                config.driver,
                DriverType::Postgres | DriverType::Mysql | DriverType::SQLite | DriverType::DuckDb
            )
        {
            return Err(DbError::Unsupported(
                "Production Guard is unavailable for this driver".into(),
            ));
        }
        if config.driver == db_pro_core::domain::connection::DriverType::MongoDb {
            let options = mongo_config(config)?;
            let inner_handle = self.mongo.connect(&options, password).await?;
            let id = self.next_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.connections.write().unwrap_or_else(|e| e.into_inner()).insert(
                id,
                ActiveConnection {
                    connector: ActiveProvider::Document(self.mongo.clone()),
                    inner_handle,
                    driver: config.driver,
                    tunnel: None,
                },
            );
            return Ok(db_pro_core::domain::connection::ConnectionHandle(id));
        }
        let factory = self
            .factories
            .get(&config.driver)
            .ok_or_else(|| DbError::Validation(format!("unsupported driver: {:?}", config.driver)))?;
        // SSH leg first: Connect and Test both exercise the real tunnel (#400).
        let (effective, tunnel) = Self::effective_config(config).await?;
        let connector = factory.build();
        let inner_handle = match connector.connect(&effective, password).await {
            Ok(handle) => handle,
            Err(error) => {
                drop(tunnel);
                return Err(error);
            }
        };

        let id = self.next_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        self.connections.write().unwrap_or_else(|e| e.into_inner()).insert(
            id,
            ActiveConnection {
                connector: ActiveProvider::Sql(Arc::from(connector)),
                inner_handle,
                driver: config.driver,
                tunnel,
            },
        );

        Ok(db_pro_core::domain::connection::ConnectionHandle(id))
    }

    async fn disconnect(&self, handle: &db_pro_core::domain::connection::ConnectionHandle) -> Result<(), DbError> {
        let conn = {
            let mut guard = self.connections.write().unwrap_or_else(|e| e.into_inner());
            guard
                .remove(&handle.0)
                .ok_or_else(|| DbError::ConnectionFailed(format!("unknown connection handle {}", handle.0)))?
        };
        let result = match conn.connector {
            ActiveProvider::Sql(connector) => connector.disconnect(&conn.inner_handle).await,
            ActiveProvider::Document(connector) => connector.disconnect(&conn.inner_handle).await,
        };
        drop(conn.tunnel);
        result
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        if config.driver == db_pro_core::domain::connection::DriverType::MongoDb {
            return self.mongo.test_connection(&mongo_config(config)?, password).await;
        }
        let factory = self
            .factories
            .get(&config.driver)
            .ok_or_else(|| DbError::Validation(format!("unsupported driver: {:?}", config.driver)))?;
        // Exercise the full chain: SSH tunnel → DB connect → auth (#400). The
        // tunnel handle drops here, killing the forwarding process.
        let (effective, tunnel) = Self::effective_config(config).await?;
        let result = factory.test_connection(&effective, password).await;
        drop(tunnel);
        result
    }

    async fn query(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        sql: &str,
        params: &[db_pro_core::domain::query::QueryParam],
    ) -> Result<db_pro_core::domain::query::QueryResult, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.query(&inner, sql, params).await
    }

    async fn stream_query(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        sql: &str,
        params: &[db_pro_core::domain::query::QueryParam],
        sink: db_pro_core::ports::SharedRowSink,
        revocation: ExecutionRevocation,
    ) -> Result<(), DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.stream_query(&inner, sql, params, sink, revocation).await
    }

    async fn query_with_revocation(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        sql: &str,
        params: &[db_pro_core::domain::query::QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<db_pro_core::domain::query::QueryResult, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.query_with_revocation(&inner, sql, params, revocation).await
    }

    async fn execute(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        sql: &str,
        params: &[db_pro_core::domain::query::QueryParam],
    ) -> Result<u64, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        if db_pro_core::application::table_data_service::grid_target().is_some() {
            use db_pro_core::ports::{ParameterizedTransactionStatement, TransactionStatementResult};
            let statement = ParameterizedTransactionStatement {
                sql: sql.to_owned(),
                params: params.to_vec(),
                expect_affected_rows: true,
                max_affected_rows: Some(1),
            };
            let result = connector
                .execute_parameterized_transaction(&inner, &[statement])
                .await
                .map_err(|failure| failure.error)?;
            return match result.as_slice() {
                [TransactionStatementResult::Affected { row_count, .. }] => Ok(*row_count),
                _ => Err(DbError::Internal("Expected one row mutation result".into())),
            };
        }
        connector.execute(&inner, sql, params).await
    }

    async fn execute_with_revocation(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        sql: &str,
        params: &[db_pro_core::domain::query::QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<u64, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.execute_with_revocation(&inner, sql, params, revocation).await
    }

    async fn cancel(&self, handle: &db_pro_core::domain::connection::ConnectionHandle) -> Result<(), DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.cancel(&inner).await
    }

    async fn cancel_revocable(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
    ) -> Result<(), DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.cancel_revocable(&inner).await
    }

    async fn session_transaction(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
    ) -> Result<db_pro_core::domain::transaction_control::SessionTransaction, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.session_transaction(&inner).await
    }

    async fn execute_batch(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        statements: &[String],
    ) -> Result<u64, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.execute_batch(&inner, statements).await
    }

    async fn execute_transaction(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, db_pro_core::ports::TransactionFailure> {
        let (connector, inner) =
            self.clone_connection(handle)
                .map_err(|error| db_pro_core::ports::TransactionFailure {
                    phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                    statement_index: 0,
                    outcome: db_pro_core::ports::TransactionFailureOutcome::NotStarted,
                    results: Vec::new(),
                    error,
                })?;
        connector.execute_transaction(&inner, statements, read_statements).await
    }

    async fn execute_transaction_with_revocation(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, db_pro_core::ports::TransactionFailure> {
        let (connector, inner) =
            self.clone_connection(handle)
                .map_err(|error| db_pro_core::ports::TransactionFailure {
                    phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                    statement_index: 0,
                    outcome: db_pro_core::ports::TransactionFailureOutcome::NotStarted,
                    results: Vec::new(),
                    error,
                })?;
        connector
            .execute_transaction_with_revocation(&inner, statements, read_statements, revocation)
            .await
    }

    async fn execute_parameterized_transaction(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        statements: &[db_pro_core::ports::ParameterizedTransactionStatement],
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, db_pro_core::ports::TransactionFailure> {
        let (connector, inner) =
            self.clone_connection(handle)
                .map_err(|error| db_pro_core::ports::TransactionFailure {
                    phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                    statement_index: 0,
                    outcome: db_pro_core::ports::TransactionFailureOutcome::NotStarted,
                    results: Vec::new(),
                    error,
                })?;
        connector.execute_parameterized_transaction(&inner, statements).await
    }

    async fn execute_parameterized_transaction_with_atomic_targets(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        targets: &[String],
        statements: &[db_pro_core::ports::ParameterizedTransactionStatement],
    ) -> Result<Vec<db_pro_core::ports::TransactionStatementResult>, db_pro_core::ports::TransactionFailure> {
        let (connector, inner) =
            self.clone_connection(handle)
                .map_err(|error| db_pro_core::ports::TransactionFailure {
                    phase: db_pro_core::ports::TransactionFailurePhase::Validation,
                    statement_index: 0,
                    outcome: db_pro_core::ports::TransactionFailureOutcome::NotStarted,
                    results: Vec::new(),
                    error,
                })?;
        connector
            .execute_parameterized_transaction_with_atomic_targets(&inner, targets, statements)
            .await
    }

    async fn validate_atomic_write_target(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        table: &str,
    ) -> Result<(), DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.validate_atomic_write_target(&inner, table).await
    }

    async fn extract_subset(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        request: SubsetRequest,
    ) -> Result<MaskedSubset, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.extract_subset(&inner, request).await
    }

    async fn introspect(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
    ) -> Result<db_pro_core::domain::schema::IntrospectResult, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.introspect(&inner).await
    }

    async fn explain(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        sql: &str,
        params: &[db_pro_core::domain::query::QueryParam],
        analyze: bool,
    ) -> Result<serde_json::Value, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.explain(&inner, sql, params, analyze).await
    }

    async fn explain_with_revocation(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        sql: &str,
        params: &[db_pro_core::domain::query::QueryParam],
        analyze: bool,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<serde_json::Value, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector
            .explain_with_revocation(&inner, sql, params, analyze, revocation)
            .await
    }

    fn dialect(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
    ) -> Result<Box<dyn db_pro_core::ports::SqlDialect>, DbError> {
        let (connector, inner) = self.clone_connection(handle)?;
        connector.dialect(&inner)
    }
}

fn mongo_config(config: &ConnectionConfig) -> Result<DocumentConnectionConfig, DbError> {
    let options = config
        .mongo
        .as_ref()
        .ok_or_else(|| DbError::Validation("MongoDB URI is required".into()))?;
    options.validate().map_err(|error| DbError::Validation(error.message))?;
    Ok(DocumentConnectionConfig {
        uri: options.uri.clone(),
        username: (!config.username.is_empty()).then(|| config.username.clone()),
        default_database: Some(config.database.clone()),
        readonly: config.readonly,
        timeout_ms: config.query_timeout_ms,
    })
}

#[async_trait]
impl DocumentConnector for CompositeConnector {
    async fn connect(
        &self,
        config: &DocumentConnectionConfig,
        password: &str,
    ) -> Result<db_pro_core::domain::connection::ConnectionHandle, DbError> {
        let inner_handle = self.mongo.connect(config, password).await?;
        let id = self.next_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.connections.write().unwrap_or_else(|e| e.into_inner()).insert(
            id,
            ActiveConnection {
                connector: ActiveProvider::Document(self.mongo.clone()),
                inner_handle,
                driver: db_pro_core::domain::connection::DriverType::MongoDb,
                tunnel: None,
            },
        );
        Ok(db_pro_core::domain::connection::ConnectionHandle(id))
    }

    async fn disconnect(&self, handle: &db_pro_core::domain::connection::ConnectionHandle) -> Result<(), DbError> {
        DbConnector::disconnect(self, handle).await
    }

    async fn test_connection(&self, config: &DocumentConnectionConfig, password: &str) -> Result<(), DbError> {
        self.mongo.test_connection(config, password).await
    }

    async fn list_databases(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
    ) -> Result<Vec<String>, DbError> {
        let (connector, inner) = self.clone_document_connection(handle)?;
        connector.list_databases(&inner).await
    }

    async fn list_collections(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        database: &str,
    ) -> Result<Vec<String>, DbError> {
        let (connector, inner) = self.clone_document_connection(handle)?;
        connector.list_collections(&inner, database).await
    }

    async fn find(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        request: &FindDocuments,
    ) -> Result<Vec<DocumentRecord>, DbError> {
        let (connector, inner) = self.clone_document_connection(handle)?;
        connector.find(&inner, request).await
    }

    async fn aggregate(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        namespace: &DocumentNamespace,
        pipeline: &str,
        limit: u32,
    ) -> Result<Vec<DocumentRecord>, DbError> {
        let (connector, inner) = self.clone_document_connection(handle)?;
        connector.aggregate(&inner, namespace, pipeline, limit).await
    }

    async fn update_one(
        &self,
        handle: &db_pro_core::domain::connection::ConnectionHandle,
        request: &UpdateDocument,
    ) -> Result<DocumentUpdateOutcome, DbError> {
        let (connector, inner) = self.clone_document_connection(handle)?;
        connector.update_one(&inner, request).await
    }
}

#[cfg(test)]
#[path = "tests/connector_tests.rs"]
mod tests;

#[cfg(all(test, unix))]
#[path = "tests/connector_tunnel_tests.rs"]
mod tunnel_tests;
