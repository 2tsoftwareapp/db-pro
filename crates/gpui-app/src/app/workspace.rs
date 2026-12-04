use gpui_kit::{AppContext as _, Context, Entity, Window};

use crate::agent::AgentPanel;
use crate::backup::BackupPanel;
use crate::data_tools::DataToolsPanel;
use crate::db_objects::DbObjectsPanel;
use crate::files::FilesPanel;
use crate::monitoring::MonitoringPanel;
use crate::query_builder::QueryBuilderPanel;
use crate::query_workbench::QueryWorkbench;
use crate::saved_tasks::TasksPanel;
use crate::schema_compare::SchemaComparePanel;
use crate::security::SecurityPanel;
use crate::server_admin::ServerAdminPanel;
use crate::settings::SettingsPanel;

use super::workspace_section::WorkspaceSection;
use super::MigrationShell;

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
    pub(super) compare: Entity<SchemaComparePanel>,
    pub(super) data: Entity<DataToolsPanel>,
    pub(super) tasks: Entity<TasksPanel>,
    pub(super) section: WorkspaceSection,
}

impl MigrationShell {
    /// Builds one set of panels for a newly connected database and selects it.
    pub(super) fn add_workspace(
        &mut self,
        connection: db_pro_protocol::UiConnectionSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let connection_id = connection.id.clone();
        let query = cx.new(|cx| QueryWorkbench::new(self.bridge.sender(), connection.clone(), window, cx));
        let agent = cx.new(|_| AgentPanel::new(self.bridge.sender(), connection.clone()));
        agent.update(cx, |panel, _| panel.attach_query(query.clone()));
        if let Some(event) = &self.agent_provider {
            agent.update(cx, |panel, cx| panel.on_event(event, cx));
        }
        let files = cx.new(|_| FilesPanel::new());
        cx.observe(&files, |_, _, cx| cx.notify()).detach();
        let builder = cx.new(|_| QueryBuilderPanel::new(self.bridge.sender(), connection.clone()));
        let settings = self.settings_store.as_ref().map(|store| {
            cx.new(|_| SettingsPanel::new(connection.clone(), store.repository.clone(), store.handle.clone()))
        });
        let monitoring = cx.new(|_| MonitoringPanel::new(self.bridge.sender(), connection.clone()));
        let security = cx.new(|_| SecurityPanel::new(self.bridge.sender(), connection.clone()));
        let server = cx.new(|_| ServerAdminPanel::new(self.bridge.sender(), connection.clone()));
        let objects = cx.new(|_| DbObjectsPanel::new(self.bridge.sender(), connection.clone()));
        let backup = cx.new(|_| BackupPanel::new(self.bridge.sender(), connection.clone()));
        let compare = cx.new(|_| SchemaComparePanel::new(self.bridge.sender(), connection.clone()));
        let data = cx.new(|_| DataToolsPanel::new(self.bridge.sender(), connection.clone()));
        let tasks = cx.new(|cx| TasksPanel::new(self.saved_tasks.clone(), query.clone(), connection.clone(), cx));
        self.workspaces.push(ConnectionWorkspace {
            tasks,
            connection,
            query,
            builder,
            files,
            settings,
            agent,
            monitoring,
            security,
            server,
            objects,
            backup,
            compare,
            data,
            section: WorkspaceSection::Query,
        });
        self.select_workspace(&connection_id);
    }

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
