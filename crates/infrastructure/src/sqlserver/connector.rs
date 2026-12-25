use async_trait::async_trait;
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionHandle, SslMode};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{QueryParam, QueryResult, Row};
use db_pro_core::domain::schema::IntrospectResult;
use db_pro_core::domain::transaction_control::SessionTransaction;
use db_pro_core::ports::{
    DbConnector, ExecutionRevocation, ParameterizedTransactionStatement, SqlDialect, TransactionFailure,
    TransactionFailureOutcome, TransactionFailurePhase, TransactionStatementResult,
};
use futures_util::TryStreamExt;
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tiberius::{AuthMethod, Client, Config, EncryptionLevel, QueryItem};
use tokio::net::TcpStream;
use tokio::sync::{Mutex, RwLock};
use tokio::time::timeout;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

use super::introspect::SqlServerIntrospect;
use super::query_mapper::{bind_query, decode_cell};

type SqlServerClient = Client<Compat<TcpStream>>;
type ClientHandle = Arc<Mutex<SqlServerClient>>;

/// TDS transport chosen for a statement before it reaches the server.
///
/// tiberius' `Query` always wraps SQL in the `sp_executesql` RPC
/// (`src/query.rs:72-82`), which runs the text in a nested batch whose
/// transaction count must return to the caller's. `BEGIN TRANSACTION` through
/// that wrapper fails with SQL Server error 266 ("Transaction count after
/// EXECUTE …") and never scopes the session, so every explicit transaction,
/// `execute_batch`, and DDL batch breaks. Transaction control and
/// multi-statement scripts therefore take the raw batch (language event) path,
/// which executes the text directly in the connection session.
///
/// Bound parameters can only travel through `sp_executesql`, so any statement
/// with params stays on the RPC path. This adds no injection surface: both
/// paths execute the SQL *text* verbatim; only bind values are parameterized,
/// and those keep going through the RPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SqlExecutionPath {
    SimpleBatch,
    ParameterizedRpc,
}

/// Pure routing decision: which statements need the raw batch path.
fn sql_execution_path(sql: &str, params_len: usize) -> SqlExecutionPath {
    if params_len == 0 && (is_transaction_control(sql) || is_multi_statement(sql)) {
        SqlExecutionPath::SimpleBatch
    } else {
        SqlExecutionPath::ParameterizedRpc
    }
}

fn is_transaction_control(sql: &str) -> bool {
    let head = sql.trim_start().to_ascii_lowercase();
    ["begin tran", "begin distributed", "commit", "rollback", "save tran"]
        .iter()
        .any(|prefix| head.starts_with(prefix))
}

/// A statement string carrying more than one `;`-delimited statement (trailing
/// semicolons do not count). Such scripts must stay a single server-side batch
/// (e.g. `CREATE TABLE …; CREATE INDEX …`), which the raw batch path delivers
/// verbatim. Session settings that need their *own* batch (SHOWPLAN) do not use
/// this rule — see `showplan_batches`.
fn is_multi_statement(sql: &str) -> bool {
    sql.trim_end().trim_end_matches(';').trim_end().contains(';')
}

/// Error of a statement that was sent. A broken socket leaves its outcome open.
fn sent_error(context: &str, error: tiberius::error::Error) -> DbError {
    let message = format!("{context}: {error}");
    if matches!(error, tiberius::error::Error::Io { .. }) {
        DbError::ConnectionLostInFlight(message)
    } else {
        DbError::QueryFailed(message)
    }
}

/// Drain a stream of TDS result items into the canonical column/row model,
/// shared by the normal query path and the SHOWPLAN batches of `explain`.
async fn collect_rows<S>(
    stream: &mut S,
    max_rows: Option<u64>,
) -> Result<(Vec<db_pro_core::domain::query::ColumnMeta>, Vec<Row>), DbError>
where
    S: futures_util::stream::TryStream<Ok = QueryItem, Error = tiberius::error::Error> + Unpin,
{
    let mut columns = Vec::new();
    let mut rows = Vec::new();
    while let Some(item) = stream
        .try_next()
        .await
        .map_err(|error| sent_error("SQL Server result stream failed", error))?
    {
        match item {
            QueryItem::Metadata(metadata) if metadata.result_index() == 0 => {
                columns = metadata
                    .columns()
                    .iter()
                    .map(|column| db_pro_core::domain::query::ColumnMeta {
                        name: column.name().to_owned(),
                        data_type: format!("{:?}", column.column_type()),
                        nullable: true,
                    })
                    .collect();
            }
            QueryItem::Row(row) if row.result_index() == 0 => {
                if let Some(max) = max_rows {
                    if rows.len() as u64 >= max {
                        break;
                    }
                }
                let cells = (0..row.len())
                    .map(|index| decode_cell(&row, index))
                    .collect::<Result<Vec<_>, _>>()?;
                rows.push(Row(cells));
            }
            _ => {}
        }
    }
    Ok((columns, rows))
}

/// Run one statement as a raw batch and discard its output. Used for the
/// `SET SHOWPLAN_TEXT` switches, which must be alone in their batch (error 1067).
async fn drain_batch(client: &mut SqlServerClient, sql: &str) -> Result<(), DbError> {
    let mut stream = client
        .simple_query(sql)
        .await
        .map_err(|error| sent_error("SQL Server batch failed", error))?;
    while stream
        .try_next()
        .await
        .map_err(|error| sent_error("SQL Server batch stream failed", error))?
        .is_some()
    {}
    Ok(())
}

/// `KILL` takes only an integer session id and rejects query parameters, so the
/// statement is formatted from the server-generated `u32` read via `@@SPID` —
/// never from user text.
fn kill_statement(spid: u32) -> String {
    format!("KILL {spid}")
}

/// SQL Server answers `KILL` for an already-exited session with
/// “Cannot find process ID with SPID N”. The cancellation goal is already met in
/// that case, so the adapter treats it as success instead of reporting a failed Stop.
fn kill_reported_missing_session(message: &str) -> bool {
    message.contains("Cannot find process ID")
}

/// One live SQL Server session: the single tiberius connection (TDS has no pool),
/// the `@@SPID` the server assigned to that connection, and the credentials needed
/// to open a second, out-of-band connection for `KILL`.
///
/// PostgreSQL tracks a backend pid per running query and MySQL per pool checkout;
/// a tiberius handle is exactly one session, so the SPID is captured once per
/// connection and reused. `active` mirrors PG's `active_backends` emptiness check
/// so Stop on an idle session succeeds without killing it.
///
/// Because SQL Server exposes no TDS attention channel through tiberius, `KILL`
/// terminates the whole session (PG's `pg_cancel_backend` only cancels the
/// statement). After a kill the connector therefore adopts a fresh connection
/// under the same handle so subsequent queries keep working.
struct SqlServerSession {
    client: ClientHandle,
    /// `@@SPID` of `client`, read from the server at connect/rotation time.
    spid: u32,
    /// Statements currently executing on `client`. Guarded by `ActiveSqlServer`.
    active: AtomicUsize,
    timeout: Duration,
    config: Config,
    password: String,
}

type SessionRef = Arc<SqlServerSession>;

/// Decrements the session's running-statement count when the statement future
/// ends, including when a deadline or a kill drops it.
struct ActiveSqlServer<'a> {
    active: &'a AtomicUsize,
}

impl<'a> ActiveSqlServer<'a> {
    fn new(active: &'a AtomicUsize) -> Self {
        active.fetch_add(1, Ordering::SeqCst);
        Self { active }
    }
}

impl Drop for ActiveSqlServer<'_> {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct SqlServerConnector {
    sessions: RwLock<HashMap<u64, SessionRef>>,
    max_rows: RwLock<HashMap<u64, u64>>,
    next_id: AtomicU64,
}

impl SqlServerConnector {
    pub fn new() -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
            max_rows: RwLock::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    async fn session(&self, handle: &ConnectionHandle) -> Result<SessionRef, DbError> {
        self.sessions
            .read()
            .await
            .get(&handle.0)
            .cloned()
            .ok_or_else(|| DbError::ConnectionFailed(format!("no SQL Server client for handle {}", handle.0)))
    }

    /// Runs one statement under `config.query_timeout_ms`, the same deadline role
    /// MySQL/PG apply on their query paths. A timeout additionally kills and
    /// rotates the session: tiberius never abandons a half-read response — the
    /// next request's pre-flight `flush_stream` (`client/connection.rs:230`)
    /// drains to the *last* packet and would block behind the runaway query.
    /// On recovery failure the abort error replaces the bare timeout so nothing
    /// is swallowed.
    async fn run_with_deadline<F, T>(
        &self,
        handle: &ConnectionHandle,
        session: &SessionRef,
        future: F,
    ) -> Result<T, DbError>
    where
        F: Future<Output = Result<T, DbError>>,
    {
        let timeout_ms = session.timeout.as_millis() as u64;
        match timeout(session.timeout, future).await {
            Ok(result) => result,
            Err(_) => match self.kill_and_reconnect(handle.0, session).await {
                Ok(()) => Err(DbError::QueryTimeout { timeout_ms }),
                Err(abort_error) => Err(DbError::Internal(format!(
                    "SQL Server query timed out after {timeout_ms} ms and the runaway session could not be killed: {abort_error}"
                ))),
            },
        }
    }

    /// Out-of-band cancellation: a second short-lived tiberius connection issues
    /// `KILL <spid>`, then is adopted as the handle's new primary connection with
    /// its own freshly-read `@@SPID`. The killed (now dead) connection stays only
    /// in the `Arc`s captured by already-running statement futures, which error
    /// promptly once the server closes their socket.
    async fn kill_and_reconnect(&self, id: u64, session: &SessionRef) -> Result<(), DbError> {
        let mut probe = connect_client_with(&session.config).await?;
        let statement = kill_statement(session.spid);
        let killed: Result<(), tiberius::error::Error> = async {
            let mut stream = probe.simple_query(&statement).await?;
            while stream.try_next().await?.is_some() {}
            Ok(())
        }
        .await;
        if let Err(error) = killed {
            if !kill_reported_missing_session(&error.to_string()) {
                return Err(DbError::QueryFailed(format!("SQL Server cancel failed: {error}")));
            }
        }
        let spid = fetch_spid(&mut probe).await?;
        let replacement = Arc::new(SqlServerSession {
            client: Arc::new(Mutex::new(probe)),
            spid,
            active: AtomicUsize::new(0),
            timeout: session.timeout,
            config: session.config.clone(),
            password: session.password.clone(),
        });
        // Only adopt the replacement while the original session is still registered:
        // a concurrent `disconnect` must not resurrect a handle the user closed.
        let mut sessions = self.sessions.write().await;
        if sessions.contains_key(&id) {
            sessions.insert(id, replacement);
        }
        Ok(())
    }

    async fn query_with_params(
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
        let configured_max_rows = self.max_rows.read().await.get(&handle.0).copied().unwrap_or(500);
        let max_rows = max_rows_override.unwrap_or(configured_max_rows);
        let session = self.session(handle).await?;
        self.run_with_deadline(
            handle,
            &session,
            self.query_stream(&session, sql, params, Some(max_rows), revocation),
        )
        .await
    }

    /// Catalog reads (introspection) keep the same single-session guarantees but skip
    /// the per-user-query deadline, mirroring the MySQL connector where introspection
    /// bypasses the wrapped query/execute paths.
    pub(crate) async fn query_uncapped(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
    ) -> Result<QueryResult, DbError> {
        let session = self.session(handle).await?;
        self.query_stream(&session, sql, params, None, None).await
    }

    async fn query_stream(
        &self,
        session: &SessionRef,
        sql: &str,
        params: &[QueryParam],
        max_rows: Option<u64>,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<QueryResult, DbError> {
        let client = Arc::clone(&session.client);
        let mut client = client.lock().await;
        let _active = ActiveSqlServer::new(&session.active);
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        let started = Instant::now();
        let mut stream = match sql_execution_path(sql, params.len()) {
            SqlExecutionPath::ParameterizedRpc => bind_query(sql, params)?
                .query(&mut *client)
                .await
                .map_err(|error| sent_error("SQL Server query failed", error))?,
            SqlExecutionPath::SimpleBatch => client
                .simple_query(sql)
                .await
                .map_err(|error| sent_error("SQL Server query failed", error))?,
        };
        let (columns, rows) = collect_rows(&mut stream, max_rows).await?;
        let row_count = rows.len() as u64;
        Ok(QueryResult {
            columns,
            rows,
            row_count,
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }

    /// EXPLAIN via `SET SHOWPLAN_TEXT`, the TDS equivalent of the PG/MySQL
    /// explain paths. SQL Server error 1067 requires each SHOWPLAN switch to be
    /// the sole statement of its batch, and a plan is never produced for the
    /// `sp_executesql` child session an RPC would use — so all three steps run
    /// as separate raw batches on this session's connection. SHOWPLAN does not
    /// execute the statement; the session is restored even when planning fails.
    async fn showplan_batches(
        &self,
        handle: &ConnectionHandle,
        session: &SessionRef,
        sql: &str,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<Row>, DbError> {
        let client = Arc::clone(&session.client);
        let mut client = client.lock().await;
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        let _active = ActiveSqlServer::new(&session.active);
        drain_batch(&mut client, "SET SHOWPLAN_TEXT ON").await?;
        // SHOWPLAN never executes the input statement, so there is no second
        // revocation gate here: an early return between ON and OFF would poison
        // the reusable session by leaving plan-only mode enabled.
        let planned = async {
            let mut stream = client
                .simple_query(sql)
                .await
                .map_err(|error| sent_error("SQL Server query failed", error))?;
            let (_columns, rows) = collect_rows(&mut stream, None).await?;
            Ok::<_, DbError>(rows)
        }
        .await;
        let restored = drain_batch(&mut client, "SET SHOWPLAN_TEXT OFF").await;
        if let Err(restore_error) = restored {
            return match self.kill_and_reconnect(handle.0, session).await {
                Ok(()) => Err(restore_error),
                Err(kill_error) => Err(DbError::Internal(format!(
                    "SQL Server SHOWPLAN restore failed: {restore_error}; contaminated session could not be replaced: {kill_error}"
                ))),
            };
        }
        planned
    }

    async fn execute_one(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<u64, DbError> {
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        let session = self.session(handle).await?;
        self.run_with_deadline(
            handle,
            &session,
            self.execute_statement(&session, sql, params, revocation),
        )
        .await
    }

    async fn execute_statement(
        &self,
        session: &SessionRef,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<u64, DbError> {
        let client = Arc::clone(&session.client);
        let mut client = client.lock().await;
        let _active = ActiveSqlServer::new(&session.active);
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        match sql_execution_path(sql, params.len()) {
            SqlExecutionPath::ParameterizedRpc => {
                let query = bind_query(sql, params)?;
                let result = query
                    .execute(&mut *client)
                    .await
                    .map_err(|error| sent_error("SQL Server execute failed", error))?;
                Ok(result.total())
            }
            // The raw batch stream does not surface DONE row
            // counts, and only control/DDL/script text is routed here, where an
            // affected-row total of 0 is the honest answer.
            SqlExecutionPath::SimpleBatch => {
                let mut stream = client
                    .simple_query(sql)
                    .await
                    .map_err(|error| sent_error("SQL Server execute failed", error))?;
                while stream
                    .try_next()
                    .await
                    .map_err(|error| sent_error("SQL Server result stream failed", error))?
                    .is_some()
                {}
                Ok(0)
            }
        }
    }

    async fn execute_transaction_inner(
        &self,
        handle: &ConnectionHandle,
        statements: &[String],
        read_statements: &[bool],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<Vec<TransactionStatementResult>, TransactionFailure> {
        if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::QueryCancelled,
            });
        }
        if statements.len() != read_statements.len() {
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::Validation("SQL Server transaction statement metadata length mismatch".into()),
            });
        }
        let already_open = match self.open_transaction_count(handle).await {
            Ok(count) => count > 0,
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
        if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome: TransactionFailureOutcome::NotStarted,
                results: Vec::new(),
                error: DbError::QueryCancelled,
            });
        }
        if !already_open {
            self.execute_control(handle, "BEGIN TRANSACTION")
                .await
                .map_err(|error| TransactionFailure {
                    phase: TransactionFailurePhase::Begin,
                    statement_index: 0,
                    outcome: TransactionFailureOutcome::NotStarted,
                    results: Vec::new(),
                    error,
                })?;
        }
        if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
            let outcome = if already_open {
                TransactionFailureOutcome::LeftOpen
            } else {
                self.rollback(handle).await
            };
            return Err(TransactionFailure {
                phase: TransactionFailurePhase::Validation,
                statement_index: 0,
                outcome,
                results: Vec::new(),
                error: DbError::QueryCancelled,
            });
        }
        let mut results = Vec::with_capacity(statements.len());
        for (index, (statement, is_read)) in statements.iter().zip(read_statements).enumerate() {
            if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
                let outcome = if already_open {
                    TransactionFailureOutcome::LeftOpen
                } else {
                    self.rollback(handle).await
                };
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Statement,
                    statement_index: index,
                    outcome,
                    results,
                    error: DbError::QueryCancelled,
                });
            }
            db_pro_core::application::report_statement_started(index);
            let outcome = if *is_read {
                self.query_with_revocation(handle, statement, &[], revocation.clone())
                    .await
                    .map(TransactionStatementResult::Query)
            } else {
                self.execute_with_revocation(handle, statement, &[], revocation.clone())
                    .await
                    .map(|row_count| TransactionStatementResult::Affected {
                        row_count,
                        duration_ms: 0,
                    })
            };
            match outcome {
                Ok(result) => results.push(result),
                // cc-scan:allow DUPLICATE_BLOCK — coincidental boilerplate, not a real clone
                Err(error) => {
                    if already_open {
                        return Err(TransactionFailure {
                            phase: TransactionFailurePhase::Statement,
                            statement_index: index,
                            outcome: TransactionFailureOutcome::LeftOpen,
                            results,
                            error,
                        });
                    }
                    let rollback = self.rollback(handle).await;
                    // cc-scan:allow DUPLICATE_BLOCK — coincidental boilerplate
                    return Err(TransactionFailure {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: index,
                        outcome: rollback,
                        results,
                        error,
                    });
                }
            }
        }
        if !already_open {
            if revocation.as_ref().is_some_and(ExecutionRevocation::is_revoked) {
                let outcome = self.rollback(handle).await;
                return Err(TransactionFailure {
                    phase: TransactionFailurePhase::Commit,
                    statement_index: statements.len(),
                    outcome,
                    results,
                    error: DbError::QueryCancelled,
                });
            }
            if let Err(error) = self.execute_control(handle, "COMMIT TRANSACTION").await {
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

    async fn execute_control(&self, handle: &ConnectionHandle, sql: &str) -> Result<(), DbError> {
        // Transaction control (BEGIN/COMMIT/ROLLBACK/SAVE) stays on the raw path,
        // exempt from the query deadline: killing a COMMIT whose ack is in flight
        // would turn an unknown commit outcome into a false failure — the same
        // choice the PostgreSQL connector makes for COMMIT.
        let session = self.session(handle).await?;
        self.execute_statement(&session, sql, &[], None).await.map(|_| ())
    }

    async fn open_transaction_count(&self, handle: &ConnectionHandle) -> Result<i64, DbError> {
        let result = self.query(handle, "SELECT CAST(@@TRANCOUNT AS bigint)", &[]).await?;
        match result.rows.first().and_then(|row| row.0.first()) {
            Some(db_pro_core::domain::query::CellValue::Int64(value)) => Ok(*value),
            Some(db_pro_core::domain::query::CellValue::Text(value)) => value
                .parse()
                .map_err(|_| DbError::Internal("SQL Server transaction count was not a number".into())),
            _ => Err(DbError::Internal("SQL Server transaction count was missing".into())),
        }
    }

    async fn rollback(&self, handle: &ConnectionHandle) -> TransactionFailureOutcome {
        match self.execute_control(handle, "ROLLBACK TRANSACTION").await {
            Ok(()) => TransactionFailureOutcome::RolledBack,
            Err(_) => TransactionFailureOutcome::Unknown,
        }
    }
    async fn rollback_parameterized_savepoint(
        &self,
        handle: &ConnectionHandle,
        cause: DbError,
    ) -> (DbError, TransactionFailureOutcome) {
        match self
            .execute_control(handle, "ROLLBACK TRANSACTION DBPRO_PARAMETERIZED_TRANSACTION")
            .await
        {
            Ok(()) => (cause, TransactionFailureOutcome::RolledBack),
            Err(rollback_error) => (
                DbError::Internal(format!(
                    "statement failed: {cause}; rollback to savepoint failed: {rollback_error}"
                )),
                TransactionFailureOutcome::LeftOpen,
            ),
        }
    }
}

impl Default for SqlServerConnector {
    fn default() -> Self {
        Self::new()
    }
}

fn sql_server_config(config: &ConnectionConfig, password: &str) -> Result<Config, DbError> {
    let mut server = Config::new();
    // These deadlines are enforced around the connection and statement paths;
    // disabling Tiberius' defaults avoids racing a timeout before session recovery.
    server.handshake_timeout(None);
    server.command_timeout(None);
    server.host(&config.host);
    server.port(config.port);
    server.database(&config.database);
    server.authentication(AuthMethod::sql_server(&config.username, password));
    match config.ssl_mode {
        SslMode::Disable => server.encryption(EncryptionLevel::Off),
        SslMode::Require => {
            server.encryption(EncryptionLevel::Required);
            server.trust_cert();
        }
        SslMode::VerifyCa | SslMode::VerifyFull => {
            server.encryption(EncryptionLevel::Required);
            let ca_path = config.ssl_root_cert_path.as_deref().ok_or_else(|| {
                DbError::Validation("SQL Server VerifyCa/VerifyFull requires a CA certificate path".into())
            })?;
            server.trust_cert_ca(ca_path);
        }
    }
    Ok(server)
}

async fn connect_client(config: &ConnectionConfig, password: &str) -> Result<Client<Compat<TcpStream>>, DbError> {
    connect_client_with(&sql_server_config(config, password)?).await
}

async fn connect_client_with(server: &Config) -> Result<Client<Compat<TcpStream>>, DbError> {
    let tcp = timeout(Duration::from_secs(10), TcpStream::connect(server.get_addr()))
        .await
        .map_err(|_| DbError::ConnectionTimeout("SQL Server TCP connect timed out".into()))?
        .map_err(|error| DbError::ConnectionRefused(format!("SQL Server TCP connect failed: {error}")))?;
    tcp.set_nodelay(true)
        .map_err(|error| DbError::Io(format!("SQL Server TCP setup failed: {error}")))?;
    timeout(
        Duration::from_secs(10),
        Client::connect(server.clone(), tcp.compat_write()),
    )
    .await
    .map_err(|_| DbError::ConnectionTimeout("SQL Server login timed out".into()))?
    .map_err(|error| DbError::ConnectionFailed(format!("SQL Server login failed: {error}")))
}

/// Reads the server-assigned session id (`@@SPID`) for a freshly opened client.
/// The value only ever flows into `KILL <spid>` as a `u32`, so no untrusted text
/// reaches the emitted SQL.
async fn fetch_spid(client: &mut SqlServerClient) -> Result<u32, DbError> {
    let mut stream = bind_query("SELECT CAST(@@SPID AS int)", &[])?
        .query(&mut *client)
        .await
        .map_err(|error| DbError::QueryFailed(format!("SQL Server @@SPID fetch failed: {error}")))?;
    while let Some(item) = stream
        .try_next()
        .await
        .map_err(|error| DbError::QueryFailed(format!("SQL Server @@SPID stream failed: {error}")))?
    {
        if let QueryItem::Row(row) = item {
            let spid = row
                .try_get::<i32, _>(0)
                .map_err(|error| DbError::Internal(format!("SQL Server @@SPID decode failed: {error}")))?
                .ok_or_else(|| DbError::Internal("SQL Server returned a NULL @@SPID".into()))?;
            return u32::try_from(spid)
                .map_err(|_| DbError::Internal(format!("SQL Server @@SPID out of range: {spid}")));
        }
    }
    Err(DbError::Internal("SQL Server returned no @@SPID row".into()))
}

impl SqlServerConnector {
    async fn explain_inner(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        _analyze: bool,
        revocation: Option<ExecutionRevocation>,
    ) -> Result<serde_json::Value, DbError> {
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        // Bound parameters can only travel through `sp_executesql`, whose child
        // session ignores SHOWPLAN, and interpolating values into the batched text
        // would be an injection surface — so a parameterized EXPLAIN is rejected
        // honestly instead of silently executing the statement (live evidence:
        // `sqlserver_showplan_text_explain_returns_a_plan_row`, #260).
        if !params.is_empty() {
            return Err(DbError::Unsupported(
                "SQL Server EXPLAIN cannot bind parameters: plans are only produced for raw batch statements"
                    .to_owned(),
            ));
        }
        let session = self.session(handle).await?;
        if let Some(revocation) = revocation.as_ref() {
            revocation.validate()?;
        }
        let rows = self
            .run_with_deadline(
                handle,
                &session,
                self.showplan_batches(handle, &session, sql, revocation),
            )
            .await?;
        serde_json::to_value(rows)
            .map_err(|error| DbError::Internal(format!("SQL Server plan serialization failed: {error}")))
    }
}

#[async_trait]
impl DbConnector for SqlServerConnector {
    async fn connect(&self, config: &ConnectionConfig, password: &str) -> Result<ConnectionHandle, DbError> {
        let server = sql_server_config(config, password)?;
        let mut client = connect_client_with(&server).await?;
        let spid = fetch_spid(&mut client).await?;
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        self.sessions.write().await.insert(
            id,
            Arc::new(SqlServerSession {
                client: Arc::new(Mutex::new(client)),
                spid,
                active: AtomicUsize::new(0),
                timeout: Duration::from_millis(config.query_timeout_ms.max(100)),
                config: server,
                password: password.to_owned(),
            }),
        );
        self.max_rows.write().await.insert(id, config.max_rows);
        Ok(ConnectionHandle::new(id))
    }

    async fn disconnect(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        self.sessions.write().await.remove(&handle.0);
        self.max_rows.write().await.remove(&handle.0);
        Ok(())
    }

    async fn test_connection(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        let client = connect_client(config, password).await?;
        drop(client);
        Ok(())
    }
    async fn query(&self, handle: &ConnectionHandle, sql: &str, params: &[QueryParam]) -> Result<QueryResult, DbError> {
        self.query_with_params(handle, sql, params, None, None).await
    }

    async fn query_with_revocation(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<QueryResult, DbError> {
        self.query_with_params(handle, sql, params, revocation, None).await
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
            .query_with_params(handle, sql, params, None, Some(limit.saturating_add(1)))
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
        self.execute_one(handle, sql, params, None).await
    }

    async fn execute_with_revocation(
        &self,
        handle: &ConnectionHandle,
        sql: &str,
        params: &[QueryParam],
        revocation: Option<ExecutionRevocation>,
    ) -> Result<u64, DbError> {
        self.execute_one(handle, sql, params, revocation).await
    }

    async fn cancel(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        let session = self.session(handle).await?;
        // Nothing is running on this session: the UI Stop button still has to
        // succeed, and killing an idle session would drop the user's connection
        // for no reason — the same emptiness check the PostgreSQL connector makes.
        if session.active.load(Ordering::SeqCst) == 0 {
            return Ok(());
        }
        self.kill_and_reconnect(handle.0, &session).await
    }

    async fn session_transaction(&self, handle: &ConnectionHandle) -> Result<SessionTransaction, DbError> {
        let result = self.query(handle, "SELECT CAST(XACT_STATE() AS bigint)", &[]).await?;
        Ok(match result.rows.first().and_then(|row| row.0.first()) {
            Some(db_pro_core::domain::query::CellValue::Int64(0)) => SessionTransaction::NotOpen,
            Some(db_pro_core::domain::query::CellValue::Int64(1)) => SessionTransaction::Open,
            Some(db_pro_core::domain::query::CellValue::Int64(-1)) => SessionTransaction::Failed,
            _ => SessionTransaction::Unknown,
        })
    }

    async fn execute_batch(&self, handle: &ConnectionHandle, statements: &[String]) -> Result<u64, DbError> {
        let results = self
            .execute_transaction(handle, statements, &vec![false; statements.len()])
            .await
            .map_err(|failure| failure.error)?;
        Ok(results
            .into_iter()
            .map(|result| match result {
                TransactionStatementResult::Affected { row_count, .. } => row_count,
                TransactionStatementResult::Query(_) => 0,
            })
            .sum())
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
        // cc-scan:allow DUPLICATE_BLOCK — coincidental transaction control boilerplate
        let already_open = match self.open_transaction_count(handle).await {
            Ok(count) => count > 0,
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
        if already_open {
            self.execute_control(handle, "SAVE TRANSACTION DBPRO_PARAMETERIZED_TRANSACTION")
                .await
                .map_err(|error| TransactionFailure {
                    phase: TransactionFailurePhase::Begin,
                    statement_index: 0,
                    outcome: TransactionFailureOutcome::LeftOpen,
                    results: Vec::new(),
                    error,
                })?;
        } else {
            self.execute_control(handle, "BEGIN TRANSACTION")
                .await
                .map_err(|error| TransactionFailure {
                    phase: TransactionFailurePhase::Begin,
                    statement_index: 0,
                    outcome: TransactionFailureOutcome::NotStarted,
                    results: Vec::new(),
                    error,
                })?;
        }
        let mut results = Vec::with_capacity(statements.len());
        for (index, statement) in statements.iter().enumerate() {
            match self.execute(handle, &statement.sql, &statement.params).await {
                Ok(row_count) if statement.expect_affected_rows && row_count == 0 => {
                    let error = DbError::Conflict("SQL Server mutation affected no rows".into());
                    if already_open {
                        let (error, outcome) = self.rollback_parameterized_savepoint(handle, error).await;
                        return Err(TransactionFailure {
                            phase: TransactionFailurePhase::Statement,
                            statement_index: index,
                            outcome,
                            results,
                            error,
                        });
                    }
                    let rollback = self.rollback(handle).await;
                    return Err(TransactionFailure {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: index,
                        outcome: rollback,
                        results,
                        error,
                    });
                }
                Ok(row_count) => {
                    if statement.max_affected_rows.is_some_and(|max| row_count > max) {
                        let error = DbError::Conflict("SQL Server mutation affected more rows than allowed".into());
                        if already_open {
                            let (error, outcome) = self.rollback_parameterized_savepoint(handle, error).await;
                            return Err(TransactionFailure {
                                phase: TransactionFailurePhase::Statement,
                                statement_index: index,
                                outcome,
                                results,
                                error,
                            });
                        }
                        let rollback = self.rollback(handle).await;
                        return Err(TransactionFailure {
                            phase: TransactionFailurePhase::Statement,
                            statement_index: index,
                            outcome: rollback,
                            results,
                            error,
                        });
                    }
                    results.push(TransactionStatementResult::Affected {
                        row_count,
                        duration_ms: 0,
                    });
                }
                Err(error) => {
                    if already_open {
                        let (error, outcome) = self.rollback_parameterized_savepoint(handle, error).await;
                        return Err(TransactionFailure {
                            phase: TransactionFailurePhase::Statement,
                            statement_index: index,
                            outcome,
                            results,
                            error,
                        });
                    }
                    let rollback = self.rollback(handle).await;
                    return Err(TransactionFailure {
                        phase: TransactionFailurePhase::Statement,
                        statement_index: index,
                        outcome: rollback,
                        results,
                        error,
                    });
                }
            }
        }
        if !already_open {
            if let Err(error) = self.execute_control(handle, "COMMIT TRANSACTION").await {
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

    async fn introspect(&self, handle: &ConnectionHandle) -> Result<IntrospectResult, DbError> {
        SqlServerIntrospect::introspect(self, handle).await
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
        Ok(Box::new(SqlServerDialect))
    }
}

pub struct SqlServerDialect;

impl SqlDialect for SqlServerDialect {
    fn placeholder(&self, index: usize) -> String {
        format!("@p{index}")
    }

    fn quote_identifier(&self, name: &str) -> String {
        format!("[{}]", name.replace(']', "]]"))
    }

    fn pagination_clause(&self, limit_placeholder: &str, offset_placeholder: &str) -> String {
        format!(" OFFSET {offset_placeholder} ROWS FETCH NEXT {limit_placeholder} ROWS ONLY")
    }

    fn pagination_requires_order_by(&self) -> bool {
        true
    }

    fn text_like(&self, column: &str, placeholder: &str) -> String {
        format!("CAST({column} AS NVARCHAR(MAX)) LIKE {placeholder}")
    }
}

#[cfg(test)]
#[path = "tests/connector_tests.rs"]
mod tests;
