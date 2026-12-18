use super::*;
use crate::sqlite::connector::SQLiteConnector;
use db_pro_core::domain::connection::ConnectionConfig;

#[tokio::test]
async fn unindexed_filter_switches_from_scan_to_search() -> Result<(), DbError> {
    let connector = SQLiteConnector::new();
    let config = ConnectionConfig {
        driver: DriverType::SQLite,
        database: ":memory:".into(),
        ..Default::default()
    };
    let handle = connector.connect(&config, "").await?;
    connector
        .execute(
            &handle,
            "CREATE TABLE orders(id INTEGER PRIMARY KEY, customer INTEGER)",
            &[],
        )
        .await?;
    connector
        .execute(
            &handle,
            "WITH RECURSIVE ids(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM ids WHERE n<1000)
        INSERT INTO orders SELECT n, n%100 FROM ids",
            &[],
        )
        .await?;
    let sql = "SELECT * FROM orders WHERE customer=42";
    let before = analyze(&connector, &handle, sql).await?;
    assert!(before.findings.iter().any(|s| s.contains("SCAN orders")));
    assert_eq!(before.recommendations.len(), 1);
    let aliased = analyze(&connector, &handle, "SELECT * FROM orders o WHERE o.customer=5").await?;
    assert_eq!(aliased.recommendations, before.recommendations);
    let ddl = &before.recommendations[0].ddl;
    assert!(ddl.contains(r#"ON "orders" ("customer")"#));
    connector.execute(&handle, ddl, &[]).await?;
    connector.execute(&handle, "ANALYZE", &[]).await?;
    let after = analyze(&connector, &handle, sql).await?;
    assert!(after.findings.iter().any(|s| s.contains("SEARCH orders")));
    assert!(after
        .findings
        .iter()
        .any(|s| s.contains("sqlite_stat1") && s.contains("1000")));
    assert!(after.recommendations.is_empty());
    assert!(analyze(&connector, &handle, "SELECT * FROM orders; DROP TABLE orders")
        .await
        .is_err());
    connector.disconnect(&handle).await
}
