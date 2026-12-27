use super::*;

fn args(sql: Option<&str>, file: Option<PathBuf>) -> QueryArgs {
    QueryArgs {
        connection: "conn".to_owned(),
        sql: sql.map(str::to_owned),
        file,
        format: OutputFormat::Table,
        timeout_ms: None,
        allow_write: false,
    }
}

#[test]
fn prefers_the_inline_sql_flag_over_a_file() {
    let sql = read_sql(&args(Some("select 1"), None)).expect("reads sql");
    assert_eq!(sql, "select 1");
}

#[test]
fn reads_sql_from_a_file_when_no_inline_sql_is_given() {
    let path = std::env::temp_dir().join(format!("db-pro-cli-query-test-{}.sql", uuid::Uuid::new_v4()));
    std::fs::write(&path, "select 2").unwrap();
    let sql = read_sql(&args(None, Some(path.clone()))).expect("reads sql from file");
    assert_eq!(sql, "select 2");
    std::fs::remove_file(&path).ok();
}

#[test]
fn reports_a_readable_error_for_a_missing_file() {
    let path = std::env::temp_dir().join(format!("db-pro-cli-query-test-missing-{}.sql", uuid::Uuid::new_v4()));
    let error = read_sql(&args(None, Some(path.clone()))).unwrap_err();
    assert!(error.contains("failed to read"), "{error}");
}

#[tokio::test]
async fn a_query_past_its_timeout_fails_as_a_sql_error() {
    let never = std::future::pending::<()>();
    assert_eq!(
        run_with_optional_timeout(never, Some(1)).await,
        Err(CliExitCode::SqlError)
    );
    assert_eq!(run_with_optional_timeout(async { 1 }, None).await, Ok(1));
}

#[test]
fn a_production_write_is_blocked_unless_allowed() {
    let mut found = db_pro_core::domain::connection::Connection::new(Default::default());
    found.config.environment = db_pro_core::domain::connection::ConnectionEnvironment::Production;
    let write = "DELETE FROM t";
    assert_eq!(
        production_write_block(&found, write, false),
        Some(CliExitCode::PolicyBlocked)
    );
    assert_eq!(production_write_block(&found, write, true), None);
    assert_eq!(production_write_block(&found, "SELECT 1", false), None);
}
