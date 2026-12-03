use db_pro_core::domain::connection::{ConnectionConfig, DriverType};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::QueryParam;
use db_pro_core::ports::{
    DbConnector, ParameterizedTransactionStatement, TransactionFailureOutcome, TransactionStatementResult,
};
use db_pro_infrastructure::oracle::connector::OracleConnector;

fn config() -> (ConnectionConfig, String) {
    (
        ConnectionConfig {
            driver: DriverType::Oracle,
            host: std::env::var("DB_PRO_ORACLE_HOST").expect("DB_PRO_ORACLE_HOST"),
            port: std::env::var("DB_PRO_ORACLE_PORT")
                .expect("DB_PRO_ORACLE_PORT")
                .parse()
                .expect("DB_PRO_ORACLE_PORT must be a number"),
            database: std::env::var("DB_PRO_ORACLE_SERVICE").expect("DB_PRO_ORACLE_SERVICE"),
            username: std::env::var("DB_PRO_ORACLE_USER").expect("DB_PRO_ORACLE_USER"),
            ..ConnectionConfig::default()
        },
        std::env::var("DB_PRO_ORACLE_PASSWORD").expect("DB_PRO_ORACLE_PASSWORD"),
    )
}

fn statement(
    sql: String,
    params: Vec<QueryParam>,
    max_affected_rows: Option<u64>,
) -> ParameterizedTransactionStatement {
    ParameterizedTransactionStatement {
        sql,
        params,
        expect_affected_rows: true,
        max_affected_rows,
    }
}

async fn value(
    connector: &OracleConnector,
    handle: &db_pro_core::domain::connection::ConnectionHandle,
    table: &str,
    id: i64,
) -> String {
    let result = connector
        .query(
            handle,
            &format!("SELECT VALUE FROM {table} WHERE ID = :1"),
            &[QueryParam::Int64(id)],
        )
        .await
        .unwrap();
    match &result.rows[0].0[0] {
        db_pro_core::domain::query::CellValue::Text(value) => value.clone(),
        other => panic!("unexpected Oracle value: {other:?}"),
    }
}

#[tokio::test]
#[ignore = "requires a disposable live Oracle fixture; set DB_PRO_ORACLE_* and run with --ignored"]
async fn parameterized_table_edits_commit_and_rollback_conflicts() {
    let (config, password) = config();
    let connector = OracleConnector::new();
    let external = OracleConnector::new();
    let handle = connector.connect(&config, &password).await.unwrap();
    let external_handle = external.connect(&config, &password).await.unwrap();
    let suffix = &uuid::Uuid::new_v4().simple().to_string()[..10];
    let table = format!("DBPTX_{suffix}");

    connector
        .query(
            &handle,
            &format!("CREATE TABLE {table} (ID NUMBER PRIMARY KEY, VALUE VARCHAR2(40))"),
            &[],
        )
        .await
        .unwrap();
    for id in [7, 8] {
        connector
            .query(
                &handle,
                &format!("INSERT INTO {table} (ID, VALUE) VALUES (:1, :2)"),
                &[QueryParam::Int64(id), QueryParam::Text("original".into())],
            )
            .await
            .unwrap();
    }
    connector.query(&handle, "COMMIT", &[]).await.unwrap();

    let dialect = connector.dialect(&handle).unwrap();
    let value_column = dialect.quote_identifier("VALUE");
    let id_column = dialect.quote_identifier("ID");
    let original_predicate = dialect.update_value_matches(&value_column, ":3", "VARCHAR2");
    let optimistic_update =
        format!("UPDATE {table} SET {value_column} = :1 WHERE {id_column} = :2 AND {original_predicate}");

    external
        .query(
            &external_handle,
            &format!("UPDATE {table} SET VALUE = :1 WHERE ID = :2"),
            &[QueryParam::Text("external".into()), QueryParam::Int64(7)],
        )
        .await
        .unwrap();

    let conflict = connector
        .execute_parameterized_transaction(
            &handle,
            &[
                statement(
                    format!("UPDATE {table} SET VALUE = :1 WHERE ID = :2"),
                    vec![QueryParam::Text("must roll back".into()), QueryParam::Int64(8)],
                    Some(1),
                ),
                statement(
                    optimistic_update.clone(),
                    vec![
                        QueryParam::Text("stale edit".into()),
                        QueryParam::Int64(7),
                        QueryParam::Text("original".into()),
                    ],
                    Some(1),
                ),
            ],
        )
        .await
        .unwrap_err();
    assert!(matches!(conflict.error, DbError::Conflict(_)));
    assert_eq!(conflict.outcome, TransactionFailureOutcome::RolledBack);
    assert_eq!(value(&connector, &handle, &table, 7).await, "external");
    assert_eq!(value(&connector, &handle, &table, 8).await, "original");

    let statement_error = connector
        .execute_parameterized_transaction(
            &handle,
            &[
                statement(
                    format!("UPDATE {table} SET VALUE = :1 WHERE ID = :2"),
                    vec![QueryParam::Text("must also roll back".into()), QueryParam::Int64(8)],
                    Some(1),
                ),
                statement(
                    format!("UPDATE {table} SET MISSING_COLUMN = :1 WHERE ID = :2"),
                    vec![QueryParam::Text("invalid".into()), QueryParam::Int64(8)],
                    Some(1),
                ),
            ],
        )
        .await
        .unwrap_err();
    assert_eq!(statement_error.outcome, TransactionFailureOutcome::RolledBack);
    assert_eq!(statement_error.statement_index, 1);
    assert_eq!(value(&connector, &handle, &table, 8).await, "original");

    connector
        .execute_parameterized_transaction(
            &handle,
            &[statement(
                format!("INSERT INTO {table} (ID, VALUE) VALUES (:1, :2)"),
                vec![QueryParam::Int64(9), QueryParam::Text("inserted".into())],
                Some(1),
            )],
        )
        .await
        .unwrap();
    assert_eq!(value(&connector, &handle, &table, 9).await, "inserted");

    let results = connector
        .execute_parameterized_transaction(
            &handle,
            &[statement(
                optimistic_update,
                vec![
                    QueryParam::Text("committed".into()),
                    QueryParam::Int64(7),
                    QueryParam::Text("external".into()),
                ],
                Some(1),
            )],
        )
        .await
        .unwrap();
    assert!(matches!(
        results.as_slice(),
        [TransactionStatementResult::Affected { row_count: 1, .. }]
    ));
    assert_eq!(value(&external, &external_handle, &table, 7).await, "committed");

    connector
        .execute_parameterized_transaction(
            &handle,
            &[statement(
                format!("DELETE FROM {table} WHERE ID = :1"),
                vec![QueryParam::Int64(8)],
                Some(1),
            )],
        )
        .await
        .unwrap();
    assert!(
        connector
            .query(
                &handle,
                &format!("SELECT ID FROM {table} WHERE ID = :1"),
                &[QueryParam::Int64(8)]
            )
            .await
            .unwrap()
            .rows
            .is_empty()
    );

    connector
        .query(&handle, &format!("DROP TABLE {table} PURGE"), &[])
        .await
        .unwrap();
    connector.disconnect(&handle).await.unwrap();
    external.disconnect(&external_handle).await.unwrap();
}
