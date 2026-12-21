use db_pro_core::domain::agent::{AgentRunId, AgentTool, AgentToolOutput};
use db_pro_core::domain::agent_workflow::AgentConfirmationKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AgentContextKind {
    SchemaSummary,
    ActiveSql,
    SelectedTableDdl,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AgentAttachedContext {
    pub(super) kind: AgentContextKind,
    pub(super) label: String,
    pub(super) payload: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AgentMessageRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AgentThreadMessage {
    pub(super) role: AgentMessageRole,
    pub(super) content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AgentActivity {
    pub(super) call_id: String,
    pub(super) label: String,
    pub(super) status: AgentActivityStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AgentActivityStatus {
    Running,
    AwaitingConfirmation,
    Success,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AgentPendingConfirmation {
    pub(super) run_id: AgentRunId,
    pub(super) kind: AgentConfirmationKind,
    pub(super) preview: Option<AgentToolOutput>,
    pub(super) document_id: String,
    pub(super) document_version: u64,
    pub(super) connection_id: Option<String>,
    pub(super) schema: Option<String>,
    pub(super) sql: Option<String>,
    pub(super) request_hash: String,
}

pub(super) fn tool_label(tool: AgentTool) -> &'static str {
    match tool {
        AgentTool::InspectSchema => "Inspecting schema",
        AgentTool::InspectTable => "Reading table metadata",
        AgentTool::InspectColumns => "Reading columns",
        AgentTool::InspectForeignKeys => "Reading foreign keys",
        AgentTool::GetCurrentQuery => "Reading current query",
        AgentTool::PatchQuery => "Preparing SQL change",
        AgentTool::RunQuery => "Running query",
        AgentTool::InspectQueryResult => "Inspecting query result",
        AgentTool::ExplainQuery => "Explaining query",
        AgentTool::SuggestIndexes => "Suggesting indexes",
        AgentTool::MonitoringRead => "Reading monitoring snapshot",
    }
}
