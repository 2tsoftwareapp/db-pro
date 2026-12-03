use db_pro_core::domain::connection::{ConnectionConfig, DriverType};
use db_pro_core::domain::query::{CellValue, QueryParam};
use db_pro_core::ports::DbConnector;
use db_pro_infrastructure::oracle::connector::OracleConnector;

#[tokio::test]
#[ignore = "requires a live Oracle fixture; set DB_PRO_ORACLE_* and run with --ignored"]
async fn connects_and_reads_a_bound_value_from_dual() {
    let config = ConnectionConfig {
        driver: DriverType::Oracle,
        host: std::env::var("DB_PRO_ORACLE_HOST").expect("DB_PRO_ORACLE_HOST"),
        port: std::env::var("DB_PRO_ORACLE_PORT")
            .expect("DB_PRO_ORACLE_PORT")
            .parse()
            .unwrap(),
        database: std::env::var("DB_PRO_ORACLE_SERVICE").expect("DB_PRO_ORACLE_SERVICE"),
        username: std::env::var("DB_PRO_ORACLE_USER").expect("DB_PRO_ORACLE_USER"),
        ..ConnectionConfig::default()
    };
    let password = std::env::var("DB_PRO_ORACLE_PASSWORD").expect("DB_PRO_ORACLE_PASSWORD");

    let connector = OracleConnector::new();
    connector.test_connection(&config, &password).await.unwrap();
    let handle = connector.connect(&config, &password).await.unwrap();
    let result = connector
        .query(&handle, "SELECT :1 AS VALUE FROM DUAL", &[QueryParam::Int64(42)])
        .await
        .unwrap();

    assert_eq!(result.columns.len(), 1);
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0].0[0], CellValue::Int64(42));

    let table = format!(
        "DBPRO_ORACLE_CHECK_{}",
        uuid::Uuid::new_v4().simple().to_string().to_uppercase()
    );
    connector
        .query(
            &handle,
            &format!("CREATE TABLE {table} (ID NUMBER PRIMARY KEY, VALUE VARCHAR2(40))"),
            &[],
        )
        .await
        .unwrap();
    connector
        .query(
            &handle,
            &format!("INSERT INTO {table} (ID, VALUE) VALUES (:1, :2)"),
            &[QueryParam::Int64(7), QueryParam::Text("oracle live".into())],
        )
        .await
        .unwrap();
    let result = connector
        .query(
            &handle,
            &format!("SELECT ID, VALUE FROM {table} WHERE ID = :1"),
            &[QueryParam::Int64(7)],
        )
        .await
        .unwrap();
    assert_eq!(result.rows.len(), 1);
    assert_eq!(
        result.rows[0].0,
        vec![CellValue::Int64(7), CellValue::Text("oracle live".into())]
    );
    let schema = connector.introspect(&handle).await.unwrap();
    assert!(
        schema.tables.iter().any(|entry| entry.name == table),
        "introspected table names: {:?}",
        schema
            .tables
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>()
    );
    assert!(schema
        .columns
        .iter()
        .any(|column| column.table_name == table && column.name == "ID" && column.is_primary_key));
    connector
        .query(&handle, &format!("DROP TABLE {table} PURGE"), &[])
        .await
        .unwrap();
    connector.disconnect(&handle).await.unwrap();
}
