use super::*;
use db_pro_protocol::{UiSchemaSummary, UiTableSummary};

#[test]
fn script_rejects_bound_parameters_but_single_statement_run_keeps_them() {
    assert!(script_bind_error(true, 1).is_some());
    assert_eq!(script_bind_error(true, 0), None);
    assert_eq!(script_bind_error(false, 1), None);
}

#[test]
fn summary_table_pair_skips_internal_schemas_and_indexes_user_tables() {
    let summary = UiSchemaSummary {
        schemas: vec!["pg_catalog".into(), "public".into(), "sales".into()],
        tables: vec![],
        columns: vec![],
        table_details: vec![
            UiTableSummary {
                schema: "pg_catalog".into(),
                name: "pg_class".into(),
                row_count: None,
                columns: vec![],
                foreign_keys: vec![],
            },
            UiTableSummary {
                schema: "information_schema".into(),
                name: "tables".into(),
                row_count: None,
                columns: vec![],
                foreign_keys: vec![],
            },
            UiTableSummary {
                schema: "public".into(),
                name: "users".into(),
                row_count: Some(10),
                columns: vec![],
                foreign_keys: vec![],
            },
            UiTableSummary {
                schema: "sales".into(),
                name: "orders".into(),
                row_count: Some(25),
                columns: vec![],
                foreign_keys: vec![],
            },
        ],
        views: vec![],
        functions: vec![],
        sequences: vec![],
        indexes: vec![],
        triggers: vec![],
    };
    assert_eq!(summary_table_pair(&summary, 0), Some(("public".into(), "users".into())));
    assert_eq!(summary_table_pair(&summary, 1), Some(("sales".into(), "orders".into())));
    assert_eq!(summary_table_pair(&summary, 2), None);
}

#[test]
fn pending_sql_for_request_matches_only_tab_with_running_request() {
    let tabs = [
        (Some(RequestId(10)), "SELECT 1;"),
        (None, "SELECT 2;"),
        (Some(RequestId(22)), "SELECT * FROM users;"),
    ];
    assert_eq!(
        running_sql_for_tabs(tabs.iter().copied(), RequestId(22)),
        Some("SELECT * FROM users;".to_owned())
    );
    assert_eq!(running_sql_for_tabs(tabs.iter().copied(), RequestId(99)), None);
}
