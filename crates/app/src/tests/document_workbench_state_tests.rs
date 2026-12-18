use super::*;

#[test]
fn stale_document_response_does_not_replace_newer_state() {
    let mut state = DocumentWorkbenchState::default();
    state.reset_for_connection("active".into());
    state.prepare_request(RequestId(1));
    state.prepare_request(RequestId(2));
    state.apply(RequestId(1), "active", DocumentResponse::Databases(vec!["old".into()]));
    assert!(state.databases.is_empty());
    state.apply(RequestId(2), "active", DocumentResponse::Databases(vec!["new".into()]));
    assert_eq!(state.databases, vec!["new"]);
}
