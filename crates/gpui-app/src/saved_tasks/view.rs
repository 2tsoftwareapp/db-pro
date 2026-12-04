//! One workspace's view of the shared task store.

use db_pro_core::domain::saved_task::{SavedTask, SavedTaskPayload, SavedTaskRunStatus};
use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{
    div, px, AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Window,
};
use uuid::Uuid;

use super::{plan, SavedTasks};
use crate::query_workbench::QueryWorkbench;

#[derive(Clone, Copy, PartialEq)]
enum Confirm {
    Run(Uuid),
    Delete(Uuid),
}

pub(crate) struct TasksPanel {
    tasks: Entity<SavedTasks>,
    query: Entity<QueryWorkbench>,
    connection: UiConnectionSummary,
    name: Option<Entity<InputState>>,
    confirm: Option<Confirm>,
    refusal: Option<&'static str>,
}

impl TasksPanel {
    pub(crate) fn new(
        tasks: Entity<SavedTasks>,
        query: Entity<QueryWorkbench>,
        connection: UiConnectionSummary,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&tasks, |_, _, cx| cx.notify()).detach();
        Self {
            tasks,
            query,
            connection,
            name: None,
            confirm: None,
            refusal: None,
        }
    }

    fn save_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.name.clone() else {
            return;
        };
        let title = name.read(cx).value().to_string();
        let sql = self.query.read(cx).active_document(cx).1;
        let connection_id = self.connection.id.clone();
        let saved = self
            .tasks
            .update(cx, |tasks, cx| tasks.create(&connection_id, &title, &sql, cx));
        if saved {
            name.update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    fn run(&mut self, task_id: Uuid, confirmed: bool, needs_confirmation: bool, cx: &mut Context<Self>) {
        self.refusal = None;
        // Same guard as the editor: a run must not interleave with an open transaction.
        if self.query.read(cx).holds_transaction() {
            self.confirm = None;
            self.refusal = Some("A query tab has an open transaction. Commit or roll it back first.");
        } else if needs_confirmation && !confirmed {
            self.confirm = Some(Confirm::Run(task_id));
        } else {
            self.confirm = None;
            let connection = self.connection.clone();
            self.tasks.update(cx, |tasks, cx| tasks.run(task_id, &connection, cx));
        }
        cx.notify();
    }

    fn render_task(&self, task: &SavedTask, running: bool, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let id = task.id;
        let warning = plan::warning(task, &self.connection.driver);
        let destructive = warning.is_some();
        let blocker = plan::plan(task, &self.connection).err();
        let detail = match &task.payload {
            SavedTaskPayload::Sql { sql } => sql.split_whitespace().collect::<Vec<_>>().join(" "),
            SavedTaskPayload::Export { table, format } => {
                format!("Export {} as {format}", table.as_deref().unwrap_or("(no table)"))
            }
            SavedTaskPayload::Backup { output_path, .. } => format!("Back up to {output_path}"),
            SavedTaskPayload::Maintenance { operation, target } => {
                format!("{operation} {}", target.as_deref().unwrap_or("(whole database)"))
            }
        };
        let mut text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .child(Label::new(task.name.clone()))
            .child(div().truncate().child(Label::new(detail).text_color(muted)));
        if let Some(run) = &task.last_run {
            let (word, color) = match run.status {
                SavedTaskRunStatus::Success => ("Succeeded", muted),
                SavedTaskRunStatus::Failed => ("Failed", cx.theme().danger),
                SavedTaskRunStatus::Cancelled => ("Cancelled", muted),
            };
            let line = format!(
                "{word} {} · {} ms · {}",
                run.finished_at
                    .with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M:%S"),
                run.duration_ms,
                run.message
            );
            text = text.child(Label::new(line).text_color(color));
        }
        if task.schedule.as_ref().is_some_and(|schedule| schedule.enabled) {
            text =
                text.child(Label::new("Has a schedule, which this build does not run.").text_color(cx.theme().warning));
        }
        if let Some(reason) = &blocker {
            text = text.child(Label::new(reason.clone()).text_color(muted));
        }
        let row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .p_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(text);
        let actions = match self.confirm {
            Some(Confirm::Run(target)) if target == id => div()
                .flex()
                .items_center()
                .gap_2()
                .child(Label::new(warning.unwrap_or("Run this task?")).text_color(cx.theme().warning))
                .child(
                    Button::new(format!("task-run-confirm-{id}"))
                        .danger()
                        .label("Run anyway")
                        .on_click(cx.listener(move |this, _, _, cx| this.run(id, true, destructive, cx))),
                )
                .child(self.cancel_button(id, cx)),
            Some(Confirm::Delete(target)) if target == id => div()
                .flex()
                .gap_2()
                .child(
                    Button::new(format!("task-delete-confirm-{id}"))
                        .danger()
                        .label("Delete task and history")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.confirm = None;
                            this.tasks.update(cx, |tasks, cx| tasks.delete(id, cx));
                        })),
                )
                .child(self.cancel_button(id, cx)),
            _ => div()
                .flex()
                .gap_2()
                .child(
                    Button::new(format!("task-run-{id}"))
                        .secondary()
                        .label(if running { "Running…" } else { "Run" })
                        .disabled(running || blocker.is_some())
                        .on_click(cx.listener(move |this, _, _, cx| this.run(id, false, destructive, cx))),
                )
                .child(
                    Button::new(format!("task-delete-{id}"))
                        .secondary()
                        .label("Delete")
                        .disabled(running)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.confirm = Some(Confirm::Delete(id));
                            cx.notify();
                        })),
                ),
        };
        row.child(actions).into_any_element()
    }

    fn cancel_button(&self, id: Uuid, cx: &mut Context<Self>) -> Button {
        Button::new(format!("task-cancel-{id}"))
            .secondary()
            .label("Cancel")
            .on_click(cx.listener(|this, _, _, cx| {
                this.confirm = None;
                cx.notify();
            }))
    }
}

impl Render for TasksPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self
            .name
            .get_or_insert_with(|| cx.new(|cx| InputState::new(window, cx).placeholder("Task name")))
            .clone();
        let muted = cx.theme().muted_foreground;
        let store = self.tasks.read(cx);
        let error = store.error.clone();
        let tasks = store
            .for_connection(&self.connection.id)
            .map(|task| (task.clone(), store.is_running(task.id)))
            .collect::<Vec<_>>();
        let mut list = div().flex().flex_col();
        if tasks.is_empty() {
            list = list.child(Label::new("No saved tasks for this connection.").text_color(muted));
        }
        for (task, running) in &tasks {
            list = list.child(self.render_task(task, *running, cx));
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .gap_3()
            .child(div().text_size(px(16.)).child(Label::new("Saved tasks")))
            .child(Label::new("Run by hand. Schedules are not run by this build.").text_color(muted))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().w(px(260.)).child(Input::new(&name)))
                    .child(
                        Button::new("task-save-current")
                            .primary()
                            .label("Save current query as task")
                            .on_click(cx.listener(|this, _, window, cx| this.save_current(window, cx))),
                    ),
            )
            .children(self.refusal.map(|text| Label::new(text).text_color(cx.theme().warning)))
            .children(error.map(|error| Label::new(error).text_color(cx.theme().danger)))
            .child(div().flex_1().min_h(px(0.)).overflow_y_scrollbar().child(list))
    }
}
