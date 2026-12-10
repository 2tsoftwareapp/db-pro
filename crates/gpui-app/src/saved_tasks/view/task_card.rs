//! Saved task cards, action bar, inline confirmation, and empty states.

use crate::app::tokens;
use chrono::{DateTime, Utc};
use db_pro_core::domain::saved_task::{SavedTask, SavedTaskKind, SavedTaskPayload, SavedTaskRun, SavedTaskRunStatus};
use db_pro_protocol::UiConnectionSummary;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    label::Label,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};
use uuid::Uuid;

use super::{Confirm, TaskScopeFilter, TasksPanel};
use crate::saved_tasks::{plan, scheduler};

impl TasksPanel {
    pub(super) fn render_task_list(
        &self,
        tasks: &[SavedTask],
        now: DateTime<Utc>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
            .rounded(tokens::radius_md())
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
                    .child(
                        div()
                            .text_size(tokens::text_body())
                            .child(Label::new(task.name.clone())),
                    )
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
            Button::new(format!("task-dup-{id}"))
                .ghost()
                .small()
                .icon(IconName::Copy)
                .tooltip("Duplicate task")
                .disabled(running)
                .on_click(cx.listener(move |this, _, window, cx| this.open_duplicate_editor(id, window, cx))),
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
            col = col.child(
                div()
                    .text_size(tokens::text_caption())
                    .child(Label::new(task.description.clone())),
            );
        }
        col = col.child(
            div()
                .truncate()
                .text_size(tokens::text_caption())
                .child(Label::new(payload_summary(&task.payload)).text_color(muted)),
        );
        if let Some(run) = &task.last_run {
            col = col.child(render_last_run_line(run, cx));
        }
        if let Some(reason) = blocker {
            col = col.child(
                div()
                    .text_size(tokens::text_caption())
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
                "Automate SQL queries, table exports, backups, or maintenance on demand or on a schedule.",
            ),
            TaskScopeFilter::ActiveConnection => (
                "No tasks for this connection",
                "Start from a template below or switch the filter to All.",
            ),
            TaskScopeFilter::Orphaned => ("No orphaned tasks", "All saved tasks point to active connections."),
        };
        let mut container = div().flex().flex_col().items_center().gap_4().py_4().w_full().child(
            Empty::new().min_h(px(110.)).header(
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
            ),
        );
        if self.scope_filter != TaskScopeFilter::Orphaned {
            container = container.child(self.render_task_templates(cx));
        }
        container.into_any_element()
    }

    fn render_task_templates(&self, cx: &mut Context<Self>) -> AnyElement {
        const TEMPLATES: [(SavedTaskKind, LucideIcon, &str, &str); 4] = [
            (
                SavedTaskKind::Sql,
                LucideIcon::Code,
                "Run SQL",
                "Execute a saved query or report on demand or on a schedule",
            ),
            (
                SavedTaskKind::Export,
                LucideIcon::Table,
                "Export data",
                "Export a table to CSV, JSON, or SQL insert statements",
            ),
            (
                SavedTaskKind::Backup,
                LucideIcon::HardDrive,
                "Database backup",
                "Create a repeatable SQL or custom-format database dump",
            ),
            (
                SavedTaskKind::Maintenance,
                LucideIcon::SlidersHorizontal,
                "Maintenance",
                "Run VACUUM, ANALYZE, or REINDEX to keep tables healthy",
            ),
        ];
        let mut grid = div()
            .flex()
            .flex_wrap()
            .justify_center()
            .gap_2p5()
            .w_full()
            .max_w(px(640.));
        for (idx, (kind, icon, title, subtitle)) in TEMPLATES.into_iter().enumerate() {
            grid = grid.child(self.render_template_card(idx, kind, icon, title, subtitle, cx));
        }
        grid.into_any_element()
    }

    fn render_template_card(
        &self,
        idx: usize,
        kind: SavedTaskKind,
        icon: LucideIcon,
        title: &'static str,
        subtitle: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(("task-template", idx))
            .w(px(300.))
            .p_3()
            .rounded(tokens::radius_md())
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().colors.list)
            .hover(|s| s.bg(cx.theme().secondary))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_new_editor_with_kind(kind, window, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2p5()
                    .child(
                        div()
                            .p_1p5()
                            .rounded(tokens::radius_sm())
                            .bg(cx.theme().secondary)
                            .child(Icon::new(icon).small().text_color(cx.theme().primary)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .text_size(tokens::text_caption())
                                    .font_semibold()
                                    .child(Label::new(title)),
                            )
                            .child(
                                div()
                                    .text_size(tokens::text_badge())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(Label::new(subtitle).text_color(cx.theme().muted_foreground)),
                            ),
                    ),
            )
            .into_any_element()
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
        .text_size(tokens::text_caption())
        .child(Label::new(line).text_color(color))
        .into_any_element()
}
