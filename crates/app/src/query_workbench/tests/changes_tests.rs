use super::*;

#[test]
fn changes_ignore_old_requests_and_other_connections() {
    let mut app = DbProApp::default();
    app.open_history_activity_for_capture();
    app.seed_changes_capture("empty");
    app.query.changes.pending = Some(RequestId(11));
    app.on_document_failed(RequestId(10), "old".into());
    assert_eq!(app.query.changes.pending, Some(RequestId(11)));
    app.on_document_response(RequestId(11), "elsewhere", DocumentResponse::Documents(vec![]));
    assert!(app.query.changes.message.is_empty());
    assert!(app.query.changes.entries.is_empty());
}
