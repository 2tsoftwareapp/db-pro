use super::{is_fetchable, needs_fetch_all_confirmation, next_row_limit, result_summary, row_limit_index};
use db_pro_core::domain::connection::DriverType;
use db_pro_protocol::UiQueryResult;

#[test]
fn only_single_read_statements_are_fetchable_for_each_sql_provider() {
    for driver in [
        DriverType::Postgres,
        DriverType::SQLite,
        DriverType::Mysql,
        DriverType::SqlServer,
        DriverType::Oracle,
    ] {
        assert!(is_fetchable("SELECT * FROM items", driver, false));
        assert!(!is_fetchable("DELETE FROM items", driver, false));
        assert!(!is_fetchable("SELECT 1; SELECT 2", driver, true));
    }
}

#[test]
fn next_page_limit_adds_one_page_to_loaded_rows() {
    assert_eq!(next_row_limit(200, Some(200)), Some(400));
    assert_eq!(next_row_limit(100, Some(0)), Some(101));
    assert_eq!(next_row_limit(100, None), None);
}

#[test]
fn fetch_all_requires_confirmation_for_unknown_or_large_results() {
    assert!(!needs_fetch_all_confirmation(Some(99_999)));
    assert!(needs_fetch_all_confirmation(Some(100_000)));
    assert!(needs_fetch_all_confirmation(None));
}

#[test]
fn row_limit_selector_defaults_to_two_hundred_and_maps_no_limit() {
    assert_eq!(row_limit_index(Some(200)), 1);
    assert_eq!(row_limit_index(None), 5);
    assert_eq!(row_limit_index(Some(77)), 1);
}

#[test]
fn truncated_result_summary_marks_more_rows_available() {
    let result = UiQueryResult {
        columns: Vec::new(),
        rows: Vec::new(),
        row_count: 200,
        duration_ms: 13,
    };
    assert_eq!(result_summary(&result, true), "200 rows (more available) · 13 ms");
    assert_eq!(result_summary(&result, false), "200 row(s) · 13 ms");
}
