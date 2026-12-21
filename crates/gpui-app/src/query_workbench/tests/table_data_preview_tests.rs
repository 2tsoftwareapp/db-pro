use super::*;

#[test]
fn filtered_preview_indices_preserve_source_rows_for_record_and_copy() {
    let result = UiQueryResult {
        columns: vec![],
        rows: vec![
            vec![db_pro_protocol::UiCell::Text("hidden".to_owned())],
            vec![db_pro_protocol::UiCell::Text("match one".to_owned())],
            vec![db_pro_protocol::UiCell::Text("hidden".to_owned())],
            vec![db_pro_protocol::UiCell::Text("match two".to_owned())],
        ],
        row_count: 4,
        duration_ms: 0,
    };

    assert_eq!(filtered_preview_indices(&result, "match"), vec![1, 3]);
    assert_eq!(filtered_preview_indices(&result, ""), vec![0, 1, 2, 3]);
}

#[test]
fn table_preview_ddl_mode_has_isolated_request_handling() {
    assert!(TablePreviewMode::ALL.contains(&TablePreviewMode::Ddl));
    assert_eq!(TablePreviewMode::Ddl.label(), "DDL");

    let mut ddl_req = Some(RequestId(42));
    let mut ddl_sql = None;
    let mut ddl_err = None;

    // Unrelated request ID from Extras::ddl_request must be ignored.
    let foreign_event = UiEvent::TableDdlLoaded {
        request_id: RequestId(999),
        sql: "CREATE TABLE other (id INT);".to_owned(),
    };
    assert!(!apply_table_ddl_event(
        &mut ddl_req,
        &mut ddl_sql,
        &mut ddl_err,
        &foreign_event
    ));
    assert_eq!(ddl_req, Some(RequestId(42)));
    assert_eq!(ddl_sql, None);

    // Matching request ID updates isolated preview DDL state and clears request.
    let own_event = UiEvent::TableDdlLoaded {
        request_id: RequestId(42),
        sql: "CREATE TABLE jobs (id BIGINT PRIMARY KEY);".to_owned(),
    };
    assert!(apply_table_ddl_event(
        &mut ddl_req,
        &mut ddl_sql,
        &mut ddl_err,
        &own_event
    ));
    assert_eq!(ddl_req, None);
    assert_eq!(ddl_sql.as_deref(), Some("CREATE TABLE jobs (id BIGINT PRIMARY KEY);"));
    assert_eq!(ddl_err, None);
}
