use super::*;

use db_pro_core::domain::connection::DriverType;
use db_pro_runtime::{ColumnSummary, TableSummary};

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

#[test]
fn data_modifying_ctes_and_analyze_are_not_reads() {
    for sql in [
        "WITH gone AS (DELETE FROM widgets RETURNING *) SELECT * FROM gone",
        "EXPLAIN ANALYZE DELETE FROM widgets",
    ] {
        assert!(
            !is_plain_read(sql, DriverType::Postgres),
            "{sql} must not be treated as a read"
        );
    }
}

#[test]
fn a_table_description_names_its_primary_key_columns() {
    let column = |name: &str, is_primary_key| ColumnSummary {
        name: name.to_owned(),
        data_type: "integer".to_owned(),
        nullable: false,
        is_primary_key,
    };
    let table = TableSummary {
        schema: "public".to_owned(),
        name: "items".to_owned(),
        row_count: None,
        columns: vec![column("id", true), column("qty", false)],
        foreign_keys: Vec::new(),
    };

    assert_eq!(table_description(&table)["primary_key"], serde_json::json!(["id"]));
}
