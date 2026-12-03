//! Live regression cases from the 2026-11-26 feature-cluster review.
//! Use only a disposable PostgreSQL cluster via DB_PRO_REVIEW_PG_PORT.
use db_pro_core::application::query_service::{QueryService, StatementResultKind};
use db_pro_core::application::registry::ConnectionRegistry;
use db_pro_core::domain::connection::{Connection, ConnectionConfig, DriverType, SslMode};
use db_pro_core::domain::query::{CellValue, QueryParam};
use db_pro_core::ports::{ConnectionRepository, DbConnector, QueryHistoryRepository};
use db_pro_infrastructure::meta::store::SQLiteMetaStore;
use db_pro_infrastructure::postgres::connector::PostgresConnector;
use db_pro_infrastructure::sqlite::connector::SQLiteConnector;
use std::sync::Arc;

fn pg_config() -> ConnectionConfig {
    ConnectionConfig {
        name: "review-regressions".into(),
        driver: DriverType::Postgres,
        host: "127.0.0.1".into(),
        port: std::env::var("DB_PRO_REVIEW_PG_PORT")
            .expect("disposable fixture port")
            .parse()
            .unwrap(),
        username: "reviewer".into(),
        database: "postgres".into(),
        ssl_mode: SslMode::Disable,
        ..Default::default()
    }
}

async fn service(
    config: ConnectionConfig,
    connector: Box<dyn DbConnector>,
) -> (QueryService, Connection, SQLiteMetaStore) {
    let handle = connector.connect(&config, "").await.unwrap();
    let connection = Connection::new(config);
    let store = SQLiteMetaStore::new(":memory:").await.unwrap();
    ConnectionRepository::save(&store, &connection).await.unwrap();
    let registry = Arc::new(ConnectionRegistry::new());
    registry.register(connection.id, handle);
    let service = QueryService::new(
        connector,
        Box::new(store.clone()),
        Box::new(store.clone()),
        Box::new(store.clone()),
        registry,
        Box::new(store.clone()),
    );
    (service, connection, store)
}

async fn assert_run_all(config: ConnectionConfig, connector: Box<dyn DbConnector>) {
    let (service, connection, _) = service(config, connector).await;
    for sql in [
        "select 1; SeLeCt 2",
        "with t(n) as (select 1) select n from t; select 2",
    ] {
        let result = service.execute_multi(&connection.id, sql, None, None).await.unwrap();
        assert!(result.error.is_none(), "{sql}: {:?}", result.error);
        assert_eq!(result.result_kinds, vec![StatementResultKind::ResultSet; 2]);
        assert_eq!(result.results[0].rows[0].0, vec![CellValue::Int64(1)]);
        assert_eq!(result.results[1].rows[0].0, vec![CellValue::Int64(2)]);
    }
}

#[tokio::test]
async fn review_r1_sqlite_run_all_returns_lowercase_result_sets() {
    assert_run_all(
        ConnectionConfig {
            driver: DriverType::SQLite,
            database: ":memory:".into(),
            ..Default::default()
        },
        Box::new(SQLiteConnector::new()),
    )
    .await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via DB_PRO_REVIEW_PG_PORT"]
async fn review_r1_pg_run_all_returns_lowercase_result_sets() {
    assert_run_all(pg_config(), Box::new(PostgresConnector::new())).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via DB_PRO_REVIEW_PG_PORT"]
async fn review_r3_arrays_preserve_binary_bytes_without_failing_the_row() {
    let connector = PostgresConnector::new();
    let handle = connector.connect(&pg_config(), "").await.unwrap();
    for expression in [
        "ARRAY[1,2]",
        "ARRAY[-1]",
        "ARRAY[]::text[]",
        "ARRAY[['a','b'],['c','d']]",
        "'[0:1]={a,b}'::text[]",
    ] {
        let sql = format!("SELECT {expression} AS array_value, array_send({expression}) AS wire, 7 AS readable");
        let result = connector.query(&handle, &sql, &[]).await.unwrap();
        assert!(
            matches!(&result.rows[0].0[0], CellValue::Bytes(_)),
            "{expression}: {:?}",
            result.rows
        );
        assert_eq!(result.rows[0].0[0], result.rows[0].0[1], "byte-exact {expression}");
        assert_eq!(result.rows[0].0[2], CellValue::Int64(7));
    }
    connector.disconnect(&handle).await.unwrap();
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via DB_PRO_REVIEW_PG_PORT"]
async fn review_r4_json_parameters_use_the_matching_wire_encoder() {
    let connector = PostgresConnector::new();
    let handle = connector.connect(&pg_config(), "").await.unwrap();
    for cast in ["json", "jsonb"] {
        let sql = format!("SELECT ($1::{cast} ->> 'key')::integer");
        let result = connector
            .query(&handle, &sql, &[QueryParam::Json(serde_json::json!({"key": 42}))])
            .await
            .unwrap();
        assert_eq!(result.rows[0].0[0], CellValue::Int64(42));
    }
    connector.disconnect(&handle).await.unwrap();
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via DB_PRO_REVIEW_PG_PORT"]
async fn review_r5_readonly_survives_default_changes_on_the_same_backend() {
    let connector = PostgresConnector::new();
    let config = pg_config();
    let writable = connector.connect(&config, "").await.unwrap();
    connector
        .execute(&writable, "CREATE TABLE review_readonly (id integer)", &[])
        .await
        .unwrap();
    connector.execute(&writable, "CREATE FUNCTION review_readonly_writer() RETURNS integer LANGUAGE plpgsql AS $$ BEGIN INSERT INTO review_readonly VALUES (1); RETURN 1; END $$", &[]).await.unwrap();
    let readonly = connector
        .connect(
            &ConnectionConfig {
                readonly: true,
                ..config
            },
            "",
        )
        .await
        .unwrap();
    // Occupy the other four slots so successive queries reuse one backend, without sleeps.
    let pool = connector.get_pool(&readonly).await.unwrap();
    let mut held = Vec::new();
    for _ in 0..4 {
        held.push(pool.acquire().await.unwrap());
    }
    connector
        .query(
            &readonly,
            "SELECT set_config('default_transaction_read_only','off',false)",
            &[],
        )
        .await
        .unwrap();
    assert!(
        connector
            .query(&readonly, "SELECT review_readonly_writer()", &[])
            .await
            .is_err(),
        "readonly query must reject the hidden INSERT"
    );
    let rows = connector
        .query(&readonly, "SELECT count(*) FROM review_readonly", &[])
        .await
        .unwrap();
    assert_eq!(rows.rows[0].0[0], CellValue::Int64(0));
    assert_eq!(
        connector.query(&readonly, "SELECT 1", &[]).await.unwrap().rows[0].0[0],
        CellValue::Int64(1)
    );
    drop(held);
    connector.disconnect(&readonly).await.unwrap();
    connector
        .execute(&writable, "DROP FUNCTION review_readonly_writer()", &[])
        .await
        .unwrap();
    connector
        .execute(&writable, "DROP TABLE review_readonly", &[])
        .await
        .unwrap();
    connector.disconnect(&writable).await.unwrap();
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via DB_PRO_REVIEW_PG_PORT"]
async fn review_r6_history_persists_only_redacted_credentials() {
    let (service, connection, store) = service(pg_config(), Box::new(PostgresConnector::new())).await;
    service
        .execute(&connection.id, "CREATE ROLE review_history_redaction", &[], None, None)
        .await
        .unwrap();
    for literal in ["E'fake_escape'", "$$fake_dollar$$", "$Tag$fake $tag$ secret$Tag$"] {
        let sql = format!("ALTER ROLE review_history_redaction PASSWORD {literal}");
        service.execute(&connection.id, &sql, &[], None, None).await.unwrap();
    }
    let history = QueryHistoryRepository::list(&store, &connection.id, 10).await.unwrap();
    let changes: Vec<_> = history.iter().filter(|row| row.sql.contains("PASSWORD")).collect();
    assert_eq!(changes.len(), 3);
    for row in changes {
        assert_eq!(row.status, db_pro_core::domain::history::QueryHistoryStatus::Success);
        assert!(!row.sql.contains("fake"), "credential leaked: {}", row.sql);
        assert!(row.sql.contains("***"));
    }
    service
        .execute(&connection.id, "DROP ROLE review_history_redaction", &[], None, None)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via DB_PRO_REVIEW_PG_PORT"]
async fn review_r5_readonly_queries_keep_the_callers_transaction_open() {
    use db_pro_core::application::with_query_session;
    let connector = PostgresConnector::new();
    let handle = connector
        .connect(
            &ConnectionConfig {
                readonly: true,
                ..pg_config()
            },
            "",
        )
        .await
        .unwrap();
    with_query_session(Some("review-readonly-tab"), async {
        connector.execute(&handle, "BEGIN", &[]).await.unwrap();
        let first = connector.query(&handle, "SELECT txid_current()", &[]).await.unwrap();
        let second = connector.query(&handle, "SELECT txid_current()", &[]).await.unwrap();
        assert_eq!(
            first.rows[0].0, second.rows[0].0,
            "a readonly read must not roll back the caller's transaction"
        );
        connector.execute(&handle, "ROLLBACK", &[]).await.unwrap();
    })
    .await;
    connector.disconnect(&handle).await.unwrap();
}
