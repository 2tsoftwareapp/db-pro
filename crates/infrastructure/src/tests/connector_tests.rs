//! Tests for `../connector.rs` (moved out of the source file).
use super::CompositeConnector;
use db_pro_core::application::sql_builder::{build_select, FilterOp, SortClause, SortDir, TableFilter};
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionHandle, DriverType};
use db_pro_core::domain::query::CellValue;
use db_pro_core::ports::{DbConnector, SqlDialect};

fn dialect_for(driver: DriverType) -> Box<dyn SqlDialect> {
    let handle = ConnectionHandle(0);
    match driver {
        DriverType::Postgres => super::PostgresConnector::new().dialect(&handle).unwrap(),
        DriverType::SQLite => super::SQLiteConnector::new().dialect(&handle).unwrap(),
        DriverType::Mysql => super::MySqlConnector::new().dialect(&handle).unwrap(),
        DriverType::SqlServer => super::SqlServerConnector::new().dialect(&handle).unwrap(),
        DriverType::Oracle => super::OracleConnector::new().dialect(&handle).unwrap(),
        DriverType::DuckDb => super::DuckDbConnector::new().dialect(&handle).unwrap(),
        DriverType::MongoDb => panic!("MongoDB has no SQL dialect"),
    }
}

#[tokio::test]
async fn composite_uses_the_connected_providers_dialect() {
    let connector = CompositeConnector::new();
    let config = ConnectionConfig {
        driver: DriverType::SQLite,
        database: ":memory:".into(),
        ..ConnectionConfig::default()
    };
    let handle = connector.connect(&config, "").await.unwrap();
    let dialect = connector.dialect(&handle).unwrap();
    assert_eq!(
        dialect.update_value_matches("\"payload\"", "?", "JSON"),
        "json(\"payload\") = json(?)"
    );
    connector.disconnect(&handle).await.unwrap();
}

fn like_name() -> Vec<TableFilter> {
    vec![TableFilter {
        column: "name".into(),
        op: FilterOp::Like,
        value: CellValue::Text("%ada%".into()),
    }]
}

/// Contains, starts-with, and ends-with all become `FilterOp::Like` before this builder.
#[test]
fn like_filter_uses_the_connection_dialect() {
    let filters = like_name();
    let (mysql, _) = build_select(
        dialect_for(DriverType::Mysql).as_ref(),
        "app",
        "users",
        &filters,
        &[],
        10,
        0,
    )
    .expect("mysql select");
    assert!(mysql.contains("CAST(`name` AS CHAR) LIKE ?"), "{mysql}");
    assert!(!mysql.contains("AS TEXT"), "{mysql}");

    let sorts = vec![SortClause {
        column: "id".into(),
        direction: SortDir::Asc,
    }];
    let (server, _) = build_select(
        dialect_for(DriverType::SqlServer).as_ref(),
        "dbo",
        "users",
        &filters,
        &sorts,
        10,
        0,
    )
    .expect("sql server select");
    assert!(server.contains("CAST([name] AS NVARCHAR(MAX)) LIKE @p1"), "{server}");
    assert!(!server.contains("AS TEXT"), "{server}");

    let (postgres, _) = build_select(
        dialect_for(DriverType::Postgres).as_ref(),
        "public",
        "users",
        &filters,
        &[],
        10,
        0,
    )
    .expect("postgres select");
    assert!(postgres.contains(r#"CAST("name" AS TEXT) LIKE $1"#), "{postgres}");

    let (sqlite, _) = build_select(
        dialect_for(DriverType::SQLite).as_ref(),
        "main",
        "users",
        &filters,
        &[],
        10,
        0,
    )
    .expect("sqlite select");
    assert!(sqlite.contains(r#"CAST("name" AS TEXT) LIKE ?"#), "{sqlite}");
}
