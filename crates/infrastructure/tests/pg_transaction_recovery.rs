//! Failed-transaction recovery and connection loss against a real PostgreSQL server.
//!
//! Run locally with:
//!   DATABASE_URL=postgres://dbpro:dbpro_test@localhost:5432/dbpro_fixture \
//!   cargo test --package db-pro-infrastructure --test pg_transaction_recovery -- --ignored

use db_pro_core::application::{with_query_schema, with_query_session};
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionHandle, DriverType};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::CellValue;
use db_pro_core::domain::transaction_control::SessionTransaction;
use db_pro_core::ports::{DbConnector, TransactionFailureOutcome};
use db_pro_infrastructure::postgres::connector::PostgresConnector;

fn config_and_password() -> (ConnectionConfig, String) {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set for PG integration tests");
    let rest = url.strip_prefix("postgres://").expect("postgres:// URL");
    let rest = rest.split_once('?').map_or(rest, |(rest, _)| rest);
    let (auth, location) = rest.rsplit_once('@').expect("credentials in DATABASE_URL");
    let (username, password) = auth.split_once(':').unwrap_or((auth, ""));
    let (address, database) = location.rsplit_once('/').expect("database in DATABASE_URL");
    let (host, port) = address.rsplit_once(':').unwrap_or((address, "5432"));
    let config = ConnectionConfig {
        name: "pg-recovery".into(),
        host: host.into(),
        port: port.parse().expect("port"),
        database: database.into(),
        username: username.into(),
        driver: DriverType::Postgres,
        ssl_mode: db_pro_core::domain::connection::SslMode::Disable,
        ssh_tunnel: None,
        ssh_profile_id: None,
        ssl_root_cert_path: None,
        ssl_client_cert_path: None,
        ssl_client_key_path: None,
        query_timeout_ms: 30_000,
        max_rows: 10_000,
        color: None,
        tags: vec![],
        group: None,
        favorite: false,
        environment: Default::default(),
        readonly: false,
        create_if_missing: false,
        mongo: None,
    };
    (config, password.to_owned())
}

async fn setup(table: &str) -> (PostgresConnector, ConnectionHandle) {
    let (config, password) = config_and_password();
    let connector = PostgresConnector::new();
    let handle = connector.connect(&config, &password).await.expect("PG connect failed");
    run(&connector, &handle, &format!("DROP TABLE IF EXISTS {table}")).await;
    run(
        &connector,
        &handle,
        &format!("CREATE TABLE {table} (id int PRIMARY KEY, status text)"),
    )
    .await;
    run(
        &connector,
        &handle,
        &format!("INSERT INTO {table} VALUES (1, 'pending')"),
    )
    .await;
    (connector, handle)
}

async fn run(connector: &PostgresConnector, handle: &ConnectionHandle, sql: &str) {
    connector
        .execute(handle, sql, &[])
        .await
        .unwrap_or_else(|error| panic!("{sql}: {error}"));
}

async fn text(connector: &PostgresConnector, handle: &ConnectionHandle, sql: &str) -> String {
    let result = connector.query(handle, sql, &[]).await.expect("read back");
    match &result.rows[0].0[0] {
        CellValue::Text(value) => value.clone(),
        other => panic!("expected text, got {other:?}"),
    }
}

async fn rollback_recovers(table: &str) {
    let (connector, handle) = setup(table).await;
    run(&connector, &handle, "BEGIN").await;
    run(&connector, &handle, &format!("UPDATE {table} SET status = 'done'")).await;
    let failed = connector
        .execute(&handle, &format!("INSERT INTO {table} VALUES (1, 'twice')"), &[])
        .await
        .expect_err("duplicate key");
    assert_eq!(failed.sqlstate(), Some("23505"));

    run(&connector, &handle, "ROLLBACK").await;

    assert_eq!(
        text(&connector, &handle, &format!("SELECT status FROM {table}")).await,
        "pending"
    );
    run(&connector, &handle, &format!("DROP TABLE {table}")).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL integration fixture"]
async fn pg_rollback_recovers_a_failed_transaction() {
    with_query_session(Some("recovery"), rollback_recovers("recovery_rollback")).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL integration fixture"]
async fn pg_rollback_recovers_a_failed_transaction_with_an_editor_schema() {
    with_query_session(
        Some("recovery"),
        with_query_schema(Some("public"), rollback_recovers("recovery_rollback_schema")),
    )
    .await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL integration fixture"]
async fn pg_session_transaction_follows_the_server() {
    with_query_session(Some("recovery"), async {
        let table = "recovery_state";
        let (connector, handle) = setup(table).await;
        let state = || connector.session_transaction(&handle);
        assert_eq!(state().await.unwrap(), SessionTransaction::NotOpen);
        run(&connector, &handle, "BEGIN").await;
        assert_eq!(state().await.unwrap(), SessionTransaction::Open);
        run(&connector, &handle, "SAVEPOINT before_insert").await;
        connector
            .execute(&handle, &format!("INSERT INTO {table} VALUES (1, 'twice')"), &[])
            .await
            .expect_err("duplicate key");
        assert_eq!(state().await.unwrap(), SessionTransaction::Failed);

        connector
            .execute(&handle, "COMMIT", &[])
            .await
            .expect_err("a failed transaction must not look committed");
        assert_eq!(state().await.unwrap(), SessionTransaction::Failed);

        run(&connector, &handle, "ROLLBACK TO SAVEPOINT before_insert").await;
        assert_eq!(state().await.unwrap(), SessionTransaction::Open);
        run(&connector, &handle, "ROLLBACK").await;
        assert_eq!(state().await.unwrap(), SessionTransaction::NotOpen);
        run(&connector, &handle, &format!("DROP TABLE {table}")).await;
    })
    .await;
}

/// Ends every other session that is running or holding `marker` in its last statement.
async fn end_sessions_running(marker: &str) {
    let (config, password) = config_and_password();
    let admin = PostgresConnector::new();
    let handle = admin.connect(&config, &password).await.expect("admin session");
    let sql = format!(
        "SELECT count(pg_terminate_backend(pid))::text FROM pg_stat_activity \
         WHERE pid <> pg_backend_pid() AND query LIKE '%{marker}%'"
    );
    for _ in 0..100 {
        if text(&admin, &handle, &sql).await != "0" {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("no session ran {marker}");
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL integration fixture"]
async fn pg_statement_lost_in_flight_has_an_unknown_outcome() {
    let table = "recovery_in_flight";
    let (connector, handle) = setup(table).await;
    let update = format!("UPDATE {table} SET status = 'done' FROM pg_sleep(20) /* in_flight_marker */");
    let (lost, ()) = tokio::join!(
        connector.execute(&handle, &update, &[]),
        end_sessions_running("in_flight_mark%er")
    );
    assert!(matches!(lost, Err(DbError::ConnectionLostInFlight(_))), "{lost:?}");
    run(&connector, &handle, &format!("DROP TABLE {table}")).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL integration fixture"]
async fn pg_transaction_ends_with_its_lost_session() {
    with_query_session(Some("recovery"), async {
        let table = "recovery_lost_tx";
        let (connector, handle) = setup(table).await;
        run(&connector, &handle, "BEGIN").await;
        run(&connector, &handle, &format!("UPDATE {table} SET status = 'done'")).await;
        end_sessions_running("recovery_lost%_tx SET").await;

        let lost = connector.execute(&handle, "COMMIT", &[]).await;
        assert!(matches!(lost, Err(DbError::ConnectionLost(_))), "{lost:?}");
        assert_eq!(
            connector.session_transaction(&handle).await.unwrap(),
            SessionTransaction::NotOpen
        );
        assert_eq!(
            text(&connector, &handle, &format!("SELECT status FROM {table}")).await,
            "pending"
        );
        run(&connector, &handle, &format!("DROP TABLE {table}")).await;
    })
    .await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL integration fixture"]
async fn pg_script_lost_before_commit_keeps_nothing() {
    let table = "recovery_script";
    let (connector, handle) = setup(table).await;
    let statements = [
        format!("UPDATE {table} SET status = 'done'"),
        "SELECT pg_sleep(20)::text /* script_marker */".to_owned(),
    ];
    let (lost, ()) = tokio::join!(
        connector.execute_transaction(&handle, &statements, &[false, true]),
        end_sessions_running("script_mark%er")
    );
    let failure = lost.expect_err("lost script");
    assert_eq!(failure.outcome, TransactionFailureOutcome::RolledBack);
    assert!(
        matches!(failure.error, DbError::ConnectionLost(_)),
        "{:?}",
        failure.error
    );
    assert_eq!(
        text(&connector, &handle, &format!("SELECT status FROM {table}")).await,
        "pending"
    );
    run(&connector, &handle, &format!("DROP TABLE {table}")).await;
}
