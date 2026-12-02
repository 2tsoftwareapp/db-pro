use std::collections::HashMap;
use std::time::Instant;

use db_pro_core::domain::agent::{
    AgentMode, AgentRunId, AgentSession, AgentSessionState, AgentSqlSafety, AgentTool, AgentToolOutput,
};
use db_pro_core::domain::agent_workflow::AgentConfirmationKind;

use crate::{AgentMessage, RequestId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentUiActivityStatus {
    Running,
    AwaitingConfirmation,
    Success,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentUiActivity {
    pub(super) call_id: Option<String>,
    pub(super) tool: Option<AgentTool>,
    pub(super) label: String,
    pub(super) status: AgentUiActivityStatus,
    pub(super) duration_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentUiToolResult {
    pub(super) call_id: String,
    pub(super) tool: AgentTool,
    pub(super) output: AgentToolOutput,
    pub(super) duration_ms: Option<u64>,
    pub(super) status: AgentUiActivityStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentUiConfirmation {
    pub(super) run_id: AgentRunId,
    pub(super) call_id: String,
    pub(super) kind: AgentConfirmationKind,
    pub(super) preview: Option<AgentToolOutput>,
    pub(super) document_id: String,
    pub(super) document_version: u64,
    pub(super) connection_id: Option<String>,
    pub(super) schema: Option<String>,
    pub(super) sql: Option<String>,
    pub(super) input_fingerprint: String,
    pub(super) request_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentAuditEntry {
    pub(super) run_id: AgentRunId,
    pub(super) tool: AgentTool,
    pub(super) duration_ms: Option<u64>,
    pub(super) safety: Option<AgentSqlSafety>,
    pub(super) confirmed: bool,
}

#[derive(Debug)]
pub(crate) struct AgentUiSession {
    pub(super) session: Option<AgentSession>,
    pub(super) active_run_id: Option<AgentRunId>,
    pub(super) mode: AgentMode,
    pub(super) state: AgentSessionState,
    pub(super) messages: Vec<AgentMessage>,
    /// How many of the most recent messages render; long sessions cap the tail
    /// so each frame builds ≤ N message widgets (#394).
    pub(super) visible_message_limit: usize,
    pub(super) activities: Vec<AgentUiActivity>,
    pub(super) pending_confirmation: Option<AgentUiConfirmation>,
    /// Local user acknowledgement for destructive confirmations. This is UX
    /// friction only; the runtime request hash remains the security boundary.
    pub(super) destructive_confirmation_acknowledged: bool,
    /// Typed confirmation draft for high-risk destructive approvals. The exact
    /// request hash remains the security boundary; this field only controls
    /// whether the destructive button can be enabled in the UI.
    pub(super) destructive_confirmation_typed: String,
    pub(super) streaming_text: String,
    pub(super) tool_results: HashMap<String, AgentUiToolResult>,
    pub(super) audit_trail: Vec<AgentAuditEntry>,
    pub(super) request_id: Option<RequestId>,
    /// Cancellation command identity is tracked separately from the run or
    /// continuation request so a runtime failure reply cannot be dropped.
    pub(super) cancel_request_id: Option<RequestId>,
    /// Local Stop timestamp used to surface immediate feedback and time out a
    /// lost runtime cancellation reply instead of spinning forever.
    pub(super) cancellation_requested_at: Option<Instant>,
}

impl Default for AgentUiSession {
    fn default() -> Self {
        Self {
            session: None,
            active_run_id: None,
            mode: AgentMode::Ask,
            state: AgentSessionState::Idle,
            messages: Vec::new(),
            visible_message_limit: 100,
            activities: Vec::new(),
            pending_confirmation: None,
            destructive_confirmation_acknowledged: false,
            destructive_confirmation_typed: String::new(),
            streaming_text: String::new(),
            tool_results: HashMap::new(),
            audit_trail: Vec::new(),
            request_id: None,
            cancel_request_id: None,
            cancellation_requested_at: None,
        }
    }
}

impl AgentUiSession {
    pub fn for_document(document_id: &str, connection_id: Option<String>, schema: Option<String>) -> Self {
        let session = AgentSession::new(document_id, connection_id, schema);
        Self {
            mode: AgentMode::Ask,
            state: AgentSessionState::Idle,
            session: Some(session),
            ..Self::default()
        }
    }
}
