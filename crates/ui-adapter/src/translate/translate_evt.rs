//! RuntimeEvent → UiEvent mapping.
use super::super::*;

use super::row_condition::map_statement_preview;
use super::translate_cmd::*;
use super::translate_map::*;

// cc-scan:allow HUGE_FUNCTION — flat RuntimeEvent→UiEvent router; each arm delegates to a per-event translator
pub fn translate_event(event: RuntimeEvent) -> Option<UiEvent> {
    match event {
        RuntimeEvent::Document {
            request_id,
            connection_id,
            response,
        } => Some(UiEvent::Document {
            request_id: ui_request_id(request_id),
            connection_id,
            response,
        }),
        RuntimeEvent::DocumentFailed { request_id, message } => Some(UiEvent::DocumentFailed {
            request_id: ui_request_id(request_id),
            message,
        }),
        RuntimeEvent::ConnectionsLoaded {
            request_id,
            connections,
        } => translate_connections_loaded(request_id, connections),
        RuntimeEvent::ConnectionDraftLoaded {
            request_id,
            connection_id,
            config,
        } => Some(UiEvent::ConnectionDraftLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            draft: draft_from_config(config),
        }),
        RuntimeEvent::SchemaLoaded { request_id, schema } => translate_schema_loaded(request_id, schema),
        RuntimeEvent::TableInfoLoaded { request_id, table_info } => translate_table_info_loaded(request_id, table_info),
        RuntimeEvent::TableDdlLoaded { request_id, ddl } => Some(UiEvent::TableDdlLoaded {
            request_id: ui_request_id(request_id),
            ddl,
        }),
        RuntimeEvent::SchemaDdlLoaded { request_id, sql } => Some(UiEvent::SchemaDdlLoaded {
            request_id: ui_request_id(request_id),
            sql,
        }),
        RuntimeEvent::DdlCompleted {
            request_id,
            affected_rows,
        } => translate_ddl_completed(request_id, affected_rows),
        RuntimeEvent::QueryFoldersLoaded { request_id, folders } => translate_query_folders_loaded(request_id, folders),
        RuntimeEvent::SavedQueriesLoaded { request_id, queries } => translate_saved_queries_loaded(request_id, queries),
        RuntimeEvent::SchemaDiagramLayoutLoaded {
            request_id,
            positions_json,
        } => Some(UiEvent::SchemaDiagramLayoutLoaded {
            request_id: ui_request_id(request_id),
            positions_json,
        }),
        RuntimeEvent::SchemaDiagramLayoutSaved { request_id } => Some(UiEvent::SchemaDiagramLayoutSaved {
            request_id: ui_request_id(request_id),
        }),
        RuntimeEvent::QueryHistoryLoaded { request_id, entries } => Some(UiEvent::QueryHistoryLoaded {
            request_id: ui_request_id(request_id),
            entries: entries.into_iter().map(query_history_entry).collect(),
        }),
        RuntimeEvent::OperationProgress {
            request_id,
            operation,
            status,
        } => translate_operation_progress(request_id, operation, status),
        RuntimeEvent::ExportProgress { request_id, rows } => Some(UiEvent::ExportProgress {
            request_id: ui_request_id(request_id),
            rows,
        }),
        RuntimeEvent::ExportCompleted {
            request_id,
            rows,
            bytes,
        } => Some(UiEvent::ExportCompleted {
            request_id: ui_request_id(request_id),
            rows,
            bytes,
        }),
        RuntimeEvent::ExportFailed { request_id, message } => Some(UiEvent::ExportFailed {
            request_id: ui_request_id(request_id),
            message,
        }),
        RuntimeEvent::ExportCancelled { request_id } => Some(UiEvent::ExportCancelled {
            request_id: ui_request_id(request_id),
        }),
        RuntimeEvent::BackupCompleted {
            request_id,
            output_path,
            size_bytes,
        } => translate_backup_completed(request_id, output_path, size_bytes),
        RuntimeEvent::MonitoringSnapshotLoaded {
            request_id,
            connection_id,
            snapshot,
        } => Some(UiEvent::MonitoringSnapshotLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            snapshot: *snapshot,
        }),
        RuntimeEvent::MonitoringWorkloadLoaded {
            request_id,
            connection_id,
            workload,
        } => Some(UiEvent::MonitoringWorkloadLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            workload,
        }),
        RuntimeEvent::AuditPageLoaded {
            request_id,
            connection_id,
            page,
        } => Some(UiEvent::AuditPageLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            page,
        }),
        RuntimeEvent::RoutineDebugProbeLoaded {
            request_id,
            connection_id,
            probe,
        } => Some(UiEvent::RoutineDebugProbeLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            probe,
        }),
        RuntimeEvent::PgSettingsLoaded {
            request_id,
            connection_id,
            snapshot,
        } => Some(UiEvent::PgSettingsLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            snapshot,
        }),
        RuntimeEvent::PgSettingActionCompleted {
            request_id,
            action,
            name,
        } => Some(UiEvent::PgSettingActionCompleted {
            request_id: ui_request_id(request_id),
            action: action.to_owned(),
            name,
        }),
        RuntimeEvent::FdwInventoryLoaded {
            request_id,
            connection_id,
            inventory,
        } => Some(UiEvent::FdwInventoryLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            inventory,
        }),
        RuntimeEvent::FdwActionCompleted {
            request_id,
            action,
            name,
        } => Some(UiEvent::FdwActionCompleted {
            request_id: ui_request_id(request_id),
            action: action.to_owned(),
            name,
        }),
        RuntimeEvent::ReplicationInventoryLoaded {
            request_id,
            connection_id,
            inventory,
        } => Some(UiEvent::ReplicationInventoryLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            inventory,
        }),
        RuntimeEvent::ReplicationActionCompleted {
            request_id,
            action,
            name,
        } => Some(UiEvent::ReplicationActionCompleted {
            request_id: ui_request_id(request_id),
            action: action.to_owned(),
            name,
        }),
        RuntimeEvent::EventTriggerInventoryLoaded {
            request_id,
            connection_id,
            inventory,
        } => Some(UiEvent::EventTriggerInventoryLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            inventory,
        }),
        RuntimeEvent::EventTriggerActionCompleted {
            request_id,
            action,
            name,
        } => Some(UiEvent::EventTriggerActionCompleted {
            request_id: ui_request_id(request_id),
            action: action.to_owned(),
            name,
        }),
        RuntimeEvent::MonitoringActionCompleted {
            request_id,
            action,
            backend_id,
            succeeded,
        } => Some(UiEvent::MonitoringActionCompleted {
            request_id: ui_request_id(request_id),
            action: action.to_owned(),
            backend_id,
            succeeded,
        }),
        RuntimeEvent::UsersLoaded {
            request_id,
            connection_id,
            users,
        } => Some(UiEvent::UsersLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            users,
        }),
        RuntimeEvent::PrivilegesLoaded {
            request_id,
            connection_id,
            role_name,
            privileges,
        } => Some(UiEvent::PrivilegesLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            role_name,
            privileges,
        }),
        RuntimeEvent::EffectivePrivilegesLoaded {
            request_id,
            connection_id,
            role_name,
            privileges,
        } => Some(UiEvent::EffectivePrivilegesLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            role_name,
            privileges,
        }),
        RuntimeEvent::MembershipsLoaded {
            request_id,
            connection_id,
            member,
            memberships,
        } => Some(UiEvent::MembershipsLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            member,
            memberships,
        }),
        RuntimeEvent::TablePropertiesLoaded {
            request_id,
            connection_id,
            properties,
        } => Some(UiEvent::TablePropertiesLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            properties,
        }),
        RuntimeEvent::TableDesignApplied { request_id } => Some(UiEvent::TableDesignApplied {
            request_id: ui_request_id(request_id),
        }),
        RuntimeEvent::TableDesignFailed { request_id, failure } => Some(UiEvent::TableDesignFailed {
            request_id: ui_request_id(request_id),
            failure,
        }),
        RuntimeEvent::TableRlsLoaded {
            request_id,
            connection_id,
            state,
        } => Some(UiEvent::TableRlsLoaded {
            request_id: ui_request_id(request_id),
            connection_id,
            state,
        }),
        RuntimeEvent::DataDiffLoaded {
            request_id,
            source_id,
            target_id,
            diff,
        } => Some(UiEvent::DataDiffLoaded {
            request_id: ui_request_id(request_id),
            source_id,
            target_id,
            diff,
        }),
        RuntimeEvent::OperationCompleted { request_id, operation } => {
            translate_operation_completed(request_id, operation)
        }
        RuntimeEvent::TableChangesPreviewed { request_id, statements } => Some(UiEvent::TableChangesPreviewed {
            request_id: ui_request_id(request_id),
            statements: statements.into_iter().map(map_statement_preview).collect(),
        }),
        RuntimeEvent::TableChangesFailed {
            request_id,
            code,
            message,
            statement_index,
            rolled_back,
        } => Some(UiEvent::TableChangesFailed {
            request_id: ui_request_id(request_id),
            code,
            message,
            statement_index,
            rolled_back,
        }),
        RuntimeEvent::Connected {
            request_id,
            connection_id,
        } => translate_connected(request_id, connection_id),
        RuntimeEvent::QueryCompleted {
            request_id,
            result,
            truncated,
            messages,
        } => translate_query_completed(request_id, result, truncated, messages),
        RuntimeEvent::QueryMultiCompleted { request_id, output } => Some(UiEvent::QueryMultiCompleted {
            request_id: ui_request_id(request_id),
            output: map_multi_query_output(output),
        }),
        RuntimeEvent::QuerySaved { request_id, query } => Some(UiEvent::QuerySaved {
            request_id: ui_request_id(request_id),
            query: UiSavedQuerySummary {
                id: query.id,
                name: query.name,
                sql: query.sql,
                folder: query.folder,
            },
        }),
        RuntimeEvent::ExplainCompleted { request_id, plan } => translate_explain_completed(request_id, plan),
        RuntimeEvent::TableDataLoaded {
            request_id,
            result,
            total_rows,
        } => translate_table_data_loaded(request_id, result, total_rows),
        RuntimeEvent::QueryCancelled { request_id } => translate_query_cancelled(request_id),
        RuntimeEvent::QueryFailedDetailed { request_id, error } => {
            let server = error.server.map(|server| *server).unwrap_or_default();
            Some(UiEvent::QueryFailedDetailed {
                request_id: ui_request_id(request_id),
                code: error.code,
                message: error.message,
                position: error.position,
                sqlstate: server.sqlstate,
                hint: server.hint,
            })
        }
        RuntimeEvent::SessionTransaction { request_id, state } => Some(UiEvent::SessionTransaction {
            request_id: ui_request_id(request_id),
            state,
        }),
        RuntimeEvent::Reconnected {
            request_id,
            connection_id,
        } => Some(UiEvent::Reconnected {
            request_id: ui_request_id(request_id),
            connection_id,
        }),
        RuntimeEvent::ReconnectFailed { request_id, message } => Some(UiEvent::ReconnectFailed {
            request_id: ui_request_id(request_id),
            message,
        }),
        RuntimeEvent::QueryStatementStarted {
            request_id,
            statement_index,
        } => Some(UiEvent::QueryStatementStarted {
            request_id: ui_request_id(request_id),
            statement_index,
        }),
        RuntimeEvent::AgentProviderReady { provider, detail } => Some(UiEvent::AgentProviderReady { provider, detail }),
        RuntimeEvent::AgentFailed { request_id, message } => translate_agent_failed(request_id, message),
        RuntimeEvent::AgentWorkflow { request_id, event } => Some(UiEvent::AgentWorkflow {
            request_id: ui_request_id(request_id),
            event,
        }),
        RuntimeEvent::AgentConfigured {
            request_id,
            provider,
            detail,
        } => Some(UiEvent::AgentConfigured {
            request_id: ui_request_id(request_id),
            provider,
            detail,
        }),
        RuntimeEvent::AgentForgotten { request_id } => Some(UiEvent::AgentForgotten {
            request_id: ui_request_id(request_id),
        }),
        RuntimeEvent::SqlPredictionReady {
            request_id,
            document_id,
            document_version,
            anchor,
            replacement_range,
            prediction,
        } => Some(UiEvent::SqlPredictionReady {
            request_id: ui_request_id(request_id),
            document_id,
            document_version,
            anchor,
            replacement_range,
            prediction,
        }),
        RuntimeEvent::SqlPredictionFailed {
            request_id,
            document_id,
            document_version,
            anchor,
            replacement_range,
            message,
        } => Some(UiEvent::SqlPredictionFailed {
            request_id: ui_request_id(request_id),
            document_id,
            document_version,
            anchor,
            replacement_range,
            message,
        }),
        RuntimeEvent::TableFillReady { request_id, rows_json } => Some(UiEvent::TableFillReady {
            request_id: ui_request_id(request_id),
            rows_json,
        }),
        RuntimeEvent::TableFillFailed { request_id, message } => Some(UiEvent::TableFillFailed {
            request_id: ui_request_id(request_id),
            message,
        }),
        RuntimeEvent::Failed { request_id, message } => translate_failed(request_id, message),
        RuntimeEvent::WorkerStalled { operation } => Some(UiEvent::WorkerStalled { operation }),
        RuntimeEvent::WorkerRecovered { operation, abandoned } => {
            Some(UiEvent::WorkerRecovered { operation, abandoned })
        }
    }
}

fn translate_table_info_loaded(
    request_id: RuntimeRequestId,
    table_info: db_pro_core::domain::schema::TableInfo,
) -> Option<UiEvent> {
    Some(UiEvent::TableInfoLoaded {
        request_id: ui_request_id(request_id),
        table_info: map_table_info(table_info),
    })
}

fn translate_ddl_completed(request_id: RuntimeRequestId, affected_rows: u64) -> Option<UiEvent> {
    Some(UiEvent::DdlCompleted {
        request_id: ui_request_id(request_id),
        affected_rows,
    })
}

fn translate_operation_progress(
    request_id: RuntimeRequestId,
    operation: &'static str,
    status: &'static str,
) -> Option<UiEvent> {
    Some(UiEvent::OperationProgress {
        request_id: ui_request_id(request_id),
        operation: operation.to_owned(),
        status: status.to_owned(),
    })
}

fn translate_backup_completed(request_id: RuntimeRequestId, output_path: String, size_bytes: u64) -> Option<UiEvent> {
    Some(UiEvent::BackupCompleted {
        request_id: ui_request_id(request_id),
        output_path,
        size_bytes,
    })
}

fn translate_operation_completed(request_id: RuntimeRequestId, operation: &'static str) -> Option<UiEvent> {
    Some(UiEvent::OperationCompleted {
        request_id: ui_request_id(request_id),
        operation: operation.to_owned(),
    })
}

fn translate_connected(request_id: RuntimeRequestId, connection_id: String) -> Option<UiEvent> {
    Some(UiEvent::Connected {
        request_id: ui_request_id(request_id),
        connection_id,
    })
}

fn translate_query_completed(
    request_id: RuntimeRequestId,
    result: db_pro_core::domain::query::QueryResult,
    truncated: bool,
    messages: Vec<String>,
) -> Option<UiEvent> {
    Some(UiEvent::QueryCompleted {
        request_id: ui_request_id(request_id),
        result: map_query_result(result),
        truncated,
        messages,
    })
}

// cc-scan:allow LONG_FUNCTION — linear pipeline — one cohesive pass
fn map_multi_query_output(output: db_pro_core::application::MultiQueryResult) -> UiQueryExecutionOutput {
    let db_pro_core::application::MultiQueryResult {
        results,
        result_kinds,
        total_duration_ms,
        error,
    } = output;
    let mut statements = results
        .into_iter()
        .enumerate()
        .map(|(statement_index, result)| {
            let kind = result_kinds.get(statement_index).copied().unwrap_or({
                // Compatibility for callers that construct the pre-kind
                // shape directly. Runtime-produced results always carry
                // the explicit core metadata.
                if result.columns.is_empty() {
                    db_pro_core::application::StatementResultKind::Command
                } else {
                    db_pro_core::application::StatementResultKind::ResultSet
                }
            });
            let affected_rows =
                matches!(kind, db_pro_core::application::StatementResultKind::Command).then_some(result.row_count);
            let message = affected_rows.map(|rows| format!("{rows} rows affected"));
            let duration_ms = result.duration_ms;
            UiStatementOutput {
                statement_index,
                result_set: matches!(kind, db_pro_core::application::StatementResultKind::ResultSet)
                    .then(|| map_query_result(result)),
                affected_rows,
                duration_ms,
                message,
                error: None,
            }
        })
        .collect::<Vec<_>>();
    if let Some((statement_index, error)) = error {
        statements.push(UiStatementOutput {
            statement_index,
            result_set: None,
            affected_rows: None,
            duration_ms: 0,
            message: None,
            error: Some(UiQueryError {
                code: error.code,
                message: error.message,
                position: error.position,
                detail: error.detail,
                hint: error.hint,
                sqlstate: error.sqlstate,
            }),
        });
        statements.sort_by_key(|statement| statement.statement_index);
    }
    UiQueryExecutionOutput {
        statements,
        total_duration_ms,
    }
}

fn translate_explain_completed(request_id: RuntimeRequestId, plan: String) -> Option<UiEvent> {
    Some(UiEvent::ExplainCompleted {
        request_id: ui_request_id(request_id),
        plan,
    })
}

fn translate_table_data_loaded(
    request_id: RuntimeRequestId,
    result: db_pro_core::domain::query::QueryResult,
    total_rows: u64,
) -> Option<UiEvent> {
    Some(UiEvent::TableDataLoaded {
        request_id: ui_request_id(request_id),
        result: map_query_result(result),
        total_rows,
    })
}

fn translate_query_cancelled(request_id: RuntimeRequestId) -> Option<UiEvent> {
    Some(UiEvent::QueryCancelled {
        request_id: ui_request_id(request_id),
    })
}

fn translate_agent_failed(request_id: RuntimeRequestId, message: String) -> Option<UiEvent> {
    Some(UiEvent::AgentFailed {
        request_id: ui_request_id(request_id),
        message,
    })
}

fn translate_failed(request_id: RuntimeRequestId, message: String) -> Option<UiEvent> {
    Some(UiEvent::QueryFailed {
        request_id: ui_request_id(request_id),
        message,
    })
}

fn translate_connections_loaded(
    request_id: RuntimeRequestId,
    connections: Vec<db_pro_runtime::ConnectionSummary>,
) -> Option<UiEvent> {
    Some(UiEvent::ConnectionsLoaded {
        request_id: ui_request_id(request_id),
        connections: connections
            .into_iter()
            .map(|connection| UiConnectionSummary {
                id: connection.id,
                name: connection.name,
                host: connection.host,
                port: connection.port,
                database: connection.database,
                username: connection.username,
                driver: connection.driver,
                ssl_mode: ui_ssl_mode(connection.ssl_mode),
                readonly: connection.readonly,
                create_if_missing: false,
                mongo_uri: connection.mongo_uri,
                tags: connection.tags,
                group: connection.group,
                favorite: connection.favorite,
                environment: connection.environment,
            })
            .collect(),
    })
}

fn draft_from_config(config: db_pro_core::domain::connection::ConnectionConfig) -> UiConnectionDraft {
    use db_pro_core::domain::connection::DriverType;

    let driver = match config.driver {
        DriverType::Postgres => UiDriver::Postgres,
        DriverType::SQLite => UiDriver::Sqlite,
        DriverType::Mysql => UiDriver::Mysql,
        DriverType::SqlServer => UiDriver::SqlServer,
        DriverType::Oracle => UiDriver::Oracle,
        DriverType::MongoDb => UiDriver::MongoDb,
        DriverType::DuckDb => UiDriver::DuckDb,
    };
    let ssh_tunnel = config.ssh_tunnel;
    let ssh_profile_id = config.ssh_profile_id.unwrap_or_default();
    let cloud_preset = config
        .tags
        .iter()
        .find_map(|tag| tag.strip_prefix("cloud:"))
        .unwrap_or_default()
        .to_owned();
    let auth_kind = if config.tags.iter().any(|tag| tag.eq_ignore_ascii_case("auth:none")) {
        "none"
    } else if config
        .tags
        .iter()
        .any(|tag| tag.eq_ignore_ascii_case("auth:ephemeral-token"))
    {
        "ephemeral_token"
    } else {
        "password"
    };

    UiConnectionDraft {
        name: config.name,
        host: config.host,
        port: config.port.to_string(),
        database: config.database,
        username: config.username,
        // Database and SSH secrets are managed by SecretStore and are never
        // returned to the UI. Blank means "keep the existing secret" on save.
        password: String::new(),
        driver,
        ssl_mode: ui_ssl_mode(config.ssl_mode),
        readonly: config.readonly,
        create_if_missing: config.create_if_missing,
        mongo_uri: config.mongo.as_ref().map(|mongo| mongo.uri.clone()).unwrap_or_default(),
        group: config.group.unwrap_or_default(),
        tags: config.tags.join(", "),
        favorite: config.favorite,
        environment: config.environment.as_label().to_owned(),
        ssh_tunnel_enabled: ssh_tunnel.is_some() || !ssh_profile_id.is_empty(),
        ssh_host: ssh_tunnel
            .as_ref()
            .map(|tunnel| tunnel.host.clone())
            .unwrap_or_default(),
        ssh_port: ssh_tunnel
            .as_ref()
            .map(|tunnel| tunnel.port.to_string())
            .unwrap_or_else(|| "22".to_owned()),
        ssh_user: ssh_tunnel
            .as_ref()
            .map(|tunnel| tunnel.user.clone())
            .unwrap_or_default(),
        ssh_private_key: ssh_tunnel
            .as_ref()
            .map(|tunnel| tunnel.private_key_path.clone())
            .unwrap_or_default(),
        ssh_profile_id,
        ssl_root_cert_path: config.ssl_root_cert_path.unwrap_or_default(),
        ssl_client_cert_path: config.ssl_client_cert_path.unwrap_or_default(),
        ssl_client_key_path: config.ssl_client_key_path.unwrap_or_default(),
        cloud_preset,
        auth_kind: auth_kind.to_owned(),
        cloud_snippet: String::new(),
        cloud_guidance: String::new(),
    }
}

fn translate_schema_loaded(request_id: RuntimeRequestId, schema: db_pro_runtime::SchemaSummary) -> Option<UiEvent> {
    Some(UiEvent::SchemaLoaded {
        request_id: ui_request_id(request_id),
        schema: map_schema_summary(schema),
    })
}

fn map_schema_summary(schema: db_pro_runtime::SchemaSummary) -> UiSchemaSummary {
    UiSchemaSummary {
        schemas: schema.schemas,
        tables: schema.tables,
        columns: schema.columns,
        table_details: schema.table_details.into_iter().map(map_table_summary).collect(),
        indexes: schema.indexes.into_iter().map(map_schema_index).collect(),
        views: schema.views.into_iter().map(map_view_summary).collect(),
        triggers: schema.triggers.into_iter().map(map_trigger_summary).collect(),
        functions: schema.functions.into_iter().map(map_function_summary).collect(),
        sequences: schema.sequences.into_iter().map(map_sequence_summary).collect(),
    }
}

fn map_sequence_summary(sequence: db_pro_core::domain::schema::Sequence) -> UiSequenceSummary {
    UiSequenceSummary {
        schema: sequence.schema,
        name: sequence.name,
        data_type: sequence.data_type,
        definition: sequence.definition,
        owned_by: sequence.owned_by,
        identity: sequence.identity,
    }
}

fn map_schema_index(index: db_pro_runtime::IndexSummary) -> UiSchemaIndex {
    UiSchemaIndex {
        schema: index.schema,
        table_name: index.table_name,
        name: index.name,
        columns: index.columns,
        unique: index.unique,
        primary: index.primary,
        definition: index.definition,
        origin: index.origin,
    }
}

fn map_table_summary(table: db_pro_runtime::TableSummary) -> UiTableSummary {
    UiTableSummary {
        schema: table.schema,
        name: table.name,
        row_count: table.row_count,
        columns: table.columns.into_iter().map(map_schema_column).collect(),
        foreign_keys: table.foreign_keys.into_iter().map(map_foreign_key).collect(),
    }
}

fn map_schema_column(column: db_pro_runtime::ColumnSummary) -> UiSchemaColumn {
    UiSchemaColumn {
        name: column.name,
        data_type: column.data_type,
        nullable: column.nullable,
        is_primary_key: column.is_primary_key,
    }
}

fn map_foreign_key(foreign_key: db_pro_runtime::ForeignKeySummary) -> UiSchemaForeignKey {
    UiSchemaForeignKey {
        name: foreign_key.name,
        from_columns: foreign_key.from_columns,
        to_schema: foreign_key.to_schema,
        to_table: foreign_key.to_table,
        to_columns: foreign_key.to_columns,
        on_update: foreign_key.on_update,
        on_delete: foreign_key.on_delete,
    }
}

fn map_view_summary(view: db_pro_runtime::ViewSummary) -> UiViewSummary {
    UiViewSummary {
        schema: view.schema,
        name: view.name,
        definition: view.definition,
        kind: view.kind,
    }
}

fn map_trigger_summary(trigger: db_pro_runtime::TriggerSummary) -> UiTriggerSummary {
    UiTriggerSummary {
        schema: trigger.schema,
        name: trigger.name,
        table_name: trigger.table_name,
        timing: trigger.timing,
        event: trigger.event,
        definition: trigger.definition,
        enabled: trigger.enabled,
    }
}

fn map_function_summary(function: db_pro_runtime::FunctionSummary) -> UiFunctionSummary {
    UiFunctionSummary {
        schema: function.schema,
        name: function.name,
        routine_type: function.routine_type,
        data_type: function.data_type,
        definition: function.definition,
        identity_arguments: function.identity_arguments,
        language: function.language,
        volatility: function.volatility,
        security_definer: function.security_definer,
        parameters: function
            .parameters
            .into_iter()
            .map(|p| db_pro_protocol::UiRoutineParameter {
                name: p.name,
                data_type: p.data_type,
                mode: p.mode,
                has_default: p.has_default,
                default_expr: p.default_expr,
            })
            .collect(),
    }
}

fn translate_query_folders_loaded(
    request_id: RuntimeRequestId,
    folders: Vec<db_pro_runtime::QueryFolderSummary>,
) -> Option<UiEvent> {
    Some(UiEvent::QueryFoldersLoaded {
        request_id: ui_request_id(request_id),
        folders: folders
            .into_iter()
            .map(|folder| UiQueryFolderSummary {
                id: folder.id,
                name: folder.name,
            })
            .collect(),
    })
}

fn translate_saved_queries_loaded(
    request_id: RuntimeRequestId,
    queries: Vec<db_pro_runtime::SavedQuerySummary>,
) -> Option<UiEvent> {
    Some(UiEvent::SavedQueriesLoaded {
        request_id: ui_request_id(request_id),
        queries: queries
            .into_iter()
            .map(|query| UiSavedQuerySummary {
                id: query.id,
                name: query.name,
                sql: query.sql,
                folder: query.folder,
            })
            .collect(),
    })
}

#[cfg(test)]
#[path = "tests/translate_evt_tests.rs"]
mod tests;
