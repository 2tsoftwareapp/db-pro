use gpui_kit::Entity;

use crate::agent::AgentPanel;
use crate::backup::BackupPanel;
use crate::db_objects::DbObjectsPanel;
use crate::files::FilesPanel;
use crate::monitoring::MonitoringPanel;
use crate::query_builder::QueryBuilderPanel;
use crate::query_workbench::QueryWorkbench;
use crate::security::SecurityPanel;
use crate::server_admin::ServerAdminPanel;
use crate::settings::SettingsPanel;

use super::MigrationShell;
use super::workspace_section::WorkspaceSection;

pub(super) struct ConnectionWorkspace {
    pub(super) connection: db_pro_protocol::UiConnectionSummary,
    pub(super) query: Entity<QueryWorkbench>,
    pub(super) agent: Entity<AgentPanel>,
    pub(super) builder: Entity<QueryBuilderPanel>,
    pub(super) files: Entity<FilesPanel>,
    pub(super) settings: Option<Entity<SettingsPanel>>,
    pub(super) monitoring: Entity<MonitoringPanel>,
    pub(super) security: Entity<SecurityPanel>,
    pub(super) server: Entity<ServerAdminPanel>,
    pub(super) objects: Entity<DbObjectsPanel>,
    pub(super) backup: Entity<BackupPanel>,
    pub(super) section: WorkspaceSection,
}

impl MigrationShell {
    pub(super) fn active_workspace(&self) -> Option<&ConnectionWorkspace> {
        let connection_id = self.active_workspace_id.as_deref()?;
        self.workspaces
            .iter()
            .find(|workspace| workspace.connection.id == connection_id)
    }

    pub(super) fn select_workspace(&mut self, connection_id: &str) {
        if self
            .workspaces
            .iter()
            .any(|workspace| workspace.connection.id == connection_id)
        {
            self.active_workspace_id = Some(connection_id.to_owned());
            self.workspace_close_confirmation = None;
            self.delete.error = None;
        }
    }

    pub(super) fn show_connections(&mut self) {
        self.active_workspace_id = None;
        self.workspace_close_confirmation = None;
        self.error = None;
    }
}
