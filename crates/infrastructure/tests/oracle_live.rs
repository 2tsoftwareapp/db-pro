use db_pro_core::domain::connection::{ConnectionConfig, DriverType};
use db_pro_core::domain::query::{CellValue, QueryParam};
use db_pro_core::domain::schema::IndexOrigin;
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
    let suffix = table.trim_start_matches("DBPRO_ORACLE_CHECK_");
    let unique_constraint = format!("DBPRO_UQ_{suffix}");
    let check_constraint = format!("DBPRO_CK_{suffix}");
    let user_index = format!("DBPRO_IX_{suffix}");
    let paging_table = format!("DBPRO_PAGE_{suffix}");
    connector
        .query(
            &handle,
            &format!(
                "CREATE TABLE {table} (ID NUMBER PRIMARY KEY, VALUE VARCHAR2(40), EXTRA VARCHAR2(40), \
                 CONSTRAINT {unique_constraint} UNIQUE (VALUE), CONSTRAINT {check_constraint} CHECK (ID > 0))"
            ),
            &[],
        )
        .await
        .unwrap();
    let paging_columns = (1..=150)
        .map(|column| format!("C{column} NUMBER"))
        .collect::<Vec<_>>()
        .join(", ");
    connector
        .query(&handle, &format!("CREATE TABLE {paging_table} ({paging_columns})"), &[])
        .await
        .unwrap();
    connector
        .query(
            &handle,
            &format!("CREATE INDEX {user_index} ON {table} (EXTRA, VALUE)"),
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
    let page_boundary_rows = connector
        .query(
            &handle,
            "SELECT 7 AS REPEATED_VALUE, LEVEL AS ROW_NUM FROM DUAL CONNECT BY LEVEL <= 250",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(page_boundary_rows.rows.len(), 250);
    assert_eq!(page_boundary_rows.rows[99].0[0], CellValue::Int64(7));
    assert_eq!(page_boundary_rows.rows[100].0[0], CellValue::Int64(7));
    assert_eq!(page_boundary_rows.rows[249].0[1], CellValue::Int64(250));
    let schema = connector.introspect(&handle).await.unwrap();
    let catalog_row = connector
        .query(
            &handle,
            "SELECT OWNER FROM ALL_TABLES WHERE TABLE_NAME = :1",
            &[QueryParam::Text(table.clone())],
        )
        .await
        .unwrap();
    assert_eq!(catalog_row.rows.len(), 1, "Oracle catalog should expose the test table");
    assert!(
        schema.tables.iter().any(|entry| entry.name == table),
        "Oracle introspection returned {} tables; final names: {:?}",
        schema.tables.len(),
        schema
            .tables
            .iter()
            .rev()
            .take(10)
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>()
    );
    assert!(
        schema
            .columns
            .iter()
            .any(|column| column.table_name == table && column.name == "ID" && column.is_primary_key)
    );
    assert!(
        schema
            .columns
            .iter()
            .any(|column| column.table_name == paging_table && column.name == "C150")
    );
    let unique_constraint_index = schema
        .indexes
        .iter()
        .find(|index| index.name == unique_constraint)
        .expect("unique constraint backing index should be introspected");
    assert_eq!(unique_constraint_index.columns, vec!["VALUE"]);
    assert!(unique_constraint_index.unique);
    assert_eq!(unique_constraint_index.origin, IndexOrigin::UniqueConstraint);
    let user_index = schema
        .indexes
        .iter()
        .find(|index| index.name == user_index)
        .expect("user-created index should be introspected");
    assert_eq!(user_index.columns, vec!["EXTRA", "VALUE"]);
    assert!(
        schema
            .check_constraints
            .iter()
            .any(|constraint| constraint.name == check_constraint && constraint.definition.contains("> 0"))
    );
    assert!(
        schema
            .indexes
            .iter()
            .all(|index| !(index.table_name == table && index.primary)),
        "primary key indexes must not be repeated"
    );
    let table_indexes: Vec<_> = schema
        .indexes
        .iter()
        .filter(|index| index.table_name == table)
        .collect();
    assert_eq!(
        table_indexes.len(),
        2,
        "only user and unique-constraint indexes should be returned"
    );
    connector
        .query(&handle, &format!("DROP TABLE {table} PURGE"), &[])
        .await
        .unwrap();
    connector
        .query(&handle, &format!("DROP TABLE {paging_table} PURGE"), &[])
        .await
        .unwrap();
    connector.disconnect(&handle).await.unwrap();
}
