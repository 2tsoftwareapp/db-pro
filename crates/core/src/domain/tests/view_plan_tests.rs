use super::*;

#[test]
fn postgres_plain_view_uses_create_or_replace() {
    let sql = plan_view_definition(ViewDefinitionPlanRequest {
        schema: "public",
        name: "order_summary",
        select_sql: "SELECT 1",
        materialized: false,
        driver: "postgresql",
    })
    .expect("preview");

    assert_eq!(sql, "CREATE OR REPLACE VIEW \"public\".\"order_summary\" AS\nSELECT 1;");
}

#[test]
fn sqlite_plain_view_drops_and_recreates() {
    let sql = plan_view_definition(ViewDefinitionPlanRequest {
        schema: "main",
        name: "order_summary",
        select_sql: "SELECT 1",
        materialized: false,
        driver: "sqlite",
    })
    .expect("preview");

    assert_eq!(
        sql,
        "DROP VIEW \"main\".\"order_summary\";\nCREATE VIEW \"main\".\"order_summary\" AS\nSELECT 1;"
    );
}

#[test]
fn postgres_materialized_view_always_drops_and_recreates() {
    let sql = plan_view_definition(ViewDefinitionPlanRequest {
        schema: "public",
        name: "daily_sales",
        select_sql: "SELECT 1",
        materialized: true,
        driver: "postgresql",
    })
    .expect("preview");

    assert_eq!(
        sql,
        "DROP MATERIALIZED VIEW \"public\".\"daily_sales\";\nCREATE MATERIALIZED VIEW \"public\".\"daily_sales\" AS\nSELECT 1;"
    );
}

#[test]
fn sqlite_materialized_view_is_rejected() {
    let error = plan_view_definition(ViewDefinitionPlanRequest {
        schema: "main",
        name: "daily_sales",
        select_sql: "SELECT 1",
        materialized: true,
        driver: "sqlite",
    })
    .unwrap_err();

    assert_eq!(error, "SQLite does not support materialized views");
}

#[test]
fn a_trailing_semicolon_from_the_loaded_definition_is_stripped() {
    let sql = plan_view_definition(ViewDefinitionPlanRequest {
        schema: "public",
        name: "order_summary",
        select_sql: "SELECT 1;\n",
        materialized: false,
        driver: "postgresql",
    })
    .expect("preview");

    assert_eq!(sql, "CREATE OR REPLACE VIEW \"public\".\"order_summary\" AS\nSELECT 1;");
}

#[test]
fn an_embedded_semicolon_is_still_rejected() {
    let error = plan_view_definition(ViewDefinitionPlanRequest {
        schema: "public",
        name: "order_summary",
        select_sql: "SELECT 1; DROP TABLE customers",
        materialized: false,
        driver: "postgresql",
    })
    .unwrap_err();

    assert!(error.contains("semicolons"), "unexpected error: {error}");
}

#[test]
fn empty_select_sql_is_rejected_before_planning() {
    let error = plan_view_definition(ViewDefinitionPlanRequest {
        schema: "public",
        name: "order_summary",
        select_sql: "   ",
        materialized: false,
        driver: "postgresql",
    })
    .unwrap_err();

    assert_eq!(error, "Enter the view's SELECT statement");
}

#[test]
fn normal_refresh_has_no_concurrently_keyword() {
    let sql = plan_refresh_materialized_view(RefreshMaterializedViewPlanRequest {
        schema: "public",
        name: "daily_sales",
        concurrently: false,
        driver: "postgresql",
    })
    .expect("preview");

    assert_eq!(sql, "REFRESH MATERIALIZED VIEW \"public\".\"daily_sales\";");
}

#[test]
fn concurrent_refresh_adds_the_keyword() {
    let sql = plan_refresh_materialized_view(RefreshMaterializedViewPlanRequest {
        schema: "public",
        name: "daily_sales",
        concurrently: true,
        driver: "postgresql",
    })
    .expect("preview");

    assert_eq!(
        sql,
        "REFRESH MATERIALIZED VIEW CONCURRENTLY \"public\".\"daily_sales\";"
    );
}

#[test]
fn refresh_on_sqlite_is_rejected() {
    let error = plan_refresh_materialized_view(RefreshMaterializedViewPlanRequest {
        schema: "main",
        name: "daily_sales",
        concurrently: false,
        driver: "sqlite",
    })
    .unwrap_err();

    assert_eq!(error, "SQLite does not support materialized views");
}
