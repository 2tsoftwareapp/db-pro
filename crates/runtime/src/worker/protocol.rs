use crate::{AgentWorkflowEvent, ConnectionSummary, SqlPredictionContext};
use db_pro_core::application::sql_builder::{RowCondition, SortClause};
use db_pro_core::application::{MutationStatementPreview, TableDataMutation};
use db_pro_core::domain::agent::{AgentDocumentSnapshot, AgentMode, AgentRunId, AgentSession, AgentToolOutput};
use db_pro_core::domain::agent_context::AgentContext as StructuredAgentContext;
use db_pro_core::domain::backup::{BackupOptions, RestoreOptions};
use db_pro_core::domain::query::{CellValue, QueryResult};

use super::agent_lifecycle::CompletedAgentRun;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuntimeRequestId(pub u64);

#[derive(Debug)]
pub enum RuntimeCommand {
    /// Stop waiting for the command the worker reported as stalled.
    AbandonStalledCommand {
        request_id: RuntimeRequestId,
    },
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
    /// Build one script that recreates every object of a schema. Answers with `SchemaDdlLoaded`.
    LoadSchemaDdl {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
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
        condition: Option<RowCondition>,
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
    /// Builds the statements `ApplyTableChanges` would run, without running them.
    PreviewTableChanges {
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
    /// Replace a session the server ended with a new one.
    Reconnect {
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
        source: db_pro_core::domain::history::QuerySource,
    },
    ExecuteQueryMulti {
        request_id: RuntimeRequestId,
        connection_id: String,
        sql: String,
        schema: Option<String>,
        /// Query tab whose open transaction this script joins.
        session_id: Option<String>,
        source: db_pro_core::domain::history::QuerySource,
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
    ListEffectivePrivileges {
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
    LoadTableProperties {
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
    },
    /// Runs reviewed table changes: one transaction, then the statements that cannot be in one.
    ApplyTableDesign {
        request_id: RuntimeRequestId,
        connection_id: String,
        plan: db_pro_core::domain::table_design::DesignPlan,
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
        with_grant_option: bool,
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
    ExportRows {
        request_id: RuntimeRequestId,
        connection_id: String,
        source: db_pro_core::application::ExportSource,
        settings: Box<db_pro_core::application::result_writer::ExportSettings>,
        path: std::path::PathBuf,
        replace: bool,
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
    RequestTableFill {
        request_id: RuntimeRequestId,
        fill: db_pro_core::domain::table_fill::TableFillRequest,
    },
    CancelTableFill {
        request_id: RuntimeRequestId,
    },
}

impl RuntimeCommand {
    /// The request this command answers to; internal completions have none.
    pub(super) fn request_id(&self) -> Option<RuntimeRequestId> {
        match self {
            Self::AbandonStalledCommand { request_id, .. }
            | Self::Document { request_id, .. }
            | Self::ListConnections { request_id, .. }
            | Self::LoadConnectionDraft { request_id, .. }
            | Self::IntrospectSchema { request_id, .. }
            | Self::LoadTableInfo { request_id, .. }
            | Self::LoadTableDdl { request_id, .. }
            | Self::LoadSchemaDdl { request_id, .. }
            | Self::ProbeRoutineDebug { request_id, .. }
            | Self::ExecuteDdl { request_id, .. }
            | Self::LoadTableData { request_id, .. }
            | Self::ListSavedQueries { request_id, .. }
            | Self::LoadSchemaDiagramLayout { request_id, .. }
            | Self::SaveSchemaDiagramLayout { request_id, .. }
            | Self::LoadQueryHistory { request_id, .. }
            | Self::ListQueryFolders { request_id, .. }
            | Self::SaveQuery { request_id, .. }
            | Self::CreateQueryFolder { request_id, .. }
            | Self::RenameSavedQuery { request_id, .. }
            | Self::DeleteSavedQuery { request_id, .. }
            | Self::DeleteQueryFolder { request_id, .. }
            | Self::UpdateTableRow { request_id, .. }
            | Self::DeleteTableRow { request_id, .. }
            | Self::InsertTableRow { request_id, .. }
            | Self::ApplyTableChanges { request_id, .. }
            | Self::PreviewTableChanges { request_id, .. }
            | Self::StartAgentWorkflow { request_id, .. }
            | Self::ContinueAgentWorkflow { request_id, .. }
            | Self::CancelAgentWorkflow { request_id, .. }
            | Self::CancelAgentWorkflowByRequest { request_id, .. }
            | Self::CreateConnection { request_id, .. }
            | Self::UpdateConnection { request_id, .. }
            | Self::DeleteConnection { request_id, .. }
            | Self::TestConnection { request_id, .. }
            | Self::CancelTestConnection { request_id, .. }
            | Self::Connect { request_id, .. }
            | Self::Disconnect { request_id, .. }
            | Self::Reconnect { request_id, .. }
            | Self::ExecuteQuery { request_id, .. }
            | Self::ExecuteQueryMulti { request_id, .. }
            | Self::ExplainQuery { request_id, .. }
            | Self::Backup { request_id, .. }
            | Self::Restore { request_id, .. }
            | Self::MonitoringSnapshot { request_id, .. }
            | Self::MonitoringCancelBackend { request_id, .. }
            | Self::MonitoringTerminateBackend { request_id, .. }
            | Self::MonitoringMaintenance { request_id, .. }
            | Self::MonitoringStatStatements { request_id, .. }
            | Self::MonitoringResetStatStatements { request_id, .. }
            | Self::AuditEventsLoad { request_id, .. }
            | Self::ListPgSettings { request_id, .. }
            | Self::SetPgSettingSession { request_id, .. }
            | Self::ResetPgSettingSession { request_id, .. }
            | Self::ListFdwInventory { request_id, .. }
            | Self::CreateFdwServer { request_id, .. }
            | Self::DropFdwServer { request_id, .. }
            | Self::ListReplicationInventory { request_id, .. }
            | Self::CreatePublicationAll { request_id, .. }
            | Self::DropPublication { request_id, .. }
            | Self::DropSubscription { request_id, .. }
            | Self::ListEventTriggers { request_id, .. }
            | Self::CreateEventTrigger { request_id, .. }
            | Self::DropEventTrigger { request_id, .. }
            | Self::AlterEventTrigger { request_id, .. }
            | Self::ListUsers { request_id, .. }
            | Self::CreateRole { request_id, .. }
            | Self::DropRole { request_id, .. }
            | Self::ListPrivileges { request_id, .. }
            | Self::ListEffectivePrivileges { request_id, .. }
            | Self::ListTableRls { request_id, .. }
            | Self::LoadTableProperties { request_id, .. }
            | Self::ApplyTableDesign { request_id, .. }
            | Self::AlterRole { request_id, .. }
            | Self::UpdateRolePassword { request_id, .. }
            | Self::ListMemberships { request_id, .. }
            | Self::GrantMembership { request_id, .. }
            | Self::RevokeMembership { request_id, .. }
            | Self::GrantPrivilege { request_id, .. }
            | Self::RevokePrivilege { request_id, .. }
            | Self::DiffTableDataKeyed { request_id, .. }
            | Self::ExportRows { request_id, .. }
            | Self::CancelQuery { request_id, .. }
            | Self::CancelOperation { request_id, .. }
            | Self::ConfigureAgent { request_id, .. }
            | Self::ForgetAgent { request_id, .. }
            | Self::RequestSqlPrediction { request_id, .. }
            | Self::CancelSqlPrediction { request_id, .. }
            | Self::RequestTableFill { request_id, .. }
            | Self::CancelTableFill { request_id, .. } => Some(*request_id),
            Self::ParkCompletedAgentRun { .. } => None,
        }
    }
}

#[derive(Debug)]
pub enum RuntimeEvent {
    /// A command has run for long enough that the ones behind it are noticeably waiting.
    WorkerStalled {
        operation: String,
    },
    /// The stalled command ended, or was abandoned.
    WorkerRecovered {
        operation: String,
        abandoned: bool,
    },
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
        ddl: db_pro_core::domain::schema::RelationDdl,
    },
    SchemaDdlLoaded {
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
    ExportProgress {
        request_id: RuntimeRequestId,
        rows: u64,
    },
    ExportCompleted {
        request_id: RuntimeRequestId,
        rows: u64,
        bytes: u64,
    },
    ExportFailed {
        request_id: RuntimeRequestId,
        message: String,
    },
    ExportCancelled {
        request_id: RuntimeRequestId,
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
    EffectivePrivilegesLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        role_name: String,
        privileges: Vec<db_pro_core::domain::user::EffectivePrivilege>,
    },
    MembershipsLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        member: String,
        memberships: Vec<db_pro_core::domain::user::RoleMembership>,
    },
    TablePropertiesLoaded {
        request_id: RuntimeRequestId,
        connection_id: String,
        properties: Box<db_pro_core::domain::table_properties::TableProperties>,
    },
    TableDesignApplied {
        request_id: RuntimeRequestId,
    },
    TableDesignFailed {
        request_id: RuntimeRequestId,
        failure: db_pro_core::domain::table_design::DesignFailure,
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
    TableChangesPreviewed {
        request_id: RuntimeRequestId,
        statements: Vec<MutationStatementPreview>,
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
    /// Transaction state of the tab's session after a run that did not succeed.
    /// Sent before the event that reports the run itself.
    SessionTransaction {
        request_id: RuntimeRequestId,
        state: db_pro_core::domain::transaction_control::SessionTransaction,
    },
    Reconnected {
        request_id: RuntimeRequestId,
        connection_id: String,
    },
    ReconnectFailed {
        request_id: RuntimeRequestId,
        message: String,
    },
    /// A script began running its statement at `statement_index`.
    QueryStatementStarted {
        request_id: RuntimeRequestId,
        statement_index: usize,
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
    TableFillReady {
        request_id: RuntimeRequestId,
        rows_json: String,
    },
    TableFillFailed {
        request_id: RuntimeRequestId,
        message: String,
    },
    Failed {
        request_id: RuntimeRequestId,
        message: String,
    },
}
