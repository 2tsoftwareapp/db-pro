use super::*;

fn app() -> DbProApp {
    let (bridge, _commands, _events) = TaskBridge::with_channels();
    DbProApp::with_task_bridge(bridge)
}

#[test]
fn destructive_agent_capture_fixture_binds_exact_target_sql_and_hash_without_provider_calls() {
    let mut app = app();
    assert!(app.open_workstation_cleanup_for_capture("query-agent-destructive-confirmation", true));
    let document = &app.query.session.documents[app.query.session.active_document_index];
    let pending = app.agent.sessions[&document.id]
        .pending_confirmation
        .as_ref()
        .expect("destructive confirmation fixture");
    assert_eq!(
        pending.kind,
        db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive
    );
    assert!(
        pending
            .sql
            .as_deref()
            .is_some_and(|sql| sql.contains("DROP TABLE IF EXISTS"))
    );
    assert!(pending.connection_id.is_some());
    assert_eq!(
        pending.schema.as_deref(),
        Some("customer_analytics_reporting_and_operations")
    );
    assert_eq!(pending.request_hash.len(), 64);
    assert!(app.agent.provider_detail.contains("no provider request"));
}

#[test]
fn query_capture_fixture_replaces_restored_tab_session_before_seeding() {
    let mut app = app();
    let restored_count = 50usize.saturating_sub(app.query.session.documents.len());
    for index in 0..restored_count {
        let mut document = crate::query::query_document::QueryDocument::new(
            format!("restored-query-{index}"),
            format!("Restored Query {index}"),
            "SELECT 1;",
        );
        document.dirty = true;
        app.query.session.add_document(document);
    }
    assert_eq!(app.query.session.documents.len(), 50);

    assert!(app.open_workstation_cleanup_for_capture("query-agent-destructive-confirmation", true));

    assert_eq!(app.query.session.documents.len(), 1);
    let document = &app.query.session.documents[app.query.session.active_document_index];
    assert_eq!(document.title, "Query 1");
    assert!(app.agent.sessions.contains_key(&document.id));
}

#[test]
fn destructive_cross_tab_capture_fixture_selects_a_non_target_tab() {
    let mut app = app();
    assert!(app.open_workstation_cleanup_for_capture("query-agent-destructive-confirmation-cross-tab", true));

    let pending_document_id = app
        .agent
        .sessions
        .values()
        .find_map(|session| session.pending_confirmation.as_ref())
        .map(|pending| pending.document_id.clone())
        .expect("destructive confirmation fixture");
    let active_document = app.query.session.active_document().expect("active query document");
    assert_ne!(active_document.id, pending_document_id);
    assert!(
        app.query
            .session
            .documents
            .iter()
            .any(|document| document.id == pending_document_id)
    );
}
