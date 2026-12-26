use db_pro_core::domain::agent::{AgentSessionState, AgentTool};
use db_pro_core::domain::agent_workflow::AgentWorkflowEvent;
use db_pro_protocol::{RequestId, UiEvent};
use gpui_kit::Context;

use super::model::{
    tool_label, AgentActivity, AgentActivityStatus, AgentMessageRole, AgentPendingConfirmation, AgentThreadMessage,
};
use super::AgentPanel;

impl AgentPanel {
    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::AgentProviderReady { provider, detail } => {
                self.provider_configured = Some(provider != "Offline draft");
                self.provider_label = provider.clone();
                self.provider_detail = detail.clone();
                true
            }
            UiEvent::AgentConfigured {
                request_id,
                provider,
                detail,
            } if self.configure_request == Some(*request_id) => {
                self.configure_request = None;
                self.provider_configured = Some(true);
                self.provider_label = provider.clone();
                self.provider_detail = detail.clone();
                self.settings_open = false;
                self.notice = Some(format!("{provider} API key saved · provider active"));
                true
            }
            UiEvent::AgentForgotten { request_id } if self.configure_request == Some(*request_id) => {
                self.configure_request = None;
                self.provider_configured = Some(false);
                self.provider_label = "Offline draft".to_owned();
                self.provider_detail = "AI provider not configured · local drafts stay unexecuted".to_owned();
                self.settings_open = false;
                self.notice = Some("API key forgotten · provider inactive".to_owned());
                true
            }
            UiEvent::AgentWorkflow { request_id, event } if self.workflow_request_ids.contains(request_id) => {
                self.apply_workflow_event(event)
            }
            UiEvent::AgentFailed { request_id, message } => self.handle_agent_failure(*request_id, message),
            UiEvent::QueryFailed { request_id, message } => self.handle_query_failure(*request_id, message),
            UiEvent::QueryFailedDetailed {
                request_id,
                code,
                message,
                ..
            } => self.handle_query_failure(*request_id, &format!("{code}: {message}")),
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }

    fn apply_workflow_event(&mut self, event: &AgentWorkflowEvent) -> bool {
        let (document_id, session_id, run_id) = workflow_event_ids(event);
        if document_id != self.document.document_id || session_id != self.session.id {
            return false;
        }
        if self.active_run_id.is_some_and(|active| active != run_id)
            || (self.active_run_id.is_none() && self.session_state != AgentSessionState::Running)
        {
            return false;
        }
        self.active_run_id = Some(run_id);

        match event {
            AgentWorkflowEvent::TextDelta { delta, .. } => self.streaming_text.push_str(delta),
            AgentWorkflowEvent::ToolRequested { call, .. } => {
                self.flush_stream();
                self.activities.push(AgentActivity {
                    call_id: call.call_id.clone(),
                    label: tool_label(call.tool).to_owned(),
                    status: AgentActivityStatus::Running,
                });
            }
            AgentWorkflowEvent::ToolCompleted { call_id, result, .. } => {
                self.set_activity_status(call_id, AgentActivityStatus::Success);
                self.session_state = AgentSessionState::Running;
                if result.tool == AgentTool::PatchQuery {
                    self.notice = Some("Agent prepared a SQL change for review.".to_owned());
                }
            }
            AgentWorkflowEvent::ToolFailed {
                call_id, tool, error, ..
            } => {
                self.set_activity_status(call_id, AgentActivityStatus::Failed);
                self.messages.push(AgentThreadMessage {
                    role: AgentMessageRole::Assistant,
                    content: format!("{} failed: {}", tool_label(*tool), error.format_user_error()),
                });
                self.session_state = AgentSessionState::Running;
            }
            AgentWorkflowEvent::ConfirmationRequired { .. } => self.apply_confirmation_required(event, run_id),
            AgentWorkflowEvent::Completed { .. } => self.finish_run(AgentSessionState::Completed),
            AgentWorkflowEvent::Failed { message, .. } => self.fail_run(message.clone()),
            AgentWorkflowEvent::Cancelled { .. } => {
                self.set_active_activities(AgentActivityStatus::Cancelled);
                self.finish_run(AgentSessionState::Cancelled);
            }
        }
        true
    }

    fn apply_confirmation_required(
        &mut self,
        event: &AgentWorkflowEvent,
        run_id: db_pro_core::domain::agent::AgentRunId,
    ) {
        let AgentWorkflowEvent::ConfirmationRequired {
            call_id,
            kind,
            preview,
            document_id,
            document_version,
            connection_id,
            schema,
            sql,
            request_hash,
            ..
        } = event
        else {
            return;
        };
        self.set_activity_status(call_id, AgentActivityStatus::AwaitingConfirmation);
        self.pending_confirmation = Some(AgentPendingConfirmation {
            run_id,
            kind: *kind,
            preview: preview.clone(),
            document_id: document_id.clone(),
            document_version: *document_version,
            connection_id: connection_id.clone(),
            schema: schema.clone(),
            sql: sql.clone(),
            request_hash: request_hash.clone(),
        });
        self.destructive_acknowledged = false;
        self.destructive_typed_hash = None;
        self.session_state = AgentSessionState::AwaitingConfirmation;
    }

    fn handle_agent_failure(&mut self, request_id: RequestId, message: &str) -> bool {
        if self.configure_request == Some(request_id) {
            self.configure_request = None;
            self.error = Some(format!("Agent key operation failed · {message}"));
            return true;
        }
        if self.cancel_request_id == Some(request_id) || self.active_request_id == Some(request_id) {
            self.fail_run(message.to_owned());
            return true;
        }
        false
    }

    fn handle_query_failure(&mut self, request_id: RequestId, message: &str) -> bool {
        if self.configure_request == Some(request_id) {
            self.configure_request = None;
            self.error = Some(format!("Agent key operation failed · {message}"));
            return true;
        }
        if self.cancel_request_id == Some(request_id) {
            self.cancel_request_id = None;
            self.error = Some(message.to_owned());
            self.notice = None;
            return true;
        }
        if self.active_request_id == Some(request_id) {
            self.fail_run(message.to_owned());
            return true;
        }
        false
    }

    fn flush_stream(&mut self) {
        if self.streaming_text.is_empty() {
            return;
        }
        self.messages.push(AgentThreadMessage {
            role: AgentMessageRole::Assistant,
            content: std::mem::take(&mut self.streaming_text),
        });
    }

    fn set_activity_status(&mut self, call_id: &str, status: AgentActivityStatus) {
        if let Some(activity) = self
            .activities
            .iter_mut()
            .rev()
            .find(|activity| activity.call_id == call_id)
        {
            activity.status = status;
        }
    }

    fn set_active_activities(&mut self, status: AgentActivityStatus) {
        for activity in &mut self.activities {
            if matches!(
                activity.status,
                AgentActivityStatus::Running | AgentActivityStatus::AwaitingConfirmation
            ) {
                activity.status = status;
            }
        }
    }

    fn finish_run(&mut self, state: AgentSessionState) {
        self.flush_stream();
        self.set_active_activities(match state {
            AgentSessionState::Completed => AgentActivityStatus::Success,
            AgentSessionState::Failed => AgentActivityStatus::Failed,
            AgentSessionState::Cancelled => AgentActivityStatus::Cancelled,
            _ => AgentActivityStatus::Running,
        });
        self.session_state = state;
        self.active_run_id = None;
        self.active_request_id = None;
        self.cancel_request_id = None;
        self.workflow_request_ids.clear();
        self.pending_confirmation = None;
        self.patch_draft = None;
        self.patch_draft_run_id = None;
        self.patch_draft_request_hash = None;
        self.destructive_acknowledged = false;
        self.destructive_typed_hash = None;
    }

    pub(super) fn fail_run(&mut self, message: String) {
        self.flush_stream();
        self.messages.push(AgentThreadMessage {
            role: AgentMessageRole::Assistant,
            content: message.clone(),
        });
        self.error = Some(message);
        self.finish_run(AgentSessionState::Failed);
    }
}

fn workflow_event_ids(
    event: &AgentWorkflowEvent,
) -> (
    &str,
    db_pro_core::domain::agent::AgentSessionId,
    db_pro_core::domain::agent::AgentRunId,
) {
    match event {
        AgentWorkflowEvent::TextDelta {
            document_id,
            session_id,
            run_id,
            ..
        }
        | AgentWorkflowEvent::ToolRequested {
            document_id,
            session_id,
            run_id,
            ..
        }
        | AgentWorkflowEvent::ToolCompleted {
            document_id,
            session_id,
            run_id,
            ..
        }
        | AgentWorkflowEvent::ToolFailed {
            document_id,
            session_id,
            run_id,
            ..
        }
        | AgentWorkflowEvent::ConfirmationRequired {
            document_id,
            session_id,
            run_id,
            ..
        }
        | AgentWorkflowEvent::Completed {
            document_id,
            session_id,
            run_id,
        }
        | AgentWorkflowEvent::Failed {
            document_id,
            session_id,
            run_id,
            ..
        }
        | AgentWorkflowEvent::Cancelled {
            document_id,
            session_id,
            run_id,
        } => (document_id.as_str(), *session_id, *run_id),
    }
}
