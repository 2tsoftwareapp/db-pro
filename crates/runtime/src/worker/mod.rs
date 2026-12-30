use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use db_pro_core::domain::agent::AgentRunId;
use tokio::sync::{mpsc, oneshot};

use crate::{CodexProvider, DbProRuntime};

mod agent;
mod agent_lifecycle;
mod backup;
mod connection;
mod data;
mod document;
mod export;
mod monitoring;
mod postgres_tools;
mod prediction;
mod protocol;
mod query;
mod saved_queries;
mod schema;
mod security;
mod table_design;
mod table_fill;
mod watchdog;

use agent_lifecycle::{AgentCancellationMap, AgentProviderCallMap, AgentRunMap, AgentTargetGenerationMap};
pub use protocol::{RuntimeCommand, RuntimeEvent, RuntimeRequestId};

type CancelMap = Arc<Mutex<HashMap<RuntimeRequestId, oneshot::Sender<()>>>>;
type QueryCancelMap = Arc<Mutex<HashMap<RuntimeRequestId, query::QueryCancellation>>>;
type ConnectionTestCancelMap = Arc<Mutex<HashMap<RuntimeRequestId, oneshot::Sender<()>>>>;
type PredictionCancelMap = Arc<Mutex<HashMap<RuntimeRequestId, oneshot::Sender<()>>>>;
type PredictionCooldown = Arc<Mutex<Option<std::time::Instant>>>;

struct Worker {
    runtime: Arc<DbProRuntime>,
    event_tx: mpsc::Sender<RuntimeEvent>,
    agent_completion_tx: mpsc::Sender<RuntimeCommand>,
    cancellations: CancelMap,
    query_cancellations: QueryCancelMap,
    prediction_cancellations: PredictionCancelMap,
    prediction_cooldown: PredictionCooldown,
    agent_runs: AgentRunMap,
    agent_provider_calls: AgentProviderCallMap,
    agent_cancellations: AgentCancellationMap,
    agent_target_generations: AgentTargetGenerationMap,
    agent_start_requests: HashMap<RuntimeRequestId, AgentRunId>,
    agent_cancellation_intents: HashSet<AgentRunId>,
    connection_test_cancellations: ConnectionTestCancelMap,
    codex_provider: Arc<Mutex<Option<CodexProvider>>>,
}

/// Spawn the async worker that translates native UI commands into application
/// service calls. The UI receives only typed events and never sees credentials
/// or infrastructure handles.
pub fn spawn_worker(
    runtime: Arc<DbProRuntime>,
    capacity: usize,
) -> (mpsc::Sender<RuntimeCommand>, mpsc::Receiver<RuntimeEvent>) {
    let (command_tx, command_rx) = mpsc::channel(capacity);
    let (event_tx, event_rx) = mpsc::channel(capacity);
    let (agent_completion_tx, agent_completion_rx) = mpsc::channel(capacity);
    let worker = Worker::new(runtime, event_tx, agent_completion_tx);
    tokio::spawn(worker.run(command_rx, agent_completion_rx));
    (command_tx, event_rx)
}

impl Worker {
    fn new(
        runtime: Arc<DbProRuntime>,
        event_tx: mpsc::Sender<RuntimeEvent>,
        agent_completion_tx: mpsc::Sender<RuntimeCommand>,
    ) -> Self {
        Self {
            runtime,
            event_tx,
            agent_completion_tx,
            cancellations: Arc::new(Mutex::new(HashMap::new())),
            query_cancellations: Arc::new(Mutex::new(HashMap::new())),
            prediction_cancellations: Arc::new(Mutex::new(HashMap::new())),
            prediction_cooldown: Arc::new(Mutex::new(None)),
            agent_runs: Arc::new(Mutex::new(HashMap::new())),
            agent_provider_calls: Arc::new(Mutex::new(HashMap::new())),
            agent_cancellations: Arc::new(Mutex::new(HashMap::new())),
            agent_target_generations: Arc::new(Mutex::new(HashMap::new())),
            agent_start_requests: HashMap::new(),
            agent_cancellation_intents: HashSet::new(),
            connection_test_cancellations: Arc::new(Mutex::new(HashMap::new())),
            // Shared so key commands can hot-swap the provider while the worker runs.
            codex_provider: Arc::new(Mutex::new(None)),
        }
    }

    async fn run(
        mut self,
        mut command_rx: mpsc::Receiver<RuntimeCommand>,
        mut agent_completion_rx: mpsc::Receiver<RuntimeCommand>,
    ) {
        self.initialize_agent_provider().await;
        // Commands that arrived while an earlier one was running.
        let mut queued = VecDeque::new();
        loop {
            let command = match queued.pop_front() {
                Some(command) => Some(command),
                None => tokio::select! {
                    biased;
                    command = command_rx.recv() => command,
                    completion = agent_completion_rx.recv() => completion,
                },
            };
            let Some(command) = command else {
                break;
            };
            let Some(command) = self.resolve_agent_cancel_request(command).await else {
                continue;
            };
            if let RuntimeCommand::CancelAgentWorkflow { run_id, .. } = &command {
                self.agent_start_requests
                    .retain(|_, mapped_run_id| mapped_run_id != run_id);
            }
            let operation = watchdog::command_name(&command);
            let request_id = command.request_id();
            let events = self.event_tx.clone();
            let cancels = self.cancel_handles();
            // Abandoning drops `dispatch` mid-await. `Connect`, `TestConnection`, `ExecuteQuery`,
            // and `ExecuteQueryMulti` spawn immediately; `Backup`/`Restore` only await the initial
            // progress event before registering cancellation and spawning; `cancel_query` and
            // `stop_active_agent_run` guard their in-memory flags/tokens on drop.
            let kept = watchdog::supervise(
                self.dispatch(command),
                &operation,
                &mut command_rx,
                &mut queued,
                &events,
                &cancels,
                watchdog::STALLED_AFTER,
            )
            .await;
            match (kept, request_id) {
                (Some(false), _) => break,
                // Answer the abandoned request, so that nothing keeps waiting for it.
                (None, Some(request_id)) => {
                    let message = format!(
                        "Stopped waiting for {operation}. It may or may not have taken effect; check before retrying."
                    );
                    if events.send(RuntimeEvent::Failed { request_id, message }).await.is_err() {
                        break;
                    }
                }
                _ => {}
            }
        }
    }

    fn cancel_handles(&self) -> watchdog::CancelHandles {
        watchdog::CancelHandles {
            cancellations: Arc::clone(&self.cancellations),
            query_cancellations: Arc::clone(&self.query_cancellations),
            connection_test_cancellations: Arc::clone(&self.connection_test_cancellations),
            event_tx: self.event_tx.clone(),
        }
    }

    async fn initialize_agent_provider(&self) {
        let initial_provider = match self.runtime.load_agent_api_key().await {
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
        *self
            .codex_provider
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = initial_provider;
        let (provider, detail) = {
            let guard = self
                .codex_provider
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        let _ = self
            .event_tx
            .send(RuntimeEvent::AgentProviderReady { provider, detail })
            .await;
    }

    async fn resolve_agent_cancel_request(&self, command: RuntimeCommand) -> Option<RuntimeCommand> {
        match command {
            RuntimeCommand::CancelAgentWorkflowByRequest {
                request_id,
                target_request_id,
            } => match self.agent_start_requests.get(&target_request_id).copied() {
                Some(run_id) => Some(RuntimeCommand::CancelAgentWorkflow { request_id, run_id }),
                None => {
                    let _ = self
                        .event_tx
                        .send(RuntimeEvent::AgentFailed {
                            request_id,
                            message: "Agent run is no longer active or has not started.".to_owned(),
                        })
                        .await;
                    None
                }
            },
            command => Some(command),
        }
    }

    // cc-scan:allow HUGE_FUNCTION — exhaustive routing keeps each command mapped to one domain handler.
    async fn dispatch(&mut self, command: RuntimeCommand) -> bool {
        match command {
            // Only means something while another command is stuck; see `watchdog`.
            RuntimeCommand::AbandonStalledCommand { .. } => {}
            RuntimeCommand::ListConnections { request_id } => self.list_connections(request_id).await,
            RuntimeCommand::LoadConnectionDraft {
                request_id,
                connection_id,
            } => self.load_connection_draft(request_id, connection_id).await,
            RuntimeCommand::CreateConnection {
                request_id,
                config,
                password,
            } => self.create_connection(request_id, config, password).await,
            RuntimeCommand::UpdateConnection {
                request_id,
                connection_id,
                config,
                password,
            } => {
                self.update_connection(request_id, connection_id, config, password)
                    .await
            }
            RuntimeCommand::DeleteConnection {
                request_id,
                connection_id,
            } => self.delete_connection(request_id, connection_id).await,
            RuntimeCommand::TestConnection {
                request_id,
                connection_id,
                config,
                password,
            } => self.test_connection(request_id, connection_id, config, password),
            RuntimeCommand::CancelTestConnection { request_id } => self.cancel_test_connection(request_id),
            RuntimeCommand::Connect {
                request_id,
                connection_id,
            } => self.connect(request_id, connection_id),
            RuntimeCommand::Disconnect {
                request_id,
                connection_id,
            } => self.disconnect(request_id, connection_id).await,
            RuntimeCommand::Reconnect {
                request_id,
                connection_id,
            } => self.reconnect(request_id, connection_id).await,

            RuntimeCommand::IntrospectSchema {
                request_id,
                connection_id,
                force_refresh,
                invalidate_cache,
            } => self.introspect_schema(request_id, connection_id, force_refresh, invalidate_cache),
            RuntimeCommand::LoadTableInfo {
                request_id,
                connection_id,
                schema,
                table,
            } => self.load_table_info(request_id, connection_id, schema, table).await,
            RuntimeCommand::LoadTableDdl {
                request_id,
                connection_id,
                schema,
                table,
            } => self.load_table_ddl(request_id, connection_id, schema, table).await,
            RuntimeCommand::LoadSchemaDdl {
                request_id,
                connection_id,
                schema,
            } => self.load_schema_ddl(request_id, connection_id, schema).await,
            RuntimeCommand::ProbeRoutineDebug {
                request_id,
                connection_id,
            } => self.probe_routine_debug(request_id, connection_id),
            RuntimeCommand::ExecuteDdl {
                request_id,
                connection_id,
                sql,
            } => self.execute_ddl(request_id, connection_id, sql).await,
            RuntimeCommand::LoadSchemaDiagramLayout {
                request_id,
                connection_id,
                schema,
                focus_table,
            } => {
                self.load_schema_diagram_layout(request_id, connection_id, schema, focus_table)
                    .await
            }
            RuntimeCommand::SaveSchemaDiagramLayout {
                request_id,
                connection_id,
                schema,
                focus_table,
                positions_json,
            } => {
                self.save_schema_diagram_layout(schema::SaveSchemaDiagramLayoutArgs {
                    request_id,
                    connection_id,
                    schema,
                    focus_table,
                    positions_json,
                })
                .await
            }

            RuntimeCommand::LoadTableData {
                request_id,
                connection_id,
                schema,
                table,
                limit,
                offset,
                condition,
                sorts,
                known_total,
            } => {
                self.load_table_data(data::LoadTableDataArgs {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    limit,
                    offset,
                    condition,
                    sorts,
                    known_total,
                })
                .await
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
                self.update_table_row(data::UpdateTableRowArgs {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    column,
                    value,
                    pk_columns,
                    pk_values,
                })
                .await
            }
            RuntimeCommand::DeleteTableRow {
                request_id,
                connection_id,
                schema,
                table,
                pk_columns,
                pk_values,
            } => {
                self.delete_table_row(data::DeleteTableRowArgs {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    pk_columns,
                    pk_values,
                })
                .await
            }
            RuntimeCommand::InsertTableRow {
                request_id,
                connection_id,
                schema,
                table,
                columns,
                values,
            } => {
                self.insert_table_row(data::InsertTableRowArgs {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    columns,
                    values,
                })
                .await
            }
            RuntimeCommand::ApplyTableChanges {
                request_id,
                connection_id,
                schema,
                table,
                changes,
            } => {
                self.apply_table_changes(data::ApplyTableChangesArgs {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    changes,
                })
                .await
            }
            RuntimeCommand::PreviewTableChanges {
                request_id,
                connection_id,
                schema,
                table,
                changes,
            } => {
                self.preview_table_changes(data::ApplyTableChangesArgs {
                    request_id,
                    connection_id,
                    schema,
                    table,
                    changes,
                })
                .await
            }
            RuntimeCommand::DiffTableDataKeyed {
                request_id,
                source_id,
                target_id,
                schema,
                table,
                key_columns,
                sample_limit,
            } => self.diff_table_data_keyed(data::DiffTableDataKeyedArgs {
                request_id,
                source_id,
                target_id,
                schema,
                table,
                key_columns,
                sample_limit,
            }),

            RuntimeCommand::ListQueryFolders {
                request_id,
                connection_id,
            } => self.list_query_folders(request_id, connection_id).await,
            RuntimeCommand::ListSavedQueries {
                request_id,
                connection_id,
            } => self.list_saved_queries(request_id, connection_id).await,
            RuntimeCommand::LoadQueryHistory {
                request_id,
                connection_id,
                limit,
            } => self.load_query_history(request_id, connection_id, limit).await,
            RuntimeCommand::SaveQuery {
                request_id,
                connection_id,
                saved_query_id,
                name,
                sql,
                folder,
            } => {
                self.save_query(saved_queries::SaveQueryArgs {
                    request_id,
                    connection_id,
                    saved_query_id,
                    name,
                    sql,
                    folder,
                })
                .await
            }
            RuntimeCommand::CreateQueryFolder {
                request_id,
                connection_id,
                name,
            } => self.create_query_folder(request_id, connection_id, name).await,
            RuntimeCommand::RenameSavedQuery { request_id, id, name } => {
                self.rename_saved_query(request_id, id, name).await
            }
            RuntimeCommand::DeleteSavedQuery { request_id, id } => self.delete_saved_query(request_id, id).await,
            RuntimeCommand::DeleteQueryFolder { request_id, id } => self.delete_query_folder(request_id, id).await,

            RuntimeCommand::ParkCompletedAgentRun { completed, events } => {
                self.handle_agent_completion(*completed, events).await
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
                self.start_agent_workflow(agent::StartAgentWorkflowArgs {
                    request_id,
                    prompt,
                    session,
                    document,
                    mode,
                    allow_read_only_auto_run,
                    context,
                })
                .await
            }
            RuntimeCommand::ContinueAgentWorkflow {
                request_id,
                run_id,
                approved,
                current_document,
                applied_patch,
                confirmation_request_hash,
            } => {
                self.continue_agent_workflow(agent::ContinueAgentWorkflowArgs {
                    request_id,
                    run_id,
                    approved,
                    current_document,
                    applied_patch,
                    confirmation_request_hash,
                })
                .await
            }
            RuntimeCommand::CancelAgentWorkflow { request_id, run_id } => {
                self.cancel_agent_workflow(request_id, run_id).await
            }
            RuntimeCommand::ForgetAgent { request_id } => {
                return self.forget_agent(request_id).await;
            }
            RuntimeCommand::ConfigureAgent { request_id, api_key } => self.configure_agent(request_id, api_key).await,

            RuntimeCommand::RequestSqlPrediction {
                request_id,
                document_id,
                document_version,
                anchor,
                replacement_range,
                context,
            } => {
                self.request_sql_prediction(prediction::RequestSqlPredictionArgs {
                    request_id,
                    document_id,
                    document_version,
                    anchor,
                    replacement_range,
                    context,
                })
                .await
            }
            RuntimeCommand::CancelSqlPrediction { request_id } | RuntimeCommand::CancelTableFill { request_id } => {
                self.cancel_sql_prediction(request_id)
            }
            RuntimeCommand::RequestTableFill { request_id, fill } => self.request_table_fill(request_id, fill).await,

            RuntimeCommand::ExecuteQuery {
                request_id,
                connection_id,
                sql,
                params,
                max_rows,
                schema,
                session_id,
                source,
            } => self.execute_query(query::ExecuteQueryArgs {
                request_id,
                connection_id,
                sql,
                params,
                max_rows,
                schema,
                session_id,
                source,
            }),
            RuntimeCommand::ExecuteQueryMulti {
                request_id,
                connection_id,
                sql,
                schema,
                session_id,
                source,
            } => self.execute_query_multi(query::ExecuteQueryMultiArgs {
                request_id,
                connection_id,
                sql,
                schema,
                session_id,
                source,
            }),
            RuntimeCommand::ExplainQuery {
                request_id,
                connection_id,
                sql,
                params,
                analyze,
                schema,
                session_id,
            } => self.explain_query(query::ExplainQueryArgs {
                request_id,
                connection_id,
                sql,
                params,
                analyze,
                schema,
                session_id,
            }),
            RuntimeCommand::ExportRows {
                request_id,
                connection_id,
                source,
                settings,
                path,
                replace,
            } => self.export_rows(export::ExportRowsArgs {
                request_id,
                connection_id,
                source,
                settings: *settings,
                path,
                replace,
            }),
            RuntimeCommand::CancelQuery { request_id } => self.cancel_query(request_id).await,

            RuntimeCommand::Backup { request_id, options } => self.backup(request_id, options).await,
            RuntimeCommand::Restore { request_id, options } => self.restore(request_id, options).await,
            RuntimeCommand::CancelOperation { request_id } => self.cancel_operation(request_id),

            RuntimeCommand::MonitoringSnapshot {
                request_id,
                connection_id,
                sort,
            } => self.monitoring_snapshot(request_id, connection_id, sort),
            RuntimeCommand::MonitoringCancelBackend {
                request_id,
                connection_id,
                backend_id,
                expected_backend_start,
            } => self.monitoring_cancel_backend(request_id, connection_id, backend_id, expected_backend_start),
            RuntimeCommand::MonitoringTerminateBackend {
                request_id,
                connection_id,
                backend_id,
                expected_backend_start,
            } => self.monitoring_terminate_backend(request_id, connection_id, backend_id, expected_backend_start),
            RuntimeCommand::MonitoringMaintenance {
                request_id,
                connection_id,
                schema,
                table,
                action,
                confirmed,
            } => self.monitoring_maintenance(monitoring::MonitoringMaintenanceArgs {
                request_id,
                connection_id,
                schema,
                table,
                action,
                confirmed,
            }),
            RuntimeCommand::MonitoringStatStatements {
                request_id,
                connection_id,
                sort,
                limit,
            } => self.monitoring_stat_statements(request_id, connection_id, sort, limit),
            RuntimeCommand::MonitoringResetStatStatements {
                request_id,
                connection_id,
                confirmed,
            } => self.monitoring_reset_stat_statements(request_id, connection_id, confirmed),
            RuntimeCommand::AuditEventsLoad {
                request_id,
                connection_id,
                filter,
                limit,
            } => self.audit_events_load(request_id, connection_id, filter, limit),
            RuntimeCommand::ListPgSettings {
                request_id,
                connection_id,
            } => self.list_pg_settings(request_id, connection_id),
            RuntimeCommand::SetPgSettingSession {
                request_id,
                connection_id,
                name,
                value,
            } => self.set_pg_setting_session(request_id, connection_id, name, value),
            RuntimeCommand::ResetPgSettingSession {
                request_id,
                connection_id,
                name,
            } => self.reset_pg_setting_session(request_id, connection_id, name),

            RuntimeCommand::ListFdwInventory {
                request_id,
                connection_id,
            } => self.list_fdw_inventory(request_id, connection_id),
            RuntimeCommand::CreateFdwServer {
                request_id,
                connection_id,
                name,
                fdw,
                host,
                dbname,
                port,
                confirmed,
            } => self.create_fdw_server(postgres_tools::CreateFdwServerArgs {
                request_id,
                connection_id,
                name,
                fdw,
                host,
                dbname,
                port,
                confirmed,
            }),
            RuntimeCommand::DropFdwServer {
                request_id,
                connection_id,
                name,
                cascade,
                confirmed,
            } => self.drop_fdw_server(postgres_tools::DropFdwServerArgs {
                request_id,
                connection_id,
                name,
                cascade,
                confirmed,
            }),
            RuntimeCommand::ListReplicationInventory {
                request_id,
                connection_id,
            } => self.list_replication_inventory(request_id, connection_id),
            RuntimeCommand::CreatePublicationAll {
                request_id,
                connection_id,
                name,
                confirmed,
            } => self.create_publication_all(request_id, connection_id, name, confirmed),
            RuntimeCommand::DropPublication {
                request_id,
                connection_id,
                name,
                confirmed,
            } => self.drop_publication(request_id, connection_id, name, confirmed),
            RuntimeCommand::DropSubscription {
                request_id,
                connection_id,
                name,
                confirmed,
            } => self.drop_subscription(request_id, connection_id, name, confirmed),
            RuntimeCommand::ListEventTriggers {
                request_id,
                connection_id,
            } => self.list_event_triggers(request_id, connection_id),
            RuntimeCommand::CreateEventTrigger {
                request_id,
                connection_id,
                name,
                event,
                function_ref,
                tags_csv,
                confirmed,
            } => self.create_event_trigger(postgres_tools::CreateEventTriggerArgs {
                request_id,
                connection_id,
                name,
                event,
                function_ref,
                tags_csv,
                confirmed,
            }),
            RuntimeCommand::DropEventTrigger {
                request_id,
                connection_id,
                name,
                confirmed,
            } => self.drop_event_trigger(request_id, connection_id, name, confirmed),
            RuntimeCommand::AlterEventTrigger {
                request_id,
                connection_id,
                name,
                mode,
                confirmed,
            } => self.alter_event_trigger(postgres_tools::AlterEventTriggerArgs {
                request_id,
                connection_id,
                name,
                mode,
                confirmed,
            }),

            RuntimeCommand::ListUsers {
                request_id,
                connection_id,
            } => self.list_users(request_id, connection_id),
            RuntimeCommand::CreateRole {
                request_id,
                connection_id,
                name,
                login,
            } => self.create_role(request_id, connection_id, name, login),
            RuntimeCommand::DropRole {
                request_id,
                connection_id,
                name,
            } => self.drop_role(request_id, connection_id, name),
            RuntimeCommand::ListPrivileges {
                request_id,
                connection_id,
                role_name,
            } => self.list_privileges(request_id, connection_id, role_name),
            RuntimeCommand::ListEffectivePrivileges {
                request_id,
                connection_id,
                role_name,
            } => self.list_effective_privileges(request_id, connection_id, role_name),
            RuntimeCommand::ListTableRls {
                request_id,
                connection_id,
                schema,
                table,
            } => self.list_table_rls(request_id, connection_id, schema, table),
            RuntimeCommand::LoadTableProperties {
                request_id,
                connection_id,
                schema,
                table,
            } => self.load_table_properties(request_id, connection_id, schema, table),
            RuntimeCommand::ApplyTableDesign {
                request_id,
                connection_id,
                plan,
            } => self.apply_table_design(request_id, connection_id, plan),
            RuntimeCommand::AlterRole {
                request_id,
                connection_id,
                name,
                attributes,
            } => self.alter_role(request_id, connection_id, name, attributes),
            RuntimeCommand::UpdateRolePassword {
                request_id,
                connection_id,
                name,
                password,
            } => self.update_role_password(request_id, connection_id, name, password),
            RuntimeCommand::ListMemberships {
                request_id,
                connection_id,
                member,
            } => self.list_memberships(request_id, connection_id, member),
            RuntimeCommand::GrantMembership {
                request_id,
                connection_id,
                role,
                member,
            } => self.grant_membership(request_id, connection_id, role, member),
            RuntimeCommand::RevokeMembership {
                request_id,
                connection_id,
                role,
                member,
            } => self.revoke_membership(request_id, connection_id, role, member),
            RuntimeCommand::GrantPrivilege {
                request_id,
                connection_id,
                role_name,
                object_kind,
                schema,
                object_name,
                privilege,
                with_grant_option,
            } => self.grant_privilege(security::GrantPrivilegeArgs {
                request_id,
                connection_id,
                role_name,
                object_kind,
                schema,
                object_name,
                privilege,
                with_grant_option,
            }),
            RuntimeCommand::RevokePrivilege {
                request_id,
                connection_id,
                role_name,
                object_kind,
                schema,
                object_name,
                privilege,
            } => self.revoke_privilege(security::RevokePrivilegeArgs {
                request_id,
                connection_id,
                role_name,
                object_kind,
                schema,
                object_name,
                privilege,
            }),

            RuntimeCommand::Document {
                request_id,
                connection_id,
                action,
            } => self.document(request_id, connection_id, action),
            RuntimeCommand::CancelAgentWorkflowByRequest { .. } => {
                unreachable!();
            }
        }
        true
    }
}

#[cfg(test)]
use document::document_request;

#[cfg(test)]
#[path = "tests/mod_tests.rs"]
mod tests;
