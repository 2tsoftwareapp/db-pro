use super::*;

#[test]
fn preview_sql_wraps_the_body_with_a_limit_and_alias() {
    let wrapped = wrap_preview_sql("SELECT id FROM orders");
    assert_eq!(
        wrapped,
        "SELECT * FROM (\nSELECT id FROM orders\n) AS view_preview LIMIT 50"
    );
}

#[test]
fn preview_sql_strips_a_trailing_semicolon_so_the_wrapped_derived_table_stays_valid() {
    let wrapped = wrap_preview_sql("SELECT id FROM orders;\n");
    assert_eq!(
        wrapped, "SELECT * FROM (\nSELECT id FROM orders\n) AS view_preview LIMIT 50",
        "pg_get_viewdef output (and hand-typed SQL) commonly ends with `;`, which must not land inside the wrapper"
    );
}

#[test]
fn strip_trailing_semicolon_only_removes_a_single_trailing_one() {
    assert_eq!(strip_trailing_semicolon("SELECT 1;"), "SELECT 1");
    assert_eq!(strip_trailing_semicolon("SELECT 1"), "SELECT 1");
    assert_eq!(strip_trailing_semicolon("SELECT ';'"), "SELECT ';'");
}

#[test]
fn a_plan_is_stale_only_once_the_sql_differs_from_what_produced_it() {
    assert!(!is_stale_source(None, "SELECT 1"));
    assert!(!is_stale_source(Some("SELECT 1"), "SELECT 1"));
    assert!(is_stale_source(Some("SELECT 1"), "SELECT 2"));
}
