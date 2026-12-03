use gpui_kit::Entity;

use crate::query_workbench::QueryWorkbench;

use super::MigrationShell;

pub(super) struct ConnectionWorkspace {
    pub(super) connection: db_pro_protocol::UiConnectionSummary,
    pub(super) query: Entity<QueryWorkbench>,
}

impl MigrationShell {
    pub(super) fn active_workspace(&self) -> Option<&ConnectionWorkspace> {
        let connection_id = self.active_workspace_id.as_deref()?;
        self.workspaces
            .iter()
            .find(|workspace| workspace.connection.id == connection_id)
    }

    pub(super) fn active_query(&self) -> Option<&Entity<QueryWorkbench>> {
        self.active_workspace().map(|workspace| &workspace.query)
    }

    pub(super) fn select_workspace(&mut self, connection_id: &str) {
        if self
            .workspaces
            .iter()
            .any(|workspace| workspace.connection.id == connection_id)
        {
            self.active_workspace_id = Some(connection_id.to_owned());
            self.workspace_close_confirmation = None;
        }
    }

    pub(super) fn show_connections(&mut self) {
        self.active_workspace_id = None;
        self.workspace_close_confirmation = None;
        self.error = None;
    }
}
