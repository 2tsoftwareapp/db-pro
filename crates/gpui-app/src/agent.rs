//! GPUI Kit Agent thread bound to one database connection.

use db_pro_core::domain::agent::{AgentDocumentSnapshot, AgentSession, AgentSessionState};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::{Context, Entity, Subscription, Window};

mod actions;
mod confirmation_view;
mod document;
mod events;
mod model;
mod view;

use model::{AgentActivity, AgentAttachedContext, AgentPendingConfirmation, AgentThreadMessage};

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";

pub(crate) struct AgentPanel {
    pub(in crate::agent) bridge: TaskBridgeSender,
    pub(in crate::agent) connection: UiConnectionSummary,
    pub(in crate::agent) document: AgentDocumentSnapshot,
    query: Option<Entity<crate::query_workbench::QueryWorkbench>>,
    document_tab: Option<String>,
    pub(in crate::agent) session: AgentSession,
    pub(in crate::agent) session_state: AgentSessionState,
    pub(in crate::agent) provider_label: String,
    pub(in crate::agent) provider_detail: String,
    pub(in crate::agent) provider_configured: Option<bool>,
    pub(in crate::agent) messages: Vec<AgentThreadMessage>,
    pub(in crate::agent) activities: Vec<AgentActivity>,
    pub(in crate::agent) streaming_text: String,
    pub(in crate::agent) active_run_id: Option<db_pro_core::domain::agent::AgentRunId>,
    pub(in crate::agent) active_request_id: Option<RequestId>,
    pub(in crate::agent) cancel_request_id: Option<RequestId>,
    pub(in crate::agent) workflow_request_ids: Vec<RequestId>,
    pub(in crate::agent) configure_request: Option<RequestId>,
    pub(in crate::agent) pending_confirmation: Option<AgentPendingConfirmation>,
    /// The editable SQL draft shown for an `ApplyPatch` confirmation; reseeded whenever a new
    /// patch proposal arrives so edits never leak across unrelated proposals.
    pub(in crate::agent) patch_draft: Option<Entity<TextareaState>>,
    pub(in crate::agent) patch_draft_run_id: Option<db_pro_core::domain::agent::AgentRunId>,
    pub(in crate::agent) patch_draft_request_hash: Option<String>,
    pub(in crate::agent) prompt: Option<Entity<TextareaState>>,
    /// Text another surface asked to put in the prompt; applied once the prompt input exists.
    pub(in crate::agent) pending_prompt: Option<String>,
    pub(in crate::agent) api_key: Option<Entity<InputState>>,
    pub(in crate::agent) destructive_typed: Option<Entity<InputState>>,
    pub(in crate::agent) destructive_typed_hash: Option<String>,
    pub(in crate::agent) input_subscriptions: Vec<Subscription>,
    pub(in crate::agent) settings_open: bool,
    pub(in crate::agent) destructive_acknowledged: bool,
    pub(in crate::agent) loaded: bool,
    pub(in crate::agent) attached_contexts: Vec<AgentAttachedContext>,
    pub(in crate::agent) notice: Option<String>,
    pub(in crate::agent) error: Option<String>,
}

impl AgentPanel {
    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        let document_id = format!("gpui-agent:{}", connection.id);
        let session = AgentSession::new(document_id.clone(), Some(connection.id.clone()), None);
        let document = AgentDocumentSnapshot {
            document_id,
            document_version: 0,
            sql: String::new(),
            cursor_offset: 0,
            selection: None,
            current_statement: None,
        };

        Self {
            bridge,
            connection,
            document,
            query: None,
            document_tab: None,
            session,
            session_state: AgentSessionState::Idle,
            provider_label: "Provider status pending".to_owned(),
            provider_detail: "Waiting for Agent provider status".to_owned(),
            provider_configured: None,
            messages: Vec::new(),
            activities: Vec::new(),
            streaming_text: String::new(),
            active_run_id: None,
            active_request_id: None,
            cancel_request_id: None,
            workflow_request_ids: Vec::new(),
            configure_request: None,
            pending_confirmation: None,
            patch_draft: None,
            patch_draft_run_id: None,
            patch_draft_request_hash: None,
            prompt: None,
            pending_prompt: None,
            api_key: None,
            destructive_typed: None,
            destructive_typed_hash: None,
            input_subscriptions: Vec::new(),
            settings_open: false,
            destructive_acknowledged: false,
            loaded: false,
            attached_contexts: Vec::new(),
            notice: None,
            error: None,
        }
    }

    /// Fill the prompt with `text` (replacing any draft) the next time the panel renders.
    pub(crate) fn queue_prompt(&mut self, text: String, cx: &mut Context<Self>) {
        self.pending_prompt = Some(text);
        cx.notify();
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.active_request_id.is_some() || self.pending_confirmation.is_some()
    }

    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.loaded {
            self.loaded = true;
            cx.notify();
        }
    }

    pub(in crate::agent) fn supports_database_provider(&self) -> bool {
        ["PostgreSQL", "SQLite", "MySQL", "SQL Server", "Oracle"]
            .iter()
            .any(|driver| self.connection.driver.eq_ignore_ascii_case(driver))
    }

    pub(in crate::agent) fn dispatch(&mut self, command: UiCommand) -> bool {
        self.error = None;
        match self.bridge.send(command) {
            Ok(()) => true,
            Err(_) => {
                self.error = Some(CHANNEL_CLOSED.to_owned());
                false
            }
        }
    }

    pub(in crate::agent) fn requires_typed_destructive_confirmation(&self, pending: &AgentPendingConfirmation) -> bool {
        db_pro_core::domain::safety::split_statements(pending.sql.as_deref().unwrap_or("")).len() > 1
            || self.connection.environment != db_pro_core::domain::connection::ConnectionEnvironment::Development
    }

    pub(in crate::agent) fn clear_input(input: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>) {
        input.update(cx, |input, cx| input.set_value("", window, cx));
    }
}
