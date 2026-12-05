//! Workspace view for managing, scheduling, and inspecting saved tasks and run history.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use db_pro_core::domain::saved_task::{
    SavedTask, SavedTaskPayload, SavedTaskRun, SavedTaskRunStatus, SavedTaskRunTrigger,
};
use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    label::Label,
    scroll::ScrollableElement as _,
    separator::Separator,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _,
};
use gpui_kit::{
    div, px, AnyElement, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Task, Window,
};
use uuid::Uuid;

use super::editor_view::{EditorSeed, TaskEditor};
use super::{plan, scheduler, SavedTasks};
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
        self.refusal = None;
        self.confirm = None;
        let initial_sql = self.query.read(cx).active_document(cx).1;
        let connections = self.tasks.read(cx).connections().to_vec();
        self.editor = Some(TaskEditor::open(
            EditorSeed {
                task: None,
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
                initial_sql: String::new(),
                active_connection: &self.connection,
                connections: &connections,
            },
            window,
            cx,
        ));
        cx.notify();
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

    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(div().text_size(px(16.)).child(Label::new("Saved tasks")))
                    .child(
                        div().text_size(px(12.)).child(
                            Label::new(
                                "Schedules run automatically while DB Pro is open. Secrets stay on connections.",
                            )
                            .text_color(muted),
                        ),
                    ),
            )
            .child(
                Button::new("tasks-new-task")
                    .primary()
                    .icon(IconName::Plus)
                    .label("New task")
                    .on_click(cx.listener(|this, _, window, cx| this.open_new_editor(window, cx))),
            )
            .into_any_element()
    }

    fn render_scope_bar(&self, counts: ScopeCounts, cx: &mut Context<Self>) -> AnyElement {
        const SCOPES: [TaskScopeFilter; 3] = [
            TaskScopeFilter::All,
            TaskScopeFilter::ActiveConnection,
            TaskScopeFilter::Orphaned,
        ];
        let selected = SCOPES.iter().position(|scope| *scope == self.scope_filter).unwrap_or(0);
        let labels = [
            format!("All ({})", counts.total),
            format!("Active connection ({})", counts.active),
            format!("Orphaned ({})", counts.orphaned),
        ];
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                TabBar::new("tasks-scope-filter")
                    .segmented()
                    .selected_index(selected)
                    .children(labels.into_iter().map(|label| Tab::new().label(label)))
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        if let Some(scope) = SCOPES.get(*index) {
                            this.scope_filter = *scope;
                            cx.notify();
                        }
                    })),
            )
            .into_any_element()
    }

    fn render_task_card(&self, task: &SavedTask, now: DateTime<Utc>, cx: &mut Context<Self>) -> AnyElement {
        let (running, orphaned, conn) = {
            let store = self.tasks.read(cx);
            let running = store.is_running(task.id);
            let orphaned = store.is_orphaned(task);
            let conn = if task.connection_id == self.connection.id {
                Some(self.connection.clone())
            } else {
                store.connection_summary(&task.connection_id).cloned()
            };
            (running, orphaned, conn)
        };
        let blocker = match &conn {
            Some(c) => plan::plan(task, c).err(),
            None => Some("Original connection no longer exists. Reassign or delete this task.".to_owned()),
        };

        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p_3()
            .rounded(px(8.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().colors.list)
            .child(self.render_card_top_row(task, conn.as_ref(), orphaned, running, blocker.is_some(), now, cx))
            .child(self.render_card_details(task, blocker.as_deref(), cx));

        if let Some(confirm) = self.render_card_confirmation(task, conn.as_ref(), cx) {
            card = card.child(confirm);
        }
        card.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_card_top_row(
        &self,
        task: &SavedTask,
        conn: Option<&UiConnectionSummary>,
        orphaned: bool,
        running: bool,
        blocked: bool,
        now: DateTime<Utc>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let badges = render_task_badges(task, conn, orphaned, now);
        let actions = self.render_card_actions(task, orphaned, running, blocked, cx);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .min_w(px(0.))
                    .child(div().text_size(px(14.)).child(Label::new(task.name.clone())))
                    .children(badges),
            )
            .child(actions)
            .into_any_element()
    }

    fn render_card_actions(
        &self,
        task: &SavedTask,
        orphaned: bool,
        running: bool,
        blocked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = task.id;
        let scheduled = task.schedule.as_ref().is_some_and(|s| s.enabled);
        let task_clone = task.clone();
        let active_name = self.connection.name.clone();
        let mut row = div().flex().flex_wrap().items_center().gap_1();

        if orphaned {
            row = row.child(
                Button::new(format!("task-reassign-{id}"))
                    .primary()
                    .small()
                    .label(format!("Move to {active_name}"))
                    .disabled(running)
                    .on_click(cx.listener(move |this, _, _, cx| this.reassign_to_active(id, cx))),
            );
        }
        row.child(
            Button::new(format!("task-run-{id}"))
                .secondary()
                .small()
                .icon(IconName::Play)
                .label(if running { "Running…" } else { "Run" })
                .disabled(running || blocked || orphaned)
                .on_click(cx.listener(move |this, _, _, cx| this.run(id, false, cx))),
        )
        .child(
            Button::new(format!("task-sched-{id}"))
                .secondary()
                .small()
                .icon(if scheduled { IconName::Pause } else { IconName::Calendar })
                .label(if scheduled { "Pause" } else { "Schedule" })
                .disabled(running || orphaned)
                .on_click(cx.listener(move |this, _, window, cx| this.toggle_schedule(&task_clone, window, cx))),
        )
        .child(
            Button::new(format!("task-edit-{id}"))
                .ghost()
                .small()
                .label("Edit")
                .disabled(running)
                .on_click(cx.listener(move |this, _, window, cx| this.open_edit_editor(id, window, cx))),
        )
        .child(
            Button::new(format!("task-hist-{id}"))
                .ghost()
                .small()
                .label("History")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.history_task_filter = Some(id);
                    cx.notify();
                })),
        )
        .child(
            Button::new(format!("task-del-{id}"))
                .ghost()
                .small()
                .icon(IconName::Delete)
                .disabled(running)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.confirm = Some(Confirm::Delete(id));
                    cx.notify();
                })),
        )
        .into_any_element()
    }

    fn render_card_details(&self, task: &SavedTask, blocker: Option<&str>, cx: &Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let mut col = div().flex().flex_col().gap_1().min_w(px(0.));
        if !task.description.trim().is_empty() {
            col = col.child(div().text_size(px(12.)).child(Label::new(task.description.clone())));
        }
        col = col.child(
            div()
                .truncate()
                .text_size(px(12.))
                .child(Label::new(payload_summary(&task.payload)).text_color(muted)),
        );
        if let Some(run) = &task.last_run {
            col = col.child(render_last_run_line(run, cx));
        }
        if let Some(reason) = blocker {
            col = col.child(
                div()
                    .text_size(px(12.))
                    .child(Label::new(reason.to_owned()).text_color(cx.theme().warning)),
            );
        }
        col.into_any_element()
    }

    fn render_card_confirmation(
        &self,
        task: &SavedTask,
        conn: Option<&UiConnectionSummary>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = task.id;
        match self.confirm? {
            Confirm::Run(target) if target == id => {
                let msg = conn
                    .and_then(|c| plan::warning(task, &c.driver))
                    .unwrap_or("Run this task?");
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .pt_1()
                        .child(Label::new(msg).text_color(cx.theme().warning))
                        .child(
                            Button::new(format!("task-run-confirm-{id}"))
                                .danger()
                                .small()
                                .label("Run anyway")
                                .on_click(cx.listener(move |this, _, _, cx| this.run(id, true, cx))),
                        )
                        .child(self.cancel_confirm_button(id, cx))
                        .into_any_element(),
                )
            }
            Confirm::Delete(target) if target == id => Some(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pt_1()
                    .child(Label::new("Delete task and its run history?").text_color(cx.theme().danger))
                    .child(
                        Button::new(format!("task-del-confirm-{id}"))
                            .danger()
                            .small()
                            .label("Delete")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.confirm = None;
                                if this.history_task_filter == Some(id) {
                                    this.history_task_filter = None;
                                }
                                this.tasks.update(cx, |tasks, cx| tasks.delete(id, cx));
                            })),
                    )
                    .child(self.cancel_confirm_button(id, cx))
                    .into_any_element(),
            ),
            _ => None,
        }
    }

    fn cancel_confirm_button(&self, id: Uuid, cx: &mut Context<Self>) -> Button {
        Button::new(format!("task-cancel-{id}"))
            .secondary()
            .small()
            .label("Cancel")
            .on_click(cx.listener(|this, _, _, cx| {
                this.confirm = None;
                cx.notify();
            }))
    }

    fn render_empty_tasks(&self, cx: &mut Context<Self>) -> AnyElement {
        let (title, desc) = match self.scope_filter {
            TaskScopeFilter::All => (
                "No saved tasks yet",
                "Create a SQL, export, backup, or maintenance task to run on demand or on an in-app schedule.",
            ),
            TaskScopeFilter::ActiveConnection => (
                "No tasks for this connection",
                "Create a new task for this connection or switch the filter to All.",
            ),
            TaskScopeFilter::Orphaned => ("No orphaned tasks", "All saved tasks point to active connections."),
        };
        let mut empty = Empty::new().min_h(px(150.)).header(
            EmptyHeader::new()
                .media(
                    EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                        Icon::new(IconName::Inbox)
                            .size(px(20.))
                            .text_color(cx.theme().muted_foreground),
                    ),
                )
                .title(EmptyTitle::new().child(Label::new(title)))
                .description(EmptyDescription::new().child(Label::new(desc))),
        );
        if self.scope_filter != TaskScopeFilter::Orphaned {
            empty = empty.child(
                Button::new("empty-create-task")
                    .primary()
                    .icon(IconName::Plus)
                    .label("New task")
                    .on_click(cx.listener(|this, _, window, cx| this.open_new_editor(window, cx))),
            );
        }
        empty.into_any_element()
    }

    fn render_history_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let (names, runs) = {
            let store = self.tasks.read(cx).store();
            let names: HashMap<Uuid, String> = store.tasks.iter().map(|t| (t.id, t.name.clone())).collect();
            let runs = filter_runs(&store.runs, self.history_task_filter, self.history_status_filter)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>();
            (names, runs)
        };
        let header = self.render_history_header(&names, cx);

        let mut list = div().flex().flex_col().gap_1();
        if runs.is_empty() {
            list = list.child(
                div()
                    .py_3()
                    .child(Label::new("No matching task runs recorded yet.").text_color(cx.theme().muted_foreground)),
            );
        } else {
            for run in &runs {
                let task_name = names.get(&run.task_id).map_or("Removed task", String::as_str);
                list = list.child(render_run_row(run, task_name, cx));
            }
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(header)
            .child(list)
            .into_any_element()
    }

    fn render_history_header(&self, names: &HashMap<Uuid, String>, cx: &mut Context<Self>) -> AnyElement {
        let mut left = div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().text_size(px(14.)).child(Label::new("Run history")));
        if let Some(task_id) = self.history_task_filter {
            let task_name = names.get(&task_id).map_or("Task", String::as_str);
            left = left
                .child(Tag::info().outline().small().child(format!("Task: {task_name}")))
                .child(
                    Button::new("history-clear-task-filter")
                        .ghost()
                        .small()
                        .label("Show all tasks")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.history_task_filter = None;
                            cx.notify();
                        })),
                );
        }
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(left)
            .child(self.render_history_status_tabs(cx))
            .into_any_element()
    }

    fn render_history_status_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        const STATUSES: [HistoryStatusFilter; 3] = [
            HistoryStatusFilter::All,
            HistoryStatusFilter::Success,
            HistoryStatusFilter::Failed,
        ];
        let selected = STATUSES
            .iter()
            .position(|status| *status == self.history_status_filter)
            .unwrap_or(0);
        TabBar::new("history-status-filter")
            .segmented()
            .selected_index(selected)
            .children([
                Tab::new().label("All"),
                Tab::new().label("Succeeded"),
                Tab::new().label("Failed"),
            ])
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let Some(status) = STATUSES.get(*index) {
                    this.history_status_filter = *status;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn render_task_list(&self, tasks: &[SavedTask], now: DateTime<Utc>, cx: &mut Context<Self>) -> AnyElement {
        let mut list = div().flex().flex_col().gap_2();
        if tasks.is_empty() {
            list = list.child(self.render_empty_tasks(cx));
        } else {
            for task in tasks {
                list = list.child(self.render_task_card(task, now, cx));
            }
        }
        list.into_any_element()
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
        let filtered = filter_tasks(tasks, self.scope_filter, &self.connection.id, |t| store.is_orphaned(t))
            .into_iter()
            .cloned()
            .collect();
        (store.error().map(str::to_owned), filtered, counts)
    }
}

impl Render for TasksPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(path) = self.pending_backup_path.take() {
            if let Some(editor) = &self.editor {
                editor.set_backup_path(&path, window, cx);
            }
        }
        let now = Utc::now();
        let (store_error, all_tasks, counts) = self.collect_render_snapshot(cx);
        let editor_el = self.render_active_editor(cx);
        let list = self.render_task_list(&all_tasks, now, cx);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .gap_3()
            .child(self.render_header(cx))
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

fn render_task_badges(
    task: &SavedTask,
    conn: Option<&UiConnectionSummary>,
    orphaned: bool,
    now: DateTime<Utc>,
) -> Vec<AnyElement> {
    let mut badges = vec![Tag::secondary().small().child(task.kind().label()).into_any_element()];
    if orphaned {
        badges.push(
            Tag::warning()
                .outline()
                .small()
                .child(format!("Orphaned · {}", task.connection_id))
                .into_any_element(),
        );
    } else if let Some(c) = conn {
        badges.push(
            Tag::secondary()
                .outline()
                .small()
                .child(format!("{} · {}", c.name, c.driver))
                .into_any_element(),
        );
    }
    if let Some(schedule) = &task.schedule {
        let label = scheduler::format_schedule_pill(schedule, now);
        let tag = if schedule.enabled {
            Tag::info().outline().small().child(label)
        } else {
            Tag::secondary().outline().small().child(label)
        };
        badges.push(tag.into_any_element());
    }
    badges
}

fn payload_summary(payload: &SavedTaskPayload) -> String {
    match payload {
        SavedTaskPayload::Sql { sql } => sql.split_whitespace().collect::<Vec<_>>().join(" "),
        SavedTaskPayload::Export { table, format } => {
            format!("Export {} as {}", table.as_deref().unwrap_or("(no table)"), format)
        }
        SavedTaskPayload::Backup {
            output_path,
            custom_format,
        } => {
            if *custom_format {
                format!("Back up (pg_dump -Fc) to {output_path}")
            } else {
                format!("Back up to {output_path}")
            }
        }
        SavedTaskPayload::Maintenance { operation, target } => {
            format!("{operation} {}", target.as_deref().unwrap_or("(whole database)"))
        }
    }
}

fn render_last_run_line(run: &SavedTaskRun, cx: &Context<TasksPanel>) -> AnyElement {
    let (word, color) = match run.status {
        SavedTaskRunStatus::Success => ("Last succeeded", cx.theme().muted_foreground),
        SavedTaskRunStatus::Failed => ("Last failed", cx.theme().danger),
        SavedTaskRunStatus::Cancelled => ("Last cancelled", cx.theme().muted_foreground),
    };
    let line = format!(
        "{word} {} · {} ms · {}",
        run.finished_at
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M:%S"),
        run.duration_ms,
        run.message
    );
    div()
        .text_size(px(12.))
        .child(Label::new(line).text_color(color))
        .into_any_element()
}

fn run_status_tag(status: SavedTaskRunStatus) -> AnyElement {
    match status {
        SavedTaskRunStatus::Success => Tag::success().outline().small().child("Success"),
        SavedTaskRunStatus::Failed => Tag::danger().outline().small().child("Failed"),
        SavedTaskRunStatus::Cancelled => Tag::secondary().outline().small().child("Cancelled"),
    }
    .into_any_element()
}

fn run_trigger_tag(trigger: SavedTaskRunTrigger) -> AnyElement {
    match trigger {
        SavedTaskRunTrigger::Manual => Tag::secondary().outline().small().child("Manual"),
        SavedTaskRunTrigger::Scheduled => Tag::info().outline().small().child("Scheduled"),
        SavedTaskRunTrigger::Retry => Tag::warning().outline().small().child("Retry"),
    }
    .into_any_element()
}

fn render_run_row(run: &SavedTaskRun, task_name: &str, cx: &Context<TasksPanel>) -> AnyElement {
    let ts = run.started_at.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S");
    let msg_color = if run.status == SavedTaskRunStatus::Failed {
        cx.theme().danger
    } else {
        cx.theme().muted_foreground
    };

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(px(6.))
        .border_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .flex_1()
                .min_w(px(0.))
                .child(run_status_tag(run.status))
                .child(run_trigger_tag(run.trigger))
                .child(Label::new(task_name.to_owned()))
                .child(
                    div()
                        .truncate()
                        .child(Label::new(run.message.clone()).text_color(msg_color)),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(12.))
                .child(Label::new(format!("{ts} · {} ms", run.duration_ms)).text_color(cx.theme().muted_foreground)),
        )
        .into_any_element()
}
