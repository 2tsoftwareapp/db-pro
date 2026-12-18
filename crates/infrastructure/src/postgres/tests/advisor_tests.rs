use super::*;

#[test]
fn cleanup_preserves_independent_review_reasons() {
    let item = cleanup(&[
        CellValue::Text("public".into()),
        CellValue::Text("idx".into()),
        CellValue::Int64(2_000_000),
        CellValue::Bool(true),
        CellValue::Bool(true),
        CellValue::Bool(true),
    ])
    .unwrap();
    assert_eq!(item.reasons.len(), 3);
    assert!(item.drop_preview(false).is_err());
}

#[tokio::test]
async fn disposable_postgres_estimates_normalized_predicates() -> Result<(), DbError> {
    let Ok(socket) = std::env::var("DB_PRO_ADVISOR_TEST_SOCKET") else {
        return Ok(());
    };
    let options = sqlx::postgres::PgConnectOptions::new()
        .socket(socket)
        .username("advisor")
        .database("postgres");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_with(options)
        .await
        .map_err(from_sqlx)?;
    let plan = ADVISOR
        .scope(None, explain(&pool, "SELECT * FROM orders WHERE customer=$1"))
        .await?;
    assert!(postgres_plan(&plan)?.cost.is_some());
    let (_, keys): (String, String) = sqlx::query_as(COVERAGE)
        .bind("orders")
        .bind("[\"customer\"]")
        .bind(None::<String>)
        .fetch_one(&pool)
        .await
        .map_err(from_sqlx)?;
    assert!(keys.contains("customer"));
    let indexes = sqlx::query(CLEANUP).fetch_all(&pool).await.map_err(from_sqlx)?;
    assert!(indexes.len() >= 2);
    pool.close().await;
    Ok(())
}
