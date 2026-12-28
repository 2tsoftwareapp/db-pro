use std::collections::HashSet;
use std::sync::Arc;

use chrono::Local;
use db_pro_core::domain::agent_workflow::AgentWorkflowEvent;
use db_pro_protocol::{
    RequestId, UiConnectionDraft, UiConnectionSummary, UiEvent, UiQueryExecutionOutput, UiQueryResult,
};
use gpui_kit::{App, Context};

use super::services_panel::{push_bounded_service_log, ServiceLogEntry};
use super::{ConnectionOperation, MigrationShell};

impl MigrationShell {
    pub(super) fn handle_runtime_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let mut changed = self.notify_workspaces(event, cx);
        changed |= self.share_agent_provider(event, cx);
        let task_consumed = self.saved_tasks.update(cx, |tasks, cx| tasks.on_event(event, cx));
        changed |= task_consumed;
        changed |= self.handle_connection_event(event, cx);
        changed |= self.handle_worker_event(event);
        self.record_global_outcome_toast(event, task_consumed);
        changed
    }

    /// The provider is app-wide, but key changes answer only the panel that asked.
    fn share_agent_provider(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let (provider, detail) = match event {
            UiEvent::AgentProviderReady { provider, detail } | UiEvent::AgentConfigured { provider, detail, .. } => {
                (provider.clone(), detail.clone())
            }
            UiEvent::AgentForgotten { .. } => (
                "Offline draft".to_owned(),
                "AI provider not configured · local drafts stay unexecuted".to_owned(),
            ),
            _ => return false,
        };
        let ready = UiEvent::AgentProviderReady { provider, detail };
        let mut changed = false;
        for workspace in &self.workspaces {
            changed |= workspace.agent.update(cx, |panel, cx| panel.on_event(&ready, cx));
        }
        self.agent_provider = Some(ready);
        changed
    }

    fn notify_workspaces(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let ids: Vec<String> = self
            .workspaces
            .iter()
            .map(|workspace| workspace.connection.id.clone())
            .collect();
        let mut changed = false;
        for connection_id in ids {
            changed |= self.notify_workspace_panels(&connection_id, event, cx);
        }
        changed
    }

    fn notify_workspace_panels(&mut self, connection_id: &str, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let Some(ws) = self.workspaces.iter().find(|w| w.connection.id == connection_id) else {
            return false;
        };
        let ws_name = ws.connection.name.clone();
        let query = ws.query.clone();
        let mongodb = ws.mongodb.clone();
        let pending_sql = query_request_id(event).and_then(|req_id| query.read(cx).pending_sql_for_request(req_id));
        let budget = super::preferences::result_memory_budget(cx);
        let mut changed = query.update(cx, |panel, _| {
            panel.result_memory_budget = budget;
            panel.on_event(event)
        });
        if let Some(sql) = pending_sql {
            if let Some(entry) = build_query_service_log(connection_id, &ws_name, sql, event) {
                push_bounded_service_log(&mut self.services_log, entry);
            }
        }
        if let Some(mongodb) = &mongodb {
            changed |= mongodb.update(cx, |panel, cx| panel.on_event(event, cx));
        }
        if changed {
            self.record_query_timing(connection_id, event);
            self.update_quick_open_cache(connection_id, event);
        }
        changed |= self.notify_secondary_workspace_panels(connection_id, event, cx);
        changed
    }

    fn notify_secondary_workspace_panels(
        &mut self,
        connection_id: &str,
        event: &UiEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(ws) = self.workspaces.iter().find(|w| w.connection.id == connection_id) else {
            return false;
        };
        let panels = [
            (ws.agent.clone(), ws.builder.clone(), ws.monitoring.clone()),
            // kept local to release borrow on self
        ];
        let (security, server, objects, backup, compare, data, test_check) = (
            ws.security.clone(),
            ws.server.clone(),
            ws.objects.clone(),
            ws.backup.clone(),
            ws.compare.clone(),
            ws.data.clone(),
            ws.test_check.clone(),
        );
        let (agent, builder, monitoring) = &panels[0];
        let mut changed = agent.update(cx, |panel, cx| panel.on_event(event, cx));
        changed |= builder.update(cx, |panel, cx| panel.on_event(event, cx));
        changed |= monitoring.update(cx, |panel, cx| panel.on_event(event, cx));
        changed |= security.update(cx, |panel, cx| panel.on_event(event, cx));
        changed |= server.update(cx, |panel, cx| panel.on_event(event, cx));
        changed |= objects.update(cx, |panel, cx| panel.on_event(event, cx));
        changed |= compare.update(cx, |panel, cx| panel.on_event(event, cx));
        changed |= test_check.update(cx, |panel, cx| panel.on_event(event, cx));

        let backup_was_busy = backup.read(cx).is_busy();
        changed |= backup.update(cx, |panel, cx| panel.on_event(event, cx));
        if backup_was_busy && !backup.read(cx).is_busy() {
            self.notify_backup_failure(event);
        }

        let data_was_busy = data.read(cx).is_busy();
        changed |= data.update(cx, |panel, cx| panel.on_event(event, cx));
        if data_was_busy && !data.read(cx).is_busy() {
            self.notify_data_write_outcome(event);
        }
        changed
    }

    fn update_quick_open_cache(&mut self, connection_id: &str, event: &UiEvent) {
        let cache = self.quick_open_cache.entry(connection_id.to_owned()).or_default();
        match event {
            UiEvent::SchemaLoaded { schema, .. } => {
                cache.schema = Some(Arc::new(schema.clone()));
            }
            UiEvent::SavedQueriesLoaded { queries, .. } => {
                cache.saved_queries = queries.clone();
            }
            UiEvent::QueryHistoryLoaded { entries, .. } => {
                cache.history = entries.clone();
            }
            _ => {}
        }
    }

    fn record_query_timing(&mut self, connection_id: &str, event: &UiEvent) {
        let summary = match event {
            UiEvent::QueryCompleted { result, .. } => Some(format_single_query_summary(result)),
            UiEvent::QueryMultiCompleted { output, .. } => Some(format_multi_query_summary(output)),
            _ => None,
        };
        if let Some(summary) = summary {
            self.last_query_summaries.insert(connection_id.to_owned(), summary);
        }
        if matches!(event, UiEvent::QueryCancelled { .. }) {
            self.last_query_summaries.remove(connection_id);
        }
    }

    fn notify_backup_failure(&mut self, event: &UiEvent) {
        if let UiEvent::QueryFailed { message, .. } = event {
            self.feedback.notify_error("Backup or restore failed", message.clone());
        }
    }

    fn notify_data_write_outcome(&mut self, event: &UiEvent) {
        match event {
            UiEvent::QueryMultiCompleted { output, .. } => {
                if let Some(statement) = output.statements.iter().find(|statement| statement.error.is_some()) {
                    let msg = statement
                        .error
                        .as_ref()
                        .map(|error| error.message.clone())
                        .unwrap_or_else(|| "Data write failed".to_owned());
                    self.feedback.notify_error("Data write failed", msg);
                } else {
                    let rows: u64 = output
                        .statements
                        .iter()
                        .filter_map(|statement| statement.affected_rows)
                        .sum();
                    self.feedback.notify_success(
                        "Data write completed",
                        format!("{rows} row(s) written in {} ms", output.total_duration_ms),
                    );
                }
            }
            UiEvent::QueryFailed { message, .. } | UiEvent::QueryFailedDetailed { message, .. } => {
                self.feedback.notify_error("Data transfer failed", message.clone());
            }
            _ => {}
        }
    }

    fn record_global_outcome_toast(&mut self, event: &UiEvent, task_consumed: bool) {
        match event {
            UiEvent::OperationCompleted { operation, .. } if operation == "table-changes.applied" => {
                self.feedback
                    .notify_success("Table updated", "Applied staged table changes.");
            }
            UiEvent::OperationCompleted { operation, .. } if operation == "restore" => {
                self.feedback
                    .notify_success("Database restored", "Restore completed successfully.");
            }
            UiEvent::TableChangesFailed {
                code,
                message,
                rolled_back,
                ..
            } => {
                if *rolled_back && code == "CONFLICT" {
                    self.feedback
                        .notify_warning("Conflict detected", "Changes rolled back because the row changed.");
                } else {
                    self.feedback.notify_error("Table update failed", message.clone());
                }
            }
            UiEvent::BackupCompleted {
                output_path,
                size_bytes,
                ..
            } if !task_consumed => {
                self.feedback
                    .notify_success("Backup created", format!("{output_path} ({size_bytes} bytes)"));
            }
            UiEvent::AgentConfigured { provider, .. } => {
                self.feedback
                    .notify_success("Agent configured", format!("{provider} provider active."));
            }
            UiEvent::AgentForgotten { .. } => {
                self.feedback
                    .notify_info("Agent key removed", "Switched to offline draft mode.");
            }
            UiEvent::AgentFailed { message, .. } => {
                self.feedback.notify_error("Agent failed", message.clone());
            }
            UiEvent::AgentWorkflow { event, .. } => self.record_agent_workflow_toast(event),
            _ => {}
        }
    }

    fn record_agent_workflow_toast(&mut self, event: &AgentWorkflowEvent) {
        match event {
            AgentWorkflowEvent::Completed { .. } => {
                self.feedback.notify_success("Agent completed", "Agent run finished.");
            }
            AgentWorkflowEvent::Failed { message, .. } => {
                self.feedback.notify_error("Agent failed", message.clone());
            }
            AgentWorkflowEvent::Cancelled { .. } => {
                self.feedback
                    .notify_info("Agent cancelled", "Cancelled active Agent run.");
            }
            _ => {}
        }
    }

    fn handle_connection_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        match event {
            UiEvent::ConnectionsLoaded {
                request_id,
                connections,
            } => self.handle_connections_loaded_event(*request_id, connections, cx),
            UiEvent::ConnectionDraftLoaded {
                request_id,
                connection_id,
                draft,
            } => self.handle_connection_draft_loaded(*request_id, connection_id, draft),
            UiEvent::Connected {
                request_id,
                connection_id,
            } => self.handle_connected(*request_id, connection_id),
            UiEvent::QueryFailed { request_id, message } => self.handle_query_failed(*request_id, message, cx),
            UiEvent::OperationCompleted { request_id, operation } => {
                self.handle_operation_completed(*request_id, operation, cx)
            }
            _ => false,
        }
    }

    fn handle_connections_loaded_event(
        &mut self,
        request_id: RequestId,
        connections: &[UiConnectionSummary],
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.handle_connections_loaded(request_id, connections, cx) {
            return false;
        }
        if self.pending_demo_auto_connect {
            self.pending_demo_auto_connect = false;
            if let Some(demo) = connections.iter().find(|c| c.name == "Demo SQLite").cloned() {
                self.pending_demo_seed_connection = Some(demo.id.clone());
                self.open_connection(demo, cx);
            }
        } else {
            self.restore_or_open_default(connections, cx);
        }
        true
    }

    fn handle_connections_loaded(
        &mut self,
        request_id: RequestId,
        connections: &[UiConnectionSummary],
        cx: &App,
    ) -> bool {
        if self.pending_list_request != Some(request_id) {
            return false;
        }
        self.resolve_applied_new_connection_id(connections, cx);
        self.connections = Some(connections.to_vec());
        self.pending_list_request = None;
        self.error = None;
        true
    }

    fn resolve_applied_new_connection_id(&mut self, connections: &[UiConnectionSummary], cx: &App) {
        let Some(prev) = self.connections.as_ref() else {
            return;
        };
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        if editor.editing_id.is_some() || editor.baseline.name.is_empty() || editor.is_dirty(cx) {
            return;
        }
        let prev_ids: HashSet<&str> = prev.iter().map(|c| c.id.as_str()).collect();
        let matched = connections
            .iter()
            .filter(|c| !prev_ids.contains(c.id.as_str()) && c.name == editor.baseline.name)
            .find(|c| c.database == editor.baseline.database)
            .or_else(|| {
                connections
                    .iter()
                    .find(|c| !prev_ids.contains(c.id.as_str()) && c.name == editor.baseline.name)
            });
        if let Some(created) = matched {
            editor.editing_id = Some(created.id.clone());
        }
    }

    fn handle_connection_draft_loaded(
        &mut self,
        request_id: RequestId,
        connection_id: &str,
        draft: &UiConnectionDraft,
    ) -> bool {
        if self.pending_editor_load_request != Some(request_id) {
            return false;
        }
        self.pending_editor_load_request = None;
        self.loaded_editor_draft = Some((connection_id.to_owned(), draft.clone()));
        true
    }

    fn handle_connected(&mut self, request_id: RequestId, connection_id: &str) -> bool {
        let matches_pending = self
            .pending_connect
            .as_ref()
            .is_some_and(|(pending_id, connection)| *pending_id == request_id && connection.id == connection_id);
        if !matches_pending {
            return false;
        }
        if let Some((_, connection)) = self.pending_connect.take() {
            let conn_id = connection.id.clone();
            let name = connection.name.clone();
            self.connected_connection = Some(connection);
            self.feedback
                .record_success("Connected", format!("Connected to {name}"));
            push_bounded_service_log(
                &mut self.services_log,
                ServiceLogEntry {
                    connection_id: conn_id,
                    connection_name: name,
                    timestamp: Local::now().format("%H:%M:%S").to_string(),
                    sql: "Connected".to_owned(),
                    duration_ms: 0,
                    row_count: None,
                    error: None,
                },
            );
        }
        self.error = None;
        true
    }

    fn handle_query_failed(&mut self, request_id: RequestId, message: &str, cx: &mut Context<Self>) -> bool {
        if self.finish_idle_disconnect(request_id) {
            self.feedback.notify_error("Disconnect failed", message.to_owned());
            return true;
        }
        if self.fail_disconnect(request_id, message) {
            self.feedback.notify_error("Disconnect failed", message.to_owned());
            return true;
        }
        if self.fail_delete(request_id, message) {
            self.feedback.notify_error("Delete failed", message.to_owned());
            return true;
        }
        if self.handle_connect_failed(request_id, message) {
            if super::workspace::should_pump_reconnect_on_failure(self.restoring_session.as_ref()) {
                let connections = self.connections.clone().unwrap_or_default();
                self.pump_session_reconnect(&connections, cx);
            }
            return true;
        }
        self.handle_connection_list_failed(request_id, message)
            || self.handle_editor_load_failed(request_id, message)
            || self.handle_connection_operation_failed(request_id, message)
    }

    fn handle_connect_failed(&mut self, request_id: RequestId, message: &str) -> bool {
        if !self
            .pending_connect
            .as_ref()
            .is_some_and(|(pending_id, _)| *pending_id == request_id)
        {
            return false;
        }
        let connection_name = self.pending_connect.take().map(|(_, connection)| connection.name);
        let detail = match connection_name {
            Some(name) => format!("Could not connect to {name}: {message}"),
            None => message.to_owned(),
        };
        self.feedback.notify_error("Connection failed", detail.clone());
        self.error = Some(detail);
        true
    }

    fn handle_connection_list_failed(&mut self, request_id: RequestId, message: &str) -> bool {
        if self.pending_list_request != Some(request_id) {
            return false;
        }
        self.connections = None;
        self.pending_list_request = None;
        self.error = Some(message.to_owned());
        self.feedback
            .notify_error("Could not load connections", message.to_owned());
        true
    }

    fn handle_editor_load_failed(&mut self, request_id: RequestId, message: &str) -> bool {
        if self.pending_editor_load_request != Some(request_id) {
            return false;
        }
        self.pending_editor_load_request = None;
        let detail = format!("Could not load connection settings: {message}");
        self.feedback.notify_error("Load failed", detail.clone());
        self.error = Some(detail);
        true
    }

    fn handle_connection_operation_failed(&mut self, request_id: RequestId, message: &str) -> bool {
        let Some(pending) = self.pending_connection.as_ref() else {
            return false;
        };
        if pending.request_id != request_id {
            return false;
        }
        let operation = pending.operation;
        self.pending_connection = None;
        if let Some(editor) = &mut self.editor {
            editor.error = Some(message.to_owned());
            editor.test_valid = false;
        }
        let title = match operation {
            ConnectionOperation::Test => "Connection test failed",
            ConnectionOperation::Apply | ConnectionOperation::SaveAndClose => "Could not save connection",
        };
        self.feedback.notify_error(title, message.to_owned());
        true
    }

    fn handle_operation_completed(&mut self, request_id: RequestId, operation: &str, cx: &mut Context<Self>) -> bool {
        if self.pending_demo_create_request == Some(request_id) {
            self.pending_demo_create_request = None;
            if operation == "connection.created" {
                self.pending_demo_auto_connect = true;
                self.reload_connections();
                self.feedback
                    .notify_success("Demo SQLite ready", "Connecting and seeding sample tables…");
            }
            return true;
        }
        if self.finish_idle_disconnect(request_id) {
            return true;
        }
        if self.finish_disconnect(request_id, operation) {
            self.feedback.notify_info("Disconnected", "Closed database workspace.");
            return true;
        }
        if self.finish_delete(request_id, operation) {
            self.feedback
                .notify_success("Connection deleted", "Removed saved connection.");
            return true;
        }
        if !self
            .pending_connection
            .as_ref()
            .is_some_and(|pending| pending.request_id == request_id)
        {
            return false;
        }
        let Some(pending) = self.pending_connection.take() else {
            return false;
        };
        self.apply_pending_connection_operation(pending, operation, cx);
        true
    }

    fn apply_pending_connection_operation(
        &mut self,
        pending: super::PendingConnectionOperation,
        operation: &str,
        cx: &mut Context<Self>,
    ) {
        match (pending.operation, operation) {
            (ConnectionOperation::Test, "connection.tested") => {
                self.mark_connection_tested(pending.tested_draft, cx);
                self.feedback
                    .notify_success("Connection test passed", "Connection parameters verified.");
            }
            (ConnectionOperation::Apply, "connection.created") => {
                self.reset_editor_baseline_on_apply(cx);
                self.reload_connections();
                self.feedback
                    .notify_success("Connection saved", "Created new saved connection.");
            }
            (ConnectionOperation::Apply, "connection.updated") => {
                self.reset_editor_baseline_on_apply(cx);
                self.reload_connections();
                self.feedback
                    .notify_success("Connection updated", "Updated saved connection.");
            }
            (ConnectionOperation::SaveAndClose, "connection.created") => {
                self.editor = None;
                self.confirm_discard = false;
                self.reload_connections();
                self.feedback
                    .notify_success("Connection saved", "Created new saved connection.");
            }
            (ConnectionOperation::SaveAndClose, "connection.updated") => {
                self.editor = None;
                self.confirm_discard = false;
                self.reload_connections();
                self.feedback
                    .notify_success("Connection updated", "Updated saved connection.");
            }
            _ => {}
        }
    }

    fn reset_editor_baseline_on_apply(&mut self, cx: &App) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        editor.baseline = editor.draft(cx);
        editor.error = None;
        self.confirm_discard = false;
    }

    fn mark_connection_tested(&mut self, tested_draft: Option<UiConnectionDraft>, cx: &mut Context<Self>) {
        if let (Some(editor), Some(tested_draft)) = (&mut self.editor, tested_draft) {
            let valid = editor.test_matches_current(cx);
            editor.set_tested(tested_draft, valid);
            editor.error = None;
        }
    }
}

fn query_request_id(event: &UiEvent) -> Option<RequestId> {
    match event {
        UiEvent::QueryCompleted { request_id, .. }
        | UiEvent::QueryMultiCompleted { request_id, .. }
        | UiEvent::QueryFailed { request_id, .. }
        | UiEvent::QueryFailedDetailed { request_id, .. } => Some(*request_id),
        _ => None,
    }
}

fn build_query_service_log(
    connection_id: &str,
    connection_name: &str,
    sql: String,
    event: &UiEvent,
) -> Option<ServiceLogEntry> {
    let timestamp = Local::now().format("%H:%M:%S").to_string();
    match event {
        UiEvent::QueryCompleted { result, .. } => Some(ServiceLogEntry {
            connection_id: connection_id.to_owned(),
            connection_name: connection_name.to_owned(),
            timestamp,
            sql,
            duration_ms: result.duration_ms,
            row_count: Some(result.row_count),
            error: None,
        }),
        UiEvent::QueryMultiCompleted { output, .. } => {
            let rows: u64 = output
                .statements
                .iter()
                .filter_map(|s| s.result_set.as_ref())
                .map(|r| r.row_count)
                .sum();
            let error = output
                .statements
                .iter()
                .find_map(|s| s.error.as_ref())
                .map(|e| e.message.clone());
            Some(ServiceLogEntry {
                connection_id: connection_id.to_owned(),
                connection_name: connection_name.to_owned(),
                timestamp,
                sql,
                duration_ms: output.total_duration_ms,
                row_count: error.is_none().then_some(rows),
                error,
            })
        }
        UiEvent::QueryFailed { message, .. } | UiEvent::QueryFailedDetailed { message, .. } => Some(ServiceLogEntry {
            connection_id: connection_id.to_owned(),
            connection_name: connection_name.to_owned(),
            timestamp,
            sql,
            duration_ms: 0,
            row_count: None,
            error: Some(message.clone()),
        }),
        _ => None,
    }
}

fn format_single_query_summary(result: &UiQueryResult) -> String {
    format!("{} ms · {} rows", result.duration_ms, result.row_count)
}

fn format_multi_query_summary(output: &UiQueryExecutionOutput) -> String {
    let rows: u64 = output
        .statements
        .iter()
        .filter_map(|statement| statement.result_set.as_ref())
        .map(|result| result.row_count)
        .sum();
    format!("{} ms · {} rows", output.total_duration_ms, rows)
}
