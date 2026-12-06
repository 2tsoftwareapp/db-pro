use db_pro_core::domain::agent::{AgentMode, AgentSessionState};
use db_pro_core::domain::agent_context::AgentContext;
use db_pro_protocol::UiCommand;
use gpui_kit::component::input::TextareaState;
use gpui_kit::{Context, Window};

use super::model::AgentMessageRole;
use super::{AgentPanel, AgentThreadMessage};

impl AgentPanel {
    pub(super) fn submit_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(message) = self.validate_prompt_submission() {
            self.error = Some(message);
            cx.notify();
            return;
        }
        if self.active_request_id.is_some() || self.pending_confirmation.is_some() {
            return;
        }
        let Some(input) = self.prompt.clone() else {
            return;
        };
        let prompt = input.read(cx).value().trim().to_owned();
        if prompt.is_empty() {
            return;
        }

        let request_id = self.bridge.next_request_id();
        let command = self.build_start_run_command(request_id, &prompt);
        self.begin_prompt_run(request_id, prompt);

        if self.dispatch(command) {
            Self::clear_textarea(&input, window, cx);
        } else {
            self.session_state = AgentSessionState::Failed;
            self.active_request_id = None;
            self.workflow_request_ids.clear();
            self.messages.pop();
        }
        cx.notify();
    }

    fn validate_prompt_submission(&self) -> Result<(), String> {
        if !self.supports_database_provider() {
            return Err(format!(
                "Agent does not support the {} database provider.",
                self.connection.driver
            ));
        }
        match self.provider_configured {
            Some(true) => Ok(()),
            Some(false) => Err("Configure an OpenAI or Groq API key in Agent Settings to start.".to_owned()),
            None => Err("Agent provider status is not available yet. Open Settings to configure a key.".to_owned()),
        }
    }

    fn build_start_run_command(&self, request_id: db_pro_protocol::RequestId, prompt: &str) -> UiCommand {
        let context = AgentContext {
            document_id: self.document.document_id.clone(),
            document_version: self.document.document_version,
            connection_id: Some(self.connection.id.clone()),
            schema: None,
            current_sql: self.document.sql.clone(),
            user_request: prompt.to_owned(),
            selected_range: None,
            referenced_tables: Vec::new(),
            foreign_keys: Vec::new(),
            diagnostics: Vec::new(),
            result_summary: None,
        };
        UiCommand::StartAgentRun {
            request_id,
            prompt: prompt.to_owned(),
            session: self.session.clone(),
            document: self.document.clone(),
            mode: AgentMode::Ask,
            allow_read_only_auto_run: false,
            context,
        }
    }

    fn begin_prompt_run(&mut self, request_id: db_pro_protocol::RequestId, prompt: String) {
        self.messages.push(AgentThreadMessage {
            role: AgentMessageRole::User,
            content: prompt,
        });
        self.session_state = AgentSessionState::Running;
        self.active_request_id = Some(request_id);
        self.active_run_id = None;
        self.cancel_request_id = None;
        self.workflow_request_ids.clear();
        self.workflow_request_ids.push(request_id);
        self.streaming_text.clear();
        self.activities.clear();
        self.pending_confirmation = None;
        self.notice = None;
    }

    pub(super) fn cancel_run(&mut self, cx: &mut Context<Self>) {
        if self.cancel_request_id.is_some() || self.pending_confirmation.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = match (self.active_run_id, self.active_request_id) {
            (Some(run_id), _) => UiCommand::CancelAgentRun { request_id, run_id },
            (None, Some(target_request_id)) => UiCommand::CancelAgentRunByRequest {
                request_id,
                target_request_id,
            },
            (None, None) => return,
        };
        if self.dispatch(command) {
            self.cancel_request_id = Some(request_id);
            self.workflow_request_ids.push(request_id);
            self.notice = Some(
                "Stop requested; waiting for cancellation confirmation. The execution outcome is not yet known."
                    .to_owned(),
            );
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(4)).await;
                let _ = this.update(cx, |this, cx| {
                    if this.cancel_request_id == Some(request_id) {
                        this.fail_run(
                            "Timed out waiting for database cancellation confirmation; the execution outcome is unknown and the mutation may still be running or may have committed.".to_owned(),
                        );
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    pub(super) fn can_approve_confirmation(&self, cx: &Context<Self>) -> bool {
        let Some(pending) = self.pending_confirmation.as_ref() else {
            return false;
        };
        if self.cancel_request_id.is_some()
            || self.active_run_id != Some(pending.run_id)
            || pending.document_id != self.document.document_id
            || pending.document_version != self.document.document_version
            || pending.connection_id.as_deref() != Some(self.connection.id.as_str())
        {
            return false;
        }
        if pending.kind != db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive {
            return true;
        }
        let typed_confirmation = self
            .destructive_typed
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default();
        self.destructive_acknowledged
            && (!self.requires_typed_destructive_confirmation(pending)
                || typed_confirmation.trim().eq_ignore_ascii_case("DROP"))
    }

    pub(super) fn confirm_action(&mut self, approved: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_confirmation.clone() else {
            return;
        };
        if self.cancel_request_id.is_some() {
            return;
        }
        if approved && !self.can_approve_confirmation(cx) {
            return;
        }
        let request_id = self.bridge.next_request_id();
        // The runtime validates the pre-patch document, so capture it before applying.
        let current_document = self.document.clone();
        let applied =
            if approved && pending.kind == db_pro_core::domain::agent_workflow::AgentConfirmationKind::ApplyPatch {
                match self.apply_patch(&pending, window, cx) {
                    Ok(applied) => Some(applied),
                    Err(error) => {
                        self.error = Some(error);
                        cx.notify();
                        return;
                    }
                }
            } else {
                None
            };
        let command = UiCommand::ContinueAgentRun {
            request_id,
            run_id: pending.run_id,
            approved,
            current_document: Some(current_document),
            applied_patch: applied.as_ref().map(|applied| applied.output.clone()),
            confirmation_request_hash: pending.request_hash,
        };
        self.pending_confirmation = None;
        self.destructive_acknowledged = false;
        self.active_request_id = Some(request_id);
        self.workflow_request_ids.push(request_id);
        self.session_state = AgentSessionState::Running;
        if let Some(input) = self.destructive_typed.clone() {
            Self::clear_input(&input, window, cx);
        }
        self.destructive_typed_hash = None;
        if !self.dispatch(command) {
            if let Some(applied) = &applied {
                self.revert_patch(applied, window, cx);
            }
            self.fail_run("Agent continuation could not reach the runtime".to_owned());
        }
        cx.notify();
    }

    pub(super) fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = !self.settings_open;
        if !self.settings_open {
            self.clear_api_key(window, cx);
        }
        self.notice = None;
        cx.notify();
    }

    pub(super) fn save_api_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.configure_request.is_some() {
            return;
        }
        let Some(input) = self.api_key.clone() else {
            return;
        };
        let api_key = input.read(cx).value().trim().to_owned();
        if api_key.is_empty() {
            self.error = Some("Enter an API key.".to_owned());
            cx.notify();
            return;
        }
        let request_id = self.bridge.next_request_id();
        let sent = self.dispatch(UiCommand::SaveAgentApiKey { request_id, api_key });
        Self::clear_input(&input, window, cx);
        if sent {
            self.configure_request = Some(request_id);
        }
        cx.notify();
    }

    pub(super) fn forget_api_key(&mut self, cx: &mut Context<Self>) {
        let has_unsaved_key = self
            .api_key
            .as_ref()
            .is_some_and(|input| !input.read(cx).value().trim().is_empty());
        if self.configure_request.is_some() || self.provider_configured == Some(false) || has_unsaved_key {
            return;
        }
        let request_id = self.bridge.next_request_id();
        if self.dispatch(UiCommand::ForgetAgentApiKey { request_id }) {
            self.configure_request = Some(request_id);
        }
        cx.notify();
    }

    fn clear_textarea(input: &gpui_kit::Entity<TextareaState>, window: &mut Window, cx: &mut Context<Self>) {
        input.update(cx, |input, cx| input.set_value("", window, cx));
    }

    fn clear_api_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = self.api_key.clone() {
            Self::clear_input(&input, window, cx);
        }
    }
}
