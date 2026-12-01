//! Tests for `../agent_confirmation.rs`.
use super::*;

fn pending(document_id: &str) -> agent_workflow_state::AgentUiConfirmation {
    agent_workflow_state::AgentUiConfirmation {
        run_id: db_pro_core::domain::agent::AgentRunId::new(),
        call_id: "call-1".to_owned(),
        document_id: document_id.to_owned(),
        kind: db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunMutation,
        sql: Some("UPDATE users SET active = true".to_owned()),
        preview: None,
        input_fingerprint: "fingerprint".to_owned(),
        request_hash: "hash".to_owned(),
        connection_id: None,
        schema: None,
        document_version: 1,
    }
}

#[test]
fn approval_does_not_fall_back_to_another_document() {
    let mut documents = vec![QueryDocument::new("doc-b", "Query 2", "SELECT 2")];

    let error = prepare_confirmation(&mut documents, &pending("doc-a"), true)
        .expect_err("approval must fail closed when the target document is unavailable");

    assert_eq!(error, AgentConfirmationError::DocumentUnavailable);
}

#[test]
fn rejection_does_not_fall_back_but_can_still_be_sent() {
    let mut documents = vec![QueryDocument::new("doc-b", "Query 2", "SELECT 2")];

    let prepared = prepare_confirmation(&mut documents, &pending("doc-a"), false)
        .expect("rejection does not execute and may omit the document snapshot");

    assert!(prepared.current_document.is_none());
}

#[test]
fn exact_target_document_snapshot_is_used() {
    let mut documents = vec![
        QueryDocument::new("doc-a", "Query 1", "SELECT 1"),
        QueryDocument::new("doc-b", "Query 2", "SELECT 2"),
    ];

    let prepared = prepare_confirmation(&mut documents, &pending("doc-a"), true)
        .expect("the exact target document should approve");

    assert_eq!(prepared.current_document.expect("target snapshot").document_id, "doc-a");
}
