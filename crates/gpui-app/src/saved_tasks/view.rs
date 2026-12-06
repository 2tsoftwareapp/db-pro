//! Workspace view for managing, scheduling, and inspecting saved tasks and run history.

mod history;
mod task_card;

use chrono::Utc;
use db_pro_core::domain::saved_task::{SavedTask, SavedTaskKind, SavedTaskPayload, SavedTaskRun, SavedTaskRunStatus};
use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::{
    input::{InputEvent, InputState},
    label::Label,
    scroll::ScrollableElement as _,
    separator::Separator,
    ActiveTheme as _,
};
use gpui_kit::{
    div, px, AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, Styled as _, Subscription, Task, Window,
};
use uuid::Uuid;

use super::editor_view::{EditorSeed, TaskEditor};
use super::{plan, SavedTasks};
use crate::query_workbench::QueryWorkbench;

const MAX_HISTORY_ROWS: usize = 50;
const DEFAULT_SCHEDULE_MINUTES: u64 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum TaskScopeFilter {
    All,
    ActiveConnection,
    Orphaned,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum HistoryStatusFilter {
    All,
    Success,
    Failed,
}

struct ScopeCounts {
    total: usize,
    active: usize,
    orphaned: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirm {
    Run(Uuid),
    Delete(Uuid),
}

pub(crate) struct TasksPanel {
    tasks: Entity<SavedTasks>,
    pub(super) query: Entity<QueryWorkbench>,
    connection: UiConnectionSummary,
    scope_filter: TaskScopeFilter,
    pub(super) search_input: Option<(Entity<InputState>, Subscription)>,
    history_task_filter: Option<Uuid>,
    history_status_filter: HistoryStatusFilter,
    pub(super) editor: Option<TaskEditor>,
    confirm: Option<Confirm>,
    refusal: Option<String>,
    pending_backup_path: Option<String>,
    picker_task: Option<Task<()>>,
}

pub(super) fn filter_tasks<'a>(
    tasks: &'a [SavedTask],
    scope: TaskScopeFilter,
    active_connection_id: &str,
    is_orphaned: impl Fn(&SavedTask) -> bool,
) -> Vec<&'a SavedTask> {
    tasks
        .iter()
        .filter(|task| match scope {
            TaskScopeFilter::All => true,
            TaskScopeFilter::ActiveConnection => task.connection_id == active_connection_id,
            TaskScopeFilter::Orphaned => is_orphaned(task),
        })
        .collect()
}

pub(super) fn filter_runs(
    runs: &[SavedTaskRun],
    task_id: Option<Uuid>,
    status: HistoryStatusFilter,
) -> Vec<&SavedTaskRun> {
    runs.iter()
        .filter(|run| task_id.is_none_or(|id| run.task_id == id))
        .filter(|run| match status {
            HistoryStatusFilter::All => true,
            HistoryStatusFilter::Success => run.status == SavedTaskRunStatus::Success,
            HistoryStatusFilter::Failed => run.status == SavedTaskRunStatus::Failed,
        })
        .take(MAX_HISTORY_ROWS)
        .collect()
}

pub(super) fn connection_holds_transaction(
    target_connection_id: &str,
    active_connection_id: &str,
    active_holds_tx: bool,
    tasks: &SavedTasks,
) -> bool {
    (target_connection_id == active_connection_id && active_holds_tx)
        || tasks.is_connection_in_transaction(target_connection_id)
}

impl TasksPanel {
    pub(crate) fn new(
        tasks: Entity<SavedTasks>,
        query: Entity<QueryWorkbench>,
        connection: UiConnectionSummary,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&tasks, |_, _, cx| cx.notify()).detach();
        if !tasks.read(cx).connections_loaded() {
            tasks.update(cx, |store, _| store.request_connections());
        }
        Self {
            tasks,
            query,
            connection,
            scope_filter: TaskScopeFilter::All,
            search_input: None,
            history_task_filter: None,
            history_status_filter: HistoryStatusFilter::All,
            editor: None,
            confirm: None,
            refusal: None,
            pending_backup_path: None,
            picker_task: None,
        }
    }

    fn open_new_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_new_editor_with_kind(SavedTaskKind::Sql, window, cx);
    }

    pub(super) fn open_new_editor_with_kind(
        &mut self,
        kind: SavedTaskKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refusal = None;
        self.confirm = None;
        let initial_sql = self.query.read(cx).active_document(cx).1;
        let connections = self.tasks.read(cx).connections().to_vec();
        self.editor = Some(TaskEditor::open(
            EditorSeed {
                task: None,
                initial_kind: Some(kind),
                initial_sql,
                active_connection: &self.connection,
                connections: &connections,
            },
            window,
            cx,
        ));
        cx.notify();
    }

    fn open_edit_editor(&mut self, task_id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        self.refusal = None;
        self.confirm = None;
        let (task, connections) = {
            let store = self.tasks.read(cx);
            let task = store.store().tasks.iter().find(|t| t.id == task_id).cloned();
            (task, store.connections().to_vec())
        };
        let Some(task) = task else {
            return;
        };
        self.editor = Some(TaskEditor::open(
            EditorSeed {
                task: Some(&task),
                initial_kind: None,
                initial_sql: String::new(),
                active_connection: &self.connection,
                connections: &connections,
            },
            window,
            cx,
        ));
        cx.notify();
    }

    fn open_duplicate_editor(&mut self, task_id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        self.refusal = None;
        self.confirm = None;
        let (task, connections) = {
            let store = self.tasks.read(cx);
            let task = store.store().tasks.iter().find(|t| t.id == task_id).cloned();
            (task, store.connections().to_vec())
        };
        let Some(mut cloned) = task else {
            return;
        };
        cloned.id = Uuid::new_v4();
        cloned.name = format!("{} (Copy)", cloned.name.trim());
        cloned.schedule = None;
        self.editor = Some(TaskEditor::open(
            EditorSeed {
                task: Some(&cloned),
                initial_kind: None,
                initial_sql: String::new(),
                active_connection: &self.connection,
                connections: &connections,
            },
            window,
            cx,
        ));
        cx.notify();
    }

    fn ensure_search_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_input.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter tasks…"));
        let sub = cx.subscribe(&input, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.search_input = Some((input, sub));
    }

    pub(super) fn save_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else {
            return;
        };
        let task = match editor.build_task(cx) {
            Ok(task) => task,
            Err(error) => {
                if let Some(editor) = &mut self.editor {
                    editor.validation_error = Some(error);
                }
                cx.notify();
                return;
            }
        };
        let result = self.tasks.update(cx, |tasks, cx| tasks.upsert_task(task, cx));
        match result {
            Ok(()) => {
                self.editor = None;
                self.refusal = None;
            }
            Err(error) => {
                if let Some(editor) = &mut self.editor {
                    editor.validation_error = Some(error);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn pick_backup_path(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if editor.picker_pending {
            return;
        }
        editor.picker_pending = true;
        self.picker_task = Some(cx.spawn(async move |this, cx| {
            let file = rfd::AsyncFileDialog::new()
                .set_title("Choose backup output path")
                .set_file_name("backup.sql")
                .add_filter("Database backups", &["sql", "dump", "backup"])
                .save_file()
                .await;
            let selected = file.map(|f| f.path().to_string_lossy().into_owned());
            let _ = this.update(cx, |this, cx| {
                if let Some(editor) = &mut this.editor {
                    editor.picker_pending = false;
                }
                if let Some(path) = selected {
                    this.pending_backup_path = Some(path);
                }
                this.picker_task = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn run(&mut self, task_id: Uuid, confirmed: bool, cx: &mut Context<Self>) {
        self.refusal = None;
        let target = self.resolve_task_connection(task_id, cx);
        let Some((task, connection)) = target else {
            self.confirm = None;
            self.refusal = Some("Original connection no longer exists. Reassign or edit this task.".to_owned());
            cx.notify();
            return;
        };
        let holds_tx = connection_holds_transaction(
            &task.connection_id,
            &self.connection.id,
            self.query.read(cx).holds_transaction(),
            self.tasks.read(cx),
        );
        if holds_tx {
            self.confirm = None;
            self.refusal = Some(format!(
                "Connection '{}' has an open transaction in a query tab. Commit or roll it back first.",
                connection.name
            ));
            cx.notify();
            return;
        }
        let needs_confirmation = plan::warning(&task, &connection.driver).is_some();
        if needs_confirmation && !confirmed {
            self.confirm = Some(Confirm::Run(task_id));
        } else {
            self.confirm = None;
            self.tasks
                .update(cx, |tasks, cx| tasks.run_task(task_id, &connection, cx));
        }
        cx.notify();
    }

    fn toggle_schedule(&mut self, task: &SavedTask, window: &mut Window, cx: &mut Context<Self>) {
        self.refusal = None;
        let enabled = task.schedule.as_ref().is_some_and(|schedule| schedule.enabled);
        if enabled {
            if let Err(error) = self.tasks.update(cx, |tasks, cx| tasks.disable_schedule(task.id, cx)) {
                self.refusal = Some(error);
            }
            cx.notify();
            return;
        }
        let mins = task
            .schedule
            .as_ref()
            .map_or(DEFAULT_SCHEDULE_MINUTES, |s| (s.interval_secs / 60).max(1));
        if task.payload.is_destructive() && !task.schedule.as_ref().is_some_and(|s| s.allow_destructive) {
            self.open_edit_editor(task.id, window, cx);
            if let Some(editor) = &mut self.editor {
                editor.schedule_enabled = true;
                editor.validation_error =
                    Some("Confirm 'Allow running destructive SQL or maintenance on schedule' to enable.".to_owned());
            }
            cx.notify();
            return;
        }
        if let Err(error) = self
            .tasks
            .update(cx, |tasks, cx| tasks.enable_schedule(task.id, mins, cx))
        {
            self.refusal = Some(error);
        }
        cx.notify();
    }

    fn reassign_to_active(&mut self, task_id: Uuid, cx: &mut Context<Self>) {
        let target_id = self.connection.id.clone();
        if let Err(error) = self
            .tasks
            .update(cx, |tasks, cx| tasks.reassign_task(task_id, target_id, cx))
        {
            self.refusal = Some(error);
        } else {
            self.refusal = None;
        }
        cx.notify();
    }

    fn resolve_task_connection(&self, task_id: Uuid, cx: &Context<Self>) -> Option<(SavedTask, UiConnectionSummary)> {
        let store = self.tasks.read(cx);
        let task = store.store().tasks.iter().find(|t| t.id == task_id)?.clone();
        let connection = if task.connection_id == self.connection.id {
            self.connection.clone()
        } else {
            store.connection_summary(&task.connection_id)?.clone()
        };
        Some((task, connection))
    }

    fn render_active_editor(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.editor.as_ref().map(|editor| {
            let selected_conn = editor.selected_connection_id(cx);
            let store = self.tasks.read(cx);
            let orphaned = store.connections_loaded() && store.connection_summary(&selected_conn).is_none();
            editor.render(orphaned, cx)
        })
    }

    fn collect_render_snapshot(&self, cx: &Context<Self>) -> (Option<String>, Vec<SavedTask>, ScopeCounts) {
        let store = self.tasks.read(cx);
        let tasks = &store.store().tasks;
        let counts = ScopeCounts {
            total: tasks.len(),
            active: tasks.iter().filter(|t| t.connection_id == self.connection.id).count(),
            orphaned: tasks.iter().filter(|t| store.is_orphaned(t)).count(),
        };
        let query = self
            .search_input
            .as_ref()
            .map(|(input, _)| input.read(cx).value().trim().to_ascii_lowercase())
            .unwrap_or_default();
        let filtered = filter_tasks(tasks, self.scope_filter, &self.connection.id, |t| store.is_orphaned(t))
            .into_iter()
            .filter(|task| {
                query.is_empty()
                    || task.name.to_ascii_lowercase().contains(&query)
                    || payload_kind_label(&task.payload).contains(&query)
            })
            .cloned()
            .collect();
        (store.error().map(str::to_owned), filtered, counts)
    }
}

impl Render for TasksPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_search_input(window, cx);
        if let Some(path) = self.pending_backup_path.take() {
            if let Some(editor) = &self.editor {
                editor.set_backup_path(&path, window, cx);
            }
        }
        let now = Utc::now();
        let (store_error, all_tasks, counts) = self.collect_render_snapshot(cx);
        let editor_el = self.render_active_editor(cx);
        let list = self.render_task_list(&all_tasks, now, cx);
        let show_new_button = counts.total > 0 || self.editor.is_some();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .gap_3()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key.eq_ignore_ascii_case("escape") && this.editor.is_some() {
                    this.editor = None;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(self.render_header(show_new_button, cx))
            .children(
                self.refusal
                    .as_ref()
                    .map(|text| Label::new(text.clone()).text_color(cx.theme().warning)),
            )
            .children(store_error.map(|error| Label::new(error).text_color(cx.theme().danger)))
            .child(
                div().flex_1().min_h(px(0.)).overflow_y_scrollbar().child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .children(editor_el)
                        .child(self.render_scope_bar(counts, cx))
                        .child(list)
                        .child(Separator::horizontal())
                        .child(self.render_history_section(cx)),
                ),
            )
    }
}

fn payload_kind_label(payload: &SavedTaskPayload) -> &'static str {
    match payload {
        SavedTaskPayload::Sql { .. } => "sql",
        SavedTaskPayload::Export { .. } => "export",
        SavedTaskPayload::Backup { .. } => "backup",
        SavedTaskPayload::Maintenance { .. } => "maintenance",
    }
}
