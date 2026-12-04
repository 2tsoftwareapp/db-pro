use db_pro_protocol::{RequestId, UiConnectionDraft, UiConnectionSummary, UiEvent};
use gpui_kit::Context;

use super::{ConnectionOperation, MigrationShell};

impl MigrationShell {
    pub(super) fn handle_runtime_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let mut changed = self.notify_workspaces(event, cx);
        changed |= self.share_agent_provider(event, cx);
        changed |= self.saved_tasks.update(cx, |tasks, cx| tasks.on_event(event, cx));
        changed |= self.handle_connection_event(event, cx);
        changed
    }

    fn open_default_connection(&mut self, connections: &[UiConnectionSummary], cx: &mut Context<Self>) {
        let Some(id) = self.default_connection_id.take() else {
            return;
        };
        if let Some(connection) = connections.iter().find(|connection| connection.id == id) {
            self.open_connection(connection.clone(), cx);
        }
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

    fn notify_workspaces(&self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let workspaces = self
            .workspaces
            .iter()
            .map(|workspace| workspace.query.clone())
            .collect::<Vec<_>>();
        let mut changed = false;
        for query in workspaces {
            changed |= query.update(cx, |query, _| query.on_event(event));
        }
        let agents = self
            .workspaces
            .iter()
            .map(|workspace| workspace.agent.clone())
            .collect::<Vec<_>>();
        for agent in agents {
            changed |= agent.update(cx, |panel, cx| panel.on_event(event, cx));
        }
        let builders = self
            .workspaces
            .iter()
            .map(|workspace| workspace.builder.clone())
            .collect::<Vec<_>>();
        for builder in builders {
            changed |= builder.update(cx, |panel, cx| panel.on_event(event, cx));
        }
        let panels = self
            .workspaces
            .iter()
            .map(|workspace| workspace.monitoring.clone())
            .collect::<Vec<_>>();
        for panel in panels {
            changed |= panel.update(cx, |panel, cx| panel.on_event(event, cx));
        }
        let panels = self
            .workspaces
            .iter()
            .map(|workspace| (workspace.security.clone(), workspace.server.clone()))
            .collect::<Vec<_>>();
        for (security, server) in panels {
            changed |= security.update(cx, |panel, cx| panel.on_event(event, cx));
            changed |= server.update(cx, |panel, cx| panel.on_event(event, cx));
        }
        let panels = self
            .workspaces
            .iter()
            .map(|workspace| (workspace.objects.clone(), workspace.backup.clone()))
            .collect::<Vec<_>>();
        for (objects, backup) in panels {
            changed |= objects.update(cx, |panel, cx| panel.on_event(event, cx));
            changed |= backup.update(cx, |panel, cx| panel.on_event(event, cx));
        }
        let panels = self
            .workspaces
            .iter()
            .map(|workspace| (workspace.compare.clone(), workspace.data.clone()))
            .collect::<Vec<_>>();
        for (compare, data) in panels {
            changed |= compare.update(cx, |panel, cx| panel.on_event(event, cx));
            changed |= data.update(cx, |panel, cx| panel.on_event(event, cx));
        }
        changed
    }

    fn handle_connection_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        match event {
            UiEvent::ConnectionsLoaded {
                request_id,
                connections,
            } => {
                let handled = self.handle_connections_loaded(*request_id, connections);
                if handled {
                    self.open_default_connection(connections, cx);
                }
                handled
            }
            UiEvent::ConnectionDraftLoaded {
                request_id,
                connection_id,
                draft,
            } => self.handle_connection_draft_loaded(*request_id, connection_id, draft),
            UiEvent::Connected {
                request_id,
                connection_id,
            } => self.handle_connected(*request_id, connection_id),
            UiEvent::QueryFailed { request_id, message } => self.handle_query_failed(*request_id, message),
            UiEvent::OperationCompleted { request_id, operation } => {
                self.handle_operation_completed(*request_id, operation, cx)
            }
            _ => false,
        }
    }

    fn handle_connections_loaded(&mut self, request_id: RequestId, connections: &[UiConnectionSummary]) -> bool {
        if self.pending_list_request != Some(request_id) {
            return false;
        }
        self.connections = Some(connections.to_vec());
        self.pending_list_request = None;
        self.error = None;
        true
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
            self.connected_connection = Some(connection);
        }
        self.error = None;
        true
    }

    fn handle_query_failed(&mut self, request_id: RequestId, message: &str) -> bool {
        self.fail_disconnect(request_id, message)
            || self.fail_delete(request_id, message)
            || self.handle_connect_failed(request_id, message)
            || self.handle_connection_list_failed(request_id, message)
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
        self.error = Some(match connection_name {
            Some(name) => format!("Could not connect to {name}: {message}"),
            None => message.to_owned(),
        });
        true
    }

    fn handle_connection_list_failed(&mut self, request_id: RequestId, message: &str) -> bool {
        if self.pending_list_request != Some(request_id) {
            return false;
        }
        self.connections = None;
        self.pending_list_request = None;
        self.error = Some(message.to_owned());
        true
    }

    fn handle_editor_load_failed(&mut self, request_id: RequestId, message: &str) -> bool {
        if self.pending_editor_load_request != Some(request_id) {
            return false;
        }
        self.pending_editor_load_request = None;
        self.error = Some(format!("Could not load connection settings: {message}"));
        true
    }

    fn handle_connection_operation_failed(&mut self, request_id: RequestId, message: &str) -> bool {
        if !self
            .pending_connection
            .as_ref()
            .is_some_and(|pending| pending.request_id == request_id)
        {
            return false;
        }
        self.pending_connection = None;
        if let Some(editor) = &mut self.editor {
            editor.error = Some(message.to_owned());
            editor.test_valid = false;
        }
        true
    }

    fn handle_operation_completed(&mut self, request_id: RequestId, operation: &str, cx: &mut Context<Self>) -> bool {
        if self.finish_disconnect(request_id, operation) || self.finish_delete(request_id, operation) {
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
        match (pending.operation, operation) {
            (ConnectionOperation::Test, "connection.tested") => self.mark_connection_tested(pending.tested_draft, cx),
            (ConnectionOperation::Save, "connection.created" | "connection.updated") => {
                self.editor = None;
                self.confirm_discard = false;
                self.reload_connections();
            }
            _ => {}
        }
        true
    }

    fn mark_connection_tested(&mut self, tested_draft: Option<UiConnectionDraft>, cx: &mut Context<Self>) {
        if let (Some(editor), Some(tested_draft)) = (&mut self.editor, tested_draft) {
            let valid = editor.test_matches_current(cx);
            editor.set_tested(tested_draft, valid);
            editor.error = None;
        }
    }
}
