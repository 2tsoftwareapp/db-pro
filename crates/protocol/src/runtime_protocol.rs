//! Typed UI command/event protocol.

use super::*;
use db_pro_core::domain::transaction_control::SessionTransaction;

impl UiCommand {
    pub fn index_advisor(
        request_id: RequestId,
        connection_id: String,
        target: db_pro_core::domain::monitoring::AdvisorTarget,
    ) -> Self {
        Self::MonitoringSnapshot {
            request_id,
            connection_id,
            sort: db_pro_core::domain::monitoring::StatStatementSort::Advisor(target),
        }
    }
}

/// Typed UI command protocol. `PartialEq` only: bound query parameters carry
/// `f64` (`QueryParam::Float64`), so the enum cannot be `Eq`.
#[derive(Debug, Clone, PartialEq)]
pub enum UiCommand {
    /// Stop waiting for the command the worker reported as stalled.
    AbandonStalledCommand {
        request_id: RequestId,
    },
    OpenQuery,
    ListConnections {
        request_id: RequestId,
    },
    LoadConnectionDraft {
        request_id: RequestId,
        connection_id: String,
    },
    Document {
        request_id: RequestId,
        connection_id: String,
        action: db_pro_core::ports::DocumentAction,
    },
    IntrospectSchema {
        request_id: RequestId,
        connection_id: String,
        force_refresh: bool,
        invalidate_cache: bool,
    },
    LoadTableInfo {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        table: String,
    },
    LoadTableDdl {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        table: String,
    },
    /// Build one script that recreates every object of a schema. Answers with `SchemaDdlLoaded`.
    LoadSchemaDdl {
        request_id: RequestId,
        connection_id: String,
        schema: String,
    },
    /// Read the server catalogs that decide whether PL/pgSQL routine debugging is
    /// possible on this connection (#252). Catalog-only: it installs nothing.
    ProbeRoutineDebug {
        request_id: RequestId,
        connection_id: String,
    },
    ExecuteDdl {
        request_id: RequestId,
        connection_id: String,
        sql: String,
    },
    LoadTableData {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        table: String,
        limit: u64,
        offset: u64,
        condition: Option<UiRowCondition>,
        sorts: Vec<UiTableDataSort>,
        known_total: Option<u64>,
    },
    ApplyTableChanges {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        table: String,
        changes: Vec<UiTableMutation>,
    },
    /// Ask for the statements `ApplyTableChanges` would run, without running them.
    PreviewTableChanges {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        table: String,
        changes: Vec<UiTableMutation>,
    },
    ListSavedQueries {
        request_id: RequestId,
        connection_id: String,
    },
    LoadSchemaDiagramLayout {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        focus_table: String,
    },
    SaveSchemaDiagramLayout {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        focus_table: String,
        positions_json: String,
    },
    LoadQueryHistory {
        request_id: RequestId,
        connection_id: String,
        limit: u32,
    },
    ListQueryFolders {
        request_id: RequestId,
        connection_id: String,
    },
    SaveQuery {
        request_id: RequestId,
        connection_id: String,
        saved_query_id: Option<String>,
        name: String,
        sql: String,
        folder: Option<String>,
    },
    CreateQueryFolder {
        request_id: RequestId,
        connection_id: String,
        name: String,
    },
    RenameSavedQuery {
        request_id: RequestId,
        id: String,
        name: String,
    },
    DeleteSavedQuery {
        request_id: RequestId,
        id: String,
    },
    DeleteQueryFolder {
        request_id: RequestId,
        id: String,
    },
    UpdateTableRow {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        table: String,
        column: String,
        data_type: String,
        value: UiCell,
        pk_columns: Vec<String>,
        pk_values: Vec<UiCell>,
    },
    DeleteTableRow {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        table: String,
        pk_columns: Vec<String>,
        pk_values: Vec<UiCell>,
    },
    InsertTableRow {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        table: String,
        columns: Vec<String>,
        values: Vec<UiCell>,
    },
    StartAgentRun {
        request_id: RequestId,
        prompt: String,
        session: db_pro_core::domain::agent::AgentSession,
        document: db_pro_core::domain::agent::AgentDocumentSnapshot,
        mode: db_pro_core::domain::agent::AgentMode,
        allow_read_only_auto_run: bool,
        context: db_pro_core::domain::agent_context::AgentContext,
    },
    ContinueAgentRun {
        request_id: RequestId,
        run_id: db_pro_core::domain::agent::AgentRunId,
        approved: bool,
        current_document: Option<db_pro_core::domain::agent::AgentDocumentSnapshot>,
        applied_patch: Option<db_pro_core::domain::agent::AgentToolOutput>,
        confirmation_request_hash: String,
    },
    CancelAgentRun {
        request_id: RequestId,
        run_id: db_pro_core::domain::agent::AgentRunId,
    },
    CancelAgentRunByRequest {
        request_id: RequestId,
        target_request_id: RequestId,
    },
    Connect {
        request_id: RequestId,
        connection_id: String,
    },
    Disconnect {
        request_id: RequestId,
        connection_id: String,
    },
    /// Replace a session the server ended with a new one. Nothing is sent again.
    Reconnect {
        request_id: RequestId,
        connection_id: String,
    },
    CreateConnection {
        request_id: RequestId,
        draft: UiConnectionDraft,
    },
    UpdateConnection {
        request_id: RequestId,
        connection_id: String,
        draft: UiConnectionDraft,
    },
    TestConnection {
        request_id: RequestId,
        /// The saved connection being edited, so a blank password means "use the stored one".
        connection_id: Option<String>,
        draft: UiConnectionDraft,
    },
    CancelTestConnection {
        request_id: RequestId,
    },
    PickSqliteFile {
        request_id: RequestId,
    },
    PickSshPrivateKey {
        request_id: RequestId,
    },
    PickBackupFile {
        request_id: RequestId,
    },
    PickRestoreFile {
        request_id: RequestId,
    },
    PickWorkspaceFolder {
        request_id: RequestId,
    },
    PickAuditExportFile {
        request_id: RequestId,
    },
    PickExportFile {
        request_id: RequestId,
    },
    DeleteConnection {
        request_id: RequestId,
        connection_id: String,
    },
    RunQuery {
        request_id: RequestId,
        connection_id: String,
        sql: String,
        /// Bound parameter values in placeholder order (#225, #252). The query
        /// editor binds discovered values as `QueryParam::Text`; typed producers
        /// (routine workbench) supply the provider-correct variant directly.
        params: Vec<db_pro_core::domain::query::QueryParam>,
        max_rows: Option<u64>,
        /// Schema chosen for this editor. Unqualified names resolve there.
        schema: Option<String>,
        /// Query tab. Empty means this run does not join a tab transaction.
        session_id: Option<String>,
        source: db_pro_core::domain::history::QuerySource,
    },
    RunQueryMulti {
        request_id: RequestId,
        connection_id: String,
        sql: String,
        schema: Option<String>,
        /// Query tab. Empty means this script does not join a tab transaction.
        session_id: Option<String>,
        source: db_pro_core::domain::history::QuerySource,
    },
    ExplainQuery {
        request_id: RequestId,
        connection_id: String,
        sql: String,
        /// Bound parameter values in placeholder order (see `RunQuery`).
        params: Vec<db_pro_core::domain::query::QueryParam>,
        analyze: bool,
        schema: Option<String>,
        /// Query tab. Explain reuses that tab's open transaction.
        session_id: Option<String>,
    },
    Backup {
        request_id: RequestId,
        connection_id: String,
        output_path: String,
        custom_format: bool,
    },
    Restore {
        request_id: RequestId,
        connection_id: String,
        input_path: String,
        custom_format: bool,
    },
    /// Advisor targets use the same request/connection guard as ordinary snapshots.
    MonitoringSnapshot {
        request_id: RequestId,
        connection_id: String,
        sort: db_pro_core::domain::monitoring::StatStatementSort,
    },
    MonitoringCancelBackend {
        request_id: RequestId,
        connection_id: String,
        backend_id: i64,
        /// `pg_stat_activity.backend_start` from the confirmed snapshot row —
        /// guards against pid reuse between snapshot and confirm (#501).
        expected_backend_start: String,
    },
    MonitoringTerminateBackend {
        request_id: RequestId,
        connection_id: String,
        backend_id: i64,
        expected_backend_start: String,
    },
    MonitoringMaintenance {
        request_id: RequestId,
        connection_id: String,
        schema: Option<String>,
        table: Option<String>,
        action: db_pro_core::domain::monitoring::MaintenanceAction,
        confirmed: bool,
    },
    MonitoringStatStatements {
        request_id: RequestId,
        connection_id: String,
        sort: db_pro_core::domain::monitoring::StatStatementSort,
        limit: usize,
    },
    MonitoringResetStatStatements {
        request_id: RequestId,
        connection_id: String,
        confirmed: bool,
    },
    AuditEventsLoad {
        request_id: RequestId,
        connection_id: String,
        filter: db_pro_core::domain::audit::AuditFilter,
        limit: Option<usize>,
    },
    ListPgSettings {
        request_id: RequestId,
        connection_id: String,
    },
    SetPgSettingSession {
        request_id: RequestId,
        connection_id: String,
        name: String,
        value: String,
    },
    ResetPgSettingSession {
        request_id: RequestId,
        connection_id: String,
        name: String,
    },
    ListFdwInventory {
        request_id: RequestId,
        connection_id: String,
    },
    CreateFdwServer {
        request_id: RequestId,
        connection_id: String,
        name: String,
        fdw: String,
        host: String,
        dbname: String,
        port: String,
        confirmed: bool,
    },
    DropFdwServer {
        request_id: RequestId,
        connection_id: String,
        name: String,
        cascade: bool,
        confirmed: bool,
    },
    ListReplicationInventory {
        request_id: RequestId,
        connection_id: String,
    },
    CreatePublicationAll {
        request_id: RequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    },
    DropPublication {
        request_id: RequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    },
    DropSubscription {
        request_id: RequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    },
    ListEventTriggers {
        request_id: RequestId,
        connection_id: String,
    },
    CreateEventTrigger {
        request_id: RequestId,
        connection_id: String,
        name: String,
        event: String,
        function_ref: String,
        tags_csv: String,
        confirmed: bool,
    },
    DropEventTrigger {
        request_id: RequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    },
    AlterEventTrigger {
        request_id: RequestId,
        connection_id: String,
        name: String,
        mode: String,
        confirmed: bool,
    },
    ListUsers {
        request_id: RequestId,
        connection_id: String,
    },
    CreateRole {
        request_id: RequestId,
        connection_id: String,
        name: String,
        login: bool,
    },
    DropRole {
        request_id: RequestId,
        connection_id: String,
        name: String,
    },
    ListPrivileges {
        request_id: RequestId,
        connection_id: String,
        role_name: String,
    },
    ListEffectivePrivileges {
        request_id: RequestId,
        connection_id: String,
        role_name: String,
    },
    ListTableRls {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        table: String,
    },
    LoadTableProperties {
        request_id: RequestId,
        connection_id: String,
        schema: String,
        table: String,
    },
    /// Runs reviewed table changes: one transaction, then the statements that cannot be in one.
    ApplyTableDesign {
        request_id: RequestId,
        connection_id: String,
        plan: db_pro_core::domain::table_design::DesignPlan,
    },
    AlterRole {
        request_id: RequestId,
        connection_id: String,
        name: String,
        attributes: db_pro_core::domain::user::RoleAttributes,
    },
    UpdateRolePassword {
        request_id: RequestId,
        connection_id: String,
        name: String,
        password: String,
    },
    ListMemberships {
        request_id: RequestId,
        connection_id: String,
        member: String,
    },
    GrantMembership {
        request_id: RequestId,
        connection_id: String,
        role: String,
        member: String,
    },
    RevokeMembership {
        request_id: RequestId,
        connection_id: String,
        role: String,
        member: String,
    },
    GrantPrivilege {
        request_id: RequestId,
        connection_id: String,
        role_name: String,
        object_kind: db_pro_core::domain::user::PrivilegeObjectKind,
        schema: String,
        object_name: String,
        privilege: String,
        with_grant_option: bool,
    },
    RevokePrivilege {
        request_id: RequestId,
        connection_id: String,
        role_name: String,
        object_kind: db_pro_core::domain::user::PrivilegeObjectKind,
        schema: String,
        object_name: String,
        privilege: String,
    },
    DiffTableDataKeyed {
        request_id: RequestId,
        source_id: String,
        target_id: String,
        schema: String,
        table: String,
        key_columns: Vec<String>,
        sample_limit: Option<u64>,
    },
    CancelQuery {
        request_id: RequestId,
    },
    /// Reads every row again and writes them to `path`.
    ExportRows {
        request_id: RequestId,
        connection_id: String,
        source: UiExportSource,
        settings: Box<db_pro_core::application::result_writer::ExportSettings>,
        path: std::path::PathBuf,
        /// Whether the user agreed to replace an existing file.
        replace: bool,
    },
    CancelExport {
        request_id: RequestId,
    },
    RequestSqlPrediction {
        request_id: RequestId,
        document_id: String,
        document_version: u64,
        anchor: usize,
        replacement_range: (usize, usize),
        context: AiSqlContext,
    },
    CancelSqlPrediction {
        request_id: RequestId,
    },
    /// Asks the AI provider for row values. Nothing is written to the database.
    RequestTableFill {
        request_id: RequestId,
        fill: db_pro_core::domain::table_fill::TableFillRequest,
    },
    CancelTableFill {
        request_id: RequestId,
    },
    /// Store a new AI provider API key and reconfigure the agent at runtime.
    /// The native adapter is responsible for persisting the key securely
    /// (OS keyring) before forwarding it to the worker.
    SaveAgentApiKey {
        request_id: RequestId,
        api_key: String,
    },
    /// Delete the persisted AI provider key and deactivate the provider.
    ForgetAgentApiKey {
        request_id: RequestId,
    },
}
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum UiEvent {
    /// A command has not finished, and the ones behind it are waiting.
    WorkerStalled {
        operation: String,
    },
    WorkerRecovered {
        operation: String,
        abandoned: bool,
    },
    Document {
        request_id: RequestId,
        connection_id: String,
        response: db_pro_core::ports::DocumentResponse,
    },
    DocumentFailed {
        request_id: RequestId,
        message: String,
    },
    ConnectionsLoaded {
        request_id: RequestId,
        connections: Vec<UiConnectionSummary>,
    },
    ConnectionDraftLoaded {
        request_id: RequestId,
        connection_id: String,
        draft: UiConnectionDraft,
    },
    SavedQueriesLoaded {
        request_id: RequestId,
        queries: Vec<UiSavedQuerySummary>,
    },
    SchemaDiagramLayoutLoaded {
        request_id: RequestId,
        positions_json: Option<String>,
    },
    SchemaDiagramLayoutSaved {
        request_id: RequestId,
    },
    QueryHistoryLoaded {
        request_id: RequestId,
        entries: Vec<UiQueryHistoryEntry>,
    },
    SchemaLoaded {
        request_id: RequestId,
        schema: UiSchemaSummary,
    },
    TableInfoLoaded {
        request_id: RequestId,
        table_info: UiTableInfo,
    },
    TableDdlLoaded {
        request_id: RequestId,
        ddl: db_pro_core::domain::schema::RelationDdl,
    },
    SchemaDdlLoaded {
        request_id: RequestId,
        sql: String,
    },
    DdlCompleted {
        request_id: RequestId,
        affected_rows: u64,
    },
    TableDataLoaded {
        request_id: RequestId,
        result: UiQueryResult,
        total_rows: u64,
    },
    QueryFoldersLoaded {
        request_id: RequestId,
        folders: Vec<UiQueryFolderSummary>,
    },
    FilePicked {
        request_id: RequestId,
        kind: String,
        path: Option<String>,
    },
    OperationProgress {
        request_id: RequestId,
        operation: String,
        status: String,
    },
    ExportProgress {
        request_id: RequestId,
        rows: u64,
    },
    ExportCompleted {
        request_id: RequestId,
        rows: u64,
        bytes: u64,
    },
    ExportFailed {
        request_id: RequestId,
        message: String,
    },
    ExportCancelled {
        request_id: RequestId,
    },
    BackupCompleted {
        request_id: RequestId,
        output_path: String,
        size_bytes: u64,
    },
    /// Includes a provider-specific advisor report only for an explicit request.
    MonitoringSnapshotLoaded {
        request_id: RequestId,
        connection_id: String,
        snapshot: db_pro_core::domain::monitoring::MonitoringSnapshot,
    },
    MonitoringWorkloadLoaded {
        request_id: RequestId,
        connection_id: String,
        workload: db_pro_core::domain::monitoring::StatStatementsSnapshot,
    },
    AuditPageLoaded {
        request_id: RequestId,
        connection_id: String,
        page: db_pro_core::domain::audit::AuditPage,
    },
    RoutineDebugProbeLoaded {
        request_id: RequestId,
        connection_id: String,
        probe: db_pro_core::domain::routine_debug::RoutineDebugProbe,
    },
    PgSettingsLoaded {
        request_id: RequestId,
        connection_id: String,
        snapshot: db_pro_core::domain::pg_settings::PgSettingsSnapshot,
    },
    PgSettingActionCompleted {
        request_id: RequestId,
        action: String,
        name: String,
    },
    FdwInventoryLoaded {
        request_id: RequestId,
        connection_id: String,
        inventory: db_pro_core::domain::fdw::FdwInventory,
    },
    FdwActionCompleted {
        request_id: RequestId,
        action: String,
        name: String,
    },
    ReplicationInventoryLoaded {
        request_id: RequestId,
        connection_id: String,
        inventory: db_pro_core::domain::replication::ReplicationInventory,
    },
    ReplicationActionCompleted {
        request_id: RequestId,
        action: String,
        name: String,
    },
    EventTriggerInventoryLoaded {
        request_id: RequestId,
        connection_id: String,
        inventory: db_pro_core::domain::event_trigger::EventTriggerInventory,
    },
    EventTriggerActionCompleted {
        request_id: RequestId,
        action: String,
        name: String,
    },
    MonitoringActionCompleted {
        request_id: RequestId,
        action: String,
        backend_id: i64,
        succeeded: bool,
    },
    UsersLoaded {
        request_id: RequestId,
        connection_id: String,
        users: Vec<db_pro_core::domain::user::DatabaseUser>,
    },
    PrivilegesLoaded {
        request_id: RequestId,
        connection_id: String,
        role_name: String,
        privileges: Vec<db_pro_core::domain::user::Privilege>,
    },
    EffectivePrivilegesLoaded {
        request_id: RequestId,
        connection_id: String,
        role_name: String,
        privileges: Vec<db_pro_core::domain::user::EffectivePrivilege>,
    },
    MembershipsLoaded {
        request_id: RequestId,
        connection_id: String,
        member: String,
        memberships: Vec<db_pro_core::domain::user::RoleMembership>,
    },
    TablePropertiesLoaded {
        request_id: RequestId,
        connection_id: String,
        properties: Box<db_pro_core::domain::table_properties::TableProperties>,
    },
    TableDesignApplied {
        request_id: RequestId,
    },
    TableDesignFailed {
        request_id: RequestId,
        failure: db_pro_core::domain::table_design::DesignFailure,
    },
    TableRlsLoaded {
        request_id: RequestId,
        connection_id: String,
        state: db_pro_core::domain::rls::TableRlsState,
    },
    DataDiffLoaded {
        request_id: RequestId,
        source_id: String,
        target_id: String,
        diff: db_pro_core::domain::cross_connection::DataDiff,
    },
    OperationCompleted {
        request_id: RequestId,
        operation: String,
    },
    TableChangesPreviewed {
        request_id: RequestId,
        statements: Vec<UiStatementPreview>,
    },
    TableChangesFailed {
        request_id: RequestId,
        code: String,
        message: String,
        statement_index: usize,
        rolled_back: bool,
    },
    Connected {
        request_id: RequestId,
        connection_id: String,
    },
    QueryQueued {
        request_id: RequestId,
    },
    QueryCompleted {
        request_id: RequestId,
        result: UiQueryResult,
        truncated: bool,
        messages: Vec<String>,
    },
    QueryMultiCompleted {
        request_id: RequestId,
        output: UiQueryExecutionOutput,
    },
    QuerySaved {
        request_id: RequestId,
        query: UiSavedQuerySummary,
    },
    ExplainCompleted {
        request_id: RequestId,
        plan: String,
    },
    QueryCancelled {
        request_id: RequestId,
    },
    AgentProviderReady {
        provider: String,
        detail: String,
    },
    AgentFailed {
        request_id: RequestId,
        message: String,
    },
    AgentWorkflow {
        request_id: RequestId,
        event: db_pro_core::domain::agent_workflow::AgentWorkflowEvent,
    },
    AgentConfigured {
        request_id: RequestId,
        provider: String,
        detail: String,
    },
    AgentForgotten {
        request_id: RequestId,
    },
    QueryFailed {
        request_id: RequestId,
        message: String,
    },
    /// Transaction state of the tab's session after a run that did not succeed.
    /// Arrives before the event that reports the run itself.
    SessionTransaction {
        request_id: RequestId,
        state: SessionTransaction,
    },
    Reconnected {
        request_id: RequestId,
        connection_id: String,
    },
    ReconnectFailed {
        request_id: RequestId,
        message: String,
    },
    QueryStatementStarted {
        request_id: RequestId,
        statement_index: usize,
    },
    QueryFailedDetailed {
        request_id: RequestId,
        code: String,
        message: String,
        position: Option<usize>,
        sqlstate: Option<String>,
        hint: Option<String>,
    },
    SqlPredictionReady {
        request_id: RequestId,
        document_id: String,
        document_version: u64,
        anchor: usize,
        replacement_range: (usize, usize),
        prediction: String,
    },
    SqlPredictionFailed {
        request_id: RequestId,
        document_id: String,
        document_version: u64,
        anchor: usize,
        replacement_range: (usize, usize),
        message: String,
    },
    /// The suggested rows as the text of a JSON array of objects, not checked yet.
    TableFillReady {
        request_id: RequestId,
        rows_json: String,
    },
    TableFillFailed {
        request_id: RequestId,
        message: String,
    },
}

impl UiCommand {
    /// Use the existing request-correlated document transport across both native bridges.
    pub fn changes(
        request_id: RequestId,
        connection_id: String,
        command: db_pro_core::domain::change_journal::ChangeCommand,
    ) -> Self {
        Self::Document {
            request_id,
            connection_id,
            action: db_pro_core::ports::DocumentAction::Changes(command),
        }
    }
}
