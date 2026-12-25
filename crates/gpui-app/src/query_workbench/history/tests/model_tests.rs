use chrono::TimeZone as _;

use super::*;

fn entry(sql: &str, status: UiQueryHistoryStatus) -> UiQueryHistoryEntry {
    UiQueryHistoryEntry {
        id: sql.to_owned(),
        sql: sql.to_owned(),
        connection_id: None,
        schema: None,
        started_at: "2026-12-21T12:42:18+00:00".to_owned(),
        duration_ms: 14,
        status,
        row_count: Some(17),
        affected_rows: None,
        error_code: None,
        error_summary: None,
        source: Some(QuerySource::Editor),
    }
}

#[test]
fn outcomes_name_rows_and_error_codes() {
    let mut row = entry("SELECT 1", UiQueryHistoryStatus::Success);
    assert_eq!(outcome_label(&row), "Succeeded · 17 rows");
    row.row_count = Some(1);
    assert_eq!(outcome_label(&row), "Succeeded · 1 row");
    row.status = UiQueryHistoryStatus::Failed;
    assert_eq!(outcome_label(&row), "Error");
    row.error_code = Some("42P01".to_owned());
    assert_eq!(outcome_label(&row), "Error · 42P01");
    row.status = UiQueryHistoryStatus::Cancelled;
    assert_eq!(outcome_label(&row), "Cancelled");
}

#[test]
fn search_covers_sql_outcome_and_error_text() {
    let mut failed = entry("SELECT * FROM order_metrics", UiQueryHistoryStatus::Failed);
    failed.error_code = Some("42P01".to_owned());
    failed.error_summary = Some("relation does not exist".to_owned());
    let rows = [
        HistoryRow::new(entry("SELECT * FROM Orders", UiQueryHistoryStatus::Success), "SQLite"),
        HistoryRow::new(failed, "SQLite"),
    ];
    let find = |search| matching_rows(&rows, search);
    assert_eq!(find("  "), [0, 1]);
    assert_eq!(find("orders"), [0]);
    assert_eq!(find("42p01"), [1]);
    assert_eq!(find("exist select"), [1]);
    assert_eq!(find("succeeded 17"), [0]);
    assert!(find("billing_ledger_v2").is_empty());
}

#[test]
fn time_gains_a_date_when_it_is_not_today() {
    let at = |year, month, day| Local.with_ymd_and_hms(year, month, day, 19, 42, 18).unwrap();
    let today = at(2026, 12, 21).date_naive();
    assert_eq!(time_label(at(2026, 12, 21), today), "19:42:18");
    assert_eq!(time_label(at(2026, 12, 20), today), "12-20 19:42");
    assert_eq!(time_label(at(2025, 12, 21), today), "2025-12-21");
}

#[test]
fn counts_say_when_older_entries_are_not_loaded() {
    assert_eq!(count_label(1, 1, 500), "1 user-run query");
    assert_eq!(count_label(2, 5, 500), "2 of 5 user-run queries");
    assert_eq!(count_label(500, 500, 500), "latest 500 user-run queries");
}

#[test]
fn concise_sql_is_one_line_without_comments() {
    assert_eq!(
        concise_sql("-- totals\nSELECT id,\n\t name /* x */ FROM t\n", "PostgreSQL"),
        "SELECT id, name FROM t"
    );
    assert_eq!(concise_sql("SELECT 'a  b'", "SQLite"), "SELECT 'a  b'");
    assert_eq!(concise_sql("-- only a note", "SQLite"), "-- only a note");
    let long = concise_sql(&"é ".repeat(5_000), "SQLite");
    assert!(long.ends_with('…') && long.chars().count() == CONCISE_CHARS + 1);
}

#[test]
fn inserted_sql_goes_after_the_statement_at_the_cursor() {
    let insert = |buffer: &str, cursor| {
        let (text, range) = insert_statement(buffer, cursor, "SELECT 9;\n", Some(DriverType::Postgres));
        assert_eq!(&text[range], "SELECT 9;");
        text
    };
    assert_eq!(insert("  \n", 1), "SELECT 9;");
    assert_eq!(insert("SELECT 1", 3), "SELECT 1;\n\nSELECT 9;");
    assert_eq!(insert("SELECT 1;\n", 10), "SELECT 1;\n\nSELECT 9;\n");
    assert_eq!(
        insert("SELECT 1;\n\nSELECT 2;", 3),
        "SELECT 1;\n\nSELECT 9;\n\nSELECT 2;"
    );
    assert_eq!(insert("SELECT 1; SELECT 2", 3), "SELECT 1;\n\nSELECT 9;\n\n SELECT 2");
    assert_eq!(insert("-- a\nSELECT 1", 0), "SELECT 9;\n\n-- a\nSELECT 1");
}

#[test]
fn separators_survive_line_comments() {
    let insert = |buffer: &str, sql: &str| insert_statement(buffer, 0, sql, Some(DriverType::Postgres)).0;
    assert_eq!(insert("SELECT 1 -- one", "SELECT 9"), "SELECT 1 -- one\n;\n\nSELECT 9");
    assert_eq!(
        insert("SELECT 1; -- one\n", "SELECT 9"),
        "SELECT 1; -- one\n\nSELECT 9\n"
    );
    assert_eq!(
        insert("SELECT 1;\nSELECT 2", "SELECT 9 -- nine"),
        "SELECT 1;\n\nSELECT 9 -- nine\n;\nSELECT 2"
    );
}

#[test]
fn prefix_cuts_between_characters() {
    assert_eq!(prefix("aéb", 2), "a");
    assert_eq!(prefix("aéb", 10), "aéb");
}
