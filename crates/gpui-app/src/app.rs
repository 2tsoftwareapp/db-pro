use std::time::Duration;

use db_pro_protocol::{RequestId, TaskBridge, UiCommand, UiConnectionDraft, UiConnectionSummary};
use gpui_kit::component::{notification::Notification, ActiveTheme as _, WindowExt as _};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::*;
use tokio::runtime::Runtime;

mod command_palette;
mod connection_delete;
mod connection_editor_view;
mod connection_fields;
mod connection_list_view;
pub(crate) mod preferences;
mod query_view;
mod runtime_events;
mod snippets;
mod startup;
mod workspace;
mod workspace_lifecycle;
mod workspace_section;
mod workspace_tabs_view;

use crate::connection_editor::ConnectionEditor;
use connection_delete::ConnectionDelete;
use connection_fields::validate_connection_draft;
pub(crate) use startup::run;
use workspace::ConnectionWorkspace;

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
    saved_tasks: Entity<crate::saved_tasks::SavedTasks>,
    _runtime: Runtime,
}

impl MigrationShell {
    fn new(bridge: TaskBridge, runtime: Runtime, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved_tasks = cx.new(|_| crate::saved_tasks::SavedTasks::new(bridge.sender()));
        let mut shell = Self {
            saved_tasks,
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
        shell.event_task = Some(cx.spawn(async move |this, cx| loop {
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
        self.announce_finished_tasks(window, cx);
        self.take_handed_sql(window, cx);
        if let Some(connection) = self.connected_connection.take() {
            self.add_workspace(connection, window, cx);
        }
        if let Some((connection_id, draft)) = self.loaded_editor_draft.take() {
            self.editor = Some(ConnectionEditor::new(draft, Some(connection_id), window, cx));
            self.confirm_discard = false;
        }
    }

    /// A run can finish while another section is on screen.
    fn announce_finished_tasks(&self, window: &mut Window, cx: &mut Context<Self>) {
        let finished = self.saved_tasks.update(cx, |tasks, _| tasks.take_announcements());
        for (succeeded, message) in finished {
            let note = if succeeded {
                Notification::success(message)
            } else {
                Notification::error(message)
            };
            window.push_notification(note, cx);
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
