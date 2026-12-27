use gpui_kit::{AppContext as _, Context, Entity, Window};

use crate::agent::AgentPanel;
use crate::backup::BackupPanel;
use crate::data_tools::DataToolsPanel;
use crate::db_objects::DbObjectsPanel;
use crate::files::FilesPanel;
use crate::mongodb_workbench::MongoWorkbench;
use crate::monitoring::MonitoringPanel;
use crate::query_builder::QueryBuilderPanel;
use crate::query_workbench::{QueryWorkbench, WorkbenchEvent};
use crate::saved_tasks::TasksPanel;
use crate::schema_compare::SchemaComparePanel;
use crate::security::SecurityPanel;
use crate::server_admin::ServerAdminPanel;
use crate::settings::{SettingsEvent, SettingsPanel};
use crate::snapshot_compare::SnapshotComparePanel;
use crate::test_check::TestCheckPanel;

use super::keybindings::WorkbenchIntent;
use super::preferences::AppSettings;
use super::session_restore::{
    save_session_atomic, section_from_slug, section_to_slug, SavedConnectionWorkspace, WorkspaceSession,
};
use super::workspace_section::WorkspaceSection;
use super::{MigrationShell, PendingEditorOpen};

pub(super) struct ConnectionWorkspace {
    pub(super) connection: db_pro_protocol::UiConnectionSummary,
    pub(super) query: Entity<QueryWorkbench>,
    pub(super) mongodb: Option<Entity<MongoWorkbench>>,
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
    pub(super) snapshots: Entity<SnapshotComparePanel>,
    pub(super) data: Entity<DataToolsPanel>,
    pub(super) tasks: Entity<TasksPanel>,
    pub(super) test_check: Entity<TestCheckPanel>,
    pub(super) section: WorkspaceSection,
    pub(super) sidebar_collapsed: bool,
    pub(super) pending_workbench_intents: Vec<WorkbenchIntent>,
    #[allow(dead_code)] // Consumed by Wave 4B `QueryWorkbench` tab-title/schema/active-index restore.
    pub(super) restored_workspace_hint: Option<SavedConnectionWorkspace>,
    pub(super) idle: super::idle_reaper::IdleClock,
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
        let saved = self
            .restoring_session
            .as_ref()
            .and_then(|session| session.workspace_for(&connection_id))
            .cloned();
        let query = cx.new(|cx| QueryWorkbench::new(self.bridge.sender(), connection.clone(), window, cx));
        if let Some(data_dir) = &self.data_dir {
            query.update(cx, |query, _| query.set_parameter_memory(data_dir));
        }
        let mongodb = (connection.driver == "MongoDB")
            .then(|| cx.new(|cx| MongoWorkbench::new(self.bridge.sender(), connection.clone(), window, cx)));
        if let Some(saved_ws) = &saved {
            restore_query_workspace(&query, saved_ws, window, cx);
        }
        let agent = cx.new(|_| AgentPanel::new(self.bridge.sender(), connection.clone()));
        agent.update(cx, |panel, _| panel.attach_query(query.clone()));
        let agent_for_events = agent.clone();
        let conn_id_for_events = connection_id.clone();
        cx.subscribe(&query, move |shell, _, event: &WorkbenchEvent, cx| match event {
            WorkbenchEvent::AskAgent(prompt) => {
                agent_for_events.update(cx, |panel, cx| panel.queue_prompt(prompt.clone(), cx));
                shell.show_section(WorkspaceSection::Agent, cx);
            }
            WorkbenchEvent::SavePinnedTables { connection_id, tables } => {
                shell.save_pinned_tables(connection_id.clone(), tables.clone(), cx);
            }
            WorkbenchEvent::SaveTableFilters { connection_id, filter } => {
                shell.save_table_filters(connection_id.clone(), filter.clone(), cx);
            }
            WorkbenchEvent::SaveVirtualGroups { connection_id, config } => {
                shell.save_virtual_groups(connection_id.clone(), config.clone(), cx);
            }
            WorkbenchEvent::SaveSidebarPreferences(prefs) => {
                shell.save_sidebar_preferences(prefs.clone(), cx);
            }
            WorkbenchEvent::OpenConnectionProperties => {
                shell.open_edit_connection(conn_id_for_events.clone(), cx);
            }
            WorkbenchEvent::NewDataSource => {
                shell.pending_editor_open = Some(PendingEditorOpen::NewConnection);
                cx.notify();
            }
            WorkbenchEvent::NewDataSourceFromClipboard => {
                shell.pending_editor_open = Some(PendingEditorOpen::FromClipboard);
                cx.notify();
            }
            WorkbenchEvent::DisconnectWorkspace => {
                shell.request_close_workspace(conn_id_for_events.clone(), cx);
            }
            WorkbenchEvent::SwitchSection(section) => {
                shell.show_section(*section, cx);
            }
        })
        .detach();
        if let Some(event) = &self.agent_provider {
            agent.update(cx, |panel, cx| panel.on_event(event, cx));
        }
        let files = cx.new(|_| FilesPanel::new());
        cx.observe(&files, |_, _, cx| cx.notify()).detach();
        let builder = cx.new(|_| QueryBuilderPanel::new(self.bridge.sender(), connection.clone()));
        let settings = self.settings_store.as_ref().map(|store| {
            let panel =
                cx.new(|_| SettingsPanel::new(connection.clone(), store.repository.clone(), store.handle.clone()));
            let ws_conn_id = connection_id.clone();
            cx.subscribe(&panel, move |shell, _, event: &SettingsEvent, cx| match event {
                SettingsEvent::ProfileImported => {
                    shell.reload_connections();
                    cx.notify();
                }
                SettingsEvent::Close => {
                    if let Some(ws) = shell.workspaces.iter_mut().find(|ws| ws.connection.id == ws_conn_id) {
                        ws.section = WorkspaceSection::Query;
                        cx.notify();
                    }
                }
            })
            .detach();
            panel
        });
        let monitoring = cx.new(|_| MonitoringPanel::new(self.bridge.sender(), connection.clone()));
        let security = cx.new(|_| SecurityPanel::new(self.bridge.sender(), connection.clone()));
        let server = cx.new(|_| ServerAdminPanel::new(self.bridge.sender(), connection.clone()));
        let objects = cx.new(|_| DbObjectsPanel::new(self.bridge.sender(), connection.clone()));
        let backup = cx.new(|_| BackupPanel::new(self.bridge.sender(), connection.clone()));
        let compare = cx.new(|_| SchemaComparePanel::new(self.bridge.sender(), connection.clone()));
        let snapshots = cx.new(|_| SnapshotComparePanel::new());
        let data = cx.new(|_| DataToolsPanel::new(self.bridge.sender(), connection.clone()));
        let tasks = cx.new(|cx| TasksPanel::new(self.saved_tasks.clone(), query.clone(), connection.clone(), cx));
        let test_check = cx.new(|_| TestCheckPanel::new(self.bridge.sender(), connection.clone()));

        let section = saved
            .as_ref()
            .map_or(WorkspaceSection::Query, |ws| section_from_slug(&ws.active_section));
        let sidebar_collapsed = saved.as_ref().is_some_and(|ws| ws.sidebar_collapsed);

        self.workspaces.push(ConnectionWorkspace {
            idle: super::idle_reaper::IdleClock::starting(std::time::Instant::now()),
            tasks,
            test_check,
            connection,
            query,
            mongodb,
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
            snapshots,
            data,
            section,
            sidebar_collapsed,
            pending_workbench_intents: Vec::new(),
            restored_workspace_hint: saved,
        });
        self.select_workspace(&connection_id);
        self.advance_session_restore(cx);
    }

    pub(super) fn active_workspace(&self) -> Option<&ConnectionWorkspace> {
        let connection_id = self.active_workspace_id.as_deref()?;
        self.workspaces
            .iter()
            .find(|workspace| workspace.connection.id == connection_id)
    }

    pub(super) fn active_workspace_mut(&mut self) -> Option<&mut ConnectionWorkspace> {
        let connection_id = self.active_workspace_id.as_deref()?.to_owned();
        self.workspaces
            .iter_mut()
            .find(|workspace| workspace.connection.id == connection_id)
    }

    pub(super) fn queue_workbench_intent(&mut self, intent: WorkbenchIntent) {
        if let Some(workspace) = self.active_workspace_mut() {
            workspace.pending_workbench_intents.push(intent);
        }
    }

    #[allow(dead_code)] // Consumed by Wave 4B `QueryWorkbench` integration.
    pub(super) fn take_workbench_intents(&mut self, connection_id: &str) -> Vec<WorkbenchIntent> {
        let Some(workspace) = self
            .workspaces
            .iter_mut()
            .find(|workspace| workspace.connection.id == connection_id)
        else {
            return Vec::new();
        };
        std::mem::take(&mut workspace.pending_workbench_intents)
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

    pub(super) fn restore_or_open_default(
        &mut self,
        connections: &[db_pro_protocol::UiConnectionSummary],
        cx: &mut Context<Self>,
    ) {
        let restore_enabled = cx
            .try_global::<AppSettings>()
            .is_none_or(|settings| settings.0.restore_tabs_on_startup);
        if restore_enabled {
            if let Some(saved) = self.pending_session_restore.take() {
                let available: Vec<&str> = connections.iter().map(|c| c.id.as_str()).collect();
                if let Some(filtered) = saved.filter_available(&available) {
                    self.default_connection_id = None;
                    self.pending_reconnect_ids = filtered.open_connection_ids.clone();
                    self.restoring_session = Some(filtered);
                    self.pump_session_reconnect(connections, cx);
                    return;
                }
            }
        } else {
            self.pending_session_restore = None;
        }

        if let Some(id) = self.default_connection_id.take() {
            if let Some(connection) = connections.iter().find(|connection| connection.id == id) {
                self.open_connection(connection.clone(), cx);
            }
        }
    }

    pub(super) fn pump_session_reconnect(
        &mut self,
        connections: &[db_pro_protocol::UiConnectionSummary],
        cx: &mut Context<Self>,
    ) {
        if self.pending_connect.is_some() {
            return;
        }
        while !self.pending_reconnect_ids.is_empty() {
            let next_id = self.pending_reconnect_ids.remove(0);
            if self.workspaces.iter().any(|ws| ws.connection.id == next_id) {
                continue;
            }
            if let Some(connection) = connections.iter().find(|c| c.id == next_id).cloned() {
                self.open_connection(connection, cx);
                if self.pending_connect.is_some() {
                    return;
                }
            }
        }
        self.finalize_session_restore();
    }

    fn advance_session_restore(&mut self, cx: &mut Context<Self>) {
        if self.restoring_session.is_none() {
            return;
        }
        let connections = self.connections.clone().unwrap_or_default();
        self.pump_session_reconnect(&connections, cx);
    }

    fn finalize_session_restore(&mut self) {
        if let Some(active_id) = finalize_session_restore_state(&mut self.restoring_session) {
            self.select_workspace(&active_id);
        }
    }

    pub(super) fn record_session_snapshot(&mut self, cx: &Context<Self>) {
        if !can_record_session_snapshot(
            self.pending_session_restore.as_ref(),
            self.restoring_session.as_ref(),
            &self.pending_reconnect_ids,
        ) {
            return;
        }
        let Some(sync) = &mut self.session_sync else {
            return;
        };
        let open_ids: Vec<String> = self.workspaces.iter().map(|ws| ws.connection.id.clone()).collect();
        let workspaces: Vec<SavedConnectionWorkspace> = self
            .workspaces
            .iter()
            .map(|ws| {
                let query = ws.query.read(cx);
                let (active_tab_index, tabs) = query.tab_snapshots(cx);
                SavedConnectionWorkspace {
                    connection_id: ws.connection.id.clone(),
                    active_section: section_to_slug(ws.section).to_owned(),
                    active_tab_index,
                    tabs,
                    sidebar_collapsed: query.is_sidebar_collapsed(),
                    sidebar_width: Some(query.sidebar_width()),
                }
            })
            .collect();
        sync.observe(
            WorkspaceSession::new(open_ids, self.active_workspace_id.clone(), workspaces)
                .with_window_size(self.last_window_size),
        );
    }

    pub(super) fn toggle_active_sidebar(&mut self, cx: &mut Context<Self>) {
        if let Some(ws) = self.active_workspace_mut() {
            let query = ws.query.clone();
            let collapsed = query.update(cx, |query, cx| {
                query.toggle_sidebar(cx);
                query.is_sidebar_collapsed()
            });
            ws.sidebar_collapsed = collapsed;
            self.record_session_snapshot(cx);
            cx.notify();
        }
    }

    pub(super) fn flush_due_session(&mut self) {
        let Some((path, session)) = self.session_sync.as_mut().and_then(|sync| sync.take_due()) else {
            return;
        };
        self._runtime.handle().spawn_blocking(move || {
            if let Err(error) = save_session_atomic(&path, &session) {
                tracing::warn!(%error, "could not persist workspace session");
            }
        });
    }
}

fn restore_query_workspace(
    query: &Entity<QueryWorkbench>,
    saved_ws: &SavedConnectionWorkspace,
    window: &mut Window,
    cx: &mut Context<MigrationShell>,
) {
    query.update(cx, |workbench, cx| {
        workbench.restore_session_tabs(saved_ws.active_tab_index, &saved_ws.tabs, window, cx);
        workbench.set_sidebar_state(saved_ws.sidebar_collapsed, saved_ws.sidebar_width, window, cx);
    });
}

pub(super) fn should_pump_reconnect_on_failure(restoring_session: Option<&WorkspaceSession>) -> bool {
    restoring_session.is_some()
}

pub(super) fn finalize_session_restore_state(restoring_session: &mut Option<WorkspaceSession>) -> Option<String> {
    restoring_session
        .take()
        .and_then(|restored| restored.active_connection_id)
}

pub(super) fn can_record_session_snapshot(
    pending_session_restore: Option<&WorkspaceSession>,
    restoring_session: Option<&WorkspaceSession>,
    pending_reconnect_ids: &[String],
) -> bool {
    pending_session_restore.is_none() && restoring_session.is_none() && pending_reconnect_ids.is_empty()
}
