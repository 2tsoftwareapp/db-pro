use std::collections::{HashMap, HashSet};
use std::time::Duration;

use db_pro_protocol::{RequestId, TaskBridge, UiCommand, UiConnectionDraft, UiConnectionSummary};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use tokio::runtime::Runtime;

mod activity_rail;
mod activity_rail_model;
mod capture;
mod command_palette;
mod connection_delete;
mod connection_editor_view;
mod connection_fields;
mod connection_list_view;
mod connection_menu;
pub(crate) mod demo_db;
pub(crate) mod i18n;
mod idle_reaper;
mod islands_explorer;
mod islands_files;
mod islands_modals;
mod islands_shell;
mod islands_welcome_center;
pub(crate) mod keybindings;
mod meta_restore;
pub(crate) mod notifications;
pub(crate) mod preferences;
mod query_view;
mod runtime_events;
pub(crate) mod services_panel;
pub(crate) mod session_restore;
mod snippets;
mod stalled_worker;
mod startup;
mod startup_notices;
mod status_bar;
pub(crate) mod theme;
mod title_bar;
pub(crate) mod tokens;
mod workspace;
mod workspace_lifecycle;
pub(crate) mod workspace_section;
mod workspace_tabs_view;

use crate::connection_editor::{default_ssl_mode, ConnectionEditor};
use connection_delete::ConnectionDelete;
use connection_fields::validate_connection_draft;
use keybindings::WorkbenchIntent;
pub(crate) use startup::run;
use workspace::ConnectionWorkspace;

const SESSION_SNAPSHOT_TICKS: u32 = 25;

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum ConnectionOperation {
    Test,
    Apply,
    SaveAndClose,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PendingEditorOpen {
    NewConnection,
    FromClipboard,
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
    pending_editor_duplicate: bool,
    loaded_editor_draft: Option<(String, UiConnectionDraft)>,
    pending_connection: Option<PendingConnectionOperation>,
    pending_connect: Option<(RequestId, UiConnectionSummary)>,
    connected_connection: Option<UiConnectionSummary>,
    workspaces: Vec<ConnectionWorkspace>,
    active_workspace_id: Option<String>,
    workspace_close_confirmation: Option<String>,
    pending_disconnect: Option<(RequestId, String)>,
    /// Disconnects the idle reaper sent; their workspaces stay open.
    idle_disconnects: HashSet<RequestId>,
    idle_reaper_task: Option<Task<()>>,
    /// Last key, click, scroll or pointer move in the window.
    last_input: std::time::Instant,
    workspace_close_error: Option<(String, String)>,
    /// A close refused because work is still running; shown only while that work runs.
    workspace_close_blocked: Option<String>,
    /// Disconnect this workspace as soon as its blocking work finishes.
    workspace_close_when_done: Option<String>,
    error: Option<String>,
    editor: Option<ConnectionEditor>,
    confirm_discard: bool,
    delete: ConnectionDelete,
    event_task: Option<Task<()>>,
    /// The command the runtime worker is stuck on.
    stalled_operation: Option<String>,
    /// Sent once at startup, before any workspace exists.
    agent_provider: Option<db_pro_protocol::UiEvent>,
    settings_store: Option<preferences::SettingsStore>,
    hub_settings: Option<Entity<crate::settings::SettingsPanel>>,
    last_window_size: Option<(f32, f32)>,
    _appearance_sub: Subscription,
    /// Opened once, after the first connection list arrives.
    default_connection_id: Option<String>,
    palette: command_palette::Palette,
    quick_open_cache: HashMap<String, command_palette::QuickOpenConnectionCache>,
    session_sync: Option<session_restore::SessionSync>,
    /// Where editors keep remembered parameter values. `None` outside the running app.
    data_dir: Option<std::path::PathBuf>,
    pending_session_restore: Option<session_restore::WorkspaceSession>,
    restoring_session: Option<session_restore::WorkspaceSession>,
    pending_reconnect_ids: Vec<String>,
    saved_tasks: Entity<crate::saved_tasks::SavedTasks>,
    _saved_tasks_sub: Subscription,
    scheduler_task: Option<Task<()>>,
    feedback: notifications::FeedbackState,
    last_query_summaries: HashMap<String, String>,
    connection_filter: connection_list_view::ConnectionFilter,
    left_island_open: bool,
    right_island_open: bool,
    workspace_files_open: bool,
    connect_url: Entity<InputState>,
    connect_url_focused: bool,
    explorer_filter: Entity<InputState>,
    _explorer_filter_sub: Subscription,
    _connect_url_sub: Subscription,
    files_scratches_only: bool,
    attached_project_dir: Option<std::path::PathBuf>,
    pending_open_scratch: Option<(std::path::PathBuf, String)>,
    welcome_modal: Option<islands_modals::WelcomeModal>,
    pending_open_agent_after_connect: bool,
    pending_demo_create_request: Option<RequestId>,
    pending_demo_auto_connect: bool,
    pending_demo_seed_connection: Option<String>,
    pending_editor_open: Option<PendingEditorOpen>,
    pub(crate) services_open: bool,
    #[allow(dead_code)]
    pub(crate) services_log: Vec<services_panel::ServiceLogEntry>,
    capture: Option<capture::CaptureController>,
    _runtime: Runtime,
}

impl MigrationShell {
    fn new(bridge: TaskBridge, runtime: Runtime, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved_tasks = cx.new(|_| crate::saved_tasks::SavedTasks::new(bridge.sender()));
        let saved_tasks_sub = cx.observe(&saved_tasks, |this, _, cx| {
            this.reschedule_saved_tasks(cx);
        });
        let appearance_sub = cx.observe_window_appearance(window, |_, window, cx| {
            if std::env::var("DB_PRO_GPUI_THEME").is_err()
                && cx
                    .try_global::<preferences::AppSettings>()
                    .is_some_and(|s| s.0.theme.eq_ignore_ascii_case("system"))
            {
                preferences::apply_theme_preference("system", Some(window), cx);
            }
        });
        let connect_url = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Paste connection URL (postgres://, mysql://, sqlite://)\u{2026}")
        });
        let connect_url_sub = cx.subscribe_in(&connect_url, window, |this, _, event: &InputEvent, window, cx| {
            match event {
                InputEvent::PressEnter { .. } => this.submit_connect_url(window, cx),
                // Redraws the field's focus ring.
                InputEvent::Focus | InputEvent::Blur => {
                    this.connect_url_focused = matches!(event, InputEvent::Focus);
                    cx.notify();
                }
                _ => {}
            }
        });
        let explorer_filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter data sources..."));
        let explorer_filter_sub = cx.subscribe(&explorer_filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let mut shell = Self {
            saved_tasks,
            _saved_tasks_sub: saved_tasks_sub,
            _appearance_sub: appearance_sub,
            hub_settings: None,
            last_window_size: None,
            scheduler_task: None,
            bridge,
            connections: None,
            pending_list_request: None,
            pending_editor_load_request: None,
            pending_editor_duplicate: false,
            loaded_editor_draft: None,
            pending_connection: None,
            pending_connect: None,
            connected_connection: None,
            workspaces: Vec::new(),
            active_workspace_id: None,
            workspace_close_confirmation: None,
            pending_disconnect: None,
            idle_disconnects: HashSet::new(),
            idle_reaper_task: None,
            last_input: std::time::Instant::now(),
            workspace_close_error: None,
            workspace_close_blocked: None,
            workspace_close_when_done: None,
            error: None,
            editor: None,
            confirm_discard: false,
            delete: ConnectionDelete::default(),
            event_task: None,
            stalled_operation: None,
            agent_provider: None,
            settings_store: None,
            default_connection_id: None,
            palette: command_palette::Palette::default(),
            quick_open_cache: HashMap::new(),
            session_sync: None,
            data_dir: None,
            pending_session_restore: None,
            restoring_session: None,
            pending_reconnect_ids: Vec::new(),
            feedback: notifications::FeedbackState::default(),
            last_query_summaries: HashMap::new(),
            connection_filter: connection_list_view::ConnectionFilter::default(),
            left_island_open: true,
            right_island_open: false,
            workspace_files_open: false,
            connect_url,
            connect_url_focused: false,
            explorer_filter,
            _explorer_filter_sub: explorer_filter_sub,
            _connect_url_sub: connect_url_sub,
            files_scratches_only: false,
            attached_project_dir: None,
            pending_open_scratch: None,
            welcome_modal: None,
            pending_open_agent_after_connect: false,
            pending_demo_create_request: None,
            pending_demo_auto_connect: false,
            pending_demo_seed_connection: None,
            pending_editor_open: None,
            services_open: false,
            services_log: Vec::new(),
            capture: None,
            _runtime: runtime,
        };
        shell.ensure_connection_filter_input(window, cx);
        shell.reload_connections();
        if std::env::var_os("DB_PRO_GPUI_CAPTURE_CONNECTION_FORM").is_some() {
            shell.open_new_connection(window, cx);
        }
        shell.bind_palette_shortcut(cx);
        shell.reschedule_saved_tasks(cx);
        // Snapshotting serializes every tab's SQL, so it runs about once a second, not per tick.
        cx.on_app_quit(|this, cx| {
            this.record_session_snapshot(cx);
            if let Some(sync) = &mut this.session_sync {
                sync.flush_now();
            }
            async {}
        })
        .detach();
        let mut ticks = 0u32;
        shell.event_task = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(40)).await;
            ticks = ticks.wrapping_add(1);
            let Ok(capture_window) = this.update(cx, |this, cx| {
                let mut changed = false;
                let events = this.bridge.drain_events(64).collect::<Vec<_>>();
                for event in events {
                    changed |= this.handle_runtime_event(&event, cx);
                }
                changed |= this.close_deferred_workspace(cx);
                if ticks.is_multiple_of(SESSION_SNAPSHOT_TICKS) {
                    this.record_session_snapshot(cx);
                }
                this.flush_due_session();
                if changed {
                    cx.notify();
                }
                this.capture_window_handle()
            }) else {
                break;
            };
            if let Some(handle) = capture_window {
                let _ = handle.update(cx, |_, window, app| {
                    let _ = this.update(app, |shell, cx| {
                        shell.apply_pending_view_state(window, cx);
                    });
                });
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
        self.open_new_connection_with_driver(db_pro_protocol::UiDriver::Postgres, None, window, cx);
    }

    pub(super) fn open_new_connection_with_driver(
        &mut self,
        driver: db_pro_protocol::UiDriver,
        preset_name: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut draft = UiConnectionDraft {
            driver,
            ..UiConnectionDraft::default()
        };
        if let Some(name) = preset_name {
            draft.name = name.to_owned();
        }
        draft.port = match driver {
            db_pro_protocol::UiDriver::Postgres => "5432".to_owned(),
            db_pro_protocol::UiDriver::Mysql => "3306".to_owned(),
            db_pro_protocol::UiDriver::SqlServer => "1433".to_owned(),
            db_pro_protocol::UiDriver::Oracle => "1521".to_owned(),
            db_pro_protocol::UiDriver::Sqlite => String::new(),
            db_pro_protocol::UiDriver::MongoDb => "27017".to_owned(),
            db_pro_protocol::UiDriver::DuckDb => String::new(),
        };
        draft.ssl_mode = default_ssl_mode(driver);
        draft.create_if_missing = matches!(
            driver,
            db_pro_protocol::UiDriver::Sqlite | db_pro_protocol::UiDriver::DuckDb
        );
        self.pending_editor_load_request = None;
        self.pending_editor_duplicate = false;
        self.open_editor_with_draft(draft, window, cx);
    }

    pub(super) fn open_new_cloud_connection(
        &mut self,
        provider: db_pro_core::domain::cloud_presets::CloudProvider,
        driver: db_pro_protocol::UiDriver,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use db_pro_core::domain::cloud_presets::find_preset;
        use db_pro_core::domain::connection::DriverType;
        let core_driver = match driver {
            db_pro_protocol::UiDriver::Postgres => DriverType::Postgres,
            db_pro_protocol::UiDriver::Mysql => DriverType::Mysql,
            db_pro_protocol::UiDriver::SqlServer => DriverType::SqlServer,
            db_pro_protocol::UiDriver::Oracle => DriverType::Oracle,
            db_pro_protocol::UiDriver::Sqlite => DriverType::SQLite,
            db_pro_protocol::UiDriver::MongoDb => DriverType::MongoDb,
            db_pro_protocol::UiDriver::DuckDb => DriverType::DuckDb,
        };
        let mut draft = UiConnectionDraft {
            name: provider.label().to_owned(),
            driver,
            ssl_mode: db_pro_protocol::UiSslMode::Require,
            cloud_preset: provider.label().to_owned(),
            ..UiConnectionDraft::default()
        };
        if let Some(preset) = find_preset(provider, core_driver) {
            draft.host = preset.host_hint.to_owned();
            draft.port = preset.default_port.to_string();
            draft.cloud_guidance = format!("{} — {}", preset.ca_guidance, preset.notes);
        } else {
            draft.port = match driver {
                db_pro_protocol::UiDriver::Postgres => "5432".to_owned(),
                db_pro_protocol::UiDriver::Mysql => "3306".to_owned(),
                db_pro_protocol::UiDriver::SqlServer => "1433".to_owned(),
                _ => "5432".to_owned(),
            };
        }
        self.pending_editor_load_request = None;
        self.pending_editor_duplicate = false;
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

    pub(super) fn open_new_connection_from_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        if self.open_connection_from_url(&raw, window, cx) {
            self.feedback
                .notify_success("Imported from Clipboard", "Pre-filled connection from clipboard URL.");
        } else {
            self.open_new_connection(window, cx);
            self.feedback.notify_info(
                "No connection URL in clipboard",
                "Paste a postgres://, mysql://, or sqlite:// URL in Connection Editor.",
            );
        }
    }

    /// Opens the editor pre-filled from a connection URL; `false` when it cannot be parsed.
    pub(super) fn open_connection_from_url(&mut self, raw: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Ok(parsed) = crate::connection_editor::parse_connection_uri(raw) else {
            return false;
        };
        self.open_editor_with_draft(draft_from_uri(parsed), window, cx);
        true
    }

    /// Picks a SQLite file and opens the connection editor filled in for it.
    pub(super) fn open_local_database(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async {
                    rfd::FileDialog::new()
                        .add_filter("SQLite database", &["db", "sqlite", "sqlite3"])
                        .pick_file()
                })
                .await;
            if let Some(path) = picked {
                let _ = this.update_in(cx, |shell, window, cx| {
                    shell.open_editor_with_draft(draft_from_file(&path), window, cx);
                });
            }
        })
        .detach();
    }

    /// Creates a scratch SQL file and reveals it in the files panel.
    pub(super) fn new_welcome_scratch(&mut self, cx: &mut Context<Self>) {
        match demo_db::create_new_scratch_file() {
            Some(path) => {
                self.right_island_open = true;
                self.feedback
                    .notify_success("Scratch created", path.display().to_string());
            }
            None => self
                .feedback
                .notify_info("Scratch not created", "The scratches folder could not be written."),
        }
        cx.notify();
    }

    fn open_editor_with_draft(&mut self, draft: UiConnectionDraft, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_editor_load_request = None;
        self.pending_editor_duplicate = false;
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

    pub(super) fn attach_welcome_directory(&mut self, cx: &mut Context<Self>) {
        if let Some(ws) = self.active_workspace() {
            let files = ws.files.clone();
            self.right_island_open = true;
            files.update(cx, |panel, cx| panel.trigger_pick_folder(cx));
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async { rfd::FileDialog::new().pick_folder() })
                .await;
            if let Some(dir) = picked {
                let _ = this.update(cx, |shell, cx| {
                    shell
                        .feedback
                        .notify_success("Directory attached", dir.display().to_string());
                    shell.attached_project_dir = Some(dir);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn open_scratch_file_in_editor(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let path = demo_db::scratches_dir_path().join(name);
        let Ok(sql) = std::fs::read_to_string(&path) else {
            self.feedback
                .notify_error("Could not read scratch", path.display().to_string());
            return;
        };
        if let Some(ws) = self.active_workspace() {
            let query = ws.query.clone();
            query.update(cx, |q, cx| q.open_sql_file(&path, &sql, window, cx));
            self.show_section(workspace_section::WorkspaceSection::Query, cx);
            return;
        }
        self.pending_open_scratch = Some((path, sql));
        if let Some(first) = self.connections.as_ref().and_then(|list| list.first()).cloned() {
            self.open_connection(first, cx);
        } else {
            self.launch_demo_sqlite(cx);
        }
    }

    fn open_edit_connection(&mut self, connection_id: String, cx: &mut Context<Self>) {
        if self.pending_editor_load_request.is_some() {
            return;
        }
        self.pending_editor_duplicate = false;
        self.load_editor_draft_request(connection_id, cx);
    }

    fn open_duplicate_connection(&mut self, connection_id: String, cx: &mut Context<Self>) {
        if self.pending_editor_load_request.is_some() {
            return;
        }
        self.pending_editor_duplicate = true;
        self.load_editor_draft_request(connection_id, cx);
    }

    fn load_editor_draft_request(&mut self, connection_id: String, cx: &mut Context<Self>) {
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
            self.pending_editor_duplicate = false;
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
        let viewport = window.viewport_size();
        self.last_window_size = Some((viewport.width.as_f32(), viewport.height.as_f32()));
        self.apply_pending_view_state(window, cx);
        // The kit root resets the rem size every frame, so this only affects the welcome screen.
        if self.hub_settings.is_none() && self.active_workspace().is_none() {
            window.set_rem_size(tokens::welcome_rem_size());
        }
        let content = self.render_active_view(cx);
        let palette_colors = theme::islands_palette(cx.theme());

        let editor_modal = self
            .editor
            .clone()
            .map(|editor| self.render_connection_editor_modal(editor, cx));
        let palette = self.render_palette(cx);
        let welcome_modal = self.render_welcome_modal(cx);
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .min_h(px(0.))
            .p_0()
            .gap_0()
            .child(content);

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(palette_colors.shell_bg)
            .text_color(cx.theme().foreground)
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.last_input = std::time::Instant::now()))
            .capture_key_down(cx.listener(|this, _, _, _| this.last_input = std::time::Instant::now()))
            .on_mouse_move(cx.listener(|this, _, _, _| this.last_input = std::time::Instant::now()))
            .on_scroll(cx.listener(|this, _, _, _| this.last_input = std::time::Instant::now()))
            .child(self.render_title_bar(cx))
            .children(self.render_stalled_banner(cx))
            .child(body)
            .children(editor_modal)
            .children(welcome_modal)
            .children(palette)
    }
}

impl MigrationShell {
    fn apply_pending_view_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.announce_finished_tasks(window, cx);
        self.take_handed_sql(window, cx);
        if let Some(connection) = self.connected_connection.take() {
            let conn_id = connection.id.clone();
            self.add_workspace(connection, window, cx);
            self.maybe_seed_demo_workspace(&conn_id, window, cx);
            if let Some((path, sql)) = self.pending_open_scratch.take() {
                if let Some(ws) = self.active_workspace() {
                    let query = ws.query.clone();
                    query.update(cx, |q, cx| q.open_sql_file(&path, &sql, window, cx));
                }
            }
            if self.pending_open_agent_after_connect {
                self.pending_open_agent_after_connect = false;
                self.show_section(workspace_section::WorkspaceSection::Agent, cx);
            }
        }
        if let Some(pending_open) = self.pending_editor_open.take() {
            match pending_open {
                PendingEditorOpen::NewConnection => self.open_new_connection(window, cx),
                PendingEditorOpen::FromClipboard => self.open_new_connection_from_clipboard(window, cx),
            }
        }
        if let Some((connection_id, mut draft)) = self.loaded_editor_draft.take() {
            let duplicate = std::mem::take(&mut self.pending_editor_duplicate);
            let editing_id = if duplicate {
                draft.name = format!("{} (Copy)", draft.name.trim());
                None
            } else {
                Some(connection_id)
            };
            self.editor = Some(ConnectionEditor::new(draft, editing_id, window, cx));
            self.confirm_discard = false;
        }
        self.apply_restored_workspace_hints(window, cx);
        self.drain_workbench_intents(window, cx);
        self.drain_workbench_notifications(cx);
        let blocked = self.transaction_blocked_connections(cx);
        self.saved_tasks
            .update(cx, |tasks, _| tasks.set_blocked_connections(blocked));
        self.sync_quick_open_caches(cx);
        self.feedback.flush_toasts(window, cx);
        self.drive_capture(window, cx);
    }

    fn reschedule_saved_tasks(&mut self, cx: &mut Context<Self>) {
        let initial_delay = self.saved_tasks.read(cx).next_scheduler_delay(chrono::Utc::now());
        self.scheduler_task = Some(cx.spawn(async move |this, cx| {
            let mut delay = initial_delay;
            loop {
                cx.background_executor().timer(delay).await;
                let next_delay = this.update(cx, |shell, cx| shell.pump_due_saved_tasks(cx));
                match next_delay {
                    Ok(next) => delay = next,
                    Err(_) => break,
                }
            }
        }));
    }

    fn transaction_blocked_connections(&self, cx: &App) -> HashSet<String> {
        self.workspaces
            .iter()
            .filter(|ws| ws.query.read(cx).holds_transaction())
            .map(|ws| ws.connection.id.clone())
            .collect()
    }

    fn pump_due_saved_tasks(&mut self, cx: &mut Context<Self>) -> Duration {
        let now = chrono::Utc::now();
        let blocked_set = self.transaction_blocked_connections(cx);
        let blocked: Vec<String> = blocked_set.iter().cloned().collect();
        let started = self.saved_tasks.update(cx, |tasks, cx| {
            tasks.set_blocked_connections(blocked_set);
            tasks.run_due_tasks(now, &blocked, cx)
        });
        if started > 0 {
            cx.notify();
        }
        self.saved_tasks.read(cx).next_scheduler_delay(chrono::Utc::now())
    }

    fn apply_restored_workspace_hints(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for ws in &mut self.workspaces {
            let Some(hint) = ws.restored_workspace_hint.as_ref() else {
                continue;
            };
            let tabs = hint.tabs.clone();
            let done = ws
                .query
                .update(cx, |query, cx| query.try_apply_restored_schemas(&tabs, window, cx));
            if done {
                ws.restored_workspace_hint = None;
            }
        }
    }

    fn drain_workbench_intents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.workspaces.iter().map(|ws| ws.connection.id.clone()).collect();
        for conn_id in ids {
            let intents = self.take_workbench_intents(&conn_id);
            if intents.is_empty() {
                continue;
            }
            let Some(ws) = self.workspaces.iter().find(|ws| ws.connection.id == conn_id) else {
                continue;
            };
            let query = ws.query.clone();
            let files = ws.files.clone();
            for intent in intents {
                if let WorkbenchIntent::OpenWorkspaceFile(path) = intent {
                    files.update(cx, |panel, cx| panel.open_relative_path(&path, cx));
                } else {
                    query.update(cx, |workbench, cx| workbench.apply_workbench_intent(intent, window, cx));
                }
            }
        }
    }

    fn drain_workbench_notifications(&mut self, cx: &mut Context<Self>) {
        for ws in &self.workspaces {
            let notes = ws.query.update(cx, |query, _| query.take_notifications());
            for (level, title, detail) in notes {
                self.feedback.push_toast(level, title, detail);
            }
        }
    }

    fn sync_quick_open_caches(&mut self, cx: &App) {
        for ws in &self.workspaces {
            let cache = self.quick_open_cache.entry(ws.connection.id.clone()).or_default();
            cache.tabs = ws.query.read(cx).quick_open_tabs(cx);
            cache.workspace_files = ws.files.read(cx).workspace_file_paths();
        }
    }

    /// A run can finish while another section is on screen.
    fn announce_finished_tasks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let finished = self.saved_tasks.update(cx, |tasks, _| tasks.take_announcements());
        for (succeeded, message) in finished {
            if succeeded {
                self.feedback.notify_success("Saved task completed", message);
            } else {
                self.feedback.notify_error("Saved task failed", message);
            }
        }
        self.feedback.flush_toasts(window, cx);
    }

    pub(super) fn open_command_palette(&self, window: &Window, cx: &mut Context<Self>) {
        let handle = window.window_handle();
        let entity = cx.weak_entity();
        cx.defer(move |app| {
            let _ = handle.update(app, |_, window, app| {
                let _ = entity.update(app, |shell, cx| {
                    shell.open_palette_mode(
                        command_palette::PaletteMode::QuickOpen {
                            scope: command_palette::QuickOpenScope::All,
                        },
                        window,
                        cx,
                    );
                });
            });
        });
    }

    pub(super) fn open_hub_settings(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.settings_store.clone() else {
            return;
        };
        let panel = cx.new(|_| crate::settings::SettingsPanel::new_standalone(store.repository, store.handle));
        cx.subscribe(
            &panel,
            |shell, _, event: &crate::settings::SettingsEvent, cx| match event {
                crate::settings::SettingsEvent::Close => {
                    shell.hub_settings = None;
                    cx.notify();
                }
                crate::settings::SettingsEvent::ProfileImported => {
                    shell.reload_connections();
                    cx.notify();
                }
            },
        )
        .detach();
        panel.update(cx, |panel, cx| panel.ensure_loaded(cx));
        self.hub_settings = Some(panel);
        cx.notify();
    }

    fn render_active_view(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(settings) = &self.hub_settings {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .bg(cx.theme().background)
                .child(settings.clone())
                .into_any_element()
        } else if self.active_workspace().is_some() {
            self.render_query(cx)
        } else {
            self.render_islands_welcome(cx)
        }
    }
}

fn draft_from_uri(parsed: crate::connection_editor::ParsedUriFields) -> UiConnectionDraft {
    let driver = parsed.driver;
    let is_sqlite = driver == db_pro_protocol::UiDriver::Sqlite;
    UiConnectionDraft {
        name: if parsed.database.is_empty() {
            format!("Imported ({})", parsed.host)
        } else {
            parsed.database.clone()
        },
        driver,
        host: parsed.host,
        port: if parsed.port == "0" { String::new() } else { parsed.port },
        database: parsed.database,
        username: parsed.username,
        password: parsed.password.unwrap_or_default(),
        ssl_mode: parsed.ssl_mode.unwrap_or_else(|| default_ssl_mode(driver)),
        create_if_missing: is_sqlite,
        ..UiConnectionDraft::default()
    }
}

fn draft_from_file(path: &std::path::Path) -> UiConnectionDraft {
    UiConnectionDraft {
        name: path
            .file_stem()
            .map_or_else(|| "SQLite".to_owned(), |stem| stem.to_string_lossy().into_owned()),
        driver: db_pro_protocol::UiDriver::Sqlite,
        database: path.to_string_lossy().into_owned(),
        ssl_mode: db_pro_protocol::UiSslMode::Disable,
        ..UiConnectionDraft::default()
    }
}

fn connection_command(
    operation: ConnectionOperation,
    request_id: RequestId,
    draft: UiConnectionDraft,
    editing_id: Option<String>,
) -> UiCommand {
    match operation {
        ConnectionOperation::Test => UiCommand::TestConnection {
            request_id,
            connection_id: editing_id,
            draft,
        },
        ConnectionOperation::Apply | ConnectionOperation::SaveAndClose => match editing_id {
            Some(connection_id) => UiCommand::UpdateConnection {
                request_id,
                connection_id,
                draft,
            },
            None => UiCommand::CreateConnection { request_id, draft },
        },
    }
}

#[cfg(test)]
#[path = "tests/app_tests.rs"]
mod tests;
