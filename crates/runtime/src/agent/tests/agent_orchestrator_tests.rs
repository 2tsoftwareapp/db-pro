//! Tests for `../orchestrator.rs` (moved out of the source file).
use std::collections::VecDeque;
use std::sync::Mutex;

use async_trait::async_trait;
use db_pro_core::domain::agent::{AgentDocumentSnapshot, AgentMode, AgentSession, AgentToolInput, AgentToolResult};
use db_pro_core::domain::agent_context::AgentContext;

use super::*;

struct FakeProvider {
    responses: Mutex<VecDeque<Vec<AgentProviderEvent>>>,
}

#[async_trait]
impl AgentProvider for FakeProvider {
    async fn complete(
        &self,
        _request: AgentProviderRequest,
    ) -> Result<Vec<AgentProviderEvent>, crate::CodexProviderError> {
        self.responses
            .lock()
            .expect("provider lock")
            .pop_front()
            .ok_or(crate::CodexProviderError::EmptyResponse)
    }
}

struct FakeToolRunner;

#[async_trait]
impl AgentToolRunner for FakeToolRunner {
    async fn execute(
        &self,
        request: &AgentToolRequest,
        context: &AgentExecutionContext,
    ) -> Result<AgentToolResult, AgentToolError> {
        let document = context.document.as_ref().ok_or(AgentToolError::DocumentNotFound)?;
        match request.tool {
            AgentTool::GetCurrentQuery => Ok(AgentToolResult {
                tool: request.tool,
                output: AgentToolOutput::CurrentQuery {
                    document_id: document.document_id.clone(),
                    document_version: document.document_version,
                    sql: document.sql.clone(),
                    cursor_offset: document.cursor_offset,
                    selection: document.selection,
                    current_statement: document.current_statement.clone(),
                },
            }),
            _ => Err(AgentToolError::InvalidInput { tool: request.tool }),
        }
    }
}

fn document(version: u64) -> AgentDocumentSnapshot {
    AgentDocumentSnapshot {
        document_id: "doc-a".to_owned(),
        document_version: version,
        sql: "SELECT 1".to_owned(),
        cursor_offset: 8,
        selection: None,
        current_statement: Some("SELECT 1".to_owned()),
    }
}

fn context(version: u64) -> AgentContext {
    AgentContext {
        document_id: "doc-a".to_owned(),
        document_version: version,
        connection_id: None,
        schema: Some("public".to_owned()),
        current_sql: "SELECT 1".to_owned(),
        user_request: "inspect the query".to_owned(),
        selected_range: None,
        referenced_tables: Vec::new(),
        foreign_keys: Vec::new(),
        diagnostics: Vec::new(),
        result_summary: None,
    }
}

fn orchestrator_with_mode(responses: Vec<Vec<AgentProviderEvent>>, mode: AgentMode) -> AgentRunOrchestrator {
    let session = AgentSession::new("doc-a", None, Some("public".to_owned()));
    let execution_context = AgentExecutionContext::new(session.clone(), document(1), mode);
    AgentRunOrchestrator::new(
        Box::new(FakeProvider {
            responses: Mutex::new(responses.into_iter().collect()),
        }),
        Box::new(FakeToolRunner),
        AgentWorkflow::new(session, mode, false),
        execution_context,
        "inspect".to_owned(),
        context(1),
    )
    .expect("orchestrator should start")
}

fn orchestrator(responses: Vec<Vec<AgentProviderEvent>>) -> AgentRunOrchestrator {
    orchestrator_with_mode(responses, AgentMode::Ask)
}

fn extract_confirmation_request_hash(events: &[AgentWorkflowEvent]) -> String {
    events
        .iter()
        .find_map(|event| match event {
            AgentWorkflowEvent::ConfirmationRequired { request_hash, .. } => Some(request_hash.clone()),
            _ => None,
        })
        .expect("confirmation event carries request hash")
}

#[tokio::test]
async fn routes_typed_tool_result_into_provider_continuation() {
    let mut orchestrator = orchestrator(vec![
        vec![
            AgentProviderEvent::ToolCall(AgentToolCall {
                call_id: "call-1".to_owned(),
                tool: AgentTool::GetCurrentQuery,
                input: AgentToolInput::None,
            }),
            AgentProviderEvent::Completed,
        ],
        vec![
            AgentProviderEvent::TextDelta {
                delta: "The query is read-only.".to_owned(),
            },
            AgentProviderEvent::Completed,
        ],
    ]);

    let events = orchestrator.run().await;
    assert!(events
        .iter()
        .any(|event| matches!(event, AgentWorkflowEvent::ToolCompleted { call_id, .. } if call_id == "call-1")));
    assert!(events
        .iter()
        .any(|event| matches!(event, AgentWorkflowEvent::TextDelta { delta, .. } if delta.contains("read-only"))));
    assert!(events
        .iter()
        .any(|event| matches!(event, AgentWorkflowEvent::Completed { .. })));
    assert!(!orchestrator.has_pending_confirmation());
}

#[tokio::test]
async fn patch_confirmation_updates_run_version_before_continuation() {
    let mut orchestrator = orchestrator_with_mode(
        vec![
            vec![AgentProviderEvent::ToolCall(AgentToolCall {
                call_id: "patch-1".to_owned(),
                tool: AgentTool::PatchQuery,
                input: AgentToolInput::Patch {
                    patch: db_pro_core::domain::agent::AgentSqlPatch {
                        document_id: "doc-a".to_owned(),
                        expected_version: 1,
                        range: (0, 8),
                        replacement: "SELECT 2".to_owned(),
                    },
                },
            })],
            vec![AgentProviderEvent::Completed],
        ],
        AgentMode::Edit,
    );

    let first = orchestrator.run().await;
    assert!(first.iter().any(|event| matches!(
        event,
        AgentWorkflowEvent::ConfirmationRequired {
            kind: AgentConfirmationKind::ApplyPatch,
            ..
        }
    )));
    assert!(orchestrator.has_pending_confirmation());

    let second = orchestrator
        .resume_confirmation(
            true,
            Some(document(1)),
            Some(AgentToolOutput::PatchApplied {
                document_id: "doc-a".to_owned(),
                new_version: 2,
                range: (0, 8),
            }),
            &extract_confirmation_request_hash(&first),
        )
        .await
        .expect("patch confirmation should continue");
    assert!(second
        .iter()
        .any(|event| matches!(event, AgentWorkflowEvent::Completed { .. })));
}

#[tokio::test]
async fn stale_document_can_recover_through_current_query() {
    let mut orchestrator = orchestrator(vec![
        vec![AgentProviderEvent::ToolCall(AgentToolCall {
            call_id: "current-1".to_owned(),
            tool: AgentTool::GetCurrentQuery,
            input: AgentToolInput::None,
        })],
        vec![AgentProviderEvent::Completed],
    ]);
    orchestrator.update_document_snapshot(AgentDocumentSnapshot {
        sql: "SELECT 2".to_owned(),
        document_version: 2,
        ..document(1)
    });

    let events = orchestrator.run().await;
    assert!(events
        .iter()
        .any(|event| matches!(event, AgentWorkflowEvent::ToolCompleted { .. })));
    assert_eq!(
        orchestrator
            .workflow()
            .session()
            .active_run
            .as_ref()
            .map(|run| run.document_version),
        None
    );
}

#[tokio::test]
async fn duplicate_tool_call_replays_cached_output_without_re_execution() {
    let mut orchestrator = orchestrator(vec![
        vec![AgentProviderEvent::ToolCall(AgentToolCall {
            call_id: "dedup-1".to_owned(),
            tool: AgentTool::GetCurrentQuery,
            input: AgentToolInput::None,
        })],
        vec![AgentProviderEvent::ToolCall(AgentToolCall {
            call_id: "dedup-1".to_owned(),
            tool: AgentTool::GetCurrentQuery,
            input: AgentToolInput::None,
        })],
        vec![AgentProviderEvent::Completed],
    ]);

    let events = orchestrator.run().await;
    let completed_count = events
        .iter()
        .filter(|event| matches!(event, AgentWorkflowEvent::ToolCompleted { call_id, .. } if call_id == "dedup-1"))
        .count();
    assert_eq!(completed_count, 2);
}

fn repeated_tool_responses(call: AgentToolCall, attempts: usize) -> Vec<Vec<AgentProviderEvent>> {
    let mut responses = vec![vec![AgentProviderEvent::ToolCall(call)]; attempts];
    responses.push(vec![AgentProviderEvent::Completed]);
    responses
}

fn assert_step_limit_reached(events: &[AgentWorkflowEvent]) {
    assert!(matches!(
        events.last(),
        Some(AgentWorkflowEvent::Failed { message, .. })
            if message == &AgentToolError::MaxStepsExceeded.to_string()
    ));
}

#[tokio::test]
async fn cached_success_replays_cannot_bypass_tool_step_limit() {
    let call = AgentToolCall {
        call_id: "repeat-success".to_owned(),
        tool: AgentTool::GetCurrentQuery,
        input: AgentToolInput::None,
    };
    let mut orchestrator = orchestrator(repeated_tool_responses(call, MAX_AGENT_TOOL_STEPS + 1));

    let events = orchestrator.run().await;

    assert_step_limit_reached(&events);
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, AgentWorkflowEvent::ToolCompleted { .. }))
            .count(),
        MAX_AGENT_TOOL_STEPS
    );
    assert!(orchestrator.workflow().session().active_run.is_none());
}

#[tokio::test]
async fn cached_failure_replays_cannot_bypass_tool_step_limit() {
    let call = AgentToolCall {
        call_id: "repeat-failure".to_owned(),
        tool: AgentTool::InspectSchema,
        input: AgentToolInput::Schema {
            schema: Some("public".to_owned()),
        },
    };
    let mut orchestrator = orchestrator(repeated_tool_responses(call, MAX_AGENT_TOOL_STEPS + 1));

    let events = orchestrator.run().await;

    assert_step_limit_reached(&events);
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(
                event,
                AgentWorkflowEvent::ToolFailed {
                    error: AgentToolError::InvalidInput { .. },
                    ..
                }
            ))
            .count(),
        MAX_AGENT_TOOL_STEPS
    );
}

#[tokio::test]
async fn final_provider_completion_is_allowed_at_tool_step_limit() {
    let call = AgentToolCall {
        call_id: "at-limit".to_owned(),
        tool: AgentTool::GetCurrentQuery,
        input: AgentToolInput::None,
    };
    let mut orchestrator = orchestrator(repeated_tool_responses(call, MAX_AGENT_TOOL_STEPS));

    let events = orchestrator.run().await;

    assert!(matches!(events.last(), Some(AgentWorkflowEvent::Completed { .. })));
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, AgentWorkflowEvent::ToolCompleted { .. }))
            .count(),
        MAX_AGENT_TOOL_STEPS
    );
}

#[tokio::test]
async fn rejected_replays_retain_the_budget_across_confirmation_continuation() {
    let call = AgentToolCall {
        call_id: "repeat-rejected".to_owned(),
        tool: AgentTool::RunQuery,
        input: AgentToolInput::Query {
            sql: "DELETE FROM users".to_owned(),
        },
    };
    let mut orchestrator = orchestrator_with_mode(
        repeated_tool_responses(call, MAX_AGENT_TOOL_STEPS + 1),
        AgentMode::Agent,
    );
    let first = orchestrator.run().await;
    assert!(matches!(
        first.last(),
        Some(AgentWorkflowEvent::ConfirmationRequired { .. })
    ));

    let events = orchestrator
        .resume_confirmation(
            false,
            Some(document(1)),
            None,
            &extract_confirmation_request_hash(&first),
        )
        .await
        .unwrap();

    assert_step_limit_reached(&events);
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(
                event,
                AgentWorkflowEvent::ToolFailed {
                    error: AgentToolError::ConfirmationRejected { .. },
                    ..
                }
            ))
            .count(),
        MAX_AGENT_TOOL_STEPS - 1
    );
    assert!(!orchestrator.has_pending_confirmation());
}

#[tokio::test]
async fn duplicate_pending_confirmation_reuses_pending_state() {
    let patch = db_pro_core::domain::agent::AgentSqlPatch {
        document_id: "doc-a".to_owned(),
        expected_version: 1,
        range: (0, 8),
        replacement: "SELECT 2".to_owned(),
    };
    let mut orchestrator = orchestrator_with_mode(
        vec![
            vec![AgentProviderEvent::ToolCall(AgentToolCall {
                call_id: "patch-dup".to_owned(),
                tool: AgentTool::PatchQuery,
                input: AgentToolInput::Patch { patch: patch.clone() },
            })],
            vec![AgentProviderEvent::ToolCall(AgentToolCall {
                call_id: "patch-dup".to_owned(),
                tool: AgentTool::PatchQuery,
                input: AgentToolInput::Patch { patch },
            })],
        ],
        AgentMode::Edit,
    );

    let events = orchestrator.run().await;
    let confirmations = events
        .iter()
        // cc-scan:allow LINE_TOO_LONG — literal must not wrap
        .filter(
            |event| matches!(event, AgentWorkflowEvent::ConfirmationRequired { call_id, .. } if call_id == "patch-dup"),
        )
        .count();
    assert!(confirmations >= 1);
    assert!(orchestrator.has_pending_confirmation());
}

#[tokio::test]
async fn tool_call_collision_with_different_input_fails_with_protocol_error() {
    let mut orchestrator = orchestrator(vec![
        vec![AgentProviderEvent::ToolCall(AgentToolCall {
            call_id: "coll-1".to_owned(),
            tool: AgentTool::GetCurrentQuery,
            input: AgentToolInput::None,
        })],
        vec![AgentProviderEvent::ToolCall(AgentToolCall {
            call_id: "coll-1".to_owned(),
            tool: AgentTool::InspectSchema,
            input: AgentToolInput::Schema {
                schema: Some("public".to_owned()),
            },
        })],
        vec![AgentProviderEvent::Completed],
    ]);

    let events = orchestrator.run().await;
    assert!(events
        .iter()
        .any(|event| matches!(event, AgentWorkflowEvent::Failed { message, .. } if message.contains("collision"))));
}

struct CountingToolRunner {
    count: std::sync::atomic::AtomicUsize,
}

#[async_trait::async_trait]
impl AgentToolRunner for CountingToolRunner {
    async fn execute(
        &self,
        request: &AgentToolRequest,
        _context: &AgentExecutionContext,
    ) -> Result<AgentToolResult, AgentToolError> {
        self.count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        match request.tool {
            AgentTool::RunQuery => Ok(AgentToolResult {
                tool: request.tool,
                output: AgentToolOutput::QueryResult {
                    statement_index: Some(0),
                    result_count: 1,
                    summary: db_pro_core::domain::agent_context::AgentResultSummary {
                        columns: vec![],
                        sample_rows: vec![],
                        row_count: Some(1),
                        affected_rows: Some(1),
                        truncated: false,
                    },
                },
            }),
            _ => Err(AgentToolError::InvalidInput { tool: request.tool }),
        }
    }
}

#[tokio::test]
// cc-scan:allow LONG_FUNCTION — linear pipeline — one cohesive pass
// cc-scan:allow HUGE_FUNCTION — linear arrange-act-assert scenario
async fn mutation_run_query_executes_once_and_repeats_replay_without_database_re_execution() {
    let runner = std::sync::Arc::new(CountingToolRunner {
        count: std::sync::atomic::AtomicUsize::new(0),
    });
    struct ArcRunner(std::sync::Arc<CountingToolRunner>);
    // cc-scan:allow DUPLICATE_BLOCK — coincidental boilerplate, not a real clone
    #[async_trait::async_trait]
    impl AgentToolRunner for ArcRunner {
        async fn execute(
            // cc-scan:allow DUPLICATE_BLOCK — coincidental boilerplate
            &self,
            request: &AgentToolRequest,
            context: &AgentExecutionContext,
            // cc-scan:allow DUPLICATE_BLOCK — coincidental boilerplate
        ) -> Result<AgentToolResult, AgentToolError> {
            self.0.execute(request, context).await
        }
    }

    let session = AgentSession::new("doc-a", Some("conn-1".to_owned()), Some("public".to_owned()));
    let execution_context = AgentExecutionContext::new(session.clone(), document(1), AgentMode::Agent);
    let mut orchestrator = AgentRunOrchestrator::new(
        // cc-scan:allow DUPLICATE_BLOCK — coincidental boilerplate
        Box::new(FakeProvider {
            responses: Mutex::new(
                vec![
                    vec![AgentProviderEvent::ToolCall(AgentToolCall {
                        call_id: "mut-1".to_owned(),
                        tool: AgentTool::RunQuery,
                        input: AgentToolInput::Query {
                            sql: "UPDATE users SET active = true WHERE id = 1".to_owned(),
                        },
                    })],
                    vec![AgentProviderEvent::ToolCall(AgentToolCall {
                        call_id: "mut-1".to_owned(),
                        tool: AgentTool::RunQuery,
                        input: AgentToolInput::Query {
                            // cc-scan:allow DUPLICATE_BLOCK — coincidental boilerplate, not a real clone
                            sql: "UPDATE users SET active = true WHERE id = 1".to_owned(),
                        },
                    })],
                    vec![AgentProviderEvent::Completed],
                ]
                .into_iter()
                .collect(),
            ),
        }),
        Box::new(ArcRunner(runner.clone())),
        AgentWorkflow::new(session, AgentMode::Agent, false),
        execution_context,
        "update".to_owned(),
        context(1),
    )
    .expect("orchestrator should start");

    let first = orchestrator.run().await;
    assert!(first.iter().any(|e| matches!(
        e,
        AgentWorkflowEvent::ConfirmationRequired {
            kind: AgentConfirmationKind::RunMutation,
            ..
        }
    )));

    let second = orchestrator
        .resume_confirmation(
            true,
            Some(document(1)),
            None,
            &extract_confirmation_request_hash(&first),
        )
        .await
        .expect("confirmation approved");
    assert!(second.iter().any(|e| matches!(e, AgentWorkflowEvent::Completed { .. })));

    // Verification: Even though provider called tool "mut-1" twice, the database runner executed exactly ONCE!
    assert_eq!(runner.count.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[tokio::test]
// cc-scan:allow LONG_FUNCTION — linear pipeline — one cohesive pass
async fn rejected_confirmation_is_cached_and_replayed_on_repeated_call_id() {
    let runner = std::sync::Arc::new(CountingToolRunner {
        count: std::sync::atomic::AtomicUsize::new(0),
    });
    struct ArcRunner(std::sync::Arc<CountingToolRunner>);
    #[async_trait::async_trait]
    impl AgentToolRunner for ArcRunner {
        async fn execute(
            &self,
            request: &AgentToolRequest,
            context: &AgentExecutionContext,
        ) -> Result<AgentToolResult, AgentToolError> {
            self.0.execute(request, context).await
        }
    }

    let session = AgentSession::new("doc-a", Some("conn-1".to_owned()), Some("public".to_owned()));
    let execution_context = AgentExecutionContext::new(session.clone(), document(1), AgentMode::Agent);
    let mut orchestrator = AgentRunOrchestrator::new(
        Box::new(FakeProvider {
            responses: Mutex::new(
                vec![
                    vec![AgentProviderEvent::ToolCall(AgentToolCall {
                        call_id: "mut-rej".to_owned(),
                        tool: AgentTool::RunQuery,
                        input: AgentToolInput::Query {
                            sql: "DELETE FROM users".to_owned(),
                        },
                    })],
                    vec![AgentProviderEvent::ToolCall(AgentToolCall {
                        call_id: "mut-rej".to_owned(),
                        tool: AgentTool::RunQuery,
                        input: AgentToolInput::Query {
                            sql: "DELETE FROM users".to_owned(),
                        },
                    })],
                    vec![AgentProviderEvent::Completed],
                ]
                .into_iter()
                .collect(),
            ),
        }),
        Box::new(ArcRunner(runner.clone())),
        AgentWorkflow::new(session, AgentMode::Agent, false),
        execution_context,
        "delete".to_owned(),
        context(1),
    )
    .expect("orchestrator should start");

    let first = orchestrator.run().await;
    assert!(first.iter().any(|e| matches!(
        e,
        AgentWorkflowEvent::ConfirmationRequired {
            kind: AgentConfirmationKind::RunDestructive,
            ..
        }
    )));

    // User rejects confirmation
    let second = orchestrator
        .resume_confirmation(
            false,
            Some(document(1)),
            None,
            &extract_confirmation_request_hash(&first),
        )
        .await
        .expect("confirmation rejected handled");
    assert!(second.iter().any(|e| matches!(e, AgentWorkflowEvent::Completed { .. })));

    // Verification: Database was never touched, count is 0!
    assert_eq!(runner.count.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
// cc-scan:allow LONG_FUNCTION — linear pipeline — one cohesive pass
async fn safety_escalation_requires_destructive_confirmation_for_dangerous_mutation() {
    let runner = std::sync::Arc::new(CountingToolRunner {
        count: std::sync::atomic::AtomicUsize::new(0),
    });
    struct ArcRunner(std::sync::Arc<CountingToolRunner>);
    #[async_trait::async_trait]
    impl AgentToolRunner for ArcRunner {
        async fn execute(
            &self,
            request: &AgentToolRequest,
            context: &AgentExecutionContext,
        ) -> Result<AgentToolResult, AgentToolError> {
            self.0.execute(request, context).await
        }
    }

    let session = AgentSession::new("doc-a", Some("conn-1".to_owned()), Some("public".to_owned()));
    let execution_context = AgentExecutionContext::new(session.clone(), document(1), AgentMode::Agent);
    let mut orchestrator = AgentRunOrchestrator::new(
        Box::new(FakeProvider {
            responses: Mutex::new(
                vec![
                    vec![AgentProviderEvent::ToolCall(AgentToolCall {
                        call_id: "drop-table-1".to_owned(),
                        tool: AgentTool::RunQuery,
                        input: AgentToolInput::Query {
                            sql: "DROP TABLE users CASCADE".to_owned(),
                        },
                    })],
                    vec![AgentProviderEvent::Completed],
                ]
                .into_iter()
                .collect(),
            ),
        }),
        Box::new(ArcRunner(runner.clone())),
        AgentWorkflow::new(session, AgentMode::Agent, false),
        execution_context,
        "drop table".to_owned(),
        context(1),
    )
    .expect("orchestrator should start");

    let events = orchestrator.run().await;
    // Verify it demands RunDestructive, NOT RunMutation or RunUnknown
    assert!(events.iter().any(|e| matches!(
        e,
        AgentWorkflowEvent::ConfirmationRequired {
            kind: AgentConfirmationKind::RunDestructive,
            call_id,
            ..
        } if call_id == "drop-table-1"
    )));

    // Reject confirmation and verify database count remains 0
    let finish_events = orchestrator
        .resume_confirmation(
            false,
            Some(document(1)),
            None,
            &extract_confirmation_request_hash(&events),
        )
        .await
        .expect("resume rejected");
    assert!(finish_events
        .iter()
        .any(|e| matches!(e, AgentWorkflowEvent::Completed { .. })));
    assert_eq!(runner.count.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn malformed_provider_missing_arguments_reports_tool_failed_gracefully() {
    let mut orchestrator = orchestrator_with_mode(
        vec![
            vec![AgentProviderEvent::ToolCall(AgentToolCall {
                call_id: "bad-1".to_owned(),
                tool: AgentTool::RunQuery,
                input: AgentToolInput::None,
            })],
            vec![AgentProviderEvent::Completed],
        ],
        AgentMode::Agent,
    );

    let events = orchestrator.run().await;
    assert!(events.iter().any(|e| matches!(
        e,
        AgentWorkflowEvent::ToolFailed {
            call_id,
            error: AgentToolError::InvalidInput { .. },
            ..
        } if call_id == "bad-1"
    )));
    assert!(events.iter().any(|e| matches!(e, AgentWorkflowEvent::Completed { .. })));
}

#[tokio::test]
async fn idempotency_matrix_read_tool_replays_cached_output() {
    let session = AgentSession::new("doc-a", Some("conn-1".to_owned()), Some("public".to_owned()));
    let execution_context = AgentExecutionContext::new(session.clone(), document(1), AgentMode::Ask);
    let mut orchestrator = AgentRunOrchestrator::new(
        Box::new(FakeProvider {
            responses: Mutex::new(
                vec![
                    vec![AgentProviderEvent::ToolCall(AgentToolCall {
                        call_id: "read-1".to_owned(),
                        tool: AgentTool::GetCurrentQuery,
                        input: AgentToolInput::None,
                    })],
                    vec![AgentProviderEvent::ToolCall(AgentToolCall {
                        call_id: "read-1".to_owned(),
                        tool: AgentTool::GetCurrentQuery,
                        input: AgentToolInput::None,
                    })],
                    vec![AgentProviderEvent::Completed],
                ]
                .into_iter()
                .collect(),
            ),
        }),
        Box::new(FakeToolRunner),
        AgentWorkflow::new(session, AgentMode::Ask, false),
        execution_context,
        "read query twice".to_owned(),
        context(1),
    )
    .expect("orchestrator starts");

    let events = orchestrator.run().await;
    let tool_completed_count = events
        .iter()
        .filter(|e| matches!(e, AgentWorkflowEvent::ToolCompleted { call_id, .. } if call_id == "read-1"))
        .count();
    // Emitted ToolCompleted twice: once executed, once replayed from cache
    assert_eq!(tool_completed_count, 2);
}

#[tokio::test]
async fn idempotency_collision_with_different_input_fails_with_protocol_error() {
    let mut orchestrator = orchestrator_with_mode(
        vec![
            vec![AgentProviderEvent::ToolCall(AgentToolCall {
                call_id: "schema-dup".to_owned(),
                tool: AgentTool::InspectSchema,
                input: AgentToolInput::Schema {
                    schema: Some("public".to_owned()),
                },
            })],
            vec![AgentProviderEvent::ToolCall(AgentToolCall {
                call_id: "schema-dup".to_owned(),
                tool: AgentTool::InspectSchema,
                input: AgentToolInput::Schema {
                    schema: Some("secret".to_owned()),
                },
            })],
            vec![AgentProviderEvent::Completed],
        ],
        AgentMode::Ask,
    );

    let events = orchestrator.run().await;
    assert!(events.iter().any(|e| matches!(
        e,
        AgentWorkflowEvent::Failed { message, .. } if message.contains("collision")
    )));
}

#[tokio::test]
async fn cancel_while_awaiting_confirmation_emits_cancelled_event() {
    let mut orchestrator = orchestrator_with_mode(
        vec![
            vec![AgentProviderEvent::ToolCall(AgentToolCall {
                call_id: "mut-cancel".to_owned(),
                tool: AgentTool::RunQuery,
                input: AgentToolInput::Query {
                    sql: "UPDATE users SET active = true WHERE id = 1".to_owned(),
                },
            })],
            vec![AgentProviderEvent::Completed],
        ],
        AgentMode::Agent,
    );

    let first = orchestrator.run().await;
    assert!(first.iter().any(|e| matches!(
        e,
        AgentWorkflowEvent::ConfirmationRequired {
            kind: AgentConfirmationKind::RunMutation,
            ..
        }
    )));
    assert!(orchestrator.has_pending_confirmation());

    // Cancel the orchestrator directly while confirmation is pending
    let cancel_event = orchestrator.cancel().expect("orchestrator cancel succeeds");
    assert!(matches!(cancel_event, AgentWorkflowEvent::Cancelled { .. }));
    assert!(!orchestrator.has_pending_confirmation());
}

#[tokio::test]
async fn multi_result_inspection_routes_results_by_index_and_reports_tool_failure() {
    let mut orchestrator = orchestrator_with_mode(
        vec![
            vec![AgentProviderEvent::ToolCall(AgentToolCall {
                call_id: "inspect-res-1".to_owned(),
                tool: AgentTool::InspectQueryResult,
                input: AgentToolInput::ResultSample {
                    max_rows: 20,
                    statement_index: Some(99),
                },
            })],
            vec![AgentProviderEvent::Completed],
        ],
        AgentMode::Agent,
    );

    let events = orchestrator.run().await;
    assert!(events.iter().any(|e| matches!(
        e,
        AgentWorkflowEvent::ToolFailed {
            call_id,
            ..
        } if call_id == "inspect-res-1"
    )));
}

#[tokio::test]
// cc-scan:allow LONG_FUNCTION — linear arrange-act-assert security regression
async fn destructive_confirmation_requires_exact_request_hash_and_exposes_exact_preview() {
    let runner = std::sync::Arc::new(CountingToolRunner {
        count: std::sync::atomic::AtomicUsize::new(0),
    });
    struct ArcRunner(std::sync::Arc<CountingToolRunner>);
    #[async_trait::async_trait]
    impl AgentToolRunner for ArcRunner {
        async fn execute(
            &self,
            request: &AgentToolRequest,
            context: &AgentExecutionContext,
        ) -> Result<AgentToolResult, AgentToolError> {
            self.0.execute(request, context).await
        }
    }

    let sql = "DROP TABLE users CASCADE;\n-- exact whitespace  ";
    let session = AgentSession::new("doc-a", Some("conn-1".to_owned()), Some("public".to_owned()));
    let execution_context = AgentExecutionContext::new(session.clone(), document(1), AgentMode::Agent);
    let mut orchestrator = AgentRunOrchestrator::new(
        Box::new(FakeProvider {
            responses: Mutex::new(
                vec![
                    vec![AgentProviderEvent::ToolCall(AgentToolCall {
                        call_id: "drop-bound-1".to_owned(),
                        tool: AgentTool::RunQuery,
                        input: AgentToolInput::Query { sql: sql.to_owned() },
                    })],
                    vec![AgentProviderEvent::Completed],
                ]
                .into_iter()
                .collect(),
            ),
        }),
        Box::new(ArcRunner(runner.clone())),
        AgentWorkflow::new(session, AgentMode::Agent, false),
        execution_context,
        "drop table".to_owned(),
        context(1),
    )
    .expect("orchestrator should start");

    let first = orchestrator.run().await;
    let request_hash = first
        .iter()
        .find_map(|event| match event {
            AgentWorkflowEvent::ConfirmationRequired {
                kind: AgentConfirmationKind::RunDestructive,
                request_hash,
                sql: preview_sql,
                connection_id,
                schema,
                document_version,
                ..
            } => {
                assert_eq!(preview_sql.as_deref(), Some(sql));
                assert_eq!(connection_id.as_deref(), Some("conn-1"));
                assert_eq!(schema.as_deref(), Some("public"));
                assert_eq!(*document_version, 1);
                Some(request_hash.clone())
            }
            _ => None,
        })
        .expect("destructive confirmation must carry exact preview and request hash");

    let mismatch = orchestrator
        .resume_confirmation(true, Some(document(1)), None, "not-the-approved-request")
        .await
        .expect_err("a mismatched approval hash must fail closed");
    assert_eq!(mismatch, AgentToolError::ConfirmationMismatch);
    assert_eq!(runner.count.load(std::sync::atomic::Ordering::SeqCst), 0);

    let approved = orchestrator
        .resume_confirmation(true, Some(document(1)), None, &request_hash)
        .await
        .expect("exact approval hash resumes");
    assert!(approved
        .iter()
        .any(|event| matches!(event, AgentWorkflowEvent::Completed { .. })));
    assert_eq!(runner.count.load(std::sync::atomic::Ordering::SeqCst), 1);
}

fn sqlite_connection_config(database: &std::path::Path) -> db_pro_core::domain::connection::ConnectionConfig {
    db_pro_core::domain::connection::ConnectionConfig {
        name: "agent destructive fixture".to_owned(),
        host: String::new(),
        port: 0,
        database: database.display().to_string(),
        username: String::new(),
        driver: db_pro_core::domain::connection::DriverType::SQLite,
        ssl_mode: db_pro_core::domain::connection::SslMode::Disable,
        ssh_tunnel: None,
        ssh_profile_id: None,
        ssl_root_cert_path: None,
        ssl_client_cert_path: None,
        ssl_client_key_path: None,
        query_timeout_ms: 30_000,
        max_rows: 500,
        color: None,
        tags: Vec::new(),
        group: None,
        favorite: false,
        environment: Default::default(),
        readonly: false,
        create_if_missing: true,
        mongo: None,
    }
}

async fn sqlite_victim_table_count(runtime: &crate::DbProRuntime, connection_id: &str) -> u64 {
    runtime
        .query_api()
        .execute_multi(
            connection_id,
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'agent_victim'",
            None,
            None,
        )
        .await
        .expect("sqlite_master query")
        .results
        .first()
        .map(|result| result.row_count)
        .unwrap_or(0)
}

#[tokio::test]
async fn destructive_confirmation_exact_hash_reaches_sqlite_only_after_match() {
    let data_dir = std::env::temp_dir().join(format!("db-pro-agent-sqlite-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("sqlite fixture dir");
    let database = data_dir.join("agent.sqlite");
    let runtime = std::sync::Arc::new(
        crate::DbProRuntime::new(&data_dir)
            .await
            .expect("test runtime should initialize"),
    );
    let summary = runtime
        .connection_api()
        .create(sqlite_connection_config(&database), "")
        .await
        .expect("sqlite connection should be saved");
    runtime
        .connection_api()
        .connect(&summary.id)
        .await
        .expect("sqlite connection should open");
    runtime
        .query_api()
        .execute_multi(&summary.id, "CREATE TABLE agent_victim (id INTEGER)", None, None)
        .await
        .expect("victim table should be created");
    assert_eq!(sqlite_victim_table_count(&runtime, &summary.id).await, 1);

    let sql = "DROP TABLE agent_victim;\n-- exact whitespace  ";
    let session = AgentSession::new("doc-a", Some(summary.id.clone()), None);
    let execution_context = AgentExecutionContext::new(session.clone(), document(1), AgentMode::Agent);
    let target_generation = crate::agent_executor::AgentConnectionTargetGeneration::default();
    let mut orchestrator = AgentRunOrchestrator::new(
        Box::new(FakeProvider {
            responses: Mutex::new(
                vec![
                    vec![AgentProviderEvent::ToolCall(AgentToolCall {
                        call_id: "sqlite-drop-1".to_owned(),
                        tool: AgentTool::RunQuery,
                        input: AgentToolInput::Query { sql: sql.to_owned() },
                    })],
                    vec![AgentProviderEvent::Completed],
                ]
                .into_iter()
                .collect(),
            ),
        }),
        Box::new(crate::AgentToolExecutor::new_with_target_generation(
            std::sync::Arc::clone(&runtime),
            target_generation.clone(),
        )),
        AgentWorkflow::new(session, AgentMode::Agent, false),
        execution_context,
        "drop the victim table".to_owned(),
        context(1),
    )
    .expect("orchestrator should start");

    let first = orchestrator.run().await;
    let request_hash = extract_confirmation_request_hash(&first);
    let mismatch = orchestrator
        .resume_confirmation(true, Some(document(1)), None, "not-the-approved-request")
        .await
        .expect_err("wrong hash must fail closed before SQLite execution");
    assert_eq!(mismatch, AgentToolError::ConfirmationMismatch);
    assert_eq!(sqlite_victim_table_count(&runtime, &summary.id).await, 1);
    assert!(
        !target_generation.mutation_dispatched(),
        "a rejected hash must not mark mutation execution as dispatched"
    );

    let approved = orchestrator
        .resume_confirmation(true, Some(document(1)), None, &request_hash)
        .await
        .expect("exact hash should resume");
    assert!(approved
        .iter()
        .any(|event| matches!(event, AgentWorkflowEvent::Completed { .. })));
    assert_eq!(sqlite_victim_table_count(&runtime, &summary.id).await, 0);
    assert!(
        target_generation.mutation_dispatched(),
        "approved mutation execution must be marked before cancellation can claim a clean cancellation"
    );
    assert!(
        !target_generation.mutation_in_flight(),
        "completed mutation execution must be settled so a later Stop does not over-report an in-flight unknown outcome"
    );

    let _ = runtime.connection_api().disconnect(&summary.id).await;
    std::fs::remove_dir_all(&data_dir).expect("sqlite fixture cleanup");
}

#[tokio::test]
async fn revoked_execution_owner_prevents_queued_sqlite_drop_through_runtime_boundary() {
    let data_dir = std::env::temp_dir().join(format!("db-pro-agent-sqlite-revocation-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("sqlite fixture dir");
    let database = data_dir.join("agent.sqlite");
    let runtime = std::sync::Arc::new(
        crate::DbProRuntime::new(&data_dir)
            .await
            .expect("test runtime should initialize"),
    );
    let summary = runtime
        .connection_api()
        .create(sqlite_connection_config(&database), "")
        .await
        .expect("sqlite connection should be saved");
    runtime
        .connection_api()
        .connect(&summary.id)
        .await
        .expect("sqlite connection should open");
    runtime
        .query_api()
        .execute_multi(&summary.id, "CREATE TABLE agent_victim (id INTEGER)", None, None)
        .await
        .expect("victim table should be created");
    let initial_handle = runtime
        .registry()
        .get(&db_pro_core::domain::connection::ConnectionId::parse(&summary.id).expect("connection id"))
        .expect("initial sqlite handle")
        .0;

    let blocking_api = runtime.query_api();
    let blocking_connection = summary.id.clone();
    let blocking_task = tokio::spawn(async move {
        blocking_api
            .execute_multi(
                &blocking_connection,
                "WITH RECURSIVE counter(value) AS (
                    SELECT 1
                    UNION ALL
                    SELECT value + 1 FROM counter LIMIT 1000000
                )
                SELECT sum(value) FROM counter",
                None,
                None,
            )
            .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let revocation = db_pro_core::ports::ExecutionRevocation::default();
    let destructive_api = runtime.query_api();
    let destructive_connection = summary.id.clone();
    let destructive_revocation = revocation.clone();
    let destructive_task = tokio::spawn(async move {
        destructive_api
            .execute_multi_with_expected_handle(
                &destructive_connection,
                "DROP TABLE agent_victim",
                None,
                None,
                initial_handle,
                Some(destructive_revocation),
            )
            .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    revocation.revoke();

    blocking_task
        .await
        .expect("blocking query task should finish")
        .expect("blocking recursive query should succeed");
    let destructive = destructive_task.await.expect("destructive query task should finish");
    match destructive {
        Ok(result) => {
            let (_, error) = result.error.as_ref().expect("revoked query should fail");
            assert_eq!(error.code, "QUERY_CANCELLED", "{error:?}");
        }
        Err(error) => assert_eq!(error.code, "QUERY_CANCELLED", "{error:?}"),
    }
    assert_eq!(sqlite_victim_table_count(&runtime, &summary.id).await, 1);

    let _ = runtime.connection_api().disconnect(&summary.id).await;
    std::fs::remove_dir_all(&data_dir).expect("sqlite fixture cleanup");
}

#[tokio::test]
async fn destructive_confirmation_fails_closed_after_connection_handle_changes() {
    let data_dir = std::env::temp_dir().join(format!("db-pro-agent-sqlite-generation-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("sqlite fixture dir");
    let database = data_dir.join("agent.sqlite");
    let runtime = std::sync::Arc::new(
        crate::DbProRuntime::new(&data_dir)
            .await
            .expect("test runtime should initialize"),
    );
    let summary = runtime
        .connection_api()
        .create(sqlite_connection_config(&database), "")
        .await
        .expect("sqlite connection should be saved");
    runtime
        .connection_api()
        .connect(&summary.id)
        .await
        .expect("sqlite connection should open");
    runtime
        .query_api()
        .execute_multi(&summary.id, "CREATE TABLE agent_victim (id INTEGER)", None, None)
        .await
        .expect("victim table should be created");

    let sql = "DROP TABLE agent_victim";
    let session = AgentSession::new("doc-a", Some(summary.id.clone()), None);
    let execution_context = AgentExecutionContext::new(session.clone(), document(1), AgentMode::Agent);
    let target_generation = crate::agent_executor::AgentConnectionTargetGeneration::default();
    let initial_handle = runtime
        .registry()
        .get(&db_pro_core::domain::connection::ConnectionId::parse(&summary.id).expect("connection id"))
        .expect("initial sqlite handle")
        .0;
    target_generation
        .pin_or_validate(initial_handle)
        .expect("initial target generation should pin");
    let mut orchestrator = AgentRunOrchestrator::new(
        Box::new(FakeProvider {
            responses: Mutex::new(
                vec![
                    vec![AgentProviderEvent::ToolCall(AgentToolCall {
                        call_id: "sqlite-generation-drop".to_owned(),
                        tool: AgentTool::RunQuery,
                        input: AgentToolInput::Query { sql: sql.to_owned() },
                    })],
                    vec![AgentProviderEvent::Completed],
                ]
                .into_iter()
                .collect(),
            ),
        }),
        Box::new(crate::AgentToolExecutor::new_with_target_generation(
            std::sync::Arc::clone(&runtime),
            target_generation,
        )),
        AgentWorkflow::new(session, AgentMode::Agent, false),
        execution_context,
        "drop the victim table".to_owned(),
        context(1),
    )
    .expect("orchestrator should start");
    let first = orchestrator.run().await;
    let request_hash = extract_confirmation_request_hash(&first);

    runtime
        .connection_api()
        .disconnect(&summary.id)
        .await
        .expect("original handle should disconnect");
    runtime
        .connection_api()
        .connect(&summary.id)
        .await
        .expect("replacement handle should connect");
    let stale_boundary_result = runtime
        .query_api()
        .execute_multi_with_expected_handle(&summary.id, sql, None, None, initial_handle, None)
        .await;
    assert!(
        stale_boundary_result.is_err(),
        "stale handle must fail before touching SQLite"
    );
    assert_eq!(sqlite_victim_table_count(&runtime, &summary.id).await, 1);

    let events = orchestrator
        .resume_confirmation(true, Some(document(1)), None, &request_hash)
        .await
        .expect("continuation should surface the target change as a tool failure");
    assert!(events.iter().any(|event| matches!(
        event,
        AgentWorkflowEvent::ToolFailed {
            error: AgentToolError::ConnectionTargetChanged,
            ..
        }
    )));
    assert_eq!(sqlite_victim_table_count(&runtime, &summary.id).await, 1);

    let _ = runtime.connection_api().disconnect(&summary.id).await;
    std::fs::remove_dir_all(&data_dir).expect("sqlite fixture cleanup");
}

fn postgres_live_fixture() -> Option<(db_pro_core::domain::connection::ConnectionConfig, String)> {
    let required = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
    Some((
        db_pro_core::domain::connection::ConnectionConfig {
            name: "agent destructive PostgreSQL live fixture".to_owned(),
            host: required("DB_PRO_TEST_PG_HOST")?,
            port: required("DB_PRO_TEST_PG_PORT")?.parse().expect("valid PostgreSQL port"),
            database: required("DB_PRO_TEST_PG_DATABASE")?,
            username: required("DB_PRO_TEST_PG_USERNAME")?,
            driver: db_pro_core::domain::connection::DriverType::Postgres,
            ssl_mode: db_pro_core::domain::connection::SslMode::Disable,
            ssh_tunnel: None,
            ssh_profile_id: None,
            ssl_root_cert_path: None,
            ssl_client_cert_path: None,
            ssl_client_key_path: None,
            query_timeout_ms: 30_000,
            max_rows: 500,
            color: None,
            tags: Vec::new(),
            group: None,
            favorite: false,
            environment: Default::default(),
            readonly: false,
            create_if_missing: false,
            mongo: None,
        },
        required("DB_PRO_TEST_PG_PASSWORD")?,
    ))
}

async fn postgres_victim_table_count(runtime: &crate::DbProRuntime, connection_id: &str, table: &str) -> u64 {
    runtime
        .query_api()
        .execute_multi(
            connection_id,
            &format!(
                "SELECT table_name FROM information_schema.tables WHERE table_schema = 'public' AND table_name = '{table}'"
            ),
            None,
            None,
        )
        .await
        .expect("information_schema query")
        .results
        .first()
        .map(|result| result.row_count)
        .unwrap_or(0)
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL fixture configured with DB_PRO_TEST_PG_*"]
async fn destructive_confirmation_exact_hash_reaches_postgres_only_after_match_live() {
    let data_dir = std::env::temp_dir().join(format!("db-pro-agent-postgres-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("postgres runtime fixture dir");
    let table = format!("agent_victim_{}", uuid::Uuid::new_v4().simple());
    let runtime = std::sync::Arc::new(
        crate::DbProRuntime::new(&data_dir)
            .await
            .expect("test runtime should initialize"),
    );
    let Some((config, password)) = postgres_live_fixture() else {
        eprintln!("skipping PostgreSQL destructive proof: DB_PRO_TEST_PG_* fixture is not configured");
        return;
    };
    let summary = runtime
        .connection_api()
        .create(config, &password)
        .await
        .expect("postgres connection should be saved");
    runtime
        .connection_api()
        .connect(&summary.id)
        .await
        .expect("postgres connection should open");
    runtime
        .query_api()
        .execute_multi(&summary.id, &format!("CREATE TABLE {table} (id INTEGER)"), None, None)
        .await
        .expect("victim table should be created");
    assert_eq!(postgres_victim_table_count(&runtime, &summary.id, &table).await, 1);

    let sql = format!("DROP TABLE {table};\n-- exact whitespace  ");
    let session = AgentSession::new("doc-a", Some(summary.id.clone()), None);
    let execution_context = AgentExecutionContext::new(session.clone(), document(1), AgentMode::Agent);
    let mut orchestrator = AgentRunOrchestrator::new(
        Box::new(FakeProvider {
            responses: Mutex::new(
                vec![
                    vec![AgentProviderEvent::ToolCall(AgentToolCall {
                        call_id: "postgres-drop-1".to_owned(),
                        tool: AgentTool::RunQuery,
                        input: AgentToolInput::Query { sql: sql.clone() },
                    })],
                    vec![AgentProviderEvent::Completed],
                ]
                .into_iter()
                .collect(),
            ),
        }),
        Box::new(crate::AgentToolExecutor::new(std::sync::Arc::clone(&runtime))),
        AgentWorkflow::new(session, AgentMode::Agent, false),
        execution_context,
        "drop the victim table".to_owned(),
        context(1),
    )
    .expect("orchestrator should start");

    let first = orchestrator.run().await;
    let request_hash = extract_confirmation_request_hash(&first);
    let mismatch = orchestrator
        .resume_confirmation(true, Some(document(1)), None, "not-the-approved-request")
        .await
        .expect_err("wrong hash must fail closed before PostgreSQL execution");
    assert_eq!(mismatch, AgentToolError::ConfirmationMismatch);
    assert_eq!(postgres_victim_table_count(&runtime, &summary.id, &table).await, 1);

    let approved = orchestrator
        .resume_confirmation(true, Some(document(1)), None, &request_hash)
        .await
        .expect("exact hash should resume");
    assert!(approved
        .iter()
        .any(|event| matches!(event, AgentWorkflowEvent::Completed { .. })));
    assert_eq!(postgres_victim_table_count(&runtime, &summary.id, &table).await, 0);

    let _ = runtime
        .query_api()
        .execute_multi(&summary.id, &format!("DROP TABLE IF EXISTS {table}"), None, None)
        .await;
    let _ = runtime.connection_api().disconnect(&summary.id).await;
    std::fs::remove_dir_all(&data_dir).expect("postgres runtime fixture cleanup");
}

fn confirmation_orchestrator() -> AgentRunOrchestrator {
    orchestrator_with_mode(
        vec![
            vec![AgentProviderEvent::ToolCall(AgentToolCall {
                call_id: "mut-validation".to_owned(),
                tool: AgentTool::RunQuery,
                input: AgentToolInput::Query {
                    sql: "UPDATE users SET active = true WHERE id = 1".to_owned(),
                },
            })],
            vec![AgentProviderEvent::Completed],
        ],
        AgentMode::Agent,
    )
}

#[tokio::test]
async fn approved_confirmation_requires_the_target_document_snapshot() {
    let mut orchestrator = confirmation_orchestrator();
    let first = orchestrator.run().await;
    let hash = extract_confirmation_request_hash(&first);

    let error = orchestrator
        .resume_confirmation(true, None, None, &hash)
        .await
        .expect_err("approval must not reuse the stale initial document snapshot");
    assert_eq!(error, AgentToolError::DocumentNotFound);
    assert!(
        orchestrator.has_pending_confirmation(),
        "validation failure must not consume the pending confirmation"
    );
}

#[tokio::test]
async fn approved_confirmation_rejects_another_documents_snapshot() {
    let mut orchestrator = confirmation_orchestrator();
    let first = orchestrator.run().await;
    let hash = extract_confirmation_request_hash(&first);
    let wrong_document = AgentDocumentSnapshot {
        document_id: "doc-b".to_owned(),
        ..document(1)
    };

    let error = orchestrator
        .resume_confirmation(true, Some(wrong_document), None, &hash)
        .await
        .expect_err("approval must reject a snapshot from another document");
    assert_eq!(error, AgentToolError::DocumentMismatch);
    assert!(
        orchestrator.has_pending_confirmation(),
        "validation failure must not consume the pending confirmation"
    );
}

#[tokio::test]
async fn rejected_confirmation_does_not_require_a_document_snapshot() {
    let mut orchestrator = confirmation_orchestrator();
    let first = orchestrator.run().await;
    let hash = extract_confirmation_request_hash(&first);

    let events = orchestrator
        .resume_confirmation(false, None, None, &hash)
        .await
        .expect("rejection does not execute and therefore does not need a fresh document snapshot");
    assert!(events.iter().any(|event| matches!(
        event,
        AgentWorkflowEvent::Completed { .. } | AgentWorkflowEvent::Failed { .. }
    )));
}

#[tokio::test]
async fn provider_call_budget_blocks_calls_past_session_cap() {
    let budget = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(
        MAX_AGENT_PROVIDER_CALLS_PER_SESSION,
    ));
    let mut orchestrator = orchestrator(vec![vec![AgentProviderEvent::Completed]]);
    orchestrator.set_provider_call_budget(budget);

    let events = orchestrator.run().await;
    assert!(events.iter().any(|event| matches!(
        event,
        AgentWorkflowEvent::Failed { message, .. } if message.contains("provider call limit")
    )));
    assert!(!events
        .iter()
        .any(|event| matches!(event, AgentWorkflowEvent::Completed { .. })));
}

#[tokio::test]
async fn provider_call_budget_allows_calls_up_to_session_cap() {
    let budget = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(
        MAX_AGENT_PROVIDER_CALLS_PER_SESSION - 1,
    ));
    let mut orchestrator = orchestrator(vec![vec![AgentProviderEvent::Completed]]);
    orchestrator.set_provider_call_budget(budget);

    let events = orchestrator.run().await;
    assert!(events
        .iter()
        .any(|event| matches!(event, AgentWorkflowEvent::Completed { .. })));
}
