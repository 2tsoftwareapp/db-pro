use super::*;

fn note(tag: MessageTag, text: &str) -> QueryMessage {
    QueryMessage::note(tag, None, text.to_owned(), 0)
}

#[test]
fn the_error_pane_lists_only_the_latest_run() {
    let messages = [
        note(MessageTag::Info, "Executing §1"),
        note(MessageTag::Ok, "done"),
        note(MessageTag::Info, "Executing §2"),
        note(MessageTag::Error, "failed"),
    ];
    let last = last_run_messages(&messages);
    assert_eq!(last.len(), 2);
    assert_eq!(last[0].text(), "Executing §2");
    assert!(last_run_messages(&[]).is_empty());
}

#[test]
fn a_statement_without_rows_reports_what_it_changed() {
    let mut statement = UiStatementOutput {
        statement_index: 0,
        result_set: None,
        affected_rows: Some(3),
        duration_ms: 1,
        message: None,
        error: None,
    };
    assert_eq!(statement_metric(&statement), "3 affected · 1 ms");
    statement.affected_rows = None;
    statement.result_set = Some(db_pro_protocol::UiQueryResult {
        columns: vec![],
        rows: vec![],
        row_count: 6,
        duration_ms: 1,
    });
    assert_eq!(statement_metric(&statement), "6 rows · 1 ms");
    statement.result_set = None;
    assert_eq!(statement_metric(&statement), "1 ms");
}
