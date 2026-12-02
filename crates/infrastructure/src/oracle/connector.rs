use async_trait::async_trait;
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionHandle, SslMode};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{CellValue, ColumnMeta, QueryParam, QueryResult, Row};
use db_pro_core::domain::schema::{Column, IntrospectResult, PrimaryKey, Schema, Table};
use db_pro_core::ports::{DbConnector, SqlDialect, TransactionFailure};
use oracle_rs::{Config, Connection, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, RwLock};

pub(crate) struct OracleDialect;

impl SqlDialect for OracleDialect {
    fn placeholder(&self, index: usize) -> String {
        format!(":{index}")
    }

    fn quote_identifier(&self, name: &str) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

pub struct OracleConnector {
    connections: RwLock<HashMap<u64, OracleSession>>,
    next_id: AtomicU64,
}

#[derive(Clone)]
struct OracleSession {
    connection: std::sync::Arc<Mutex<Connection>>,
    timeout: Duration,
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

    async fn connection(&self, handle: &ConnectionHandle) -> Result<OracleSession, DbError> {
        self.connections
            .read()
            .await
            .get(&handle.0)
            .cloned()
            .ok_or_else(|| DbError::ConnectionFailed("Oracle connection handle not found".into()))
    }
}

fn bind_values(params: &[QueryParam]) -> Vec<Value> {
    params
        .iter()
        .map(|param| match param {
            QueryParam::Null => Value::Null,
            QueryParam::Bool(value) => Value::Boolean(*value),
            QueryParam::Int64(value) => Value::Integer(*value),
            QueryParam::Float64(value) => Value::Float(*value),
            QueryParam::Bytes(value) => Value::Bytes(value.clone()),
            QueryParam::Decimal(value) => Value::Number(oracle_rs::types::OracleNumber::new(value.clone())),
            QueryParam::Text(value)
            | QueryParam::Uuid(value)
            | QueryParam::DateTime(value)
            | QueryParam::Time(value)
            | QueryParam::Interval(value)
            | QueryParam::Inet(value) => Value::String(value.clone()),
            QueryParam::Json(value) => Value::String(value.to_string()),
        })
        .collect()
}

fn cell(value: Value, oracle_type: &str) -> Result<CellValue, DbError> {
    let value = match value {
        Value::Null => CellValue::Null,
        Value::Boolean(value) => CellValue::Bool(value),
        Value::Integer(value) => CellValue::Int64(value),
        Value::Float(value) => CellValue::Float64(value),
        Value::Number(value) => CellValue::Decimal(value.as_str().to_owned()),
        Value::Bytes(value) => CellValue::Bytes(value),
        Value::Json(value) => CellValue::Json(value),
        Value::Date(value) => CellValue::DateTime(format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            value.year, value.month, value.day, value.hour, value.minute, value.second
        )),
        Value::Timestamp(value) => CellValue::Timestamp(format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:06}",
            value.year, value.month, value.day, value.hour, value.minute, value.second, value.microsecond
        )),
        Value::String(value) if oracle_type.contains("Number") => value
            .parse::<i64>()
            .map(CellValue::Int64)
            .unwrap_or_else(|_| CellValue::Decimal(value)),
        Value::String(value) => CellValue::Text(value),
        other => {
            return Err(DbError::Unsupported(format!(
                "Oracle value type is not supported: {other:?}"
            )))
        }
    };
    Ok(value)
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
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.connections.write().await.insert(
            id,
            OracleSession {
                connection: std::sync::Arc::new(Mutex::new(connection)),
                timeout: Duration::from_millis(config.query_timeout_ms),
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
        let started = Instant::now();
        let conn = session.connection.lock().await;
        let mut result = tokio::time::timeout(session.timeout, conn.execute(sql, &bind_values(params)))
            .await
            .map_err(|_| DbError::QueryTimeout {
                timeout_ms: session.timeout.as_millis() as u64,
            })?
            .map_err(|error| DbError::QueryFailed(format!("Oracle query failed: {error}")))?;
        while result.has_more_rows && (result.rows.len() as u64) < session.max_rows {
            let remaining = session.max_rows - result.rows.len() as u64;
            let page = tokio::time::timeout(
                session.timeout,
                conn.fetch_more(result.cursor_id, &result.columns, remaining.min(1000) as u32),
            )
            .await
            .map_err(|_| DbError::QueryTimeout {
                timeout_ms: session.timeout.as_millis() as u64,
            })?
            .map_err(|error| DbError::QueryFailed(format!("Oracle fetch failed: {error}")))?;
            result.has_more_rows = page.has_more_rows;
            result.rows.extend(page.rows);
        }
        drop(conn);
        let columns = result
            .columns
            .iter()
            .map(|column| ColumnMeta {
                name: column.name.clone(),
                data_type: format!("{:?}", column.oracle_type),
                nullable: column.nullable,
            })
            .collect();
        let rows = result
            .rows
            .into_iter()
            .map(|row| {
                Ok(Row(row
                    .into_values()
                    .into_iter()
                    .zip(&result.columns)
                    .map(|(value, column)| cell(value, &format!("{:?}", column.oracle_type)))
                    .collect::<Result<Vec<_>, _>>()?))
            })
            .collect::<Result<Vec<_>, DbError>>()?;
        let row_count = rows.len() as u64;
        Ok(QueryResult {
            columns,
            rows,
            row_count,
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }

    async fn execute(&self, _handle: &ConnectionHandle, _sql: &str, _params: &[QueryParam]) -> Result<u64, DbError> {
        Err(DbError::Unsupported(
            "Oracle data mutations are not enabled until transaction semantics are verified".into(),
        ))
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
        let tables = self.query(handle,
            "SELECT OWNER, TABLE_NAME FROM ALL_TABLES WHERE OWNER = SYS_CONTEXT('USERENV', 'CURRENT_SCHEMA') ORDER BY TABLE_NAME", &[]).await?;
        let columns = self.query(handle,
            "SELECT OWNER, TABLE_NAME, COLUMN_NAME, DATA_TYPE, NULLABLE, COLUMN_ID FROM ALL_TAB_COLUMNS WHERE OWNER = SYS_CONTEXT('USERENV', 'CURRENT_SCHEMA') ORDER BY TABLE_NAME, COLUMN_ID", &[]).await?;
        let pk_rows = self.query(handle,
            "SELECT C.OWNER, C.TABLE_NAME, C.CONSTRAINT_NAME, CC.COLUMN_NAME, CC.POSITION FROM ALL_CONSTRAINTS C JOIN ALL_CONS_COLUMNS CC ON CC.OWNER = C.OWNER AND CC.CONSTRAINT_NAME = C.CONSTRAINT_NAME AND CC.TABLE_NAME = C.TABLE_NAME WHERE C.CONSTRAINT_TYPE = 'P' AND C.OWNER = SYS_CONTEXT('USERENV', 'CURRENT_SCHEMA') ORDER BY C.TABLE_NAME, CC.POSITION", &[]).await?;

        let mut result = IntrospectResult::empty();
        let mut schema_names = HashSet::new();
        for row in tables.rows {
            let owner = value_text(&row.0[0]);
            schema_names.insert(owner.clone());
            result.tables.push(Table {
                schema: owner,
                name: value_text(&row.0[1]),
                row_count: None,
            });
        }

        for row in columns.rows {
            let owner = value_text(&row.0[0]);
            let table_name = value_text(&row.0[1]);
            let column_name = value_text(&row.0[2]);
            result.columns.push(Column {
                name: column_name,
                data_type: value_text(&row.0[3]),
                nullable: value_text(&row.0[4]).eq_ignore_ascii_case("Y"),
                ordinal: value_text(&row.0[5]).parse().unwrap_or_default(),
                default: None,
                is_primary_key: false,
                is_unique: false,
                is_identity: false,
                is_generated: false,
                collation: None,
                enum_labels: Vec::new(),
                table_name,
                schema: owner,
            });
        }

        let mut primary_keys = BTreeMap::<(String, String, String), Vec<String>>::new();
        for row in pk_rows.rows {
            primary_keys
                .entry((value_text(&row.0[0]), value_text(&row.0[1]), value_text(&row.0[2])))
                .or_default()
                .push(value_text(&row.0[3]));
        }
        for ((schema, table, constraint_name), columns) in primary_keys {
            for column in &mut result.columns {
                if column.schema == schema && column.table_name == table && columns.contains(&column.name) {
                    column.is_primary_key = true;
                }
            }
            result.primary_keys.push(PrimaryKey {
                schema,
                table_name: table,
                constraint_name,
                columns,
            });
        }
        result.schemas = schema_names.into_iter().map(|name| Schema { name }).collect();
        result.schemas.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(result)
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

fn value_text(value: &CellValue) -> String {
    match value {
        CellValue::Text(value) | CellValue::Decimal(value) => value.clone(),
        CellValue::Int64(value) => value.to_string(),
        CellValue::Null => String::new(),
        other => format!("{other:?}"),
    }
}
