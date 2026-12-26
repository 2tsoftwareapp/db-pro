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
