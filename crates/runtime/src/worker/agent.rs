use db_pro_core::domain::agent::{AgentDocumentSnapshot, AgentMode, AgentRunId, AgentSession, AgentToolOutput};
use db_pro_core::domain::agent_context::AgentContext as StructuredAgentContext;
use db_pro_core::domain::agent_workflow::{AgentExecutionContext, AgentWorkflow};

use crate::{
    agent_executor::AgentConnectionTargetGeneration, AgentRunOrchestrator, AgentToolExecutor, AgentWorkflowEvent,
};

use super::agent_lifecycle::{
    agent_stop_terminal_event, cancel_agent_connection_backend, current_connection_handle, park_completed_agent_run,
    register_agent_cancellation, remove_agent_cancellation_if_current, AgentCancellation, AgentMutationState,
    AgentRunParkingContext, AgentTargetGenerationEntry, CompletedAgentRun,
};
use super::*;

pub(super) struct StartAgentWorkflowArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) prompt: String,
    pub(super) session: AgentSession,
    pub(super) document: AgentDocumentSnapshot,
    pub(super) mode: AgentMode,
    pub(super) allow_read_only_auto_run: bool,
    pub(super) context: StructuredAgentContext,
}

pub(super) struct ContinueAgentWorkflowArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) run_id: AgentRunId,
    pub(super) approved: bool,
    pub(super) current_document: Option<AgentDocumentSnapshot>,
    pub(super) applied_patch: Option<AgentToolOutput>,
    pub(super) confirmation_request_hash: String,
}

impl Worker {
    pub(super) async fn handle_agent_completion(
        &mut self,
        completed: CompletedAgentRun,
        events: Vec<AgentWorkflowEvent>,
    ) {
        let request_id = completed.request_id;
        self.agent_start_requests.remove(&request_id);
        let parking = AgentRunParkingContext {
            runtime: Arc::clone(&self.runtime),
            event_tx: self.event_tx.clone(),
            agent_runs: Arc::clone(&self.agent_runs),
            target_generations: Arc::clone(&self.agent_target_generations),
        };
        let cancel_requested = self.agent_cancellation_intents.remove(&completed.run_id);
        if park_completed_agent_run(&parking, completed, cancel_requested).await {
            send_agent_workflow_events(&self.event_tx, request_id, events).await;
        }
    }

    pub(super) async fn start_agent_workflow(&mut self, args: StartAgentWorkflowArgs) {
        let request_id = args.request_id;
        let provider = self
            .codex_provider
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let Some(provider) = provider else {
            let _ = self
                .event_tx
                .send(RuntimeEvent::AgentFailed {
                    request_id,
                    message: "AI provider is not configured. Open Agent settings and enter an API key.".to_owned(),
                })
                .await;
            return;
        };
        let Some((orchestrator, target_generation)) = self.build_agent_orchestrator(provider, args) else {
            let _ = self
                .event_tx
                .send(RuntimeEvent::AgentFailed {
                    request_id,
                    message: "Agent workflow could not start because its document is unavailable.".to_owned(),
                })
                .await;
            return;
        };
        let run_id = match orchestrator.run_id() {
            Ok(run_id) => run_id,
            Err(error) => {
                let _ = self
                    .event_tx
                    .send(RuntimeEvent::AgentFailed {
                        request_id,
                        message: error.to_string(),
                    })
                    .await;
                return;
            }
        };
        let session_id = orchestrator.workflow().session().id;
        let document_id = orchestrator.workflow().session().document_id.clone();
        let connection_id = orchestrator.workflow().session().connection_id.clone();
        self.spawn_agent_run(CompletedAgentRun {
            orchestrator,
            run_id,
            session_id,
            document_id,
            connection_id,
            target_generation,
            request_id,
        });
    }

    fn build_agent_orchestrator(
        &self,
        provider: CodexProvider,
        args: StartAgentWorkflowArgs,
    ) -> Option<(AgentRunOrchestrator, AgentConnectionTargetGeneration)> {
        let StartAgentWorkflowArgs {
            prompt,
            session,
            document,
            mode,
            allow_read_only_auto_run,
            context,
            ..
        } = args;
        let workflow = AgentWorkflow::new(session.clone(), mode, allow_read_only_auto_run);
        let initial_connection_id = session.connection_id.clone();
        let execution_context = AgentExecutionContext::new(session, document, mode);
        let target_generation = AgentConnectionTargetGeneration::default();
        if let Some(handle) = current_connection_handle(&self.runtime, initial_connection_id.as_deref()) {
            let _ = target_generation.pin_or_validate(handle);
        }
        let mut orchestrator = AgentRunOrchestrator::new(
            Box::new(provider),
            Box::new(AgentToolExecutor::new_with_target_generation(
                Arc::clone(&self.runtime),
                target_generation.clone(),
            )),
            workflow,
            execution_context,
            prompt,
            context,
        )
        .ok()?;
        let provider_call_budget = self
            .agent_provider_calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entry(orchestrator.workflow().session().id)
            .or_default()
            .clone();
        orchestrator.set_provider_call_budget(provider_call_budget);
        Some((orchestrator, target_generation))
    }

    fn spawn_agent_run(&mut self, mut run: CompletedAgentRun) {
        let run_id = run.run_id;
        self.agent_start_requests.insert(run.request_id, run_id);
        self.agent_target_generations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                run_id,
                AgentTargetGenerationEntry {
                    connection_id: run.connection_id.clone(),
                    generation: run.target_generation.clone(),
                },
            );
        let task_cancellations = Arc::clone(&self.agent_cancellations);
        let task_command_tx = self.agent_completion_tx.clone();
        let (cancellation_task_id, cancellation_token) = register_agent_cancellation(
            &self.agent_cancellations,
            run_id,
            run.session_id,
            run.document_id.clone(),
            run.connection_id.clone(),
        );
        tokio::spawn(async move {
            let outcome = tokio::select! {
                biased;
                _ = cancellation_token.cancelled() => None,
                events = run.orchestrator.run() => Some(events),
            };
            remove_agent_cancellation_if_current(&task_cancellations, run_id, cancellation_task_id);
            if let Some(events) = outcome {
                let _ = task_command_tx
                    .send(RuntimeCommand::ParkCompletedAgentRun {
                        completed: Box::new(run),
                        events,
                    })
                    .await;
            }
        });
    }

    pub(super) async fn continue_agent_workflow(&self, args: ContinueAgentWorkflowArgs) {
        let ContinueAgentWorkflowArgs { request_id, run_id, .. } = args;
        let Some(orchestrator) = self
            .agent_runs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&run_id)
        else {
            let _ = self
                .event_tx
                .send(RuntimeEvent::AgentFailed {
                    request_id,
                    message: format!("Agent run {run_id:?} is no longer active."),
                })
                .await;
            return;
        };
        let session_id = orchestrator.workflow().session().id;
        let document_id = orchestrator.workflow().session().document_id.clone();
        let connection_id = orchestrator.workflow().session().connection_id.clone();
        let Some(target_generation) = self
            .agent_target_generations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&run_id)
            .map(|entry| entry.generation.clone())
        else {
            let _ = self
                .event_tx
                .send(RuntimeEvent::AgentFailed {
                    request_id,
                    message: format!("Agent run {run_id:?} target connection changed before continuation."),
                })
                .await;
            return;
        };
        self.spawn_agent_continuation(
            CompletedAgentRun {
                orchestrator,
                run_id,
                session_id,
                document_id,
                connection_id,
                target_generation,
                request_id,
            },
            args,
        );
    }

    fn spawn_agent_continuation(&self, mut run: CompletedAgentRun, args: ContinueAgentWorkflowArgs) {
        let ContinueAgentWorkflowArgs {
            approved,
            current_document,
            applied_patch,
            confirmation_request_hash,
            ..
        } = args;
        let run_id = run.run_id;
        let request_id = run.request_id;
        let event_tx = self.event_tx.clone();
        let task_cancellations = Arc::clone(&self.agent_cancellations);
        let task_command_tx = self.agent_completion_tx.clone();
        let task_target_generations = Arc::clone(&self.agent_target_generations);
        let (cancellation_task_id, cancellation_token) = register_agent_cancellation(
            &self.agent_cancellations,
            run_id,
            run.session_id,
            run.document_id.clone(),
            run.connection_id.clone(),
        );
        tokio::spawn(async move {
            let outcome = tokio::select! {
                biased;
                _ = cancellation_token.cancelled() => None,
                result = run.orchestrator.resume_confirmation(
                    approved,
                    current_document,
                    applied_patch,
                    &confirmation_request_hash,
                ) => Some(result),
            };
            remove_agent_cancellation_if_current(&task_cancellations, run_id, cancellation_task_id);
            if let Some(result) = outcome {
                match result {
                    Ok(events) => {
                        let _ = task_command_tx
                            .send(RuntimeCommand::ParkCompletedAgentRun {
                                completed: Box::new(run),
                                events,
                            })
                            .await;
                    }
                    Err(error) => {
                        let _ = event_tx
                            .send(RuntimeEvent::AgentFailed {
                                request_id,
                                message: error.to_string(),
                            })
                            .await;
                        task_target_generations
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .remove(&run_id);
                    }
                }
            }
        });
    }

    pub(super) async fn cancel_agent_workflow(&mut self, request_id: RuntimeRequestId, run_id: AgentRunId) {
        let mutation_state = if let Some(entry) = self
            .agent_target_generations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&run_id)
        {
            entry.generation.revoke();
            AgentMutationState::from_generation(&entry.generation)
        } else {
            AgentMutationState::default()
        };
        let cancellation = self
            .agent_cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&run_id);
        if let Some(cancellation) = cancellation {
            let event = self.stop_active_agent_run(run_id, cancellation, mutation_state).await;
            let _ = self
                .event_tx
                .send(RuntimeEvent::AgentWorkflow { request_id, event })
                .await;
            return;
        }
        let Some(mut orchestrator) = self
            .agent_runs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&run_id)
        else {
            // The executing task removes its cancellation registration just before
            // publishing completion. If Stop arrives in that handoff window, remember
            // the intent so a simultaneous confirmation can never be parked.
            self.agent_cancellation_intents.insert(run_id);
            let _ = self
                .event_tx
                .send(RuntimeEvent::AgentFailed {
                    request_id,
                    message: format!("Agent run {run_id:?} is no longer active."),
                })
                .await;
            return;
        };
        let session_id = orchestrator.workflow().session().id;
        let document_id = orchestrator.workflow().session().document_id.clone();
        match orchestrator.cancel() {
            Ok(event) => {
                let event = agent_stop_terminal_event(run_id, session_id, document_id, mutation_state, event);
                let _ = self
                    .event_tx
                    .send(RuntimeEvent::AgentWorkflow { request_id, event })
                    .await;
            }
            Err(error) => {
                let _ = self
                    .event_tx
                    .send(RuntimeEvent::AgentFailed {
                        request_id,
                        message: error.to_string(),
                    })
                    .await;
            }
        }
    }

    async fn stop_active_agent_run(
        &self,
        run_id: AgentRunId,
        cancellation: AgentCancellation,
        mutation_state: AgentMutationState,
    ) -> AgentWorkflowEvent {
        // Signal the backend before dropping the in-flight future. Dropping first
        // removes the published PostgreSQL backend pid, so a late cancel can report
        // success without interrupting a lock-waiting destructive statement.
        // Guard the token so abandoning this await still cancels the spawned task.
        // Calling cancel again on the normal return path is intentional and idempotent.
        struct CancelTokenOnDrop(tokio_util::sync::CancellationToken);
        impl Drop for CancelTokenOnDrop {
            fn drop(&mut self) {
                self.0.cancel();
            }
        }
        let _cancel_on_drop = CancelTokenOnDrop(cancellation.token.clone());
        let backend_cancel_error = if let Some(connection_id) = cancellation.connection_id.clone() {
            cancel_agent_connection_backend(&self.runtime, &connection_id).await
        } else {
            None
        };
        cancellation.token.cancel();
        if let Some(error) = backend_cancel_error {
            return AgentWorkflowEvent::Failed {
                run_id,
                session_id: cancellation.session_id,
                document_id: cancellation.document_id,
                message: format!(
                    "Database cancellation could not be confirmed; execution outcome is unknown: {}",
                    error
                ),
            };
        }
        let clean_cancelled = AgentWorkflowEvent::Cancelled {
            run_id,
            session_id: cancellation.session_id,
            document_id: cancellation.document_id.clone(),
        };
        agent_stop_terminal_event(
            run_id,
            cancellation.session_id,
            cancellation.document_id,
            mutation_state,
            clean_cancelled,
        )
    }

    pub(super) async fn forget_agent(&self, request_id: RuntimeRequestId) -> bool {
        let event = match self.runtime.delete_agent_api_key().await {
            Ok(()) => {
                *self
                    .codex_provider
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                tracing::info!("AI provider key forgotten");
                RuntimeEvent::AgentForgotten { request_id }
            }
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: format!("could not forget Agent API key: {error}"),
            },
        };
        self.event_tx.send(event).await.is_ok()
    }

    pub(super) async fn configure_agent(&self, request_id: RuntimeRequestId, api_key: String) {
        let api_key = api_key.trim().to_owned();
        // Build the new provider (Groq if key looks like one, else OpenAI).
        let event = match CodexProvider::from_api_key(api_key.clone()) {
            Ok(new_provider) => match self.runtime.store_agent_api_key(&api_key).await {
                Ok(()) => {
                    let provider_name = new_provider.provider_name().to_owned();
                    let detail = format!("{provider_name} Responses API · SQL drafts stay unexecuted");
                    *self
                        .codex_provider
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(new_provider);
                    tracing::info!(provider = provider_name, "AI provider reconfigured");
                    RuntimeEvent::AgentConfigured {
                        request_id,
                        provider: provider_name,
                        detail,
                    }
                }
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: format!("could not save Agent API key: {error}"),
                },
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: format!("AI provider configuration rejected: {error}"),
            },
        };
        let _ = self.event_tx.send(event).await;
    }
}

async fn send_agent_workflow_events(
    event_tx: &mpsc::Sender<RuntimeEvent>,
    request_id: RuntimeRequestId,
    events: Vec<AgentWorkflowEvent>,
) {
    for event in events {
        if event_tx
            .send(RuntimeEvent::AgentWorkflow { request_id, event })
            .await
            .is_err()
        {
            break;
        }
    }
}
