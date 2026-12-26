use super::*;

use db_pro_core::domain::connection::DriverType;

#[test]
fn selects_and_other_reads_are_allowed() {
    assert!(is_plain_read("SELECT * FROM widgets", DriverType::SQLite));
    assert!(is_plain_read("select 1", DriverType::Postgres));
    assert!(is_plain_read("EXPLAIN SELECT 1", DriverType::Postgres));
}

#[test]
fn mutating_statements_are_rejected_by_default() {
    for sql in [
        "INSERT INTO widgets (id) VALUES (1)",
        "UPDATE widgets SET name = 'x'",
        "DELETE FROM widgets WHERE id = 1",
        "DROP TABLE widgets",
        "CREATE TABLE widgets (id INT)",
        "TRUNCATE widgets",
    ] {
        assert!(
            !is_plain_read(sql, DriverType::SQLite),
            "{sql} must not be treated as a read"
        );
    }
}

#[test]
fn audit_detail_captures_the_sql_for_query_tools_and_the_table_for_describe() {
    assert_eq!(
        audit_detail("run_readonly_query", &serde_json::json!({"sql": "select 1"})),
        "select 1"
    );
    assert_eq!(
        audit_detail(
            "describe_table",
            &serde_json::json!({"schema": "public", "table": "widgets"})
        ),
        "public.widgets"
    );
    assert_eq!(audit_detail("list_schemas", &serde_json::json!({})), "");
}
