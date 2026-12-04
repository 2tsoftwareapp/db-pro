use std::error::Error;
use std::time::Duration;

use db_pro_protocol::{RequestId, TaskBridge, UiCommand, UiConnectionDraft, UiConnectionSummary};
use db_pro_runtime::{DbProRuntime, resolve_data_dir, spawn_worker};
use db_pro_ui_adapter::{spawn_command_pump, spawn_event_pump};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::*;
use tokio::runtime::{Builder, Runtime};

mod command_palette;
mod connection_delete;
mod connection_editor_view;
mod connection_fields;
mod connection_list_view;
pub(crate) mod preferences;
mod query_view;
mod runtime_events;
mod workspace;
mod workspace_lifecycle;
mod workspace_section;
mod workspace_tabs_view;

use crate::agent::AgentPanel;
use crate::backup::BackupPanel;
use crate::connection_editor::ConnectionEditor;
use crate::db_objects::DbObjectsPanel;
use crate::files::FilesPanel;
use crate::monitoring::MonitoringPanel;
use crate::query_builder::QueryBuilderPanel;
use crate::query_workbench::QueryWorkbench;
use crate::security::SecurityPanel;
use crate::server_admin::ServerAdminPanel;
use crate::settings::SettingsPanel;
use connection_delete::ConnectionDelete;
use connection_fields::validate_connection_draft;
use workspace::ConnectionWorkspace;
use workspace_section::WorkspaceSection;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConnectionOperation {
    Test,
    Save,
}

struct PendingConnectionOperation {
    request_id: RequestId,
    operation: ConnectionOperation,
    tested_draft: Option<UiConnectionDraft>,
}

struct MigrationShell {
    bridge: TaskBridge,
    connections: Option<Vec<UiConnectionSummary>>,
    pending_list_request: Option<RequestId>,
    pending_editor_load_request: Option<RequestId>,
    loaded_editor_draft: Option<(String, UiConnectionDraft)>,
    pending_connection: Option<PendingConnectionOperation>,
    pending_connect: Option<(RequestId, UiConnectionSummary)>,
    connected_connection: Option<UiConnectionSummary>,
    workspaces: Vec<ConnectionWorkspace>,
    active_workspace_id: Option<String>,
    workspace_close_confirmation: Option<String>,
    pending_disconnect: Option<(RequestId, String)>,
    workspace_close_error: Option<(String, String)>,
    error: Option<String>,
    editor: Option<ConnectionEditor>,
    confirm_discard: bool,
    delete: ConnectionDelete,
    event_task: Option<Task<()>>,
    /// Sent once at startup, before any workspace exists.
    agent_provider: Option<db_pro_protocol::UiEvent>,
    settings_store: Option<preferences::SettingsStore>,
    /// Opened once, after the first connection list arrives.
    default_connection_id: Option<String>,
    palette: command_palette::Palette,
    _runtime: Runtime,
}

impl MigrationShell {
    fn new(bridge: TaskBridge, runtime: Runtime, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut shell = Self {
            bridge,
            connections: None,
            pending_list_request: None,
            pending_editor_load_request: None,
            loaded_editor_draft: None,
            pending_connection: None,
            pending_connect: None,
            connected_connection: None,
            workspaces: Vec::new(),
            active_workspace_id: None,
            workspace_close_confirmation: None,
            pending_disconnect: None,
            workspace_close_error: None,
            error: None,
            editor: None,
            confirm_discard: false,
            delete: ConnectionDelete::default(),
            event_task: None,
            agent_provider: None,
            settings_store: None,
            default_connection_id: None,
            palette: command_palette::Palette::default(),
            _runtime: runtime,
        };
        shell.reload_connections();
        if std::env::var_os("DB_PRO_GPUI_CAPTURE_CONNECTION_FORM").is_some() {
            shell.open_new_connection(window, cx);
        }
        shell.bind_palette_shortcut(cx);
        shell.event_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(40)).await;
                let updated = this.update(cx, |this, cx| {
                    let mut changed = false;
                    let events = this.bridge.drain_events(64).collect::<Vec<_>>();
                    for event in events {
                        changed |= this.handle_runtime_event(&event, cx);
                    }
                    if changed {
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        }));
        shell
    }

    fn reload_connections(&mut self) {
        let request_id = self.bridge.next_request_id();
        self.pending_list_request = Some(request_id);
        self.error = None;
        if self.bridge.send(UiCommand::ListConnections { request_id }).is_err() {
            self.pending_list_request = None;
            self.error = Some("Runtime command channel is closed".to_owned());
        }
    }

    fn open_new_connection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = UiConnectionDraft::default();
        self.pending_editor_load_request = None;
        self.loaded_editor_draft = None;
        if let Some(editor) = &mut self.editor {
            editor.reset(draft, None, window, cx);
        } else {
            self.editor = Some(ConnectionEditor::new(draft, None, window, cx));
        }
        self.pending_connection = None;
        self.confirm_discard = false;
        self.error = None;
        cx.notify();
    }

    fn open_edit_connection(&mut self, connection_id: String, cx: &mut Context<Self>) {
        if self.pending_editor_load_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        self.pending_editor_load_request = Some(request_id);
        self.error = None;
        if self
            .bridge
            .send(UiCommand::LoadConnectionDraft {
                request_id,
                connection_id,
            })
            .is_err()
        {
            self.pending_editor_load_request = None;
            self.error = Some("Runtime command channel is closed".to_owned());
        }
        cx.notify();
    }

    fn open_connection(&mut self, connection: UiConnectionSummary, cx: &mut Context<Self>) {
        if self.pending_connect.is_some() {
            return;
        }
        if self
            .workspaces
            .iter()
            .any(|workspace| workspace.connection.id == connection.id)
        {
            self.select_workspace(&connection.id);
            self.error = None;
            cx.notify();
            return;
        }
        let request_id = self.bridge.next_request_id();
        match self.bridge.send(UiCommand::Connect {
            request_id,
            connection_id: connection.id.clone(),
        }) {
            Ok(()) => {
                self.pending_connect = Some((request_id, connection));
                self.error = None;
            }
            Err(_) => self.error = Some("Runtime command channel is closed".to_owned()),
        }
        cx.notify();
    }

    fn request_close_editor(&mut self, cx: &mut Context<Self>) {
        if let Some(pending) = self.pending_connection.take() {
            if pending.operation == ConnectionOperation::Test {
                let _ = self.bridge.send(UiCommand::CancelTestConnection {
                    request_id: pending.request_id,
                });
            } else {
                self.pending_connection = Some(pending);
                return;
            }
        }
        if self.editor.as_ref().is_some_and(|editor| editor.is_dirty(cx)) {
            self.confirm_discard = true;
        } else {
            self.editor = None;
            self.confirm_discard = false;
        }
        cx.notify();
    }

    fn submit_connection(&mut self, operation: ConnectionOperation, cx: &mut Context<Self>) {
        if self.pending_connection.is_some() {
            return;
        }
        let Some(draft) = self.validated_connection_draft(cx) else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        let editing_id = self.editor.as_ref().and_then(|editor| editor.editing_id.clone());
        let command = connection_command(operation, request_id, draft.clone(), editing_id);
        match self.bridge.send(command) {
            Ok(()) => self.track_connection_request(request_id, operation, draft),
            Err(_) => self.set_connection_error("Runtime command channel is closed"),
        }
        cx.notify();
    }

    fn validated_connection_draft(&mut self, cx: &mut Context<Self>) -> Option<UiConnectionDraft> {
        let draft = self.editor.as_ref()?.draft(cx);
        if let Err(message) = validate_connection_draft(&draft) {
            self.set_connection_error(&message);
            cx.notify();
            return None;
        }
        Some(draft)
    }

    fn track_connection_request(
        &mut self,
        request_id: RequestId,
        operation: ConnectionOperation,
        draft: UiConnectionDraft,
    ) {
        if let Some(editor) = &mut self.editor {
            editor.error = None;
            if operation == ConnectionOperation::Test {
                editor.test_valid = false;
            }
        }
        self.pending_connection = Some(PendingConnectionOperation {
            request_id,
            operation,
            tested_draft: (operation == ConnectionOperation::Test).then_some(draft),
        });
    }

    fn set_connection_error(&mut self, message: &str) {
        if let Some(editor) = &mut self.editor {
            editor.error = Some(message.to_owned());
            editor.test_valid = false;
        }
    }
}

impl Render for MigrationShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.apply_pending_view_state(window, cx);
        let content = self.render_active_view(self.connection_status(), cx);
        // A workspace is a tool surface and uses the whole window; forms stay a readable column.
        let in_workspace = self.editor.is_none() && self.active_workspace().is_some();

        let palette = self.render_palette(cx);
        div()
            .relative()
            .flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .h_full()
                    .min_h(px(0.))
                    .when(in_workspace, |this| this.px_3().py_2().gap_2())
                    .when(!in_workspace, |this| {
                        this.max_w(px(1120.)).mx_auto().px_8().py_8().gap_6()
                    })
                    .child(content),
            )
            .children(palette)
    }
}

impl MigrationShell {
    fn apply_pending_view_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_handed_sql(window, cx);
        if let Some(connection) = self.connected_connection.take() {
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
            self.workspaces.push(ConnectionWorkspace {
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
                section: WorkspaceSection::Query,
            });
            self.select_workspace(&connection_id);
        }
        if let Some((connection_id, draft)) = self.loaded_editor_draft.take() {
            self.editor = Some(ConnectionEditor::new(draft, Some(connection_id), window, cx));
            self.confirm_discard = false;
        }
    }

    fn connection_status(&self) -> String {
        if self.pending_editor_load_request.is_some() {
            "Loading saved connection settings…".to_owned()
        } else if self.pending_list_request.is_some() {
            "Loading connections…".to_owned()
        } else if let Some(error) = &self.error {
            format!("Could not load connections: {error}")
        } else if let Some(connections) = &self.connections {
            if connections.is_empty() {
                "No saved connections".to_owned()
            } else if connections.len() == 1 {
                "1 saved connection".to_owned()
            } else {
                format!("{} saved connections", connections.len())
            }
        } else {
            "Starting runtime…".to_owned()
        }
    }

    fn render_active_view(&self, status: String, cx: &mut Context<Self>) -> AnyElement {
        if let Some(editor) = self.editor.clone() {
            self.render_connection_editor(editor, cx)
        } else if self.active_workspace().is_some() {
            self.render_query(cx)
        } else {
            self.render_connections(status, cx)
        }
    }
}

pub(crate) fn run() -> Result<(), Box<dyn Error>> {
    init_tracing();
    let runtime = Builder::new_multi_thread().enable_all().build()?;
    let db_runtime = runtime.block_on(DbProRuntime::new(resolve_data_dir()))?;
    match runtime.block_on(crate::legacy_diagram_layout::import(
        &db_runtime.schema_diagram_layout_api(),
    )) {
        Ok(0) => {}
        Ok(count) => tracing::info!(count, "imported legacy ER layout snapshots"),
        Err(error) => tracing::warn!(%error, "could not import legacy ER layouts"),
    }
    let settings_store = preferences::SettingsStore {
        repository: db_runtime.meta_store(),
        handle: runtime.handle().clone(),
    };
    let settings = runtime
        .block_on(settings_store.repository.load())
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "could not load settings; using defaults");
            Default::default()
        });
    let (runtime_tx, runtime_rx) = runtime.block_on(async { spawn_worker(db_runtime, 64) });
    let (bridge, command_rx, event_tx) = TaskBridge::with_channels();
    spawn_command_pump(command_rx, runtime_tx, runtime.handle().clone());
    spawn_event_pump(runtime_rx, event_tx, runtime.handle().clone());

    application().with_assets(assets::Assets).run(move |cx| {
        init(cx);
        preferences::apply_theme(&settings, cx);
        cx.set_global(preferences::AppSettings(settings.clone()));
        let (width, height) = window_size();
        if let Err(error) = open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(width), px(height)), cx)),
                ..WindowOptions::default()
            },
            cx,
            move |window, cx| {
                cx.new(|cx| {
                    let mut shell = MigrationShell::new(bridge, runtime, window, cx);
                    shell.default_connection_id = settings.default_connection_id.clone();
                    shell.settings_store = Some(settings_store);
                    shell
                })
            },
        ) {
            tracing::error!(%error, "failed to open DB Pro GPUI window");
            cx.quit();
        }
    });
    Ok(())
}

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "db_pro_runtime=info".to_owned()))
        .try_init();
}

fn window_size() -> (f32, f32) {
    std::env::var("DB_PRO_WINDOW_SIZE")
        .ok()
        .and_then(|raw| {
            let (width, height) = raw.split_once('x')?;
            let width = width.parse::<f32>().ok()?;
            let height = height.parse::<f32>().ok()?;
            (width.is_finite() && height.is_finite() && width >= 800.0 && height >= 560.0).then_some((width, height))
        })
        .unwrap_or((1000.0, 700.0))
}

fn connection_command(
    operation: ConnectionOperation,
    request_id: RequestId,
    draft: UiConnectionDraft,
    editing_id: Option<String>,
) -> UiCommand {
    match operation {
        ConnectionOperation::Test => UiCommand::TestConnection { request_id, draft },
        ConnectionOperation::Save => match editing_id {
            Some(connection_id) => UiCommand::UpdateConnection {
                request_id,
                connection_id,
                draft,
            },
            None => UiCommand::CreateConnection { request_id, draft },
        },
    }
}
