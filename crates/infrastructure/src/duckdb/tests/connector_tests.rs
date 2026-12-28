use super::*;
use db_pro_core::domain::connection::{ConnectionConfig, DriverType};
use db_pro_core::domain::query::QueryParam;

fn memory_config() -> ConnectionConfig {
    ConnectionConfig {
        driver: DriverType::DuckDb,
        database: ":memory:".to_owned(),
        ..ConnectionConfig::default()
    }
}

#[tokio::test]
async fn connect_runs_a_query_and_disconnects_cleanly() {
    let connector = DuckDbConnector::new();
    let handle = connector.connect(&memory_config(), "").await.expect("connect");

    let result = connector
        .query(&handle, "SELECT 1 AS n, 'hi' AS s", &[])
        .await
        .expect("query");
    assert_eq!(result.row_count, 1);
    assert_eq!(result.columns.len(), 2);
    assert_eq!(result.rows[0].0[0], CellValue::Int64(1));
    assert_eq!(result.rows[0].0[1], CellValue::Text("hi".to_owned()));

    connector.disconnect(&handle).await.expect("disconnect");
    let error = connector
        .query(&handle, "SELECT 1", &[])
        .await
        .expect_err("handle is gone");
    assert!(matches!(error, DbError::ConnectionFailed(_)));
}

#[tokio::test]
async fn test_connection_never_leaves_a_handle_behind() {
    let connector = DuckDbConnector::new();
    connector
        .test_connection(&memory_config(), "")
        .await
        .expect("ping succeeds");
}

#[tokio::test]
async fn test_connection_rejects_an_empty_database() {
    let connector = DuckDbConnector::new();
    let mut config = memory_config();
    config.database = "  ".to_owned();
    let error = connector
        .test_connection(&config, "")
        .await
        .expect_err("empty path rejected");
    assert!(matches!(error, DbError::ConnectionFailed(_)));
}

#[tokio::test]
async fn execute_bound_params_round_trips_through_query() {
    let connector = DuckDbConnector::new();
    let handle = connector.connect(&memory_config(), "").await.expect("connect");

    connector
        .execute(&handle, "CREATE TABLE widgets (id BIGINT, name TEXT)", &[])
        .await
        .expect("create table");
    let affected = connector
        .execute(
            &handle,
            "INSERT INTO widgets VALUES (?, ?)",
            &[QueryParam::Int64(1), QueryParam::Text("gizmo".to_owned())],
        )
        .await
        .expect("insert");
    assert_eq!(affected, 1);

    let result = connector
        .query(
            &handle,
            "SELECT id, name FROM widgets WHERE id = ?",
            &[QueryParam::Int64(1)],
        )
        .await
        .expect("select");
    assert_eq!(result.row_count, 1);
    assert_eq!(result.rows[0].0[0], CellValue::Int64(1));
    assert_eq!(result.rows[0].0[1], CellValue::Text("gizmo".to_owned()));
}

#[tokio::test]
async fn execute_batch_rolls_back_atomically_on_a_later_failure() {
    let connector = DuckDbConnector::new();
    let handle = connector.connect(&memory_config(), "").await.expect("connect");
    connector
        .execute(&handle, "CREATE TABLE widgets (id BIGINT PRIMARY KEY)", &[])
        .await
        .expect("create table");

    let statements = vec![
        "INSERT INTO widgets VALUES (1)".to_owned(),
        "INSERT INTO widgets VALUES (1)".to_owned(), // duplicate PK fails
    ];
    connector
        .execute_batch(&handle, &statements)
        .await
        .expect_err("second statement violates the primary key");

    let result = connector
        .query(&handle, "SELECT COUNT(*) FROM widgets", &[])
        .await
        .expect("count");
    assert_eq!(
        result.rows[0].0[0],
        CellValue::Int64(0),
        "the whole batch must be rolled back"
    );
}

#[tokio::test]
async fn execute_transaction_mixes_reads_and_writes_and_commits() {
    let connector = DuckDbConnector::new();
    let handle = connector.connect(&memory_config(), "").await.expect("connect");
    connector
        .execute(&handle, "CREATE TABLE widgets (id BIGINT)", &[])
        .await
        .expect("create table");

    let statements = vec![
        "INSERT INTO widgets VALUES (1)".to_owned(),
        "SELECT COUNT(*) FROM widgets".to_owned(),
    ];
    let results = connector
        .execute_transaction(&handle, &statements, &[false, true])
        .await
        .expect("transaction succeeds");

    assert_eq!(results.len(), 2);
    match &results[1] {
        TransactionStatementResult::Query(result) => {
            assert_eq!(result.rows[0].0[0], CellValue::Int64(1));
        }
        other => panic!("expected a query result, got {other:?}"),
    }
}

#[tokio::test]
async fn introspect_reports_tables_columns_and_primary_keys() {
    let connector = DuckDbConnector::new();
    let handle = connector.connect(&memory_config(), "").await.expect("connect");
    connector
        .execute(
            &handle,
            "CREATE TABLE widgets (id BIGINT PRIMARY KEY, name TEXT NOT NULL)",
            &[],
        )
        .await
        .expect("create table");

    let introspected = connector.introspect(&handle).await.expect("introspect");
    assert!(introspected.tables.iter().any(|t| t.name == "widgets"));
    let columns: Vec<_> = introspected
        .columns
        .iter()
        .filter(|c| c.name == "id" || c.name == "name")
        .collect();
    assert_eq!(columns.len(), 2);
    assert!(columns.iter().all(|c| c.table_name == "widgets" && c.schema == "main"));
    assert!(introspected
        .primary_keys
        .iter()
        .any(|pk| pk.table_name == "widgets" && pk.columns == ["id"]));
}

#[tokio::test]
async fn explain_returns_a_plan_without_running_the_query() {
    let connector = DuckDbConnector::new();
    let handle = connector.connect(&memory_config(), "").await.expect("connect");
    connector
        .execute(&handle, "CREATE TABLE widgets (id BIGINT)", &[])
        .await
        .expect("create table");

    let plan = connector
        .explain(&handle, "SELECT * FROM widgets", &[], false)
        .await
        .expect("explain");
    let lines = plan["plan"].as_array().expect("plan array");
    assert!(!lines.is_empty());

    let count = connector
        .query(&handle, "SELECT COUNT(*) FROM widgets", &[])
        .await
        .expect("count");
    assert_eq!(
        count.rows[0].0[0],
        CellValue::Int64(0),
        "EXPLAIN must not have run the query"
    );
}

#[tokio::test]
async fn cancel_interrupts_a_long_running_query_on_another_task() {
    let connector = std::sync::Arc::new(DuckDbConnector::new());
    let handle = connector.connect(&memory_config(), "").await.expect("connect");

    let running = std::sync::Arc::clone(&connector);
    let running_handle = handle;
    let task = tokio::spawn(async move {
        running
            .query(
                &running_handle,
                "SELECT count(*) FROM range(100000000) t1, range(100) t2",
                &[],
            )
            .await
    });

    // An interrupt that arrives before DuckDB starts the statement is dropped, and
    // a loaded runner can take any time to start it, so keep asking until it ends.
    while !task.is_finished() {
        connector.cancel(&handle).await.expect("cancel");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }

    let outcome = task.await.expect("join");
    assert!(outcome.is_err(), "the interrupted query must fail, not succeed");

    // The same connection must still be usable after an interrupted query.
    let result = connector
        .query(&handle, "SELECT 1", &[])
        .await
        .expect("connection survives an interrupt");
    assert_eq!(result.rows[0].0[0], CellValue::Int64(1));
}

#[tokio::test]
async fn temporal_columns_carry_their_type_and_readable_text() {
    let connector = DuckDbConnector::new();
    let handle = connector.connect(&memory_config(), "").await.expect("connect");

    let result = connector
        .query(
            &handle,
            "SELECT DATE '2024-01-01' AS d, TIMESTAMP '2024-01-01 12:30:00' AS ts, \
             TIMESTAMPTZ '2024-01-01 12:30:00+00' AS tz, TIME '01:02:03' AS t, \
             INTERVAL '2 days' AS i, 1.50::DECIMAL(10,2) AS n",
            &[],
        )
        .await
        .expect("query");

    let types: Vec<&str> = result.columns.iter().map(|column| column.data_type.as_str()).collect();
    assert_eq!(
        types,
        ["DATE", "TIMESTAMP", "TIMESTAMPTZ", "TIME", "INTERVAL", "DECIMAL(10,2)"]
    );
    assert_eq!(
        result.rows[0].0[..5],
        [
            CellValue::Date("2024-01-01".into()),
            CellValue::Timestamp("2024-01-01 12:30:00".into()),
            CellValue::Timestamp("2024-01-01 12:30:00+00".into()),
            CellValue::Time("01:02:03".into()),
            CellValue::Interval("2 days".into()),
        ]
    );
}

#[tokio::test]
async fn a_failed_transaction_reports_the_statement_and_keeps_earlier_results() {
    let connector = DuckDbConnector::new();
    let handle = connector.connect(&memory_config(), "").await.expect("connect");
    connector
        .execute(&handle, "CREATE TABLE t (id INTEGER PRIMARY KEY)", &[])
        .await
        .expect("create");

    let statements = vec![
        "INSERT INTO t VALUES (1)".to_owned(),
        "INSERT INTO missing VALUES (1)".to_owned(),
    ];
    let failure = connector
        .execute_transaction(&handle, &statements, &[false, false])
        .await
        .expect_err("second statement fails");

    assert_eq!(failure.phase, TransactionFailurePhase::Statement);
    assert_eq!(failure.statement_index, 1);
    assert_eq!(failure.outcome, TransactionFailureOutcome::RolledBack);
    assert_eq!(failure.results.len(), 1);
    let count = connector
        .query(&handle, "SELECT count(*) FROM t", &[])
        .await
        .expect("count");
    assert_eq!(count.rows[0].0[0], CellValue::Int64(0));
}

#[tokio::test]
async fn nested_and_precise_timestamp_columns_use_duckdb_type_names() {
    let connector = DuckDbConnector::new();
    let handle = connector.connect(&memory_config(), "").await.expect("connect");

    let result = connector
        .query(
            &handle,
            "SELECT [1, 2] AS l, {'a': 1, 'b': 'x'} AS s, MAP {'k': 1} AS m, \
             TIMESTAMP_S '2024-01-01 00:00:00' AS ts",
            &[],
        )
        .await
        .expect("query");

    let types: Vec<&str> = result.columns.iter().map(|column| column.data_type.as_str()).collect();
    assert_eq!(
        types,
        [
            "INTEGER[]",
            "STRUCT(a INTEGER, b VARCHAR)",
            "MAP(VARCHAR, INTEGER)",
            "TIMESTAMP_S"
        ]
    );
}

#[test]
fn a_failed_commit_is_reported_as_rolled_back() {
    let first = Connection::open_in_memory().expect("open");
    first
        .execute_batch("CREATE TABLE t (id INTEGER PRIMARY KEY)")
        .expect("create");
    let second = first.try_clone().expect("clone");
    first
        .execute_batch("BEGIN TRANSACTION; INSERT INTO t VALUES (1)")
        .expect("insert in the open transaction");
    second
        .execute_batch("INSERT INTO t VALUES (1)")
        .expect("concurrent insert");

    first.execute_batch("COMMIT").expect_err("duplicate key at commit");

    assert_eq!(commit_failure_outcome(&first), TransactionFailureOutcome::RolledBack);
}
