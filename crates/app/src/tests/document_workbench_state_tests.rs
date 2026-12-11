use super::*;

#[test]
fn stale_document_response_does_not_replace_newer_state() {
    let mut state = DocumentWorkbenchState::default();
    state.reset_for_connection("active".into());
    state.command(RequestId(1), DocumentAction::ListDatabases);
    state.command(RequestId(2), DocumentAction::ListDatabases);
    state.apply(RequestId(1), "active", DocumentResponse::Databases(vec!["old".into()]));
    assert!(state.databases.is_empty());
    state.apply(RequestId(2), "active", DocumentResponse::Databases(vec!["new".into()]));
    assert_eq!(state.databases, vec!["new"]);
}
