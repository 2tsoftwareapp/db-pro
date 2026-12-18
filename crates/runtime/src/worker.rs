use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use db_pro_core::application::sql_builder::{SortClause, TableFilter};
use db_pro_core::application::TableDataMutation;
use db_pro_core::domain::agent::{AgentDocumentSnapshot, AgentMode, AgentRunId, AgentSession, AgentToolOutput};
use db_pro_core::domain::agent_context::AgentContext as StructuredAgentContext;
use db_pro_core::domain::agent_workflow::{AgentExecutionContext, AgentWorkflow};
use db_pro_core::domain::backup::{BackupOptions, RestoreOptions};
use db_pro_core::domain::query::{CellValue, QueryResult};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::{
    agent_executor::AgentConnectionTargetGeneration, AgentRunOrchestrator, AgentToolExecutor, AgentWorkflowEvent,
    CodexProvider, CodexProviderError, ConnectionSummary, DbProRuntime, QueryApi, SqlPredictionContext,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuntimeRequestId(pub u64);

#[derive(Debug)]
pub enum RuntimeCommand {
    Document {
        request_id: RuntimeRequestId,
        connection_id: String,
        action: db_pro_core::ports::DocumentAction,
    },
    ListConnections {
        request_id: RuntimeRequestId,
    },
    LoadConnectionDraft {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    IntrospectSchema {
        request_id: RuntimeRequestId,
        connection_id: String,
        force_refresh: bool,
        invalidate_cache: bool,
    },
    LoadTableInfo {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
    },
    LoadTableDdl {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
    },
    /// Read the server catalogs that decide whether PL/pgSQL routine debugging is
    /// possible on this connection (#252). Catalog-only; installs nothing.
    ProbeRoutineDebug {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    ExecuteDdl {
        request_id: RuntimeRequestId,
        connection_id: String,
        sql: String,
    },
    LoadTableData {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
        limit: u64,
        offset: u64,
        filters: Vec<TableFilter>,
        sorts: Vec<SortClause>,
    },
    ListSavedQueries {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    LoadSchemaDiagramLayout {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        focus_table: String,
    },
    SaveSchemaDiagramLayout {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        focus_table: String,
        positions_json: String,
    },
    LoadQueryHistory {
        request_id: RuntimeRequestId,
        connection_id: String,
        limit: u32,
    },
    ListQueryFolders {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    SaveQuery {
        request_id: RuntimeRequestId,
        connection_id: String,
        saved_query_id: Option<String>,
        name: String,
        sql: String,
        folder: Option<String>,
    },
    CreateQueryFolder {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
    },
    RenameSavedQuery {
        request_id: RuntimeRequestId,
        id: String,
        name: String,
    },
    DeleteSavedQuery {
        request_id: RuntimeRequestId,
        id: String,
    },
    DeleteQueryFolder {
        request_id: RuntimeRequestId,
        id: String,
    },
    UpdateTableRow {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
        column: String,
        value: CellValue,
        pk_columns: Vec<String>,
        pk_values: Vec<CellValue>,
    },
    DeleteTableRow {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
        pk_columns: Vec<String>,
        pk_values: Vec<CellValue>,
    },
    InsertTableRow {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
        columns: Vec<String>,
        values: Vec<CellValue>,
    },
    ApplyTableChanges {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
        changes: Vec<TableDataMutation>,
    },
    StartAgentWorkflow {
        request_id: RuntimeRequestId,
        prompt: String,
        session: AgentSession,
        document: AgentDocumentSnapshot,
        mode: AgentMode,
        allow_read_only_auto_run: bool,
        context: StructuredAgentContext,
    },
    ContinueAgentWorkflow {
        request_id: RuntimeRequestId,
        run_id: AgentRunId,
        approved: bool,
        current_document: Option<AgentDocumentSnapshot>,
        applied_patch: Option<AgentToolOutput>,
        confirmation_request_hash: String,
    },
    CancelAgentWorkflow {
        request_id: RuntimeRequestId,
        run_id: AgentRunId,
    },
    CancelAgentWorkflowByRequest {
        request_id: RuntimeRequestId,
        target_request_id: RuntimeRequestId,
    },
    /// Internal completion handoff from an agent task back to the worker loop.
    /// Parking and publication must be serialized with Continue/Cancel commands;
    /// UI clients must never construct this variant.
    #[doc(hidden)]
    ParkCompletedAgentRun {
        completed: Box<CompletedAgentRun>,
        events: Vec<AgentWorkflowEvent>,
    },
    CreateConnection {
        request_id: RuntimeRequestId,
        config: db_pro_core::domain::connection::ConnectionConfig,
        password: String,
    },
    UpdateConnection {
        request_id: RuntimeRequestId,
        connection_id: String,
        config: db_pro_core::domain::connection::ConnectionConfig,
        password: Option<String>,
    },
    DeleteConnection {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    TestConnection {
        request_id: RuntimeRequestId,
        config: db_pro_core::domain::connection::ConnectionConfig,
        password: String,
    },
    CancelTestConnection {
        request_id: RuntimeRequestId,
    },
    Connect {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    Disconnect {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    ExecuteQuery {
        request_id: RuntimeRequestId,
        connection_id: String,
        sql: String,
        /// Bound parameter values in placeholder order (#225, #252) — already
        /// typed `QueryParam`s; the worker binds them without re-coercion.
        params: Vec<db_pro_core::domain::query::QueryParam>,
        max_rows: Option<u64>,
        /// Editor schema. Postgres applies it as `search_path` for this query only.
        schema: Option<String>,
        /// Query tab whose open transaction this statement joins.
        session_id: Option<String>,
    },
    ExecuteQueryMulti {
        request_id: RuntimeRequestId,
        connection_id: String,
        sql: String,
        schema: Option<String>,
        /// Query tab whose open transaction this script joins.
        session_id: Option<String>,
    },
    ExplainQuery {
        request_id: RuntimeRequestId,
        connection_id: String,
        sql: String,
        params: Vec<db_pro_core::domain::query::QueryParam>,
        analyze: bool,
        schema: Option<String>,
        /// Query tab whose open transaction this explain joins.
        session_id: Option<String>,
    },
    Backup {
        request_id: RuntimeRequestId,
        options: BackupOptions,
    },
    Restore {
        request_id: RuntimeRequestId,
        options: RestoreOptions,
    },
    MonitoringSnapshot {
        request_id: RuntimeRequestId,
        connection_id: String,
        sort: db_pro_core::domain::monitoring::StatStatementSort,
    },
    MonitoringCancelBackend {
        request_id: RuntimeRequestId,
        connection_id: String,
        backend_id: i64,
        /// `pg_stat_activity.backend_start` from the snapshot the user
        /// confirmed — guards against pid reuse (#501).
        expected_backend_start: String,
    },
    MonitoringTerminateBackend {
        request_id: RuntimeRequestId,
        connection_id: String,
        backend_id: i64,
        expected_backend_start: String,
    },
    MonitoringMaintenance {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: Option<String>,
        table: Option<String>,
        action: db_pro_core::domain::monitoring::MaintenanceAction,
        confirmed: bool,
    },
    MonitoringStatStatements {
        request_id: RuntimeRequestId,
        connection_id: String,
        sort: db_pro_core::domain::monitoring::StatStatementSort,
        limit: usize,
    },
    MonitoringResetStatStatements {
        request_id: RuntimeRequestId,
        connection_id: String,
        confirmed: bool,
    },
    AuditEventsLoad {
        request_id: RuntimeRequestId,
        connection_id: String,
        filter: db_pro_core::domain::audit::AuditFilter,
        limit: Option<usize>,
    },
    ListPgSettings {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    SetPgSettingSession {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        value: String,
    },
    ResetPgSettingSession {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
    },
    ListFdwInventory {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    CreateFdwServer {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        fdw: String,
        host: String,
        dbname: String,
        port: String,
        confirmed: bool,
    },
    DropFdwServer {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        cascade: bool,
        confirmed: bool,
    },
    ListReplicationInventory {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    CreatePublicationAll {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    },
    DropPublication {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    },
    DropSubscription {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    },
    ListEventTriggers {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    CreateEventTrigger {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        event: String,
        function_ref: String,
        tags_csv: String,
        confirmed: bool,
    },
    DropEventTrigger {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    },
    AlterEventTrigger {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        mode: String,
        confirmed: bool,
    },
    ListUsers {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    CreateRole {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        login: bool,
    },
    DropRole {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
    },
    ListPrivileges {
        request_id: RuntimeRequestId,
        connection_id: String,
        role_name: String,
    },
    ListTableRls {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
    },
    AlterRole {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        attributes: db_pro_core::domain::user::RoleAttributes,
    },
    UpdateRolePassword {
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        password: String,
    },
    ListMemberships {
        request_id: RuntimeRequestId,
        connection_id: String,
        member: String,
    },
    GrantMembership {
        request_id: RuntimeRequestId,
        connection_id: String,
        role: String,
        member: String,
    },
    RevokeMembership {
        request_id: RuntimeRequestId,
        connection_id: String,
        role: String,
        member: String,
    },
    GrantPrivilege {
        request_id: RuntimeRequestId,
        connection_id: String,
        role_name: String,
        object_kind: db_pro_core::domain::user::PrivilegeObjectKind,
        schema: String,
        object_name: String,
        privilege: String,
    },
    RevokePrivilege {
        request_id: RuntimeRequestId,
        connection_id: String,
        role_name: String,
        object_kind: db_pro_core::domain::user::PrivilegeObjectKind,
        schema: String,
        object_name: String,
        privilege: String,
    },
    DiffTableDataKeyed {
        request_id: RuntimeRequestId,
        source_id: String,
        target_id: String,
        schema: String,
        table: String,
        key_columns: Vec<String>,
        sample_limit: Option<u64>,
    },
    CancelQuery {
        request_id: RuntimeRequestId,
    },
    CancelOperation {
        request_id: RuntimeRequestId,
    },
    /// Replace the AI provider key at runtime without restarting the app.
    ConfigureAgent {
        request_id: RuntimeRequestId,
        api_key: String,
    },
    /// Delete the persisted AI provider key and deactivate the provider.
    ForgetAgent {
        request_id: RuntimeRequestId,
    },
    RequestSqlPrediction {
        request_id: RuntimeRequestId,
        document_id: String,
        document_version: u64,
        anchor: usize,
        replacement_range: (usize, usize),
        context: SqlPredictionContext,
    },
    CancelSqlPrediction {
        request_id: RuntimeRequestId,
    },
}

#[derive(Debug)]
pub enum RuntimeEvent {
    Document {
        request_id: RuntimeRequestId,
        connection_id: String,
        response: db_pro_core::ports::DocumentResponse,
    },
    DocumentFailed {
        request_id: RuntimeRequestId,
        message: String,
    },
    ConnectionsLoaded {
        request_id: RuntimeRequestId,
        connections: Vec<ConnectionSummary>,
    },
    ConnectionDraftLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        config: db_pro_core::domain::connection::ConnectionConfig,
    },
    SchemaLoaded {
        request_id: RuntimeRequestId,
        schema: crate::SchemaSummary,
    },
    TableInfoLoaded {
        request_id: RuntimeRequestId,
        table_info: db_pro_core::domain::schema::TableInfo,
    },
    TableDdlLoaded {
        request_id: RuntimeRequestId,
        sql: String,
    },
    DdlCompleted {
        request_id: RuntimeRequestId,
        affected_rows: u64,
    },
    TableDataLoaded {
        request_id: RuntimeRequestId,
        result: QueryResult,
        total_rows: u64,
    },
    SavedQueriesLoaded {
        request_id: RuntimeRequestId,
        queries: Vec<crate::SavedQuerySummary>,
    },
    SchemaDiagramLayoutLoaded {
        request_id: RuntimeRequestId,
        positions_json: Option<String>,
    },
    SchemaDiagramLayoutSaved {
        request_id: RuntimeRequestId,
    },
    QueryHistoryLoaded {
        request_id: RuntimeRequestId,
        entries: Vec<db_pro_core::domain::history::QueryHistory>,
    },
    QueryFoldersLoaded {
        request_id: RuntimeRequestId,
        folders: Vec<crate::QueryFolderSummary>,
    },
    OperationProgress {
        request_id: RuntimeRequestId,
        operation: &'static str,
        status: &'static str,
    },
    BackupCompleted {
        request_id: RuntimeRequestId,
        output_path: String,
        size_bytes: u64,
    },
    MonitoringSnapshotLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        snapshot: Box<db_pro_core::domain::monitoring::MonitoringSnapshot>,
    },
    MonitoringWorkloadLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        workload: db_pro_core::domain::monitoring::StatStatementsSnapshot,
    },
    AuditPageLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        page: db_pro_core::domain::audit::AuditPage,
    },
    RoutineDebugProbeLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        probe: db_pro_core::domain::routine_debug::RoutineDebugProbe,
    },
    PgSettingsLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        snapshot: db_pro_core::domain::pg_settings::PgSettingsSnapshot,
    },
    PgSettingActionCompleted {
        request_id: RuntimeRequestId,
        action: &'static str,
        name: String,
    },
    FdwInventoryLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        inventory: db_pro_core::domain::fdw::FdwInventory,
    },
    FdwActionCompleted {
        request_id: RuntimeRequestId,
        action: &'static str,
        name: String,
    },
    ReplicationInventoryLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        inventory: db_pro_core::domain::replication::ReplicationInventory,
    },
    ReplicationActionCompleted {
        request_id: RuntimeRequestId,
        action: &'static str,
        name: String,
    },
    EventTriggerInventoryLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        inventory: db_pro_core::domain::event_trigger::EventTriggerInventory,
    },
    EventTriggerActionCompleted {
        request_id: RuntimeRequestId,
        action: &'static str,
        name: String,
    },
    MonitoringActionCompleted {
        request_id: RuntimeRequestId,
        action: &'static str,
        backend_id: i64,
        succeeded: bool,
    },
    UsersLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        users: Vec<db_pro_core::domain::user::DatabaseUser>,
    },
    PrivilegesLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        role_name: String,
        privileges: Vec<db_pro_core::domain::user::Privilege>,
    },
    MembershipsLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        member: String,
        memberships: Vec<db_pro_core::domain::user::RoleMembership>,
    },
    TableRlsLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        state: db_pro_core::domain::rls::TableRlsState,
    },
    DataDiffLoaded {
        request_id: RuntimeRequestId,
        source_id: String,
        target_id: String,
        diff: db_pro_core::domain::cross_connection::DataDiff,
    },
    OperationCompleted {
        request_id: RuntimeRequestId,
        operation: &'static str,
    },
    TableChangesFailed {
        request_id: RuntimeRequestId,
        code: String,
        message: String,
        statement_index: usize,
        rolled_back: bool,
    },
    Connected {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    QueryCompleted {
        request_id: RuntimeRequestId,
        result: QueryResult,
        truncated: bool,
        messages: Vec<String>,
    },
    QueryMultiCompleted {
        request_id: RuntimeRequestId,
        output: db_pro_core::application::MultiQueryResult,
    },
    QuerySaved {
        request_id: RuntimeRequestId,
        query: crate::SavedQuerySummary,
    },
    ExplainCompleted {
        request_id: RuntimeRequestId,
        plan: String,
    },
    QueryCancelled {
        request_id: RuntimeRequestId,
    },
    QueryFailedDetailed {
        request_id: RuntimeRequestId,
        error: crate::DbErrorDto,
    },
    AgentProviderReady {
        provider: String,
        detail: String,
    },
    AgentFailed {
        request_id: RuntimeRequestId,
        message: String,
    },
    AgentWorkflow {
        request_id: RuntimeRequestId,
        event: AgentWorkflowEvent,
    },
    AgentConfigured {
        request_id: RuntimeRequestId,
        provider: String,
        detail: String,
    },
    AgentForgotten {
        request_id: RuntimeRequestId,
    },
    SqlPredictionReady {
        request_id: RuntimeRequestId,
        document_id: String,
        document_version: u64,
        anchor: usize,
        replacement_range: (usize, usize),
        prediction: String,
    },
    SqlPredictionFailed {
        request_id: RuntimeRequestId,
        document_id: String,
        document_version: u64,
        anchor: usize,
        replacement_range: (usize, usize),
        message: String,
    },
    Failed {
        request_id: RuntimeRequestId,
        message: String,
    },
}

type CancelMap = Arc<Mutex<HashMap<RuntimeRequestId, oneshot::Sender<()>>>>;

struct QueryCancellation {
    sender: oneshot::Sender<()>,
    query_api: QueryApi,
    connection_id: String,
}

type QueryCancelMap = Arc<Mutex<HashMap<RuntimeRequestId, QueryCancellation>>>;
type ConnectionTestCancelMap = Arc<Mutex<HashMap<RuntimeRequestId, oneshot::Sender<()>>>>;

type PredictionCancelMap = Arc<Mutex<HashMap<RuntimeRequestId, oneshot::Sender<()>>>>;
type PredictionCooldown = Arc<Mutex<Option<std::time::Instant>>>;
type AgentRunMap = Arc<Mutex<HashMap<AgentRunId, AgentRunOrchestrator>>>;
/// Per-session external-LLM call counters shared by every run of a session,
/// so the provider-call cap survives across runs (#630).
type AgentProviderCallMap =
    Arc<Mutex<HashMap<db_pro_core::domain::agent::AgentSessionId, Arc<std::sync::atomic::AtomicUsize>>>>;

#[derive(Clone)]
struct AgentTargetGenerationEntry {
    connection_id: Option<String>,
    generation: AgentConnectionTargetGeneration,
}

type AgentTargetGenerationMap = Arc<Mutex<HashMap<AgentRunId, AgentTargetGenerationEntry>>>;

struct AgentCancellation {
    task_id: uuid::Uuid,
    token: CancellationToken,
    session_id: db_pro_core::domain::agent::AgentSessionId,
    document_id: String,
    connection_id: Option<String>,
}

type AgentCancellationMap = Arc<Mutex<HashMap<AgentRunId, AgentCancellation>>>;

#[derive(Clone, Copy, Default)]
struct AgentMutationState {
    dispatched: bool,
    in_flight: bool,
}

impl AgentMutationState {
    fn from_generation(generation: &AgentConnectionTargetGeneration) -> Self {
        Self {
            dispatched: generation.mutation_dispatched(),
            in_flight: generation.mutation_in_flight(),
        }
    }

    fn stop_message(self) -> Option<&'static str> {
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

fn agent_stop_terminal_event(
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

async fn cancel_agent_connection_backend(runtime: &Arc<DbProRuntime>, connection_id: &str) -> Option<String> {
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

fn connection_has_active_agent_cancellation(agent_cancellations: &AgentCancellationMap, connection_id: &str) -> bool {
    agent_cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .values()
        .any(|cancellation| cancellation.connection_id.as_deref() == Some(connection_id))
}

fn revoke_agent_target_generations_for_connection(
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

fn invalidate_agent_runs_for_connection(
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

fn current_connection_handle(runtime: &Arc<DbProRuntime>, connection_id: Option<&str>) -> Option<u64> {
    let parsed = db_pro_core::domain::connection::ConnectionId::parse(connection_id?).ok()?;
    runtime.registry().get(&parsed).map(|handle| handle.0)
}

fn register_agent_cancellation(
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

fn remove_agent_cancellation_if_current(cancellations: &AgentCancellationMap, run_id: AgentRunId, task_id: uuid::Uuid) {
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

struct AgentRunParkingContext {
    runtime: Arc<DbProRuntime>,
    event_tx: mpsc::Sender<RuntimeEvent>,
    agent_runs: AgentRunMap,
    target_generations: AgentTargetGenerationMap,
}

#[doc(hidden)]
#[derive(Debug)]
pub struct CompletedAgentRun {
    orchestrator: AgentRunOrchestrator,
    run_id: AgentRunId,
    session_id: db_pro_core::domain::agent::AgentSessionId,
    document_id: String,
    connection_id: Option<String>,
    target_generation: AgentConnectionTargetGeneration,
    request_id: RuntimeRequestId,
}

async fn park_completed_agent_run(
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

/// Spawn the async worker that translates native UI commands into application
/// service calls. The UI receives only typed events and never sees credentials
/// or infrastructure handles.
pub fn spawn_worker(
    runtime: Arc<DbProRuntime>,
    capacity: usize,
) -> (mpsc::Sender<RuntimeCommand>, mpsc::Receiver<RuntimeEvent>) {
    let (command_tx, mut command_rx) = mpsc::channel(capacity);
    let (event_tx, event_rx) = mpsc::channel(capacity);
    let cancellations: CancelMap = Arc::new(Mutex::new(HashMap::new()));
    let query_cancellations: QueryCancelMap = Arc::new(Mutex::new(HashMap::new()));
    let prediction_cancellations: PredictionCancelMap = Arc::new(Mutex::new(HashMap::new()));
    let prediction_cooldown: PredictionCooldown = Arc::new(Mutex::new(None));
    let agent_runs: AgentRunMap = Arc::new(Mutex::new(HashMap::new()));
    let agent_provider_calls: AgentProviderCallMap = Arc::new(Mutex::new(HashMap::new()));
    let agent_cancellations: AgentCancellationMap = Arc::new(Mutex::new(HashMap::new()));
    let agent_target_generations: AgentTargetGenerationMap = Arc::new(Mutex::new(HashMap::new()));
    let mut agent_start_requests: HashMap<RuntimeRequestId, AgentRunId> = HashMap::new();
    let mut agent_cancellation_intents: HashSet<AgentRunId> = HashSet::new();
    let connection_test_cancellations: ConnectionTestCancelMap = Arc::new(Mutex::new(HashMap::new()));
    // Shared mutable cell: allows Agent key commands to hot-swap the provider
    // while the worker is running (no restart required).
    let codex_provider: Arc<Mutex<Option<CodexProvider>>> = Arc::new(Mutex::new(None));

    let (agent_completion_tx, mut agent_completion_rx) = mpsc::channel(capacity);
    tokio::spawn(async move {
        let initial_provider = match runtime.load_agent_api_key().await {
            Ok(Some(api_key)) => match CodexProvider::from_api_key(api_key) {
                Ok(provider) => Some(provider),
                Err(error) => {
                    tracing::warn!(%error, "saved Agent API key was rejected");
                    None
                }
            },
            Ok(None) => CodexProvider::from_env(),
            Err(error) => {
                tracing::warn!(%error, "saved Agent API key could not be loaded");
                CodexProvider::from_env()
            }
        };
        *codex_provider.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = initial_provider;
        let (provider, detail) = {
            let guard = codex_provider.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            guard
                .as_ref()
                .map(|p| {
                    (
                        p.provider_name().to_owned(),
                        "Responses API · SQL drafts stay unexecuted".to_owned(),
                    )
                })
                .unwrap_or_else(|| {
                    (
                        "Offline draft".to_owned(),
                        "AI provider not configured · local drafts stay unexecuted".to_owned(),
                    )
                })
        };
        let _ = event_tx
            .send(RuntimeEvent::AgentProviderReady { provider, detail })
            .await;
        loop {
            let command = tokio::select! {
                biased;
                command = command_rx.recv() => command,
                completion = agent_completion_rx.recv() => completion,
            };
            let Some(command) = command else {
                break;
            };
            let command = match command {
                RuntimeCommand::CancelAgentWorkflowByRequest {
                    request_id,
                    target_request_id,
                } => match agent_start_requests.get(&target_request_id).copied() {
                    Some(run_id) => RuntimeCommand::CancelAgentWorkflow { request_id, run_id },
                    None => {
                        let _ = event_tx
                            .send(RuntimeEvent::AgentFailed {
                                request_id,
                                message: "Agent run is no longer active or has not started.".to_owned(),
                            })
                            .await;
                        continue;
                    }
                },
                command => command,
            };
            if let RuntimeCommand::CancelAgentWorkflow { run_id, .. } = &command {
                agent_start_requests.retain(|_, mapped_run_id| mapped_run_id != run_id);
            }
            match command {
                RuntimeCommand::ListConnections { request_id } => {
                    let event = match runtime.connection_api().list().await {
                        Ok(connections) => RuntimeEvent::ConnectionsLoaded {
                            request_id,
                            connections,
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::LoadConnectionDraft {
                    request_id,
                    connection_id,
                } => {
                    let event = match runtime.connection_api().get(&connection_id).await {
                        Ok(Some(connection)) => RuntimeEvent::ConnectionDraftLoaded {
                            request_id,
                            connection_id,
                            config: connection.config,
                        },
                        Ok(None) => RuntimeEvent::Failed {
                            request_id,
                            message: "Connection no longer exists".to_owned(),
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::IntrospectSchema {
                    request_id,
                    connection_id,
                    force_refresh,
                    invalidate_cache,
                } => {
                    let schema_api = runtime.schema_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        tracing::info!(
                            request_id = request_id.0,
                            connection_id = %connection_id,
                            force_refresh,
                            invalidate_cache,
                            "schema introspection started"
                        );
                        let result = async {
                            if invalidate_cache {
                                schema_api.invalidate_cache(&connection_id).await?;
                            }
                            schema_api.introspect_summary(&connection_id, force_refresh).await
                        }
                        .await;
                        let event = match result {
                            Ok(schema) => {
                                tracing::info!(
                                    request_id = request_id.0,
                                    connection_id = %connection_id,
                                    tables = schema.tables.len(),
                                    "schema introspection completed"
                                );
                                RuntimeEvent::SchemaLoaded { request_id, schema }
                            }
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::LoadTableInfo {
                    request_id,
                    connection_id,
                    schema,
                    table,
                } => {
                    let event = match runtime.schema_api().table_info(&connection_id, &schema, &table).await {
                        Ok(table_info) => RuntimeEvent::TableInfoLoaded { request_id, table_info },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::LoadTableDdl {
                    request_id,
                    connection_id,
                    schema,
                    table,
                } => {
                    let event = match runtime.schema_api().table_ddl(&connection_id, &schema, &table).await {
                        Ok(sql) => RuntimeEvent::TableDdlLoaded { request_id, sql },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::ProbeRoutineDebug {
                    request_id,
                    connection_id,
                } => {
                    let schema_api = runtime.schema_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match schema_api.routine_debug_probe(&connection_id).await {
                            Ok(probe) => RuntimeEvent::RoutineDebugProbeLoaded {
                                request_id,
                                connection_id,
                                probe,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ExecuteDdl {
                    request_id,
                    connection_id,
                    sql,
                } => {
                    let event = match runtime.schema_api().execute_ddl(&connection_id, &sql).await {
                        Ok(affected_rows) => RuntimeEvent::DdlCompleted {
                            request_id,
                            affected_rows,
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::LoadTableData {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    limit,
                    offset,
                    filters,
                    sorts,
                } => {
                    let event = match runtime
                        .table_data_api()
                        .fetch_rows(&connection_id, &schema, &table, &filters, &sorts, limit, offset)
                        .await
                    {
                        Ok((result, total_rows)) => RuntimeEvent::TableDataLoaded {
                            request_id,
                            result,
                            total_rows,
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::ListQueryFolders {
                    request_id,
                    connection_id,
                } => {
                    let event = match runtime.query_api().list_folders(&connection_id).await {
                        Ok(folders) => RuntimeEvent::QueryFoldersLoaded {
                            request_id,
                            folders: folders
                                .into_iter()
                                .map(|folder| crate::QueryFolderSummary {
                                    id: folder.id.to_string(),
                                    name: folder.name,
                                })
                                .collect(),
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::ListSavedQueries {
                    request_id,
                    connection_id,
                } => {
                    let event = match runtime.query_api().list_saved_queries(&connection_id).await {
                        Ok(queries) => RuntimeEvent::SavedQueriesLoaded {
                            request_id,
                            queries: queries
                                .into_iter()
                                .map(|query| crate::SavedQuerySummary {
                                    id: query.id.to_string(),
                                    name: query.name,
                                    sql: query.sql,
                                    folder: query.folder,
                                })
                                .collect(),
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::LoadSchemaDiagramLayout {
                    request_id,
                    connection_id,
                    schema,
                    focus_table,
                } => {
                    let event = crate::schema_diagram_layout_worker::load(
                        &runtime,
                        request_id,
                        &connection_id,
                        &schema,
                        &focus_table,
                    )
                    .await;
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::SaveSchemaDiagramLayout {
                    request_id,
                    connection_id,
                    schema,
                    focus_table,
                    positions_json,
                } => {
                    let event = crate::schema_diagram_layout_worker::save(
                        &runtime,
                        request_id,
                        &connection_id,
                        &schema,
                        &focus_table,
                        &positions_json,
                    )
                    .await;
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::LoadQueryHistory {
                    request_id,
                    connection_id,
                    limit,
                } => {
                    let event = match runtime.query_api().history(&connection_id, limit).await {
                        Ok(entries) => RuntimeEvent::QueryHistoryLoaded { request_id, entries },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::SaveQuery {
                    request_id,
                    connection_id,
                    saved_query_id,
                    name,
                    sql,
                    folder,
                } => {
                    let event = match runtime
                        .query_api()
                        .save_query_with_id(
                            &connection_id,
                            saved_query_id.as_deref(),
                            &name,
                            &sql,
                            folder.as_deref(),
                        )
                        .await
                    {
                        Ok(query) => RuntimeEvent::QuerySaved {
                            request_id,
                            query: crate::SavedQuerySummary {
                                id: query.id.to_string(),
                                name: query.name,
                                sql: query.sql,
                                folder: query.folder,
                            },
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::CreateQueryFolder {
                    request_id,
                    connection_id,
                    name,
                } => {
                    let event = match runtime.query_api().create_folder(&connection_id, &name).await {
                        Ok(_) => RuntimeEvent::OperationCompleted {
                            request_id,
                            operation: "query-folder.created",
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::RenameSavedQuery { request_id, id, name } => {
                    let event = match uuid::Uuid::parse_str(&id) {
                        Ok(id) => match runtime.query_api().rename_saved_query(&id, &name).await {
                            Ok(()) => RuntimeEvent::OperationCompleted {
                                request_id,
                                operation: "query.renamed",
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.to_string(),
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::DeleteSavedQuery { request_id, id } => {
                    let event = match uuid::Uuid::parse_str(&id) {
                        Ok(id) => match runtime.query_api().delete_saved_query(&id).await {
                            Ok(()) => RuntimeEvent::OperationCompleted {
                                request_id,
                                operation: "query.deleted",
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.to_string(),
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::DeleteQueryFolder { request_id, id } => {
                    let event = match uuid::Uuid::parse_str(&id) {
                        Ok(id) => match runtime.query_api().delete_folder(&id).await {
                            Ok(()) => RuntimeEvent::OperationCompleted {
                                request_id,
                                operation: "query-folder.deleted",
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.to_string(),
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::UpdateTableRow {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    column,
                    value,
                    pk_columns,
                    pk_values,
                } => {
                    let event = match runtime
                        .table_data_api()
                        .update_row(
                            &connection_id,
                            &schema,
                            &table,
                            &[column],
                            &[value],
                            &pk_columns,
                            &pk_values,
                        )
                        .await
                    {
                        Ok(_) => RuntimeEvent::OperationCompleted {
                            request_id,
                            operation: "table-row.updated",
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::DeleteTableRow {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    pk_columns,
                    pk_values,
                } => {
                    let event = match runtime
                        .table_data_api()
                        .delete_row(&connection_id, &schema, &table, &pk_columns, &pk_values)
                        .await
                    {
                        Ok(_) => RuntimeEvent::OperationCompleted {
                            request_id,
                            operation: "table-row.deleted",
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::InsertTableRow {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    columns,
                    values,
                } => {
                    let event = match runtime
                        .table_data_api()
                        .insert_row(&connection_id, &schema, &table, &columns, &values)
                        .await
                    {
                        Ok(_) => RuntimeEvent::OperationCompleted {
                            request_id,
                            operation: "table-row.inserted",
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::ApplyTableChanges {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    changes,
                } => {
                    let event = match runtime
                        .table_data_api()
                        .apply_mutations_detailed(&connection_id, &schema, &table, &changes)
                        .await
                    {
                        Ok(_) => RuntimeEvent::OperationCompleted {
                            request_id,
                            operation: "table-changes.applied",
                        },
                        Err(failure) => RuntimeEvent::TableChangesFailed {
                            request_id,
                            code: failure.error.code.clone(),
                            message: failure.error.message,
                            statement_index: failure.statement_index,
                            rolled_back: failure.rolled_back,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::ParkCompletedAgentRun { completed, events } => {
                    let request_id = completed.request_id;
                    agent_start_requests.remove(&request_id);
                    let parking = AgentRunParkingContext {
                        runtime: Arc::clone(&runtime),
                        event_tx: event_tx.clone(),
                        agent_runs: Arc::clone(&agent_runs),
                        target_generations: Arc::clone(&agent_target_generations),
                    };
                    let cancel_requested = agent_cancellation_intents.remove(&completed.run_id);
                    if park_completed_agent_run(&parking, *completed, cancel_requested).await {
                        send_agent_workflow_events(&event_tx, request_id, events).await;
                    }
                }
                RuntimeCommand::StartAgentWorkflow {
                    request_id,
                    prompt,
                    session,
                    document,
                    mode,
                    allow_read_only_auto_run,
                    context,
                } => {
                    let provider = codex_provider
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .clone();
                    let Some(provider) = provider else {
                        let _ = event_tx
                            .send(RuntimeEvent::AgentFailed {
                                request_id,
                                message: "AI provider is not configured. Open Agent settings and enter an API key."
                                    .to_owned(),
                            })
                            .await;
                        continue;
                    };
                    let workflow = AgentWorkflow::new(session.clone(), mode, allow_read_only_auto_run);
                    let initial_connection_id = session.connection_id.clone();
                    let execution_context = AgentExecutionContext::new(session, document, mode);
                    let target_generation = AgentConnectionTargetGeneration::default();
                    if let Some(handle) = current_connection_handle(&runtime, initial_connection_id.as_deref()) {
                        let _ = target_generation.pin_or_validate(handle);
                    }
                    let mut orchestrator = AgentRunOrchestrator::new(
                        Box::new(provider),
                        Box::new(AgentToolExecutor::new_with_target_generation(
                            Arc::clone(&runtime),
                            target_generation.clone(),
                        )),
                        workflow,
                        execution_context,
                        prompt,
                        context,
                    );
                    if let Ok(orchestrator) = orchestrator.as_mut() {
                        let provider_call_budget = agent_provider_calls
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .entry(orchestrator.workflow().session().id)
                            .or_default()
                            .clone();
                        orchestrator.set_provider_call_budget(provider_call_budget);
                    }
                    let Ok(mut orchestrator) = orchestrator else {
                        let _ = event_tx
                            .send(RuntimeEvent::AgentFailed {
                                request_id,
                                message: "Agent workflow could not start because its document is unavailable."
                                    .to_owned(),
                            })
                            .await;
                        continue;
                    };
                    let start_request_id = request_id;
                    let run_id = match orchestrator.run_id() {
                        Ok(run_id) => run_id,
                        Err(error) => {
                            let _ = event_tx
                                .send(RuntimeEvent::AgentFailed {
                                    request_id,
                                    message: error.to_string(),
                                })
                                .await;
                            continue;
                        }
                    };
                    let session_id = orchestrator.workflow().session().id;
                    let document_id = orchestrator.workflow().session().document_id.clone();
                    let connection_id = orchestrator.workflow().session().connection_id.clone();
                    agent_start_requests.insert(start_request_id, run_id);
                    agent_target_generations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(
                            run_id,
                            AgentTargetGenerationEntry {
                                connection_id: connection_id.clone(),
                                generation: target_generation.clone(),
                            },
                        );
                    // cc-scan:allow DUPLICATE_BLOCK — lifecycle setup is intentionally shared
                    let agent_cancellations = Arc::clone(&agent_cancellations);
                    let task_cancellations = Arc::clone(&agent_cancellations);
                    let task_command_tx = agent_completion_tx.clone();
                    let task_target_generation = target_generation.clone();
                    let task_connection_id = connection_id.clone();
                    let task_document_id = document_id.clone();
                    let (cancellation_task_id, cancellation_token) = register_agent_cancellation(
                        &agent_cancellations,
                        run_id,
                        session_id,
                        document_id,
                        connection_id,
                    );
                    tokio::spawn(async move {
                        let outcome = tokio::select! {
                            biased;
                            _ = cancellation_token.cancelled() => None,
                            events = orchestrator.run() => Some(events),
                        };
                        remove_agent_cancellation_if_current(&task_cancellations, run_id, cancellation_task_id);
                        if let Some(events) = outcome {
                            let _ = task_command_tx
                                .send(RuntimeCommand::ParkCompletedAgentRun {
                                    completed: Box::new(CompletedAgentRun {
                                        orchestrator,
                                        run_id,
                                        session_id,
                                        document_id: task_document_id,
                                        connection_id: task_connection_id,
                                        target_generation: task_target_generation,
                                        request_id,
                                    }),
                                    events,
                                })
                                .await;
                        }
                    });
                }
                RuntimeCommand::ContinueAgentWorkflow {
                    request_id,
                    run_id,
                    approved,
                    current_document,
                    applied_patch,
                    confirmation_request_hash,
                } => {
                    let Some(mut orchestrator) = agent_runs
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .remove(&run_id)
                    else {
                        let _ = event_tx
                            .send(RuntimeEvent::AgentFailed {
                                request_id,
                                message: format!("Agent run {run_id:?} is no longer active."),
                            })
                            .await;
                        continue;
                    };
                    let session_id = orchestrator.workflow().session().id;
                    let document_id = orchestrator.workflow().session().document_id.clone();
                    let connection_id = orchestrator.workflow().session().connection_id.clone();
                    let Some(task_target_generation) = agent_target_generations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .get(&run_id)
                        .map(|entry| entry.generation.clone())
                    else {
                        let _ = event_tx
                            .send(RuntimeEvent::AgentFailed {
                                request_id,
                                message: format!("Agent run {run_id:?} target connection changed before continuation."),
                            })
                            .await;
                        continue;
                    };
                    let event_tx = event_tx.clone();
                    let agent_cancellations = Arc::clone(&agent_cancellations);
                    let task_cancellations = Arc::clone(&agent_cancellations);
                    let task_command_tx = agent_completion_tx.clone();
                    let task_target_generations = Arc::clone(&agent_target_generations);
                    let task_connection_id = connection_id.clone();
                    let task_document_id = document_id.clone();
                    let (cancellation_task_id, cancellation_token) = register_agent_cancellation(
                        &agent_cancellations,
                        run_id,
                        session_id,
                        document_id,
                        connection_id,
                    );
                    tokio::spawn(async move {
                        let outcome = tokio::select! {
                            biased;
                            _ = cancellation_token.cancelled() => None,
                            result = orchestrator.resume_confirmation(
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
                                            completed: Box::new(CompletedAgentRun {
                                                orchestrator,
                                                run_id,
                                                session_id,
                                                document_id: task_document_id,
                                                connection_id: task_connection_id,
                                                target_generation: task_target_generation,
                                                request_id,
                                            }),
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
                RuntimeCommand::CancelAgentWorkflow { request_id, run_id } => {
                    let mutation_state = if let Some(entry) = agent_target_generations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .remove(&run_id)
                    {
                        entry.generation.revoke();
                        AgentMutationState::from_generation(&entry.generation)
                    } else {
                        AgentMutationState::default()
                    };
                    let cancellation = agent_cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .remove(&run_id);
                    if let Some(cancellation) = cancellation {
                        // Signal the backend before dropping the in-flight future. Dropping first
                        // removes the published PostgreSQL backend pid, so a late cancel can report
                        // success without interrupting a lock-waiting destructive statement.
                        let backend_cancel_error = if let Some(connection_id) = cancellation.connection_id.clone() {
                            cancel_agent_connection_backend(&runtime, &connection_id).await
                        } else {
                            None
                        };
                        cancellation.token.cancel();
                        if let Some(error) = backend_cancel_error {
                            let event = AgentWorkflowEvent::Failed {
                                run_id,
                                session_id: cancellation.session_id,
                                document_id: cancellation.document_id,
                                message: format!(
                                    "Database cancellation could not be confirmed; execution outcome is unknown: {}",
                                    error
                                ),
                            };
                            let _ = event_tx.send(RuntimeEvent::AgentWorkflow { request_id, event }).await;
                            continue;
                        }
                        let clean_cancelled = AgentWorkflowEvent::Cancelled {
                            run_id,
                            session_id: cancellation.session_id,
                            document_id: cancellation.document_id.clone(),
                        };
                        let event = agent_stop_terminal_event(
                            run_id,
                            cancellation.session_id,
                            cancellation.document_id,
                            mutation_state,
                            clean_cancelled,
                        );
                        let _ = event_tx.send(RuntimeEvent::AgentWorkflow { request_id, event }).await;
                        continue;
                    }
                    let Some(mut orchestrator) = agent_runs
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .remove(&run_id)
                    else {
                        // The executing task removes its cancellation registration just before
                        // publishing completion. If Stop arrives in that handoff window, remember
                        // the intent so a simultaneous confirmation can never be parked.
                        agent_cancellation_intents.insert(run_id);
                        let _ = event_tx
                            .send(RuntimeEvent::AgentFailed {
                                request_id,
                                message: format!("Agent run {run_id:?} is no longer active."),
                            })
                            .await;
                        continue;
                    };
                    let session_id = orchestrator.workflow().session().id;
                    let document_id = orchestrator.workflow().session().document_id.clone();
                    match orchestrator.cancel() {
                        Ok(event) => {
                            let event =
                                agent_stop_terminal_event(run_id, session_id, document_id, mutation_state, event);
                            let _ = event_tx.send(RuntimeEvent::AgentWorkflow { request_id, event }).await;
                        }
                        Err(error) => {
                            let _ = event_tx
                                .send(RuntimeEvent::AgentFailed {
                                    request_id,
                                    message: error.to_string(),
                                })
                                .await;
                        }
                    }
                }
                RuntimeCommand::CancelAgentWorkflowByRequest { .. } => {
                    unreachable!("request-scoped agent cancellation is resolved before command dispatch")
                }
                RuntimeCommand::RequestSqlPrediction {
                    request_id,
                    document_id,
                    document_version,
                    anchor,
                    replacement_range,
                    context,
                } => {
                    if prediction_is_in_cooldown(&prediction_cooldown) {
                        let _ = event_tx
                            .send(RuntimeEvent::SqlPredictionFailed {
                                request_id,
                                document_id,
                                document_version,
                                anchor,
                                replacement_range,
                                message: "AI prediction temporarily unavailable; retry shortly".to_owned(),
                            })
                            .await;
                        continue;
                    }
                    let provider = codex_provider
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .clone();
                    let Some(provider) = provider else {
                        let _ = event_tx
                            .send(RuntimeEvent::SqlPredictionFailed {
                                request_id,
                                document_id,
                                document_version,
                                anchor,
                                replacement_range,
                                message: "AI provider is not configured".to_owned(),
                            })
                            .await;
                        continue;
                    };
                    let (cancel_tx, mut cancel_rx) = oneshot::channel();
                    prediction_cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(request_id, cancel_tx);
                    let event_tx = event_tx.clone();
                    let cancellation_map = Arc::clone(&prediction_cancellations);
                    let prediction_cooldown = Arc::clone(&prediction_cooldown);
                    tokio::spawn(async move {
                        let provider_started_at = std::time::Instant::now();
                        tokio::select! {
                            _ = &mut cancel_rx => {}
                            prediction = provider.predict_sql(&context) => {
                                let provider_latency_ms = provider_started_at.elapsed().as_millis();
                                tracing::debug!(
                                    request_id = request_id.0,
                                    document_id = %document_id,
                                    provider_latency_ms,
                                    "SQL prediction provider completed"
                                );
                                let backoff = prediction.as_ref().err().and_then(prediction_backoff);
                                let event = match prediction {
                                    Ok(prediction) => RuntimeEvent::SqlPredictionReady {
                                        request_id,
                                        document_id,
                                    document_version,
                                    anchor,
                                    replacement_range,
                                    prediction,
                                    },
                                    Err(error) => RuntimeEvent::SqlPredictionFailed {
                                        request_id,
                                        document_id,
                                        document_version,
                                        anchor,
                                        replacement_range,
                                        message: error.to_string(),
                                    },
                                };
                                if let Some(duration) = backoff {
                                    *prediction_cooldown
                                        .lock()
                                        .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                                        Some(std::time::Instant::now() + duration);
                                }
                                let _ = event_tx.send(event).await;
                            }
                        }
                        cancellation_map
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .remove(&request_id);
                    });
                }
                RuntimeCommand::CreateConnection {
                    request_id,
                    config,
                    password,
                } => {
                    let event = match runtime.connection_api().create(config, &password).await {
                        Ok(_) => RuntimeEvent::OperationCompleted {
                            request_id,
                            operation: "connection.created",
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::UpdateConnection {
                    request_id,
                    connection_id,
                    config,
                    password,
                } => {
                    let mutation_states =
                        revoke_agent_target_generations_for_connection(&agent_target_generations, &connection_id);
                    let backend_cancel_error =
                        if connection_has_active_agent_cancellation(&agent_cancellations, &connection_id) {
                            // Revoke first so no newly published backend can start executing, then
                            // signal the backend before dropping the task future erases its pid.
                            cancel_agent_connection_backend(&runtime, &connection_id).await
                        } else {
                            None
                        };
                    for event in invalidate_agent_runs_for_connection(
                        &agent_runs,
                        &agent_cancellations,
                        &connection_id,
                        backend_cancel_error.as_deref(),
                        &mutation_states,
                    ) {
                        let _ = event_tx.send(RuntimeEvent::AgentWorkflow { request_id, event }).await;
                    }
                    let event = match runtime
                        .connection_api()
                        .update(&connection_id, config, password.as_deref())
                        .await
                    {
                        Ok(()) => RuntimeEvent::OperationCompleted {
                            request_id,
                            operation: "connection.updated",
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::DeleteConnection {
                    request_id,
                    connection_id,
                } => {
                    let mutation_states =
                        revoke_agent_target_generations_for_connection(&agent_target_generations, &connection_id);
                    let backend_cancel_error =
                        if connection_has_active_agent_cancellation(&agent_cancellations, &connection_id) {
                            // Revoke first so no newly published backend can start executing, then
                            // signal the backend before dropping the task future erases its pid.
                            cancel_agent_connection_backend(&runtime, &connection_id).await
                        } else {
                            None
                        };
                    for event in invalidate_agent_runs_for_connection(
                        &agent_runs,
                        &agent_cancellations,
                        &connection_id,
                        backend_cancel_error.as_deref(),
                        &mutation_states,
                    ) {
                        let _ = event_tx.send(RuntimeEvent::AgentWorkflow { request_id, event }).await;
                    }
                    let event = match runtime.connection_api().delete(&connection_id).await {
                        Ok(()) => RuntimeEvent::OperationCompleted {
                            request_id,
                            operation: "connection.deleted",
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::TestConnection {
                    request_id,
                    config,
                    password,
                } => {
                    let (cancel_tx, cancel_rx) = oneshot::channel();
                    connection_test_cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(request_id, cancel_tx);
                    let connection_api = runtime.connection_api();
                    let event_tx = event_tx.clone();
                    let cancellations = Arc::clone(&connection_test_cancellations);
                    tokio::spawn(async move {
                        let result = await_test_or_cancel(connection_api.test(&config, &password), cancel_rx).await;
                        cancellations
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .remove(&request_id);
                        if let Some(result) = result {
                            let event = match result {
                                Ok(()) => RuntimeEvent::OperationCompleted {
                                    request_id,
                                    operation: "connection.tested",
                                },
                                Err(error) => {
                                    tracing::warn!(
                                        request_id = request_id.0,
                                        error = %error.message,
                                        "test connection failed"
                                    );
                                    RuntimeEvent::Failed {
                                        request_id,
                                        message: error.message,
                                    }
                                }
                            };
                            let _ = event_tx.send(event).await;
                        }
                    });
                }
                RuntimeCommand::CancelTestConnection { request_id } => {
                    if let Some(cancel) = connection_test_cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .remove(&request_id)
                    {
                        let _ = cancel.send(());
                    }
                }
                RuntimeCommand::Document {
                    request_id,
                    connection_id,
                    action,
                } => {
                    let runtime = runtime.clone();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match db_pro_core::domain::connection::ConnectionId::parse(&connection_id) {
                            Ok(id) => match document_request(&runtime, id, action).await {
                                Ok(response) => RuntimeEvent::Document {
                                    request_id,
                                    connection_id,
                                    response,
                                },
                                Err(error) => RuntimeEvent::DocumentFailed {
                                    request_id,
                                    message: error.to_string(),
                                },
                            },
                            Err(_) => RuntimeEvent::DocumentFailed {
                                request_id,
                                message: "invalid connection ID".into(),
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::Connect {
                    request_id,
                    connection_id,
                } => {
                    let connection_api = runtime.connection_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        tracing::info!(
                            request_id = request_id.0,
                            connection_id = %connection_id,
                            "connection started"
                        );
                        let event = match connection_api.connect(&connection_id).await {
                            Ok(()) => {
                                tracing::info!(
                                    request_id = request_id.0,
                                    connection_id = %connection_id,
                                    "connection completed"
                                );
                                RuntimeEvent::Connected {
                                    request_id,
                                    connection_id,
                                }
                            }
                            Err(error) => {
                                tracing::warn!(
                                    request_id = request_id.0,
                                    connection_id = %connection_id,
                                    error = %error.message,
                                    "connection failed"
                                );
                                RuntimeEvent::Failed {
                                    request_id,
                                    message: error.message,
                                }
                            }
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::Disconnect {
                    request_id,
                    connection_id,
                } => {
                    let mutation_states =
                        revoke_agent_target_generations_for_connection(&agent_target_generations, &connection_id);
                    let backend_cancel_error =
                        if connection_has_active_agent_cancellation(&agent_cancellations, &connection_id) {
                            // Revoke first so no newly published backend can start executing, then
                            // signal the backend before dropping the task future erases its pid.
                            cancel_agent_connection_backend(&runtime, &connection_id).await
                        } else {
                            None
                        };
                    for event in invalidate_agent_runs_for_connection(
                        &agent_runs,
                        &agent_cancellations,
                        &connection_id,
                        backend_cancel_error.as_deref(),
                        &mutation_states,
                    ) {
                        let _ = event_tx.send(RuntimeEvent::AgentWorkflow { request_id, event }).await;
                    }
                    // Awaited so a following Connect cannot reuse the handle this call closes.
                    let event = match runtime.connection_api().disconnect(&connection_id).await {
                        Ok(()) => RuntimeEvent::OperationCompleted {
                            request_id,
                            operation: "connection.disconnected",
                        },
                        Err(error) if error.code == "NOT_FOUND" => RuntimeEvent::OperationCompleted {
                            request_id,
                            operation: "connection.disconnected",
                        },
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        },
                    };
                    let _ = event_tx.send(event).await;
                }
                RuntimeCommand::ExecuteQuery {
                    request_id,
                    connection_id,
                    sql,
                    params,
                    max_rows,
                    schema,
                    session_id,
                } => {
                    let (cancel_tx, cancel_rx) = oneshot::channel();
                    let query_api = runtime.query_api();
                    query_cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(
                            request_id,
                            QueryCancellation {
                                sender: cancel_tx,
                                query_api: query_api.clone(),
                                connection_id: connection_id.clone(),
                            },
                        );
                    let event_tx = event_tx.clone();
                    let query_cancellations = Arc::clone(&query_cancellations);
                    tokio::spawn(async move {
                        let result = tokio::select! {
                            result = db_pro_core::application::with_query_session(
                                session_id.as_deref(),
                                query_api.execute_page_with_params(
                                    &connection_id,
                                    &sql,
                                    &params,
                                    None,
                                    schema.as_deref(),
                                    max_rows,
                                ),
                            ) => result,
                            _ = cancel_rx => Err(crate::DbErrorDto {
                                code: "QUERY_CANCELLED".to_owned(),
                                message: "Query cancelled".to_owned(),
                                message_id: "error.query.cancelled".to_owned(),
                                retryable: false,
                                position: None,
                            }),
                        };
                        let event = match result {
                            Ok(page) => RuntimeEvent::QueryCompleted {
                                request_id,
                                result: page.result,
                                truncated: page.truncated,
                                messages: page.messages,
                            },
                            Err(error) if error.code == "QUERY_CANCELLED" => {
                                RuntimeEvent::QueryCancelled { request_id }
                            }
                            Err(error) => RuntimeEvent::QueryFailedDetailed { request_id, error },
                        };
                        query_cancellations
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .remove(&request_id);
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ExecuteQueryMulti {
                    request_id,
                    connection_id,
                    sql,
                    schema,
                    session_id,
                } => {
                    let (cancel_tx, cancel_rx) = oneshot::channel();
                    let query_api = runtime.query_api();
                    query_cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(
                            request_id,
                            QueryCancellation {
                                sender: cancel_tx,
                                query_api: query_api.clone(),
                                connection_id: connection_id.clone(),
                            },
                        );
                    let event_tx = event_tx.clone();
                    let query_cancellations = Arc::clone(&query_cancellations);
                    tokio::spawn(async move {
                        let result = tokio::select! {
                            result = db_pro_core::application::with_query_session(
                                session_id.as_deref(),
                                query_api.execute_multi(&connection_id, &sql, None, schema.as_deref()),
                            ) => result,
                            _ = cancel_rx => Err(crate::DbErrorDto {
                                code: "QUERY_CANCELLED".to_owned(),
                                message: "Query cancelled".to_owned(),
                                message_id: "error.query.cancelled".to_owned(),
                                retryable: false,
                                position: None,
                            }),
                        };
                        let event = match result {
                            Ok(output) => RuntimeEvent::QueryMultiCompleted { request_id, output },
                            Err(error) if error.code == "QUERY_CANCELLED" => {
                                RuntimeEvent::QueryCancelled { request_id }
                            }
                            Err(error) => RuntimeEvent::QueryFailedDetailed { request_id, error },
                        };
                        query_cancellations
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .remove(&request_id);
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ExplainQuery {
                    request_id,
                    connection_id,
                    sql,
                    params,
                    analyze,
                    schema,
                    session_id,
                } => {
                    let (cancel_tx, cancel_rx) = oneshot::channel();
                    let query_api = runtime.query_api();
                    query_cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(
                            request_id,
                            QueryCancellation {
                                sender: cancel_tx,
                                query_api: query_api.clone(),
                                connection_id: connection_id.clone(),
                            },
                        );
                    let event_tx = event_tx.clone();
                    let query_cancellations = Arc::clone(&query_cancellations);
                    tokio::spawn(async move {
                        let result = tokio::select! {
                            result = db_pro_core::application::with_query_session(
                                session_id.as_deref(),
                                query_api.explain(&connection_id, &sql, &params, analyze, schema.as_deref()),
                            ) => result,
                            _ = cancel_rx => Err(crate::DbErrorDto {
                                code: "QUERY_CANCELLED".to_owned(),
                                message: "Query cancelled".to_owned(),
                                message_id: "error.query.cancelled".to_owned(),
                                retryable: false,
                                position: None,
                            }),
                        };
                        let event = match result {
                            Ok(plan) => match serde_json::to_string_pretty(&plan) {
                                Ok(plan) => RuntimeEvent::ExplainCompleted { request_id, plan },
                                Err(error) => RuntimeEvent::Failed {
                                    request_id,
                                    message: format!("failed to format query plan: {error}"),
                                },
                            },
                            Err(error) if error.code == "QUERY_CANCELLED" => {
                                RuntimeEvent::QueryCancelled { request_id }
                            }
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        query_cancellations
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .remove(&request_id);
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::Backup { request_id, options } => {
                    let _ = event_tx
                        .send(RuntimeEvent::OperationProgress {
                            request_id,
                            operation: "backup",
                            status: "started",
                        })
                        .await;
                    let (cancel_tx, cancel_rx) = oneshot::channel();
                    cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(request_id, cancel_tx);
                    let backup_api = runtime.backup_api();
                    let event_tx = event_tx.clone();
                    let cancellations = Arc::clone(&cancellations);
                    tokio::spawn(async move {
                        let result = tokio::select! {
                            result = backup_api.backup(&options) => Some(result),
                            _ = cancel_rx => None,
                        };
                        cancellations
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .remove(&request_id);
                        let status = match result {
                            Some(Ok(result)) => {
                                let _ = event_tx
                                    .send(RuntimeEvent::BackupCompleted {
                                        request_id,
                                        output_path: result.output_path,
                                        size_bytes: result.size_bytes,
                                    })
                                    .await;
                                "completed"
                            }
                            Some(Err(error)) => {
                                let _ = event_tx
                                    .send(RuntimeEvent::Failed {
                                        request_id,
                                        message: error.message,
                                    })
                                    .await;
                                "failed"
                            }
                            None => "cancelled",
                        };
                        let _ = event_tx
                            .send(RuntimeEvent::OperationProgress {
                                request_id,
                                operation: "backup",
                                status,
                            })
                            .await;
                    });
                }
                RuntimeCommand::Restore { request_id, options } => {
                    let _ = event_tx
                        .send(RuntimeEvent::OperationProgress {
                            request_id,
                            operation: "restore",
                            status: "started",
                        })
                        .await;
                    let (cancel_tx, cancel_rx) = oneshot::channel();
                    cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(request_id, cancel_tx);
                    let backup_api = runtime.backup_api();
                    let event_tx = event_tx.clone();
                    let cancellations = Arc::clone(&cancellations);
                    tokio::spawn(async move {
                        let result = tokio::select! {
                            result = backup_api.restore(&options) => Some(result),
                            _ = cancel_rx => None,
                        };
                        cancellations
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .remove(&request_id);
                        let status = match result {
                            Some(Ok(())) => "completed",
                            Some(Err(error)) => {
                                let _ = event_tx
                                    .send(RuntimeEvent::Failed {
                                        request_id,
                                        message: error.message,
                                    })
                                    .await;
                                "failed"
                            }
                            None => "cancelled",
                        };
                        let _ = event_tx
                            .send(RuntimeEvent::OperationProgress {
                                request_id,
                                operation: "restore",
                                status,
                            })
                            .await;
                    });
                }
                RuntimeCommand::MonitoringSnapshot {
                    request_id,
                    connection_id,
                    sort,
                } => {
                    let monitoring_api = runtime.monitoring_api();
                    let queries = runtime.query_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let result = match sort {
                            db_pro_core::domain::monitoring::StatStatementSort::Advisor(target) => {
                                monitoring_api.advisor_snapshot(&connection_id, target, &queries).await
                            }
                            _ => monitoring_api.snapshot(&connection_id, sort).await,
                        };
                        let event = match result {
                            Ok(snapshot) => RuntimeEvent::MonitoringSnapshotLoaded {
                                request_id,
                                connection_id,
                                snapshot: Box::new(snapshot),
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::MonitoringCancelBackend {
                    request_id,
                    connection_id,
                    backend_id,
                    expected_backend_start,
                } => {
                    let monitoring_api = runtime.monitoring_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match monitoring_api
                            .cancel_backend(&connection_id, backend_id, &expected_backend_start)
                            .await
                        {
                            Ok(succeeded) => RuntimeEvent::MonitoringActionCompleted {
                                request_id,
                                action: "cancel",
                                backend_id,
                                succeeded,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::MonitoringTerminateBackend {
                    request_id,
                    connection_id,
                    backend_id,
                    expected_backend_start,
                } => {
                    let monitoring_api = runtime.monitoring_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match monitoring_api
                            .terminate_backend(&connection_id, backend_id, &expected_backend_start)
                            .await
                        {
                            Ok(succeeded) => RuntimeEvent::MonitoringActionCompleted {
                                request_id,
                                action: "terminate",
                                backend_id,
                                succeeded,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::MonitoringMaintenance {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    action,
                    confirmed,
                } => {
                    let monitoring_api = runtime.monitoring_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match monitoring_api
                            .run_maintenance(&connection_id, schema.as_deref(), table.as_deref(), action, confirmed)
                            .await
                        {
                            Ok(()) => RuntimeEvent::MonitoringActionCompleted {
                                request_id,
                                action: "maintenance",
                                backend_id: 0,
                                succeeded: true,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::MonitoringStatStatements {
                    request_id,
                    connection_id,
                    sort,
                    limit,
                } => {
                    let monitoring_api = runtime.monitoring_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match monitoring_api.stat_statements(&connection_id, sort, limit).await {
                            Ok(workload) => RuntimeEvent::MonitoringWorkloadLoaded {
                                request_id,
                                connection_id,
                                workload,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::MonitoringResetStatStatements {
                    request_id,
                    connection_id,
                    confirmed,
                } => {
                    let monitoring_api = runtime.monitoring_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match monitoring_api.reset_stat_statements(&connection_id, confirmed).await {
                            Ok(()) => RuntimeEvent::MonitoringActionCompleted {
                                request_id,
                                action: "reset_stat_statements",
                                backend_id: 0,
                                succeeded: true,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::AuditEventsLoad {
                    request_id,
                    connection_id,
                    filter,
                    limit,
                } => {
                    let audit_api = runtime.audit_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match audit_api.load_page(&connection_id, filter, limit).await {
                            Ok(page) => RuntimeEvent::AuditPageLoaded {
                                request_id,
                                connection_id,
                                page,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ListPgSettings {
                    request_id,
                    connection_id,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api.list_pg_settings(&connection_id).await {
                            Ok(snapshot) => RuntimeEvent::PgSettingsLoaded {
                                request_id,
                                connection_id,
                                snapshot,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::SetPgSettingSession {
                    request_id,
                    connection_id,
                    name,
                    value,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api.set_pg_setting_session(&connection_id, &name, &value).await {
                            Ok(()) => RuntimeEvent::PgSettingActionCompleted {
                                request_id,
                                action: "set",
                                name,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ResetPgSettingSession {
                    request_id,
                    connection_id,
                    name,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api.reset_pg_setting_session(&connection_id, &name).await {
                            Ok(()) => RuntimeEvent::PgSettingActionCompleted {
                                request_id,
                                action: "reset",
                                name,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ListFdwInventory {
                    request_id,
                    connection_id,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api.list_fdw_inventory(&connection_id).await {
                            Ok(inventory) => RuntimeEvent::FdwInventoryLoaded {
                                request_id,
                                connection_id,
                                inventory,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::CreateFdwServer {
                    request_id,
                    connection_id,
                    name,
                    fdw,
                    host,
                    dbname,
                    port,
                    confirmed,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api
                            .create_fdw_server(&connection_id, &name, &fdw, &host, &dbname, &port, confirmed)
                            .await
                        {
                            Ok(()) => RuntimeEvent::FdwActionCompleted {
                                request_id,
                                action: "create_server",
                                name,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::DropFdwServer {
                    request_id,
                    connection_id,
                    name,
                    cascade,
                    confirmed,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api
                            .drop_fdw_server(&connection_id, &name, cascade, confirmed)
                            .await
                        {
                            Ok(()) => RuntimeEvent::FdwActionCompleted {
                                request_id,
                                action: "drop_server",
                                name,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ListReplicationInventory {
                    request_id,
                    connection_id,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api.list_replication_inventory(&connection_id).await {
                            Ok(inventory) => RuntimeEvent::ReplicationInventoryLoaded {
                                request_id,
                                connection_id,
                                inventory,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::CreatePublicationAll {
                    request_id,
                    connection_id,
                    name,
                    confirmed,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api
                            .create_publication_all(&connection_id, &name, confirmed)
                            .await
                        {
                            Ok(()) => RuntimeEvent::ReplicationActionCompleted {
                                request_id,
                                action: "create_publication",
                                name,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::DropPublication {
                    request_id,
                    connection_id,
                    name,
                    confirmed,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api.drop_publication(&connection_id, &name, confirmed).await {
                            Ok(()) => RuntimeEvent::ReplicationActionCompleted {
                                request_id,
                                action: "drop_publication",
                                name,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::DropSubscription {
                    request_id,
                    connection_id,
                    name,
                    confirmed,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api.drop_subscription(&connection_id, &name, confirmed).await {
                            Ok(()) => RuntimeEvent::ReplicationActionCompleted {
                                request_id,
                                action: "drop_subscription",
                                name,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ListEventTriggers {
                    request_id,
                    connection_id,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api.list_event_triggers(&connection_id).await {
                            Ok(inventory) => RuntimeEvent::EventTriggerInventoryLoaded {
                                request_id,
                                connection_id,
                                inventory,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::CreateEventTrigger {
                    request_id,
                    connection_id,
                    name,
                    event,
                    function_ref,
                    tags_csv,
                    confirmed,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api
                            .create_event_trigger(&connection_id, &name, &event, &function_ref, &tags_csv, confirmed)
                            .await
                        {
                            Ok(()) => RuntimeEvent::EventTriggerActionCompleted {
                                request_id,
                                action: "create",
                                name,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::DropEventTrigger {
                    request_id,
                    connection_id,
                    name,
                    confirmed,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api.drop_event_trigger(&connection_id, &name, confirmed).await {
                            Ok(()) => RuntimeEvent::EventTriggerActionCompleted {
                                request_id,
                                action: "drop",
                                name,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::AlterEventTrigger {
                    request_id,
                    connection_id,
                    name,
                    mode,
                    confirmed,
                } => {
                    let postgres_api = runtime.postgres_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match postgres_api
                            .alter_event_trigger(&connection_id, &name, &mode, confirmed)
                            .await
                        {
                            Ok(()) => RuntimeEvent::EventTriggerActionCompleted {
                                request_id,
                                action: "alter",
                                name,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ListUsers {
                    request_id,
                    connection_id,
                } => {
                    let user_api = runtime.user_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match user_api.list_users(&connection_id).await {
                            Ok(users) => RuntimeEvent::UsersLoaded {
                                request_id,
                                connection_id,
                                users,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::CreateRole {
                    request_id,
                    connection_id,
                    name,
                    login,
                } => {
                    let user_api = runtime.user_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match user_api.create_role(&connection_id, &name, login).await {
                            Ok(()) => RuntimeEvent::OperationCompleted {
                                request_id,
                                operation: "create_role",
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::DropRole {
                    request_id,
                    connection_id,
                    name,
                } => {
                    let user_api = runtime.user_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match user_api.drop_role(&connection_id, &name).await {
                            Ok(()) => RuntimeEvent::OperationCompleted {
                                request_id,
                                operation: "drop_role",
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ListPrivileges {
                    request_id,
                    connection_id,
                    role_name,
                } => {
                    let user_api = runtime.user_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match user_api.list_privileges(&connection_id, &role_name).await {
                            Ok(privileges) => RuntimeEvent::PrivilegesLoaded {
                                request_id,
                                connection_id,
                                role_name,
                                privileges,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ListTableRls {
                    request_id,
                    connection_id,
                    schema,
                    table,
                } => {
                    let rls_api = runtime.rls_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match rls_api.table_rls_state(&connection_id, &schema, &table).await {
                            Ok(state) => RuntimeEvent::TableRlsLoaded {
                                request_id,
                                connection_id,
                                state,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::AlterRole {
                    request_id,
                    connection_id,
                    name,
                    attributes,
                } => {
                    let user_api = runtime.user_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match user_api.alter_role(&connection_id, &name, attributes).await {
                            Ok(()) => RuntimeEvent::OperationCompleted {
                                request_id,
                                operation: "alter_role",
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::UpdateRolePassword {
                    request_id,
                    connection_id,
                    name,
                    password,
                } => {
                    let user_api = runtime.user_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        // Do not include password in any event/log payload.
                        let event = match user_api.update_password(&connection_id, &name, &password).await {
                            Ok(()) => RuntimeEvent::OperationCompleted {
                                request_id,
                                operation: "update_role_password",
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        drop(password);
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::ListMemberships {
                    request_id,
                    connection_id,
                    member,
                } => {
                    let user_api = runtime.user_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match user_api.list_memberships(&connection_id, &member).await {
                            Ok(memberships) => RuntimeEvent::MembershipsLoaded {
                                request_id,
                                connection_id,
                                member,
                                memberships,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::GrantMembership {
                    request_id,
                    connection_id,
                    role,
                    member,
                } => {
                    let user_api = runtime.user_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match user_api.grant_membership(&connection_id, &role, &member).await {
                            Ok(()) => RuntimeEvent::OperationCompleted {
                                request_id,
                                operation: "grant_membership",
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::RevokeMembership {
                    request_id,
                    connection_id,
                    role,
                    member,
                } => {
                    let user_api = runtime.user_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match user_api.revoke_membership(&connection_id, &role, &member).await {
                            Ok(()) => RuntimeEvent::OperationCompleted {
                                request_id,
                                operation: "revoke_membership",
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::GrantPrivilege {
                    request_id,
                    connection_id,
                    role_name,
                    object_kind,
                    schema,
                    object_name,
                    privilege,
                } => {
                    let user_api = runtime.user_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match user_api
                            .grant_privilege(
                                &connection_id,
                                &role_name,
                                object_kind,
                                &schema,
                                &object_name,
                                &privilege,
                            )
                            .await
                        {
                            Ok(()) => RuntimeEvent::OperationCompleted {
                                request_id,
                                operation: "grant_privilege",
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::RevokePrivilege {
                    request_id,
                    connection_id,
                    role_name,
                    object_kind,
                    schema,
                    object_name,
                    privilege,
                } => {
                    let user_api = runtime.user_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match user_api
                            .revoke_privilege(
                                &connection_id,
                                &role_name,
                                object_kind,
                                &schema,
                                &object_name,
                                &privilege,
                            )
                            .await
                        {
                            Ok(()) => RuntimeEvent::OperationCompleted {
                                request_id,
                                operation: "revoke_privilege",
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::DiffTableDataKeyed {
                    request_id,
                    source_id,
                    target_id,
                    schema,
                    table,
                    key_columns,
                    sample_limit,
                } => {
                    let data_diff_api = runtime.data_diff_api();
                    let event_tx = event_tx.clone();
                    tokio::spawn(async move {
                        let event = match data_diff_api
                            .diff_table_data_keyed(&source_id, &target_id, &schema, &table, &key_columns, sample_limit)
                            .await
                        {
                            Ok(diff) => RuntimeEvent::DataDiffLoaded {
                                request_id,
                                source_id,
                                target_id,
                                diff,
                            },
                            Err(error) => RuntimeEvent::Failed {
                                request_id,
                                message: error.message,
                            },
                        };
                        let _ = event_tx.send(event).await;
                    });
                }
                RuntimeCommand::CancelQuery { request_id } => {
                    let query_cancellation = query_cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .remove(&request_id);
                    if let Some(query_cancellation) = query_cancellation {
                        match query_cancellation
                            .query_api
                            .cancel(&query_cancellation.connection_id)
                            .await
                        {
                            Ok(()) => {
                                let _ = query_cancellation.sender.send(());
                            }
                            Err(error) => {
                                tracing::warn!(
                                    request_id = request_id.0,
                                    code = %error.code,
                                    "query cancellation was not applied"
                                );
                                let _ = event_tx
                                    .send(RuntimeEvent::Failed {
                                        request_id,
                                        message: format!("query cancellation failed: {}", error.message),
                                    })
                                    .await;
                            }
                        }
                    }
                }
                RuntimeCommand::CancelSqlPrediction { request_id } => {
                    if let Some(sender) = prediction_cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .remove(&request_id)
                    {
                        let _ = sender.send(());
                    }
                }
                RuntimeCommand::CancelOperation { request_id } => {
                    if let Some(sender) = cancellations
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .remove(&request_id)
                    {
                        let _ = sender.send(());
                    }
                }
                RuntimeCommand::ForgetAgent { request_id } => {
                    let event = match runtime.delete_agent_api_key().await {
                        Ok(()) => {
                            *codex_provider.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                            tracing::info!("AI provider key forgotten");
                            RuntimeEvent::AgentForgotten { request_id }
                        }
                        Err(error) => RuntimeEvent::Failed {
                            request_id,
                            message: format!("could not forget Agent API key: {error}"),
                        },
                    };
                    if event_tx.send(event).await.is_err() {
                        break;
                    }
                }
                RuntimeCommand::ConfigureAgent { request_id, api_key } => {
                    let api_key = api_key.trim().to_owned();
                    // Build the new provider (Groq if key looks like one, else OpenAI).
                    let event = match CodexProvider::from_api_key(api_key.clone()) {
                        Ok(new_provider) => match runtime.store_agent_api_key(&api_key).await {
                            Ok(()) => {
                                let provider_name = new_provider.provider_name().to_owned();
                                let detail = format!("{provider_name} Responses API · SQL drafts stay unexecuted");
                                *codex_provider.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
                                    Some(new_provider);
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
                    let _ = event_tx.send(event).await;
                }
            }
        }
    });

    (command_tx, event_rx)
}

fn prediction_is_in_cooldown(cooldown: &PredictionCooldown) -> bool {
    let mut guard = cooldown.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match *guard {
        Some(until) if until > std::time::Instant::now() => true,
        Some(_) => {
            *guard = None;
            false
        }
        None => false,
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

fn prediction_backoff(error: &CodexProviderError) -> Option<std::time::Duration> {
    match error {
        CodexProviderError::Http { status: 429, .. } => Some(std::time::Duration::from_secs(2)),
        CodexProviderError::Http { status, .. } if *status >= 500 => Some(std::time::Duration::from_secs(1)),
        CodexProviderError::Request(_) => Some(std::time::Duration::from_secs(1)),
        _ => None,
    }
}

async fn await_test_or_cancel<F: Future>(test: F, cancel_rx: oneshot::Receiver<()>) -> Option<F::Output> {
    tokio::select! {
        result = test => Some(result),
        _ = cancel_rx => None,
    }
}

#[cfg(test)]
#[path = "tests/worker_tests.rs"]
mod tests;

async fn document_request(
    runtime: &DbProRuntime,
    id: db_pro_core::domain::connection::ConnectionId,
    action: db_pro_core::ports::DocumentAction,
) -> Result<db_pro_core::ports::DocumentResponse, db_pro_core::domain::error::DbError> {
    use db_pro_core::{
        domain::error::DbError,
        ports::{DbConnector, DocumentAction, DocumentRecord, DocumentResponse},
    };
    let DocumentAction::Changes(command) = action else {
        return runtime.documents().execute(&id, action).await;
    };
    let handle = runtime
        .registry()
        .get(&id)
        .ok_or_else(|| DbError::ConnectionFailed("Connect before opening Changes".into()))?;
    let event = runtime.connector().change(&handle, command).await?;
    let extended_json = serde_json::to_string(&event).map_err(|e| DbError::Internal(e.to_string()))?;
    Ok(DocumentResponse::Documents(vec![DocumentRecord {
        extended_json,
        bson: vec![],
        id_bson: None,
        fields: vec![],
    }]))
}
