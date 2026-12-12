use db_pro_protocol::{RequestId, UiCommand};
use gpui_kit::Context;

use super::MigrationShell;

impl MigrationShell {
    pub(super) fn request_close_active_workspace(&mut self, cx: &mut Context<Self>) {
        if self.pending_disconnect.is_some() {
            return;
        }
        let Some(connection_id) = self.active_workspace_id.clone() else {
            return;
        };
        self.request_close_workspace(connection_id, cx);
    }

    pub(super) fn request_close_workspace(&mut self, connection_id: String, cx: &mut Context<Self>) {
        let Some(query) = self
            .workspaces
            .iter()
            .find(|workspace| workspace.connection.id == connection_id)
            .map(|workspace| workspace.query.clone())
        else {
            return;
        };
        self.workspace_close_error = None;
        if self.close_blocker(&connection_id, cx).is_some() {
            self.workspace_close_blocked = Some(connection_id);
            self.workspace_close_confirmation = None;
            return;
        }
        self.workspace_close_blocked = None;
        if query.read(cx).has_unsaved_workspace_changes(cx) {
            self.workspace_close_confirmation = Some(connection_id);
        } else {
            self.disconnect_workspace(connection_id);
        }
    }

    pub(super) fn confirm_close_workspace(&mut self, cx: &mut Context<Self>) {
        let Some(connection_id) = self.workspace_close_confirmation.take() else {
            return;
        };
        if self.close_blocker(&connection_id, cx).is_some() {
            self.workspace_close_blocked = Some(connection_id);
            return;
        }
        self.disconnect_workspace(connection_id);
    }

    /// Turns a refused close into a close that runs once the blocking work finishes.
    pub(super) fn close_workspace_when_done(&mut self) {
        if let Some(connection_id) = self.workspace_close_blocked.take() {
            self.workspace_close_when_done = Some(connection_id);
        }
    }

    pub(super) fn dismiss_close_notice(&mut self) {
        self.workspace_close_error = None;
        self.workspace_close_blocked = None;
        self.workspace_close_when_done = None;
    }

    /// Runs a deferred close once nothing blocks it; returns whether state changed.
    pub(super) fn close_deferred_workspace(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(connection_id) = self.workspace_close_when_done.clone() else {
            return false;
        };
        if self.pending_disconnect.is_some() || self.close_blocker(&connection_id, cx).is_some() {
            return false;
        }
        self.workspace_close_when_done = None;
        self.request_close_workspace(connection_id, cx);
        true
    }

    /// Disconnecting would abort work that is still changing the database.
    pub(super) fn close_blocker(&self, connection_id: &str, cx: &Context<Self>) -> Option<&'static str> {
        let workspace = self
            .workspaces
            .iter()
            .find(|workspace| workspace.connection.id == connection_id)?;
        if self.saved_tasks.read(cx).is_running_on(connection_id) {
            return Some("Wait for the saved task to finish before closing this connection.");
        }
        if workspace.backup.read(cx).is_busy() {
            return Some("Wait for the backup or restore to finish before closing this connection.");
        }
        if workspace.data.read(cx).is_busy() {
            return Some("Wait for the data write to finish before closing this connection.");
        }
        if self
            .workspaces
            .iter()
            .any(|other| other.data.read(cx).is_copying_into(connection_id))
        {
            return Some("Wait for the table copy into this connection to finish before closing it.");
        }
        if workspace.monitoring.read(cx).mutation_busy() {
            return Some("Wait for the monitoring action to finish before closing this connection.");
        }
        if workspace.server.read(cx).mutation_busy() {
            return Some("Wait for the server setting change to finish before closing this connection.");
        }
        if workspace.security.read(cx).mutation_busy() {
            return Some("Wait for the security change to finish before closing this connection.");
        }
        if workspace.objects.read(cx).is_busy() {
            return Some("Wait for the database object change to finish before closing this connection.");
        }
        if workspace.agent.read(cx).is_busy() {
            return Some("Stop the Agent run or answer its confirmation before closing this connection.");
        }
        workspace.query.read(cx).connection_close_blocker()
    }

    pub(super) fn cancel_close_workspace(&mut self) {
        self.workspace_close_confirmation = None;
    }

    fn disconnect_workspace(&mut self, connection_id: String) {
        let request_id = self.bridge.next_request_id();
        match self.bridge.send(UiCommand::Disconnect {
            request_id,
            connection_id: connection_id.clone(),
        }) {
            Ok(()) => {
                self.pending_disconnect = Some((request_id, connection_id));
                self.workspace_close_error = None;
            }
            Err(_) => {
                self.workspace_close_error = Some((
                    connection_id,
                    "Runtime command channel is closed; the connection remains open.".to_owned(),
                ));
            }
        }
    }

    pub(super) fn finish_disconnect(&mut self, request_id: RequestId, operation: &str) -> bool {
        let Some((pending_id, connection_id)) = self.pending_disconnect.take() else {
            return false;
        };
        if pending_id != request_id {
            self.pending_disconnect = Some((pending_id, connection_id));
            return false;
        }
        if operation != "connection.disconnected" {
            self.workspace_close_error = Some((connection_id, format!("Unexpected disconnect result: {operation}")));
            return true;
        }
        self.remove_workspace(&connection_id);
        self.workspace_close_error = None;
        true
    }

    pub(super) fn fail_disconnect(&mut self, request_id: RequestId, message: &str) -> bool {
        let Some((pending_id, connection_id)) = self.pending_disconnect.take() else {
            return false;
        };
        if pending_id != request_id {
            self.pending_disconnect = Some((pending_id, connection_id));
            return false;
        }
        self.workspace_close_error = Some((connection_id, format!("Could not close connection: {message}")));
        true
    }

    fn remove_workspace(&mut self, connection_id: &str) {
        let Some(index) = self
            .workspaces
            .iter()
            .position(|workspace| workspace.connection.id == connection_id)
        else {
            return;
        };
        let was_active = self.active_workspace_id.as_deref() == Some(connection_id);
        self.workspaces.remove(index);
        if self.workspace_close_blocked.as_deref() == Some(connection_id) {
            self.workspace_close_blocked = None;
        }
        if self.workspace_close_when_done.as_deref() == Some(connection_id) {
            self.workspace_close_when_done = None;
        }
        self.quick_open_cache.remove(connection_id);
        self.last_query_summaries.remove(connection_id);
        if was_active {
            self.active_workspace_id = self
                .workspaces
                .get(index.min(self.workspaces.len().saturating_sub(1)))
                .map(|workspace| workspace.connection.id.clone());
        }
    }
}
