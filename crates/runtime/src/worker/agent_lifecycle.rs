use std::time::Duration;

use tokio_util::sync::CancellationToken;

use crate::{agent_executor::AgentConnectionTargetGeneration, AgentRunOrchestrator, AgentWorkflowEvent};

use super::*;

pub(super) type AgentRunMap = Arc<Mutex<HashMap<AgentRunId, AgentRunOrchestrator>>>;
/// Per-session external-LLM call counters shared by every run of a session,
/// so the provider-call cap survives across runs (#630).
pub(super) type AgentProviderCallMap =
    Arc<Mutex<HashMap<db_pro_core::domain::agent::AgentSessionId, Arc<std::sync::atomic::AtomicUsize>>>>;

#[derive(Clone)]
pub(super) struct AgentTargetGenerationEntry {
    pub(super) connection_id: Option<String>,
    pub(super) generation: AgentConnectionTargetGeneration,
}

pub(super) type AgentTargetGenerationMap = Arc<Mutex<HashMap<AgentRunId, AgentTargetGenerationEntry>>>;

pub(super) struct AgentCancellation {
    pub(super) task_id: uuid::Uuid,
    pub(super) token: CancellationToken,
    pub(super) session_id: db_pro_core::domain::agent::AgentSessionId,
    pub(super) document_id: String,
    pub(super) connection_id: Option<String>,
}

pub(super) type AgentCancellationMap = Arc<Mutex<HashMap<AgentRunId, AgentCancellation>>>;

#[derive(Clone, Copy, Default)]
pub(super) struct AgentMutationState {
    pub(super) dispatched: bool,
    pub(super) in_flight: bool,
}

impl AgentMutationState {
    pub(super) fn from_generation(generation: &AgentConnectionTargetGeneration) -> Self {
        Self {
            dispatched: generation.mutation_dispatched(),
            in_flight: generation.mutation_in_flight(),
        }
    }

    pub(super) fn stop_message(self) -> Option<&'static str> {
        if self.in_flight {
            return Some(
                "Stop was requested while database mutation execution was in flight; execution outcome is unknown and the mutation may have committed.",
            );
        }
        if self.dispatched {
            return Some(
                "Stop was requested after database mutation execution had been dispatched; inspect the target database state before retrying.",
            );
        }
        None
    }

    fn invalidation_message(self) -> Option<&'static str> {
        if self.in_flight {
            return Some(
                "database mutation execution was in flight when the target changed; execution outcome is unknown and the mutation may have committed",
            );
        }
        if self.dispatched {
            return Some(
                "database mutation execution had been dispatched before the target changed; inspect the target database state before retrying",
            );
        }
        None
    }
}

pub(super) fn agent_stop_terminal_event(
    run_id: AgentRunId,
    session_id: db_pro_core::domain::agent::AgentSessionId,
    document_id: String,
    mutation_state: AgentMutationState,
    clean_cancelled: AgentWorkflowEvent,
) -> AgentWorkflowEvent {
    if let Some(message) = mutation_state.stop_message() {
        return AgentWorkflowEvent::Failed {
            run_id,
            session_id,
            document_id,
            message: message.to_owned(),
        };
    }
    clean_cancelled
}

fn agent_target_invalidated_event(
    run_id: AgentRunId,
    session_id: db_pro_core::domain::agent::AgentSessionId,
    document_id: String,
    backend_cancel_error: Option<&str>,
    mutation_state: AgentMutationState,
) -> AgentWorkflowEvent {
    let message = if let Some(error) = backend_cancel_error {
        format!(
            "Agent confirmation was invalidated because the target connection changed or disconnected; database cancellation could not be confirmed and the execution outcome is unknown: {error}"
        )
    } else if let Some(mutation_message) = mutation_state.invalidation_message() {
        format!(
            "Agent confirmation was invalidated because the target connection changed or disconnected; {mutation_message}."
        )
    } else {
        "Agent confirmation was invalidated because the target connection changed or disconnected.".to_owned()
    };
    AgentWorkflowEvent::Failed {
        run_id,
        session_id,
        document_id,
        message,
    }
}

pub(super) async fn cancel_agent_connection_backend(
    runtime: &Arc<DbProRuntime>,
    connection_id: &str,
) -> Option<String> {
    match tokio::time::timeout(
        Duration::from_secs(2),
        runtime.query_api().cancel_revocable(connection_id),
    )
    .await
    {
        Ok(Ok(())) => None,
        Ok(Err(error)) => Some(error.message),
        Err(_) => Some("timed out while waiting for database cancellation".to_owned()),
    }
}

pub(super) fn connection_has_active_agent_cancellation(
    agent_cancellations: &AgentCancellationMap,
    connection_id: &str,
) -> bool {
    agent_cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .values()
        .any(|cancellation| cancellation.connection_id.as_deref() == Some(connection_id))
}

pub(super) fn revoke_agent_target_generations_for_connection(
    target_generations: &AgentTargetGenerationMap,
    connection_id: &str,
) -> HashMap<AgentRunId, AgentMutationState> {
    let mut mutation_states = HashMap::new();
    target_generations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .retain(|run_id, entry| {
            if entry.connection_id.as_deref() != Some(connection_id) {
                return true;
            }
            entry.generation.revoke();
            mutation_states.insert(*run_id, AgentMutationState::from_generation(&entry.generation));
            false
        });
    mutation_states
}

pub(super) fn invalidate_agent_runs_for_connection(
    agent_runs: &AgentRunMap,
    agent_cancellations: &AgentCancellationMap,
    connection_id: &str,
    backend_cancel_error: Option<&str>,
    mutation_states: &HashMap<AgentRunId, AgentMutationState>,
) -> Vec<AgentWorkflowEvent> {
    let mut invalidated = Vec::new();
    agent_cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .retain(|run_id, cancellation| {
            if cancellation.connection_id.as_deref() != Some(connection_id) {
                return true;
            }
            cancellation.token.cancel();
            invalidated.push(agent_target_invalidated_event(
                *run_id,
                cancellation.session_id,
                cancellation.document_id.clone(),
                backend_cancel_error,
                mutation_states.get(run_id).copied().unwrap_or_default(),
            ));
            false
        });
    agent_runs
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .retain(|run_id, orchestrator| {
            let session = orchestrator.workflow().session();
            if session.connection_id.as_deref() != Some(connection_id) {
                return true;
            }
            invalidated.push(agent_target_invalidated_event(
                *run_id,
                session.id,
                session.document_id.clone(),
                None,
                mutation_states.get(run_id).copied().unwrap_or_default(),
            ));
            false
        });
    invalidated
}

pub(super) fn current_connection_handle(runtime: &Arc<DbProRuntime>, connection_id: Option<&str>) -> Option<u64> {
    let parsed = db_pro_core::domain::connection::ConnectionId::parse(connection_id?).ok()?;
    runtime.registry().get(&parsed).map(|handle| handle.0)
}

pub(super) fn register_agent_cancellation(
    cancellations: &AgentCancellationMap,
    run_id: AgentRunId,
    session_id: db_pro_core::domain::agent::AgentSessionId,
    document_id: String,
    connection_id: Option<String>,
) -> (uuid::Uuid, CancellationToken) {
    let task_id = uuid::Uuid::new_v4();
    let token = CancellationToken::new();
    cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(
            run_id,
            AgentCancellation {
                task_id,
                token: token.clone(),
                session_id,
                document_id,
                connection_id,
            },
        );
    (task_id, token)
}

pub(super) fn remove_agent_cancellation_if_current(
    cancellations: &AgentCancellationMap,
    run_id: AgentRunId,
    task_id: uuid::Uuid,
) {
    let mut entries = cancellations.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if entries.get(&run_id).is_some_and(|entry| entry.task_id == task_id) {
        entries.remove(&run_id);
    }
}

fn target_generation_is_current(
    runtime: &Arc<DbProRuntime>,
    generation: Option<AgentConnectionTargetGeneration>,
    connection_id: Option<&str>,
) -> bool {
    let Some(generation) = generation else {
        return false;
    };
    generation.is_current_for_execution(current_connection_handle(runtime, connection_id))
}

pub(super) struct AgentRunParkingContext {
    pub(super) runtime: Arc<DbProRuntime>,
    pub(super) event_tx: mpsc::Sender<RuntimeEvent>,
    pub(super) agent_runs: AgentRunMap,
    pub(super) target_generations: AgentTargetGenerationMap,
}

#[doc(hidden)]
#[derive(Debug)]
pub struct CompletedAgentRun {
    pub(super) orchestrator: AgentRunOrchestrator,
    pub(super) run_id: AgentRunId,
    pub(super) session_id: db_pro_core::domain::agent::AgentSessionId,
    pub(super) document_id: String,
    pub(super) connection_id: Option<String>,
    pub(super) target_generation: AgentConnectionTargetGeneration,
    pub(super) request_id: RuntimeRequestId,
}

pub(super) async fn park_completed_agent_run(
    context: &AgentRunParkingContext,
    completed: CompletedAgentRun,
    cancel_requested: bool,
) -> bool {
    let CompletedAgentRun {
        orchestrator,
        run_id,
        session_id,
        document_id,
        connection_id,
        target_generation,
        request_id,
    } = completed;
    if orchestrator.has_pending_confirmation() && cancel_requested {
        let mutation_state = AgentMutationState::from_generation(&target_generation);
        let clean_cancelled = AgentWorkflowEvent::Cancelled {
            run_id,
            session_id,
            document_id: document_id.clone(),
        };
        let event = agent_stop_terminal_event(run_id, session_id, document_id, mutation_state, clean_cancelled);
        let _ = context
            .event_tx
            .send(RuntimeEvent::AgentWorkflow { request_id, event })
            .await;
        return false;
    }
    let invalidated_event = if orchestrator.has_pending_confirmation() {
        let mut generations = context
            .target_generations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if target_generation_is_current(
            &context.runtime,
            Some(target_generation.clone()),
            connection_id.as_deref(),
        ) {
            generations.insert(
                run_id,
                AgentTargetGenerationEntry {
                    connection_id: connection_id.clone(),
                    generation: target_generation,
                },
            );
            context
                .agent_runs
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(run_id, orchestrator);
            None
        } else {
            generations.remove(&run_id);
            Some(agent_target_invalidated_event(
                run_id,
                session_id,
                document_id,
                None,
                AgentMutationState::from_generation(&target_generation),
            ))
        }
    } else {
        context
            .target_generations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&run_id);
        None
    };
    if let Some(event) = invalidated_event {
        let _ = context
            .event_tx
            .send(RuntimeEvent::AgentWorkflow { request_id, event })
            .await;
        return false;
    }
    true
}
