//! Saved task editor form layout and field renderers.

use crate::app::tokens;
use db_pro_core::domain::saved_task::{MissedRunPolicy, SavedTaskKind};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    group_box::{GroupBox, GroupBoxVariants as _},
    input::{Input, Textarea},
    label::Label,
    select::Select,
    switch::Switch,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, App, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::TaskEditor;
use crate::saved_tasks::view::TasksPanel;

const SCHEDULE_PRESETS: [(u64, &str); 4] = [(1, "1m"), (5, "5m"), (15, "15m"), (60, "60m")];

impl TaskEditor {
    pub(in crate::saved_tasks) fn render(&self, is_orphaned: bool, cx: &mut Context<TasksPanel>) -> AnyElement {
        let title = if self.editing_id.is_some() {
            "Edit task"
        } else {
            "New task"
        };
        let mut box_el = GroupBox::new()
            .id("saved-task-editor")
            .outline()
            .title(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(div().text_size(tokens::text_body()).child(Label::new(title)))
                    .when_tag(is_orphaned),
            )
            .child(self.render_kind_tabs(cx))
            .child(self.render_identity_fields(cx))
            .child(self.render_payload_fields(cx))
            .child(self.render_schedule_fields(cx));

        if let Some(error) = &self.validation_error {
            box_el = box_el.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        box_el.child(self.render_actions(cx)).into_any_element()
    }

    fn render_kind_tabs(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        const KINDS: [SavedTaskKind; 4] = [
            SavedTaskKind::Sql,
            SavedTaskKind::Export,
            SavedTaskKind::Backup,
            SavedTaskKind::Maintenance,
        ];
        let selected = KINDS.iter().position(|kind| *kind == self.kind).unwrap_or(0);
        TabBar::new("task-editor-kind")
            .segmented()
            .selected_index(selected)
            .children(KINDS.iter().map(|kind| Tab::new().label(kind.label())))
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let (Some(editor), Some(kind)) = (&mut this.editor, KINDS.get(*index)) {
                    editor.kind = *kind;
                    editor.validation_error = None;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn render_identity_fields(&self, cx: &Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            .child(field_col("Name", px(220.), Input::new(&self.name), cx))
            .child(field_col("Description", px(260.), Input::new(&self.description), cx))
            .child(field_col(
                "Connection",
                px(240.),
                Select::new(&self.connection_select).placeholder("Choose connection"),
                cx,
            ))
            .into_any_element()
    }

    fn render_payload_fields(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        match self.kind {
            SavedTaskKind::Sql => self.render_sql_fields(cx),
            SavedTaskKind::Export => self.render_export_fields(cx),
            SavedTaskKind::Backup => self.render_backup_fields(cx),
            SavedTaskKind::Maintenance => self.render_maintenance_fields(cx),
        }
    }

    fn render_sql_fields(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Label::new("SQL script").text_color(cx.theme().muted_foreground))
                    .child(
                        Button::new("task-editor-load-active-sql")
                            .ghost()
                            .small()
                            .label("Use active query tab SQL")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let sql = this.query.read(cx).active_document(cx).1;
                                if let Some(editor) = &mut this.editor {
                                    editor.set_sql(&sql, window, cx);
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(Textarea::new(&self.sql_input).h(px(110.)).w_full())
            .children(self.render_parameter_fields(cx))
            .into_any_element()
    }

    fn render_export_fields(&self, cx: &Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            .child(field_col(
                "Table (schema.table)",
                px(260.),
                Input::new(&self.export_table),
                cx,
            ))
            .child(field_col("Format", px(140.), Select::new(&self.export_format), cx))
            .into_any_element()
    }

    fn render_backup_fields(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_2()
                    .child(field_col(
                        "Backup output path",
                        px(360.),
                        Input::new(&self.backup_path),
                        cx,
                    ))
                    .child(
                        Button::new("task-editor-pick-backup-path")
                            .secondary()
                            .label(if self.picker_pending { "Opening…" } else { "Browse…" })
                            .disabled(self.picker_pending)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.pick_backup_path(window, cx);
                            })),
                    ),
            )
            .child(
                Checkbox::new("task-editor-backup-custom-format")
                    .label("Custom archive format (pg_dump -Fc)")
                    .checked(self.backup_custom_format)
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.backup_custom_format = *checked;
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_maintenance_fields(&self, cx: &Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            .child(field_col("Operation", px(160.), Select::new(&self.maintenance_op), cx))
            .child(field_col(
                "Target table (optional)",
                px(260.),
                Input::new(&self.maintenance_target),
                cx,
            ))
            .into_any_element()
    }

    fn render_schedule_fields(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        let destructive = self.is_current_payload_destructive(cx);
        let mut block = div().flex().flex_col().gap_2().pt_1().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(Label::new("Run automatically while DB Pro is open"))
                .child(
                    Switch::new("task-editor-schedule-enabled")
                        .checked(self.schedule_enabled)
                        .on_change(cx.listener(|this, checked, _, cx| {
                            if let Some(editor) = &mut this.editor {
                                editor.schedule_enabled = *checked;
                                editor.validation_error = None;
                            }
                            cx.notify();
                        })),
                ),
        );
        if self.schedule_enabled {
            block = block.child(self.render_schedule_controls(destructive, cx));
        }
        block.into_any_element()
    }

    fn render_schedule_controls(&self, destructive: bool, cx: &mut Context<TasksPanel>) -> AnyElement {
        let mut row = div().flex().flex_wrap().items_end().gap_2().child(field_col(
            "Every (minutes)",
            px(110.),
            Input::new(&self.schedule_minutes),
            cx,
        ));
        row = self.append_schedule_presets(row, cx);
        let mut wrapper = div().flex().flex_col().gap_2().child(row);
        if destructive {
            wrapper = wrapper.child(
                Checkbox::new("task-editor-allow-destructive")
                    .label("Allow running destructive SQL or maintenance on schedule")
                    .checked(self.schedule_allow_destructive)
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.schedule_allow_destructive = *checked;
                            editor.validation_error = None;
                        }
                        cx.notify();
                    })),
            );
        }
        wrapper.into_any_element()
    }

    fn append_schedule_presets(&self, mut row: gpui_kit::Div, cx: &mut Context<TasksPanel>) -> gpui_kit::Div {
        for (mins, label) in SCHEDULE_PRESETS {
            row = row.child(
                Button::new(format!("task-editor-preset-{mins}"))
                    .secondary()
                    .small()
                    .label(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(editor) = &this.editor {
                            editor.set_schedule_minutes(mins, window, cx);
                        }
                        cx.notify();
                    })),
            );
        }
        row.child(
            Button::new("task-editor-missed-policy")
                .secondary()
                .small()
                .label(match self.missed_run_policy {
                    MissedRunPolicy::SkipMissed => "Missed: Skip",
                    MissedRunPolicy::RunOnce => "Missed: Catch up once",
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(editor) = &mut this.editor {
                        editor.missed_run_policy = match editor.missed_run_policy {
                            MissedRunPolicy::SkipMissed => MissedRunPolicy::RunOnce,
                            MissedRunPolicy::RunOnce => MissedRunPolicy::SkipMissed,
                        };
                    }
                    cx.notify();
                })),
        )
    }

    fn render_actions(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("task-editor-save")
                    .primary()
                    .label(if self.editing_id.is_some() {
                        "Save changes"
                    } else {
                        "Create task"
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.save_editor(cx))),
            )
            .child(
                Button::new("task-editor-cancel")
                    .secondary()
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editor = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}

trait OrphanTagExt: Sized {
    fn when_tag(self, is_orphaned: bool) -> Self;
}

impl OrphanTagExt for gpui_kit::Div {
    fn when_tag(self, is_orphaned: bool) -> Self {
        if is_orphaned {
            self.child(Tag::warning().outline().small().child("Orphaned connection"))
        } else {
            self
        }
    }
}

#[track_caller]
fn field_col(
    label: &'static str,
    width: gpui_kit::Pixels,
    control: impl gpui_kit::IntoElement,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w(width)
        .child(
            div()
                .text_size(tokens::text_caption())
                .child(Label::new(label).text_color(cx.theme().muted_foreground)),
        )
        .child(control)
        .into_any_element()
}
