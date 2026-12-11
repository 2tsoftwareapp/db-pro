use db_pro_core::application::sql_builder::build_update_with_original;
use db_pro_core::domain::connection::{ConnectionConfig, DriverType, SslMode};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{CellValue, QueryParam};
use db_pro_core::ports::{
    DbConnector, ParameterizedTransactionStatement, TransactionFailureOutcome, TransactionFailurePhase,
};
use db_pro_infrastructure::sqlite::connector::SQLiteConnector;

#[tokio::test]
async fn staged_update_conflicts_after_an_external_same_field_change() {
    let connector = SQLiteConnector::new();
    let config = ConnectionConfig {
        name: "table-edit-concurrency".into(),
        host: String::new(),
        port: 0,
        database: ":memory:".into(),
        username: String::new(),
        driver: DriverType::SQLite,
        ssl_mode: SslMode::Disable,
        ssh_tunnel: None,
        ssh_profile_id: None,
        ssl_root_cert_path: None,
        ssl_client_cert_path: None,
        ssl_client_key_path: None,
        query_timeout_ms: 10_000,
        max_rows: 100,
        color: None,
        tags: Vec::new(),
        group: None,
        favorite: false,
        environment: Default::default(),
        readonly: false,
        create_if_missing: false,
        mongo: None,
    };
    let handle = connector.connect(&config, "").await.expect("connect");
    connector
        .execute(
            &handle,
            "CREATE TABLE edit_probe (id INTEGER PRIMARY KEY, name TEXT, payload JSON)",
            &[],
        )
        .await
        .expect("create table");
    connector
        .execute(
            &handle,
            "INSERT INTO edit_probe (id, name, payload) VALUES (?, ?, ?)",
            &[
                QueryParam::Int64(1),
                QueryParam::Text("before".into()),
                QueryParam::Text("{ \"a\" : 1 }".into()),
            ],
        )
        .await
        .expect("seed row");

    let dialect = connector.dialect(&handle).expect("dialect");
    let (sql, params) = build_update_with_original(
        dialect.as_ref(),
        "main",
        "edit_probe",
        &["name".into()],
        &[CellValue::Text("staged".into())],
        &[CellValue::Text("before".into())],
        &["text".into()],
        &["id".into()],
        &[CellValue::Int64(1)],
    )
    .expect("build optimistic update");
    connector
        .execute(
            &handle,
            "UPDATE edit_probe SET name = ? WHERE id = ?",
            &[QueryParam::Text("external".into()), QueryParam::Int64(1)],
        )
        .await
        .expect("simulate external update");

    let failure = connector
        .execute_parameterized_transaction(
            &handle,
            &[ParameterizedTransactionStatement {
                sql,
                params,
                expect_affected_rows: true,
                max_affected_rows: Some(1),
            }],
        )
        .await
        .expect_err("stale staged update must conflict");
    assert_eq!(failure.phase, TransactionFailurePhase::Statement);
    assert_eq!(failure.outcome, TransactionFailureOutcome::RolledBack);
    assert!(matches!(failure.error, DbError::Conflict(_)));

    let result = connector
        .query(
            &handle,
            "SELECT name FROM edit_probe WHERE id = ?",
            &[QueryParam::Int64(1)],
        )
        .await
        .expect("read preserved external update");
    assert!(matches!(&result.rows[0].0[0], CellValue::Text(value) if value == "external"));

    let (json_sql, json_params) = build_update_with_original(
        dialect.as_ref(),
        "main",
        "edit_probe",
        &["payload".into()],
        &[CellValue::Text(r#"{"a":2}"#.into())],
        &[CellValue::Text(r#"{"a":1}"#.into())],
        &["JSON".into()],
        &["id".into()],
        &[CellValue::Int64(1)],
    )
    .expect("build JSON optimistic update");
    connector
        .execute_parameterized_transaction(
            &handle,
            &[ParameterizedTransactionStatement {
                sql: json_sql,
                params: json_params,
                expect_affected_rows: true,
                max_affected_rows: Some(1),
            }],
        )
        .await
        .expect("JSON update must compare semantic values");
    let result = connector
        .query(
            &handle,
            "SELECT payload FROM edit_probe WHERE id = ?",
            &[QueryParam::Int64(1)],
        )
        .await
        .expect("read JSON update");
    assert!(matches!(&result.rows[0].0[0], CellValue::Text(value) if value == r#"{"a":2}"#));
    connector.disconnect(&handle).await.expect("disconnect");
}
