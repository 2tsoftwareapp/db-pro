use std::collections::HashMap;
use std::sync::Arc;

use db_pro_core::application::{copy_tables, CopyFormat, TableCopyConnector, TableCopyRequest};
use db_pro_core::domain::cloud_presets::parse_connection_snippet;
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionHandle, DriverType, SslMode};
use db_pro_core::domain::query::{CellValue, QueryParam, QueryResult};
use db_pro_core::domain::transfer::TransferConflictPolicy;
use db_pro_core::ports::{DbConnector, ParameterizedTransactionStatement};
use db_pro_infrastructure::mysql::connector::MySqlConnector;
use db_pro_infrastructure::postgres::connector::PostgresConnector;
use db_pro_infrastructure::sqlite::connector::SQLiteConnector;
use db_pro_infrastructure::sqlserver::connector::SqlServerConnector;
use uuid::Uuid;

struct ConnectorCopy {
    connector: Arc<dyn DbConnector>,
    handles: HashMap<String, ConnectionHandle>,
    runtime: tokio::runtime::Handle,
    before_write: Option<String>,
}

impl ConnectorCopy {
    fn new(
        connector: Arc<dyn DbConnector>,
        runtime: tokio::runtime::Handle,
        source: ConnectionHandle,
        target: ConnectionHandle,
    ) -> Self {
        Self {
            connector,
            handles: HashMap::from([("source".into(), source), ("target".into(), target)]),
            runtime,
            before_write: None,
        }
    }

    fn handle(&self, connection_id: &str) -> Result<ConnectionHandle, String> {
        self.handles
            .get(connection_id)
            .copied()
            .ok_or_else(|| format!("connection {connection_id} is not open"))
    }
}

impl TableCopyConnector for ConnectorCopy {
    fn quote(&self, connection_id: &str, identifier: &str) -> Result<String, String> {
        let handle = self.handle(connection_id)?;
        self.connector
            .dialect(&handle)
            .map(|dialect| dialect.quote_identifier(identifier))
            .map_err(|error| error.to_string())
    }

    fn placeholder(&self, connection_id: &str, index: usize) -> Result<String, String> {
        let handle = self.handle(connection_id)?;
        self.connector
            .dialect(&handle)
            .map(|dialect| dialect.placeholder(index))
            .map_err(|error| error.to_string())
    }

    fn query(&self, connection_id: &str, sql: &str, params: &[QueryParam]) -> Result<QueryResult, String> {
        let handle = self.handle(connection_id)?;
        self.runtime
            .block_on(self.connector.query(&handle, sql, params))
            .map_err(|error| error.to_string())
    }

    fn validate_atomic_write_target(&self, connection_id: &str, table: &str) -> Result<(), String> {
        let handle = self.handle(connection_id)?;
        self.runtime
            .block_on(self.connector.validate_atomic_write_target(&handle, table))
            .map_err(|error| error.to_string())
    }

    fn execute_transaction(
        &self,
        connection_id: &str,
        statements: Vec<ParameterizedTransactionStatement>,
    ) -> Result<(), String> {
        self.execute_transaction_with_atomic_targets(connection_id, Vec::new(), statements)
    }

    fn execute_transaction_with_atomic_targets(
        &self,
        connection_id: &str,
        targets: Vec<String>,
        statements: Vec<ParameterizedTransactionStatement>,
    ) -> Result<(), String> {
        let handle = self.handle(connection_id)?;
        if let Some(sql) = &self.before_write {
            self.runtime
                .block_on(self.connector.execute(&handle, sql, &[]))
                .map_err(|error| error.to_string())?;
        }
        self.runtime
            .block_on(self.connector.execute_parameterized_transaction_with_atomic_targets(
                &handle,
                &targets,
                &statements,
            ))
            .map(|_| ())
            .map_err(|failure| failure.error.to_string())
    }
}

fn request() -> TableCopyRequest {
    TableCopyRequest {
        source_connection_id: "source".into(),
        target_connection_id: "target".into(),
        tables: vec!["orders".into()],
        format: CopyFormat::Csv,
        conflict: TransferConflictPolicy::Replace,
        columns: vec!["tenant".into(), "id".into(), "payload".into(), "note".into()],
        key_columns: vec!["tenant".into(), "id".into()],
    }
}

#[test]
fn sqlite_copy_preserves_binary_null_and_composite_key_identity() {
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let connector: Arc<dyn DbConnector> = Arc::new(SQLiteConnector::new());
    let config = ConnectionConfig {
        name: "sqlite-copy-source".into(),
        driver: DriverType::SQLite,
        database: ":memory:".into(),
        ..ConnectionConfig::default()
    };
    let mut target_config = config.clone();
    target_config.name = "sqlite-copy-target".into();
    let source = runtime
        .block_on(connector.connect(&config, ""))
        .expect("connect source");
    let target = runtime
        .block_on(connector.connect(&target_config, ""))
        .expect("connect target");
    let schema = "CREATE TABLE orders (tenant TEXT NOT NULL, id INTEGER NOT NULL, payload BLOB, note TEXT, PRIMARY KEY (tenant, id))";

    for handle in [source, target] {
        runtime
            .block_on(connector.execute(&handle, schema, &[]))
            .expect("create orders table");
    }
    runtime
        .block_on(connector.execute(
            &source,
            "INSERT INTO orders (tenant, id, payload, note) VALUES (?, ?, ?, ?)",
            &[
                QueryParam::Text("a".into()),
                QueryParam::Int64(1),
                QueryParam::Bytes(vec![0, 255]),
                QueryParam::Text("A".into()),
            ],
        ))
        .expect("seed source row a");
    runtime
        .block_on(connector.execute(
            &source,
            "INSERT INTO orders (tenant, id, payload, note) VALUES (?, ?, ?, ?)",
            &[
                QueryParam::Text("b".into()),
                QueryParam::Int64(1),
                QueryParam::Bytes(vec![1, 2]),
                QueryParam::Null,
            ],
        ))
        .expect("seed source row b");
    runtime
        .block_on(connector.execute(
            &target,
            "INSERT INTO orders (tenant, id, payload, note) VALUES (?, ?, ?, ?)",
            &[
                QueryParam::Text("b".into()),
                QueryParam::Int64(1),
                QueryParam::Bytes(vec![9]),
                QueryParam::Text("Existing".into()),
            ],
        ))
        .expect("seed conflicting target row");

    let copy = ConnectorCopy::new(connector.clone(), runtime.handle().clone(), source, target);
    let output = copy_tables(&copy, &request()).expect("copy typed rows");

    assert_eq!(output.rows_written, 2);
    let rows = runtime
        .block_on(connector.query(
            &target,
            "SELECT tenant, id, payload, note FROM orders ORDER BY tenant, id",
            &[],
        ))
        .expect("read copied rows");
    assert_eq!(rows.rows.len(), 2);
    assert_eq!(rows.rows[0].0[0], CellValue::Text("a".into()));
    assert_eq!(rows.rows[0].0[1], CellValue::Int64(1));
    assert_eq!(rows.rows[0].0[2], CellValue::Bytes(vec![0, 255]));
    assert_eq!(rows.rows[0].0[3], CellValue::Text("A".into()));
    assert_eq!(rows.rows[1].0[0], CellValue::Text("b".into()));
    assert_eq!(rows.rows[1].0[1], CellValue::Int64(1));
    assert_eq!(rows.rows[1].0[2], CellValue::Bytes(vec![1, 2]));
    assert_eq!(rows.rows[1].0[3], CellValue::Null);

    runtime
        .block_on(connector.disconnect(&source))
        .expect("disconnect source");
    runtime
        .block_on(connector.disconnect(&target))
        .expect("disconnect target");
}

#[test]
fn sqlite_replace_preserves_target_columns_and_cascade_children() {
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let connector: Arc<dyn DbConnector> = Arc::new(SQLiteConnector::new());
    let config = ConnectionConfig {
        name: "copy-preservation".into(),
        driver: DriverType::SQLite,
        database: ":memory:".into(),
        ..ConnectionConfig::default()
    };
    let source = runtime.block_on(connector.connect(&config, "")).expect("source");
    let target = runtime.block_on(connector.connect(&config, "")).expect("target");
    for (handle, sql) in [
        (source, "CREATE TABLE orders (id TEXT, note TEXT)"),
        (source, "INSERT INTO orders VALUES ('a', 'new')"),
        (target, "PRAGMA foreign_keys = ON"),
        (target, "CREATE TABLE orders (id TEXT PRIMARY KEY COLLATE NOCASE, note TEXT, local TEXT NOT NULL DEFAULT 'default')"),
        (target, "CREATE TABLE children (parent TEXT REFERENCES orders(id) ON DELETE CASCADE ON UPDATE CASCADE)"),
        (target, "INSERT INTO orders VALUES ('A', 'old', 'keep')"),
        (target, "INSERT INTO children VALUES ('A')"),
    ] {
        runtime.block_on(connector.execute(&handle, sql, &[])).expect("setup fixture");
    }
    let copy = ConnectorCopy::new(connector.clone(), runtime.handle().clone(), source, target);
    let mut copy_request = request();
    copy_request.columns = vec!["id".into(), "note".into()];
    copy_request.key_columns = vec!["id".into()];
    let output = copy_tables(&copy, &copy_request).expect("replace existing row");
    assert_eq!(output.rows_written, 1);
    let result = runtime
        .block_on(connector.query(&target, "SELECT id, note, local FROM orders", &[]))
        .expect("read parent");
    assert_eq!(
        result.rows[0].0,
        vec![
            CellValue::Text("A".into()),
            CellValue::Text("new".into()),
            CellValue::Text("keep".into())
        ]
    );
    let children = runtime
        .block_on(connector.query(&target, "SELECT parent FROM children", &[]))
        .expect("read children");
    assert_eq!(children.rows.len(), 1);
    assert_eq!(children.rows[0].0[0], CellValue::Text("A".into()));
    // A selection containing only keys must still validate the existing row.
    copy_request.columns = vec!["id".into()];
    copy_tables(&copy, &copy_request).expect("key-only replace");
    runtime
        .block_on(connector.disconnect(&source))
        .expect("disconnect source");
    runtime
        .block_on(connector.disconnect(&target))
        .expect("disconnect target");
}

#[test]
fn sqlite_replace_row_count_guard_rolls_back_the_entire_copy() {
    for (race, remaining) in [
        ("DELETE FROM orders", 0),
        ("INSERT INTO orders VALUES (1, 'duplicate')", 2),
    ] {
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        let connector: Arc<dyn DbConnector> = Arc::new(SQLiteConnector::new());
        let config = ConnectionConfig {
            driver: DriverType::SQLite,
            database: ":memory:".into(),
            ..ConnectionConfig::default()
        };
        let source = runtime.block_on(connector.connect(&config, "")).expect("source");
        let target = runtime.block_on(connector.connect(&config, "")).expect("target");
        for (handle, sql) in [
            (source, "CREATE TABLE orders (id INTEGER, note TEXT)"),
            (target, "CREATE TABLE orders (id INTEGER, note TEXT)"),
            (
                source,
                "INSERT INTO orders VALUES (2, 'insert first'), (1, 'replace second')",
            ),
            (target, "INSERT INTO orders VALUES (1, 'existing')"),
        ] {
            runtime
                .block_on(connector.execute(&handle, sql, &[]))
                .expect("setup fixture");
        }
        let mut copy = ConnectorCopy::new(connector.clone(), runtime.handle().clone(), source, target);
        copy.before_write = Some(race.into());
        let mut copy_request = request();
        copy_request.columns = vec!["id".into(), "note".into()];
        copy_request.key_columns = vec!["id".into()];
        copy_tables(&copy, &copy_request).expect_err("zero/multi-row update must abort");
        let rows = runtime
            .block_on(connector.query(&target, "SELECT id, note FROM orders", &[]))
            .expect("read rollback");
        assert_eq!(rows.rows.len(), remaining);
        assert!(rows.rows.iter().all(|row| row.0[0] == CellValue::Int64(1)));
        assert!(rows
            .rows
            .iter()
            .all(|row| row.0[1] != CellValue::Text("replace second".into())));
        runtime
            .block_on(connector.disconnect(&source))
            .expect("disconnect source");
        runtime
            .block_on(connector.disconnect(&target))
            .expect("disconnect target");
    }
}

#[test]
fn sqlite_copy_rolls_back_replace_when_update_fails() {
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let connector: Arc<dyn DbConnector> = Arc::new(SQLiteConnector::new());
    let config = ConnectionConfig {
        name: "sqlite-copy-source".into(),
        driver: DriverType::SQLite,
        database: ":memory:".into(),
        ..ConnectionConfig::default()
    };
    let mut target_config = config.clone();
    target_config.name = "sqlite-copy-target".into();
    let source = runtime
        .block_on(connector.connect(&config, ""))
        .expect("connect source");
    let target = runtime
        .block_on(connector.connect(&target_config, ""))
        .expect("connect target");
    runtime
        .block_on(connector.execute(&source, "CREATE TABLE orders (id INTEGER PRIMARY KEY, note TEXT)", &[]))
        .expect("create source orders table");
    runtime
        .block_on(connector.execute(
            &target,
            "CREATE TABLE orders (id INTEGER PRIMARY KEY, note TEXT CHECK (note <> 'FAIL'))",
            &[],
        ))
        .expect("create target orders table");
    runtime
        .block_on(connector.execute(
            &source,
            "INSERT INTO orders (id, note) VALUES (?, ?)",
            &[QueryParam::Int64(1), QueryParam::Text("FAIL".into())],
        ))
        .expect("seed failing source row");
    runtime
        .block_on(connector.execute(
            &target,
            "INSERT INTO orders (id, note) VALUES (?, ?)",
            &[QueryParam::Int64(1), QueryParam::Text("Existing".into())],
        ))
        .expect("seed conflicting target row");

    let mut copy_request = request();
    copy_request.columns = vec!["id".into(), "note".into()];
    copy_request.key_columns = vec!["id".into()];
    let copy = ConnectorCopy::new(connector.clone(), runtime.handle().clone(), source, target);
    let error = copy_tables(&copy, &copy_request).expect_err("replacement update must fail");
    assert!(error.contains("CHECK constraint failed"), "{error}");

    let rows = runtime
        .block_on(connector.query(&target, "SELECT id, note FROM orders", &[]))
        .expect("read target after rollback");
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(rows.rows[0].0[0], CellValue::Int64(1));
    assert_eq!(rows.rows[0].0[1], CellValue::Text("Existing".into()));

    runtime
        .block_on(connector.disconnect(&source))
        .expect("disconnect source");
    runtime
        .block_on(connector.disconnect(&target))
        .expect("disconnect target");
}

fn postgres_config() -> Option<(ConnectionConfig, String)> {
    let url = std::env::var("DATABASE_URL").ok()?;
    let without_scheme = url.strip_prefix("postgres://")?;
    let (auth_host_db, _) = without_scheme.split_once('?').unwrap_or((without_scheme, ""));
    let (auth, host_db) = if auth_host_db.contains('@') {
        auth_host_db.rsplit_once('@').unwrap()
    } else {
        ("postgres:", auth_host_db)
    };
    let (username, password) = auth.split_once(':').unwrap_or((auth, ""));
    let (host_port, database) = host_db.rsplit_once('/').unwrap_or((host_db, "postgres"));
    let (host, port) = if let Some((host, port)) = host_port.rsplit_once(':') {
        (host, port.parse().unwrap_or(5432))
    } else {
        (host_port, 5432)
    };
    Some((
        ConnectionConfig {
            name: "postgres-copy".into(),
            host: host.into(),
            port,
            database: database.into(),
            username: username.into(),
            driver: DriverType::Postgres,
            ..ConnectionConfig::default()
        },
        password.into(),
    ))
}

#[test]
#[ignore = "requires the disposable PostgreSQL integration fixture"]
fn postgres_copy_preserves_typed_values_and_composite_replace() {
    let Some((config, password)) = postgres_config() else {
        eprintln!("DATABASE_URL is not set; PostgreSQL copy evidence was not collected");
        return;
    };
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let connector: Arc<dyn DbConnector> = Arc::new(PostgresConnector::new());
    let suffix = format!(
        "{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let source_database = format!("dbpro_copy_src_{suffix}");
    let target_database = format!("dbpro_copy_dst_{suffix}");
    let mut maintenance_config = config.clone();
    maintenance_config.database = "postgres".into();
    let maintenance = runtime
        .block_on(connector.connect(&maintenance_config, &password))
        .expect("connect maintenance");
    for database in [&source_database, &target_database] {
        runtime
            .block_on(connector.execute(&maintenance, &format!("CREATE DATABASE \"{database}\""), &[]))
            .expect("create isolated database");
    }
    runtime
        .block_on(connector.disconnect(&maintenance))
        .expect("disconnect maintenance");

    let mut source_config = config.clone();
    source_config.database = source_database.clone();
    let mut target_config = config;
    target_config.database = target_database.clone();
    let source = runtime
        .block_on(connector.connect(&source_config, &password))
        .expect("connect source");
    let target = runtime
        .block_on(connector.connect(&target_config, &password))
        .expect("connect target");
    let schema = "tenant TEXT NOT NULL, id BIGINT NOT NULL, active BOOLEAN NOT NULL, amount NUMERIC(20, 4) NOT NULL, payload BYTEA, note TEXT, created_at TIMESTAMPTZ NOT NULL, PRIMARY KEY (tenant, id)";

    for handle in [source, target] {
        runtime
            .block_on(connector.execute(&handle, &format!("CREATE TABLE orders ({schema})"), &[]))
            .expect("create isolated orders table");
    }

    let insert = "INSERT INTO orders (tenant, id, active, amount, payload, note, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7)";
    for (tenant, payload, note, created_at) in [
        ("a", vec![0, 255], Some("A"), "2026-11-30T12:34:56.123456Z"),
        ("b", vec![1, 2], None, "2026-11-30T12:34:56.123456Z"),
    ] {
        runtime
            .block_on(
                connector.execute(
                    &source,
                    insert,
                    &[
                        QueryParam::Text(tenant.into()),
                        QueryParam::Int64(1),
                        QueryParam::Bool(true),
                        QueryParam::Decimal("123.4500".into()),
                        QueryParam::Bytes(payload),
                        note.map(|value| QueryParam::Text(value.into()))
                            .unwrap_or(QueryParam::Null),
                        QueryParam::DateTime(created_at.into()),
                    ],
                ),
            )
            .expect("seed typed source row");
    }
    runtime
        .block_on(connector.execute(
            &target,
            insert,
            &[
                QueryParam::Text("b".into()),
                QueryParam::Int64(1),
                QueryParam::Bool(false),
                QueryParam::Decimal("0.0000".into()),
                QueryParam::Bytes(vec![9]),
                QueryParam::Text("Existing".into()),
                QueryParam::DateTime("2026-01-01T00:00:00Z".into()),
            ],
        ))
        .expect("seed conflicting target row");

    for sql in [
        "ALTER TABLE orders ADD COLUMN local TEXT NOT NULL DEFAULT 'default'",
        "UPDATE orders SET local = 'keep'",
        "CREATE TABLE children (tenant TEXT, id BIGINT, FOREIGN KEY (tenant, id) REFERENCES orders(tenant, id) ON DELETE CASCADE)",
        "INSERT INTO children VALUES ('b', 1)",
    ] {
        runtime.block_on(connector.execute(&target, sql, &[])).expect("setup preservation fixture");
    }

    let mut copy_request = request();
    copy_request.columns = vec![
        "tenant".into(),
        "id".into(),
        "active".into(),
        "amount".into(),
        "payload".into(),
        "note".into(),
        "created_at".into(),
    ];
    let copy = ConnectorCopy::new(connector.clone(), runtime.handle().clone(), source, target);
    let output = copy_tables(&copy, &copy_request).expect("copy typed rows");
    assert_eq!(output.rows_written, 2);

    let rows = runtime
        .block_on(connector.query(
            &target,
            "SELECT tenant, id, active, amount, payload, note, created_at FROM orders ORDER BY tenant, id",
            &[],
        ))
        .expect("read copied rows");
    assert_eq!(rows.rows.len(), 2);
    let row = &rows.rows[1].0;
    assert_eq!(row[0], CellValue::Text("b".into()));
    assert_eq!(row[1], CellValue::Int64(1));
    assert_eq!(row[2], CellValue::Bool(true));
    assert!(
        matches!(&row[3], CellValue::Decimal(value) if value == "123.4500"),
        "{row:?}"
    );
    assert_eq!(row[4], CellValue::Bytes(vec![1, 2]));
    assert_eq!(row[5], CellValue::Null);
    assert!(
        matches!(&row[6], CellValue::TimestampTz(value) if value == "2026-11-30T12:34:56.123456Z"),
        "{row:?}"
    );

    let local = runtime
        .block_on(connector.query(&target, "SELECT local FROM orders WHERE tenant = 'b'", &[]))
        .expect("read target-only column");
    assert_eq!(local.rows[0].0[0], CellValue::Text("keep".into()));
    let children = runtime
        .block_on(connector.query(&target, "SELECT tenant, id FROM children", &[]))
        .expect("read cascade children");
    assert_eq!(children.rows.len(), 1);
    assert_eq!(
        children.rows[0].0,
        vec![CellValue::Text("b".into()), CellValue::Int64(1)]
    );

    runtime
        .block_on(connector.disconnect(&source))
        .expect("disconnect source");
    runtime
        .block_on(connector.disconnect(&target))
        .expect("disconnect target");
    let maintenance = runtime
        .block_on(connector.connect(&maintenance_config, &password))
        .expect("reconnect maintenance");
    for database in [&source_database, &target_database] {
        runtime
            .block_on(connector.execute(&maintenance, &format!("DROP DATABASE \"{database}\""), &[]))
            .expect("drop isolated database");
    }
    runtime
        .block_on(connector.disconnect(&maintenance))
        .expect("disconnect maintenance");
}

#[test]
#[ignore = "requires the disposable PostgreSQL integration fixture"]
fn postgres_copy_rolls_back_replace_when_update_fails() {
    let Some((config, password)) = postgres_config() else {
        eprintln!("DATABASE_URL is not set; PostgreSQL rollback evidence was not collected");
        return;
    };
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let connector: Arc<dyn DbConnector> = Arc::new(PostgresConnector::new());
    let suffix = format!(
        "{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let source_database = format!("dbpro_copy_rollback_src_{suffix}");
    let target_database = format!("dbpro_copy_rollback_dst_{suffix}");
    let mut maintenance_config = config.clone();
    maintenance_config.database = "postgres".into();
    let maintenance = runtime
        .block_on(connector.connect(&maintenance_config, &password))
        .expect("connect maintenance");
    for database in [&source_database, &target_database] {
        runtime
            .block_on(connector.execute(&maintenance, &format!("CREATE DATABASE \"{database}\""), &[]))
            .expect("create isolated database");
    }
    runtime
        .block_on(connector.disconnect(&maintenance))
        .expect("disconnect maintenance");

    let mut source_config = config.clone();
    source_config.database = source_database.clone();
    let mut target_config = config;
    target_config.database = target_database.clone();
    let source = runtime
        .block_on(connector.connect(&source_config, &password))
        .expect("connect source");
    let target = runtime
        .block_on(connector.connect(&target_config, &password))
        .expect("connect target");
    runtime
        .block_on(connector.execute(&source, "CREATE TABLE orders (id BIGINT PRIMARY KEY, note TEXT)", &[]))
        .expect("create source orders table");
    runtime
        .block_on(connector.execute(
            &target,
            "CREATE TABLE orders (id BIGINT PRIMARY KEY, note TEXT CHECK (note <> 'FAIL'))",
            &[],
        ))
        .expect("create target orders table");
    runtime
        .block_on(connector.execute(
            &source,
            "INSERT INTO orders (id, note) VALUES ($1, $2)",
            &[QueryParam::Int64(1), QueryParam::Text("FAIL".into())],
        ))
        .expect("seed failing source row");
    runtime
        .block_on(connector.execute(
            &target,
            "INSERT INTO orders (id, note) VALUES ($1, $2)",
            &[QueryParam::Int64(1), QueryParam::Text("Existing".into())],
        ))
        .expect("seed conflicting target row");

    let mut copy_request = request();
    copy_request.columns = vec!["id".into(), "note".into()];
    copy_request.key_columns = vec!["id".into()];
    let copy = ConnectorCopy::new(connector.clone(), runtime.handle().clone(), source, target);
    let error = copy_tables(&copy, &copy_request).expect_err("replacement update must fail");
    assert!(error.contains("violates check constraint"), "{error}");

    let rows = runtime
        .block_on(connector.query(&target, "SELECT id, note FROM orders", &[]))
        .expect("read target after rollback");
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(rows.rows[0].0[0], CellValue::Int64(1));
    assert_eq!(rows.rows[0].0[1], CellValue::Text("Existing".into()));

    runtime
        .block_on(connector.disconnect(&source))
        .expect("disconnect source");
    runtime
        .block_on(connector.disconnect(&target))
        .expect("disconnect target");
    let maintenance = runtime
        .block_on(connector.connect(&maintenance_config, &password))
        .expect("reconnect maintenance");
    for database in [&source_database, &target_database] {
        runtime
            .block_on(connector.execute(&maintenance, &format!("DROP DATABASE \"{database}\""), &[]))
            .expect("drop isolated database");
    }
    runtime
        .block_on(connector.disconnect(&maintenance))
        .expect("disconnect maintenance");
}

fn configured_connection(
    variable: &str,
    schemes: &[&str],
    driver: DriverType,
    default_ssl_mode: SslMode,
) -> Option<(ConnectionConfig, String)> {
    let raw = std::env::var(variable).ok()?;
    let scheme = raw
        .trim()
        .split_once("://")
        .map(|(scheme, _)| scheme.to_ascii_lowercase());
    if !scheme.as_deref().is_some_and(|scheme| schemes.contains(&scheme)) {
        return None;
    }
    let parsed = parse_connection_snippet(&raw).expect("configured provider URL must parse");
    if parsed.driver != driver {
        return None;
    }
    Some((
        ConnectionConfig {
            name: format!("{variable}-table-copy"),
            host: parsed.host,
            port: parsed.port,
            database: parsed.database,
            username: parsed.username,
            driver,
            ssl_mode: parsed.ssl_mode.unwrap_or(default_ssl_mode),
            ..ConnectionConfig::default()
        },
        parsed.password.unwrap_or_default(),
    ))
}

fn mysql_config() -> Option<(ConnectionConfig, String, String)> {
    let reference_database = std::env::var("MYSQL_REFERENCE_DATABASE").ok()?;
    if reference_database.trim().is_empty() {
        return None;
    }
    let (config, password) = configured_connection("DATABASE_URL", &["mysql"], DriverType::Mysql, SslMode::Disable)?;
    Some((config, password, reference_database))
}

fn sqlserver_config() -> Option<(ConnectionConfig, String)> {
    configured_connection(
        "SQLSERVER_URL",
        &["sqlserver", "mssql"],
        DriverType::SqlServer,
        SslMode::Require,
    )
}

fn unique_name(prefix: &str) -> String {
    format!("dbpro_{prefix}_{}", Uuid::new_v4().simple())
}

fn mysql_identifier(identifier: &str) -> String {
    format!("`{}`", identifier.replace('`', "``"))
}

fn sqlserver_identifier(identifier: &str) -> String {
    format!("[{}]", identifier.replace(']', "]]"))
}

fn cleanup_result(errors: Vec<String>) -> Result<(), String> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!("live table-copy fixture cleanup failed: {}", errors.join("; ")))
    }
}

struct MysqlCopyFixture {
    runtime: tokio::runtime::Runtime,
    connector: Arc<dyn DbConnector>,
    maintenance_config: ConnectionConfig,
    password: String,
    source_database: String,
    source: Option<ConnectionHandle>,
    target: Option<ConnectionHandle>,
    table: String,
}

impl MysqlCopyFixture {
    fn new(source_config: &ConnectionConfig, target_config: &ConnectionConfig, password: &str, table: String) -> Self {
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let connector: Arc<dyn DbConnector> = Arc::new(MySqlConnector::new());
        let source_database = unique_name("mysql_copy_src");
        let mut fixture = Self {
            runtime,
            connector,
            maintenance_config: source_config.clone(),
            password: password.to_owned(),
            source_database,
            source: None,
            target: None,
            table,
        };
        let maintenance = fixture
            .runtime
            .block_on(fixture.connector.connect(&fixture.maintenance_config, password))
            .expect("connect MySQL maintenance database");
        fixture
            .runtime
            .block_on(fixture.connector.execute(
                &maintenance,
                &format!("CREATE DATABASE {}", mysql_identifier(&fixture.source_database)),
                &[],
            ))
            .expect("create isolated MySQL source database");
        fixture
            .runtime
            .block_on(fixture.connector.disconnect(&maintenance))
            .expect("disconnect MySQL maintenance connection");

        let mut isolated_source_config = source_config.clone();
        isolated_source_config.database = fixture.source_database.clone();
        let source = fixture
            .runtime
            .block_on(fixture.connector.connect(&isolated_source_config, password))
            .expect("connect MySQL source");
        fixture.source = Some(source);
        let target = fixture
            .runtime
            .block_on(fixture.connector.connect(target_config, password))
            .expect("connect MySQL reference target");
        fixture.target = Some(target);
        fixture
    }

    fn handles(&self) -> (ConnectionHandle, ConnectionHandle) {
        (
            self.source.expect("MySQL source is connected"),
            self.target.expect("MySQL target is connected"),
        )
    }

    fn copy(&self) -> ConnectorCopy {
        let (source, target) = self.handles();
        ConnectorCopy::new(self.connector.clone(), self.runtime.handle().clone(), source, target)
    }

    fn cleanup(&mut self) -> Result<(), String> {
        let mut errors = Vec::new();
        let table = mysql_identifier(&self.table);
        for handle in [self.source, self.target].into_iter().flatten() {
            if let Err(error) = self.runtime.block_on(self.connector.execute(
                &handle,
                &format!("DROP TABLE IF EXISTS {table}"),
                &[],
            )) {
                errors.push(format!("drop MySQL table on one connection: {error}"));
            }
        }
        if let Some(handle) = self.source {
            match self.runtime.block_on(self.connector.disconnect(&handle)) {
                Ok(()) => self.source = None,
                Err(error) => errors.push(format!("disconnect MySQL source: {error}")),
            }
        }
        if let Some(handle) = self.target {
            match self.runtime.block_on(self.connector.disconnect(&handle)) {
                Ok(()) => self.target = None,
                Err(error) => errors.push(format!("disconnect MySQL target: {error}")),
            }
        }
        if !self.source_database.is_empty() {
            match self
                .runtime
                .block_on(self.connector.connect(&self.maintenance_config, &self.password))
            {
                Ok(maintenance) => {
                    let result = self.runtime.block_on(self.connector.execute(
                        &maintenance,
                        &format!("DROP DATABASE IF EXISTS {}", mysql_identifier(&self.source_database)),
                        &[],
                    ));
                    if let Err(error) = result {
                        errors.push(format!("drop MySQL source database: {error}"));
                    } else {
                        self.source_database.clear();
                    }
                    if let Err(error) = self.runtime.block_on(self.connector.disconnect(&maintenance)) {
                        errors.push(format!("disconnect MySQL maintenance connection: {error}"));
                    }
                }
                Err(error) => errors.push(format!("reconnect MySQL maintenance connection: {error}")),
            }
        }
        cleanup_result(errors)
    }
}

impl Drop for MysqlCopyFixture {
    fn drop(&mut self) {
        if let Err(error) = self.cleanup() {
            eprintln!("{error}");
        }
    }
}

fn mysql_fixture(prefix: &str) -> Option<MysqlCopyFixture> {
    let (source_config, password, reference_database) = mysql_config()?;
    let mut target_config = source_config.clone();
    target_config.name = "mysql-copy-reference".into();
    target_config.database = reference_database;
    Some(MysqlCopyFixture::new(
        &source_config,
        &target_config,
        &password,
        unique_name(prefix),
    ))
}

#[test]
#[ignore = "requires DATABASE_URL=mysql://... and MYSQL_REFERENCE_DATABASE"]
fn mysql_copy_preserves_typed_values_and_composite_replace() {
    let Some(mut fixture) = mysql_fixture("mysql_typed_copy") else {
        eprintln!("skipping MySQL typed copy: MySQL DATABASE_URL or MYSQL_REFERENCE_DATABASE is unavailable");
        return;
    };
    let (source, target) = fixture.handles();
    let table = mysql_identifier(&fixture.table);
    let schema = "tenant VARCHAR(64) NOT NULL, id BIGINT NOT NULL, active BOOLEAN NOT NULL, amount DECIMAL(20, 4) NOT NULL, payload BLOB, note TEXT, duration TIME(6), created_at TIMESTAMP(6) NOT NULL, PRIMARY KEY (tenant, id)";
    for handle in [source, target] {
        fixture
            .runtime
            .block_on(fixture.connector.execute(
                &handle,
                &format!("CREATE TABLE {table} ({schema}) ENGINE=InnoDB"),
                &[],
            ))
            .expect("create MySQL typed copy table");
    }

    let insert = format!("INSERT INTO {table} (tenant, id, active, amount, payload, note, duration, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)");
    for (tenant, active, amount, payload, note, duration) in [
        ("a", true, "123.4500", vec![0, 255], Some("A"), "800:59:59.123456"),
        (
            "b",
            false,
            "-9876543210123456.7890",
            vec![1, 2, 0, 255],
            None,
            "-100:30:15.500000",
        ),
    ] {
        fixture
            .runtime
            .block_on(
                fixture.connector.execute(
                    &source,
                    &insert,
                    &[
                        QueryParam::Text(tenant.into()),
                        QueryParam::Int64(1),
                        QueryParam::Bool(active),
                        QueryParam::Decimal(amount.into()),
                        QueryParam::Bytes(payload),
                        note.map(|value| QueryParam::Text(value.into()))
                            .unwrap_or(QueryParam::Null),
                        QueryParam::Time(duration.into()),
                        QueryParam::DateTime("2026-11-30T12:34:56.123456Z".into()),
                    ],
                ),
            )
            .expect("seed typed MySQL source row");
    }
    fixture
        .runtime
        .block_on(fixture.connector.execute(
            &target,
            &insert,
            &[
                QueryParam::Text("b".into()),
                QueryParam::Int64(1),
                QueryParam::Bool(true),
                QueryParam::Decimal("0.0000".into()),
                QueryParam::Bytes(vec![9]),
                QueryParam::Text("Existing".into()),
                QueryParam::Time("-100:30:15.500000".into()),
                QueryParam::DateTime("2026-01-01T00:00:00.000000Z".into()),
            ],
        ))
        .expect("seed conflicting MySQL target row");

    let mut copy_request = request();
    copy_request.tables = vec![fixture.table.clone()];
    copy_request.columns = vec![
        "tenant".into(),
        "id".into(),
        "active".into(),
        "amount".into(),
        "payload".into(),
        "note".into(),
        "duration".into(),
        "created_at".into(),
    ];
    let output = copy_tables(&fixture.copy(), &copy_request).expect("copy typed MySQL rows");
    assert_eq!(output.rows_written, 2);

    let rows = fixture
        .runtime
        .block_on(fixture.connector.query(
            &target,
            &format!("SELECT tenant, id, active, amount, payload, note, duration, created_at FROM {table} ORDER BY tenant, id"),
            &[],
        ))
        .expect("read copied MySQL rows");
    let expected = vec![
        vec![
            CellValue::Text("a".into()),
            CellValue::Int64(1),
            CellValue::Bool(true),
            CellValue::Decimal("123.4500".into()),
            CellValue::Bytes(vec![0, 255]),
            CellValue::Text("A".into()),
            CellValue::Time("800:59:59.123456".into()),
            CellValue::TimestampTz("2026-11-30T12:34:56.123456Z".into()),
        ],
        vec![
            CellValue::Text("b".into()),
            CellValue::Int64(1),
            CellValue::Bool(false),
            CellValue::Decimal("-9876543210123456.7890".into()),
            CellValue::Bytes(vec![1, 2, 0, 255]),
            CellValue::Null,
            CellValue::Time("-100:30:15.500000".into()),
            CellValue::TimestampTz("2026-11-30T12:34:56.123456Z".into()),
        ],
    ];
    assert_eq!(rows.rows.iter().map(|row| row.0.clone()).collect::<Vec<_>>(), expected);
    fixture.cleanup().expect("clean up MySQL typed copy fixture");
}

#[test]
#[ignore = "requires DATABASE_URL=mysql://... and MYSQL_REFERENCE_DATABASE"]
fn mysql_copy_rolls_back_replace_when_update_fails() {
    let Some(mut fixture) = mysql_fixture("mysql_copy_rollback") else {
        eprintln!("skipping MySQL rollback copy: MySQL DATABASE_URL or MYSQL_REFERENCE_DATABASE is unavailable");
        return;
    };
    let (source, target) = fixture.handles();
    let table = mysql_identifier(&fixture.table);
    fixture
        .runtime
        .block_on(fixture.connector.execute(
            &source,
            &format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY, note TEXT) ENGINE=InnoDB"),
            &[],
        ))
        .expect("create MySQL rollback source table");
    fixture
        .runtime
        .block_on(fixture.connector.execute(
            &target,
            &format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY, note TEXT CHECK (note <> 'FAIL')) ENGINE=InnoDB"),
            &[],
        ))
        .expect("create MySQL rollback target table");
    for (handle, note) in [(source, "FAIL"), (target, "Existing")] {
        fixture
            .runtime
            .block_on(fixture.connector.execute(
                &handle,
                &format!("INSERT INTO {table} (id, note) VALUES (?, ?)"),
                &[QueryParam::Int64(1), QueryParam::Text(note.into())],
            ))
            .expect("seed MySQL rollback row");
    }

    let mut copy_request = request();
    copy_request.tables = vec![fixture.table.clone()];
    copy_request.columns = vec!["id".into(), "note".into()];
    copy_request.key_columns = vec!["id".into()];
    let error = copy_tables(&fixture.copy(), &copy_request)
        .expect_err("replacement insert must violate the MySQL CHECK constraint");
    assert!(error.to_ascii_lowercase().contains("check constraint"), "{error}");

    let rows = fixture
        .runtime
        .block_on(
            fixture
                .connector
                .query(&target, &format!("SELECT id, note FROM {table}"), &[]),
        )
        .expect("read MySQL target after rollback");
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(rows.rows[0].0[0], CellValue::Int64(1));
    assert_eq!(rows.rows[0].0[1], CellValue::Text("Existing".into()));
    fixture.cleanup().expect("clean up MySQL rollback fixture");
}

#[test]
#[ignore = "requires DATABASE_URL=mysql://... and MYSQL_REFERENCE_DATABASE"]
fn mysql_atomic_target_holds_metadata_lock_until_commit() {
    let Some(mut fixture) = mysql_fixture("mysql_engine_lock") else {
        eprintln!("skipping MySQL metadata-lock proof: MySQL fixture is unavailable");
        return;
    };
    let (_, target) = fixture.handles();
    let table = mysql_identifier(&fixture.table);
    fixture
        .runtime
        .block_on(fixture.connector.execute(
            &target,
            &format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY, note TEXT) ENGINE=InnoDB"),
            &[],
        ))
        .expect("create MySQL metadata-lock table");

    let transaction_connector = fixture.connector.clone();
    let transaction_table = fixture.table.clone();
    let insert_sql = format!("INSERT INTO {table} (id, note) VALUES (?, ?)");
    let transaction = std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("transaction tokio runtime");
        runtime
            .block_on(
                transaction_connector.execute_parameterized_transaction_with_atomic_targets(
                    &target,
                    &[transaction_table],
                    &[
                        ParameterizedTransactionStatement {
                            sql: insert_sql,
                            params: vec![QueryParam::Int64(1), QueryParam::Text("copied".into())],
                            expect_affected_rows: true,
                            max_affected_rows: Some(1),
                        },
                        ParameterizedTransactionStatement {
                            sql: "SELECT SLEEP(2)".into(),
                            params: Vec::new(),
                            expect_affected_rows: false,
                            max_affected_rows: None,
                        },
                    ],
                ),
            )
            .expect("atomic target transaction must commit");
    });

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let sleep_observed = loop {
        let processlist = fixture
            .runtime
            .block_on(fixture.connector.query(
                &target,
                "SELECT STATE, INFO FROM information_schema.PROCESSLIST WHERE INFO = 'SELECT SLEEP(2)'",
                &[],
            ))
            .expect("read MySQL process list");
        if !processlist.rows.is_empty() {
            break true;
        }
        if std::time::Instant::now() >= deadline {
            break false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert!(
        sleep_observed,
        "transaction did not reach its synchronized SLEEP statement"
    );

    let alter_connector = fixture.connector.clone();
    let alter = std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("alter tokio runtime");
        runtime
            .block_on(alter_connector.execute(&target, &format!("ALTER TABLE {table} ENGINE=MyISAM"), &[]))
            .expect("engine alteration must complete after the transaction commits");
    });

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let metadata_wait_observed = loop {
        let processlist = fixture
            .runtime
            .block_on(fixture.connector.query(
                &target,
                "SELECT STATE FROM information_schema.PROCESSLIST WHERE INFO LIKE 'ALTER TABLE %' AND STATE = 'Waiting for table metadata lock'",
                &[],
            ))
            .expect("read MySQL metadata-lock waiters");
        if !processlist.rows.is_empty() {
            break true;
        }
        if std::time::Instant::now() >= deadline {
            break false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert!(
        metadata_wait_observed,
        "engine alteration was not blocked by the transaction metadata lock"
    );

    transaction.join().expect("transaction thread must not panic");
    alter.join().expect("alter thread must not panic");
    let engine = fixture
        .runtime
        .block_on(fixture.connector.query(
            &target,
            "SELECT ENGINE FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ?",
            &[QueryParam::Text(fixture.table.clone())],
        ))
        .expect("read MySQL storage engine after commit");
    assert_eq!(engine.rows[0].0[0], CellValue::Text("MyISAM".into()));
    fixture.cleanup().expect("clean up MySQL metadata-lock fixture");
}

#[test]
#[ignore = "requires DATABASE_URL=mysql://... and MYSQL_REFERENCE_DATABASE"]
fn mysql_copy_rejects_myisam_before_writes() {
    let Some(mut fixture) = mysql_fixture("mysql_myisam_copy") else {
        eprintln!("skipping MySQL MyISAM copy: MySQL DATABASE_URL or MYSQL_REFERENCE_DATABASE is unavailable");
        return;
    };
    let (source, target) = fixture.handles();
    let table = mysql_identifier(&fixture.table);
    fixture
        .runtime
        .block_on(fixture.connector.execute(
            &source,
            &format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY, note TEXT) ENGINE=InnoDB"),
            &[],
        ))
        .expect("create MySQL MyISAM rejection source table");
    fixture
        .runtime
        .block_on(fixture.connector.execute(
            &target,
            &format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY, note TEXT) ENGINE=MyISAM"),
            &[],
        ))
        .expect("create MySQL MyISAM target table");
    for (handle, note) in [(source, "Copied"), (target, "Existing")] {
        fixture
            .runtime
            .block_on(fixture.connector.execute(
                &handle,
                &format!("INSERT INTO {table} (id, note) VALUES (?, ?)"),
                &[QueryParam::Int64(1), QueryParam::Text(note.into())],
            ))
            .expect("seed MySQL MyISAM rejection row");
    }

    let mut copy_request = request();
    copy_request.tables = vec![fixture.table.clone()];
    copy_request.columns = vec!["id".into(), "note".into()];
    copy_request.key_columns = vec!["id".into()];
    let error =
        copy_tables(&fixture.copy(), &copy_request).expect_err("nontransactional MySQL target must be rejected");
    assert!(error.contains("uses MyISAM"), "{error}");
    assert!(error.contains("transactional storage engine"), "{error}");

    let rows = fixture
        .runtime
        .block_on(
            fixture
                .connector
                .query(&target, &format!("SELECT id, note FROM {table}"), &[]),
        )
        .expect("read MySQL MyISAM target after rejection");
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(rows.rows[0].0[0], CellValue::Int64(1));
    assert_eq!(rows.rows[0].0[1], CellValue::Text("Existing".into()));
    fixture.cleanup().expect("clean up MySQL MyISAM fixture");
}

struct SqlServerCopyFixture {
    runtime: tokio::runtime::Runtime,
    connector: Arc<dyn DbConnector>,
    maintenance: Option<ConnectionHandle>,
    source: Option<ConnectionHandle>,
    target: Option<ConnectionHandle>,
    databases: Vec<String>,
    maintenance_config: ConnectionConfig,
    password: String,
    table: String,
}

impl SqlServerCopyFixture {
    fn new(config: &ConnectionConfig, password: &str) -> Self {
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let connector: Arc<dyn DbConnector> = Arc::new(SqlServerConnector::new());
        let suffix = Uuid::new_v4().simple();
        let databases = vec![format!("dbpro_copy_src_{suffix}"), format!("dbpro_copy_dst_{suffix}")];
        let mut maintenance_config = config.clone();
        maintenance_config.database = "master".into();
        let mut fixture = Self {
            runtime,
            connector,
            maintenance: None,
            source: None,
            target: None,
            databases,
            maintenance_config,
            password: password.to_owned(),
            table: unique_name("sqlserver_copy"),
        };
        let maintenance = fixture
            .runtime
            .block_on(fixture.connector.connect(&fixture.maintenance_config, password))
            .expect("connect SQL Server maintenance database");
        fixture.maintenance = Some(maintenance);
        for database in &fixture.databases {
            fixture
                .runtime
                .block_on(fixture.connector.execute(
                    &maintenance,
                    &format!("CREATE DATABASE {}", sqlserver_identifier(database)),
                    &[],
                ))
                .expect("create isolated SQL Server copy database");
        }
        fixture
            .runtime
            .block_on(fixture.connector.disconnect(&maintenance))
            .expect("disconnect SQL Server maintenance connection");
        fixture.maintenance = None;

        let mut source_config = config.clone();
        source_config.database = fixture.databases[0].clone();
        let source = fixture
            .runtime
            .block_on(fixture.connector.connect(&source_config, password))
            .expect("connect SQL Server copy source");
        fixture.source = Some(source);
        let mut target_config = config.clone();
        target_config.database = fixture.databases[1].clone();
        let target = fixture
            .runtime
            .block_on(fixture.connector.connect(&target_config, password))
            .expect("connect SQL Server copy target");
        fixture.target = Some(target);
        fixture
    }

    fn handles(&self) -> (ConnectionHandle, ConnectionHandle) {
        (
            self.source.expect("SQL Server source is connected"),
            self.target.expect("SQL Server target is connected"),
        )
    }

    fn copy(&self) -> ConnectorCopy {
        let (source, target) = self.handles();
        ConnectorCopy::new(self.connector.clone(), self.runtime.handle().clone(), source, target)
    }

    fn connect_maintenance(&mut self) -> Result<ConnectionHandle, String> {
        if let Some(handle) = self.maintenance {
            return Ok(handle);
        }
        let handle = self
            .runtime
            .block_on(self.connector.connect(&self.maintenance_config, &self.password))
            .map_err(|error| format!("reconnect SQL Server maintenance connection: {error}"))?;
        self.maintenance = Some(handle);
        Ok(handle)
    }

    fn cleanup(&mut self) -> Result<(), String> {
        let mut errors = Vec::new();
        let table = sqlserver_identifier(&self.table);
        for handle in [self.source, self.target].into_iter().flatten() {
            if let Err(error) = self.runtime.block_on(self.connector.execute(
                &handle,
                &format!("DROP TABLE IF EXISTS {table}"),
                &[],
            )) {
                errors.push(format!("drop SQL Server copy table on one database: {error}"));
            }
        }
        if let Some(handle) = self.source {
            match self.runtime.block_on(self.connector.disconnect(&handle)) {
                Ok(()) => self.source = None,
                Err(error) => errors.push(format!("disconnect SQL Server source: {error}")),
            }
        }
        if let Some(handle) = self.target {
            match self.runtime.block_on(self.connector.disconnect(&handle)) {
                Ok(()) => self.target = None,
                Err(error) => errors.push(format!("disconnect SQL Server target: {error}")),
            }
        }
        if self.databases.is_empty() {
            return cleanup_result(errors);
        }

        let maintenance = match self.connect_maintenance() {
            Ok(handle) => handle,
            Err(error) => {
                errors.push(error);
                return cleanup_result(errors);
            }
        };
        let mut dropped_all = true;
        for database in &self.databases {
            if let Err(error) = self.runtime.block_on(self.connector.execute(
                &maintenance,
                &format!("DROP DATABASE IF EXISTS {}", sqlserver_identifier(database)),
                &[],
            )) {
                dropped_all = false;
                errors.push(format!("drop SQL Server copy database: {error}"));
            }
        }
        if dropped_all {
            self.databases.clear();
        }
        match self.runtime.block_on(self.connector.disconnect(&maintenance)) {
            Ok(()) => self.maintenance = None,
            Err(error) => errors.push(format!("disconnect SQL Server maintenance connection: {error}")),
        }
        cleanup_result(errors)
    }
}

impl Drop for SqlServerCopyFixture {
    fn drop(&mut self) {
        if let Err(error) = self.cleanup() {
            eprintln!("{error}");
        }
    }
}

fn sqlserver_fixture() -> Option<SqlServerCopyFixture> {
    let (config, password) = sqlserver_config()?;
    Some(SqlServerCopyFixture::new(&config, &password))
}

#[test]
#[ignore = "requires SQLSERVER_URL with CREATE DATABASE permission"]
fn sqlserver_copy_preserves_typed_values_and_composite_replace() {
    let Some(mut fixture) = sqlserver_fixture() else {
        eprintln!("skipping SQL Server typed copy: SQLSERVER_URL is unavailable");
        return;
    };
    let (source, target) = fixture.handles();
    let table = sqlserver_identifier(&fixture.table);
    let schema = "tenant NVARCHAR(64) NOT NULL, id BIGINT NOT NULL, active BIT NOT NULL, amount DECIMAL(20, 4) NOT NULL, payload VARBINARY(MAX), note NVARCHAR(MAX), created_at DATETIME2(7) NOT NULL, PRIMARY KEY (tenant, id)";
    for handle in [source, target] {
        fixture
            .runtime
            .block_on(
                fixture
                    .connector
                    .execute(&handle, &format!("CREATE TABLE {table} ({schema})"), &[]),
            )
            .expect("create SQL Server typed copy table");
    }

    let insert = format!("INSERT INTO {table} (tenant, id, active, amount, payload, note, created_at) VALUES (@p1, @p2, @p3, @p4, @p5, @p6, @p7)");
    for (tenant, active, amount, payload, note) in [
        ("a", true, "123.4500", vec![0, 255], Some("A")),
        ("b", false, "-9876543210123456.7890", vec![1, 2, 0, 255], None),
    ] {
        fixture
            .runtime
            .block_on(
                fixture.connector.execute(
                    &source,
                    &insert,
                    &[
                        QueryParam::Text(tenant.into()),
                        QueryParam::Int64(1),
                        QueryParam::Bool(active),
                        QueryParam::Decimal(amount.into()),
                        QueryParam::Bytes(payload),
                        note.map(|value| QueryParam::Text(value.into()))
                            .unwrap_or(QueryParam::Null),
                        QueryParam::DateTime("2026-11-30T12:34:56.1234567".into()),
                    ],
                ),
            )
            .expect("seed typed SQL Server source row");
    }
    fixture
        .runtime
        .block_on(fixture.connector.execute(
            &target,
            &insert,
            &[
                QueryParam::Text("b".into()),
                QueryParam::Int64(1),
                QueryParam::Bool(true),
                QueryParam::Decimal("0.0000".into()),
                QueryParam::Bytes(vec![9]),
                QueryParam::Text("Existing".into()),
                QueryParam::DateTime("2026-01-01T00:00:00.0000000".into()),
            ],
        ))
        .expect("seed conflicting SQL Server target row");

    let mut copy_request = request();
    copy_request.tables = vec![fixture.table.clone()];
    copy_request.columns = vec![
        "tenant".into(),
        "id".into(),
        "active".into(),
        "amount".into(),
        "payload".into(),
        "note".into(),
        "created_at".into(),
    ];
    let output = copy_tables(&fixture.copy(), &copy_request).expect("copy typed SQL Server rows");
    assert_eq!(output.rows_written, 2);

    let rows = fixture
        .runtime
        .block_on(fixture.connector.query(
            &target,
            &format!("SELECT tenant, id, active, amount, payload, note, created_at FROM {table} ORDER BY tenant, id"),
            &[],
        ))
        .expect("read copied SQL Server rows");
    let expected = vec![
        vec![
            CellValue::Text("a".into()),
            CellValue::Int64(1),
            CellValue::Bool(true),
            CellValue::Decimal("123.4500".into()),
            CellValue::Bytes(vec![0, 255]),
            CellValue::Text("A".into()),
            CellValue::Timestamp("2026-11-30T12:34:56.1234567".into()),
        ],
        vec![
            CellValue::Text("b".into()),
            CellValue::Int64(1),
            CellValue::Bool(false),
            CellValue::Decimal("-9876543210123456.7890".into()),
            CellValue::Bytes(vec![1, 2, 0, 255]),
            CellValue::Null,
            CellValue::Timestamp("2026-11-30T12:34:56.1234567".into()),
        ],
    ];
    assert_eq!(rows.rows.iter().map(|row| row.0.clone()).collect::<Vec<_>>(), expected);
    fixture.cleanup().expect("clean up SQL Server typed copy fixture");
}

#[test]
#[ignore = "requires SQLSERVER_URL with CREATE DATABASE permission"]
fn sqlserver_copy_rolls_back_replace_when_update_fails() {
    let Some(mut fixture) = sqlserver_fixture() else {
        eprintln!("skipping SQL Server rollback copy: SQLSERVER_URL is unavailable");
        return;
    };
    let (source, target) = fixture.handles();
    let table = sqlserver_identifier(&fixture.table);
    fixture
        .runtime
        .block_on(fixture.connector.execute(
            &source,
            &format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY, note NVARCHAR(MAX))"),
            &[],
        ))
        .expect("create SQL Server rollback source table");
    fixture
        .runtime
        .block_on(fixture.connector.execute(
            &target,
            &format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY, note NVARCHAR(MAX) CHECK (note <> 'FAIL'))"),
            &[],
        ))
        .expect("create SQL Server rollback target table");
    for (handle, note) in [(source, "FAIL"), (target, "Existing")] {
        fixture
            .runtime
            .block_on(fixture.connector.execute(
                &handle,
                &format!("INSERT INTO {table} (id, note) VALUES (@p1, @p2)"),
                &[QueryParam::Int64(1), QueryParam::Text(note.into())],
            ))
            .expect("seed SQL Server rollback row");
    }

    let mut copy_request = request();
    copy_request.tables = vec![fixture.table.clone()];
    copy_request.columns = vec!["id".into(), "note".into()];
    copy_request.key_columns = vec!["id".into()];
    let error = copy_tables(&fixture.copy(), &copy_request)
        .expect_err("replacement insert must violate the SQL Server CHECK constraint");
    assert!(error.to_ascii_lowercase().contains("check constraint"), "{error}");

    let rows = fixture
        .runtime
        .block_on(
            fixture
                .connector
                .query(&target, &format!("SELECT id, note FROM {table}"), &[]),
        )
        .expect("read SQL Server target after rollback");
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(rows.rows[0].0[0], CellValue::Int64(1));
    assert_eq!(rows.rows[0].0[1], CellValue::Text("Existing".into()));
    fixture.cleanup().expect("clean up SQL Server rollback fixture");
}
