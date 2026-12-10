//! Saved tasks header, scope bar, and run history list rendering.

use crate::app::tokens;
use std::collections::HashMap;

use db_pro_core::domain::saved_task::{SavedTaskRun, SavedTaskRunStatus, SavedTaskRunTrigger};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, IconName, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};
use uuid::Uuid;

use super::{filter_runs, HistoryStatusFilter, ScopeCounts, TaskScopeFilter, TasksPanel};

impl TasksPanel {
    pub(super) fn render_header(&self, show_new_button: bool, cx: &mut Context<Self>) -> AnyElement {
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
                    .child(
                        div()
                            .text_size(tokens::text_panel_title())
                            .child(Label::new("Saved tasks")),
                    )
                    .child(
                        div().text_size(tokens::text_caption()).child(
                            Label::new(
                                "Schedules run automatically while DB Pro is open. Secrets stay on connections.",
                            )
                            .text_color(muted),
                        ),
                    ),
            )
            .when(show_new_button, |row| {
                row.child(
                    Button::new("tasks-new-task")
                        .primary()
                        .small()
                        .icon(IconName::Plus)
                        .label("New task")
                        .on_click(cx.listener(|this, _, window, cx| this.open_new_editor(window, cx))),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_scope_bar(&self, counts: ScopeCounts, cx: &mut Context<Self>) -> AnyElement {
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
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                TabBar::new("tasks-scope-filter")
                    .segmented()
                    .small()
                    .selected_index(selected)
                    .children(labels.into_iter().map(|label| Tab::new().label(label)))
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        if let Some(scope) = SCOPES.get(*index) {
                            this.scope_filter = *scope;
                            cx.notify();
                        }
                    })),
            )
            .when(counts.total > 0, |row| {
                row.when_some(self.search_input.as_ref(), |row, (input, _)| {
                    row.child(div().w(px(220.)).child(Input::new(input).small()))
                })
            })
            .into_any_element()
    }

    pub(super) fn render_history_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let (names, runs, total_runs) = {
            let store = self.tasks.read(cx).store();
            let names: HashMap<Uuid, String> = store.tasks.iter().map(|t| (t.id, t.name.clone())).collect();
            let total_runs = store.runs.len();
            let runs = filter_runs(&store.runs, self.history_task_filter, self.history_status_filter)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>();
            (names, runs, total_runs)
        };
        let header = self.render_history_header(&names, total_runs > 0, cx);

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

    fn render_history_header(
        &self,
        names: &HashMap<Uuid, String>,
        has_runs: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut left = div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().text_size(tokens::text_body()).child(Label::new("Run history")));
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
            .when(has_runs, |row| row.child(self.render_history_status_tabs(cx)))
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
            .small()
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
        .rounded(tokens::radius_sm())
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
                .text_size(tokens::text_caption())
                .child(Label::new(format!("{ts} · {} ms", run.duration_ms)).text_color(cx.theme().muted_foreground)),
        )
        .into_any_element()
}
