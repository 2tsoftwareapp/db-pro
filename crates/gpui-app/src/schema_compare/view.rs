use db_pro_core::application::MigrationPlanner;
use db_pro_core::domain::migration::MigrationRisk;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, App, ClipboardItem, Context, Div, IntoElement, ParentElement as _, Render, Styled as _, Window,
};

use super::{connection_label, provider, Confirmation, SchemaComparePanel, SchemaRequest};

impl Render for SchemaComparePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_loaded(cx);
        let mut root = div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .gap_3()
            .p_4()
            .child(Label::new("Schema compare").text_lg())
            .child(Label::new(connection_label(&self.connection)).text_color(cx.theme().muted_foreground));
        if provider(&self.connection).is_none() {
            return root.child(
                Label::new(format!(
                    "Schema and row comparison are unavailable for {}. Use PostgreSQL or SQLite.",
                    self.connection.driver
                ))
                .text_color(cx.theme().warning),
            );
        }
        self.ensure_data_inputs(window, cx);
        if let Some(confirmation) = self.render_confirmation(cx) {
            root = root.child(confirmation);
        }
        root.child(
            div().flex_1().min_h(px(0.)).overflow_y_scrollbar().child(
                div()
                    .flex()
                    .flex_col()
                    .gap_6()
                    .pr_3()
                    .child(self.render_schema(cx))
                    .child(self.render_data(cx)),
            ),
        )
    }
}

impl SchemaComparePanel {
    fn render_schema(&self, cx: &mut Context<Self>) -> Div {
        let locked = self.schema_request.is_some() || self.confirmation.is_some();
        let mut controls = action_row()
            .child(
                Button::new("schema-compare-snapshot")
                    .secondary()
                    .label(if self.snapshot.is_some() {
                        "Replace snapshot"
                    } else {
                        "Take snapshot"
                    })
                    .disabled(locked || self.schema.is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.request_snapshot();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("schema-compare-against-snapshot")
                    .primary()
                    .label("Compare with live schema")
                    .disabled(locked || self.snapshot.is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.request_schema(SchemaRequest::Compare);
                        cx.notify();
                    })),
            );
        if self.schema_error.is_some() && self.schema.is_none() {
            controls = controls.child(
                Button::new("schema-compare-retry")
                    .secondary()
                    .label("Retry schema load")
                    .disabled(locked)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.request_schema(SchemaRequest::Load);
                        cx.notify();
                    })),
            );
        }
        let mut body = section("Schema snapshot").child(controls);
        if let Some((_, request)) = self.schema_request {
            let message = match request {
                SchemaRequest::Load => "Loading schema…",
                SchemaRequest::Compare => "Refreshing live schema for comparison…",
            };
            body = body.child(Label::new(message).text_color(cx.theme().muted_foreground));
        }
        if let Some(error) = &self.schema_error {
            body = body.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        if let Some(snapshot) = &self.snapshot {
            body = body.child(
                Label::new(format!(
                    "Captured {} · {} tables",
                    snapshot.captured_at,
                    snapshot.schema.table_details.len()
                ))
                .text_color(cx.theme().muted_foreground),
            );
        } else if self.schema.is_some() {
            body = body.child(
                Label::new("Take a snapshot to compare against a fresh schema.")
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if let Some(diff) = &self.comparison {
            if diff.removed.is_empty() && diff.added.is_empty() && diff.changed.is_empty() {
                body = body.child(Label::new("No schema differences found.").text_color(cx.theme().success));
            } else {
                let groups = [
                    ("Added in live schema", &diff.added, cx.theme().success),
                    ("Removed from live schema", &diff.removed, cx.theme().danger),
                    ("Column changes", &diff.changed, cx.theme().warning),
                ];
                for (index, (title, items, color)) in groups.into_iter().enumerate() {
                    if items.is_empty() {
                        continue;
                    }
                    body = body.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                Label::new(format!("{title} ({})", items.len()))
                                    .id(("schema-compare-group-title", index))
                                    .text_color(color),
                            )
                            .children(items.iter().enumerate().map(|(row, item)| {
                                Label::new(item.clone()).id(format!("schema-compare-group-{index}-row-{row}"))
                            })),
                    );
                }
            }
            if let Some(blocker) = &diff.migration_blocker {
                body = body.child(Label::new(blocker.clone()).text_color(cx.theme().warning));
            }
            body = body.child(
                Button::new("schema-compare-plan")
                    .secondary()
                    .label("Generate migration plan")
                    .disabled(locked || diff.migration_blocker.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.generate_migration();
                        cx.notify();
                    })),
            );
        }
        if let Some(migration) = self.render_migration(cx) {
            body = body.child(migration);
        }
        body
    }

    fn render_migration(&self, cx: &mut Context<Self>) -> Option<Div> {
        let plan = self.migration.as_ref()?;
        let mut body = section("Migration plan")
            .child(Label::new(format!(
                "Restore snapshot on {}",
                connection_label(&self.connection)
            )))
            .child(
                Label::new(format!("{} operations · {}", plan.operations.len(), plan.fingerprint))
                    .text_color(cx.theme().muted_foreground),
            )
            .children(plan.warnings.iter().enumerate().map(|(index, warning)| {
                Label::new(warning.clone())
                    .id(("schema-migration-warning", index))
                    .text_color(cx.theme().warning)
            }));
        if plan.operations.is_empty() {
            return Some(body.child(Label::new("No migration SQL available.").text_color(cx.theme().muted_foreground)));
        }
        body = body.children(plan.operations.iter().enumerate().map(|(index, op)| {
            let (risk, color) = match op.risk {
                MigrationRisk::Safe => ("Safe", cx.theme().success),
                MigrationRisk::Mutating => ("Mutating", cx.theme().warning),
                MigrationRisk::Destructive => ("Destructive", cx.theme().danger),
            };
            Label::new(format!("{risk} · {} · {}", op.id, op.sql))
                .id(("schema-migration-operation", index))
                .text_color(color)
        }));
        let can_send = self.migration_sql().is_some();
        body = body
            .child(sql_preview(
                "schema-migration-preview",
                MigrationPlanner::preview_sql(plan, true),
                cx,
            ))
            .when(!can_send, |body| {
                body.child(
                    Label::new("No supported, complete migration SQL is available for the editor.")
                        .text_color(cx.theme().muted_foreground),
                )
            })
            .child(
                action_row()
                    .child(
                        Button::new("schema-compare-copy-migration")
                            .secondary()
                            .label("Copy migration preview")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(plan) = &this.migration {
                                    cx.write_to_clipboard(ClipboardItem::new_string(MigrationPlanner::preview_sql(
                                        plan, true,
                                    )));
                                }
                            })),
                    )
                    .child(
                        Button::new("schema-compare-use-migration")
                            .secondary()
                            .label("Send migration SQL to editor")
                            .disabled(!can_send || self.confirmation.is_some())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.request_migration_sql();
                                cx.notify();
                            })),
                    ),
            );
        Some(body)
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> Option<Div> {
        let confirmation = self.confirmation?;
        let (prompt, confirm_label) = match confirmation {
            Confirmation::ReplaceSnapshot => (
                format!(
                    "Replace the snapshot from {} for {}?",
                    self.snapshot.as_ref()?.captured_at,
                    connection_label(&self.connection)
                ),
                "Replace snapshot",
            ),
            Confirmation::MigrationSql => (
                format!(
                    "Send destructive migration SQL targeting {} to the editor?",
                    connection_label(&self.connection)
                ),
                "Send migration SQL",
            ),
            Confirmation::DataSql => (
                format!(
                    "Send sync SQL that may modify {} to the editor?",
                    self.data_sql_target()?
                ),
                "Send sync SQL",
            ),
        };
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(cx.theme().muted)
            .rounded_md()
            .child(Label::new(prompt).text_color(cx.theme().warning));
        if confirmation == Confirmation::MigrationSql {
            let plan = self.migration.as_ref()?;
            let targets = plan
                .operations
                .iter()
                .filter(|op| op.provider_supported && op.risk == MigrationRisk::Destructive)
                .map(|op| op.sql.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            body = body.child(div().max_h(px(120.)).overflow_y_scrollbar().child(sql_preview(
                "schema-confirm-sql-preview",
                targets,
                cx,
            )));
        }
        Some(
            body.child(
                action_row()
                    .child(
                        Button::new("schema-compare-confirm")
                            .danger()
                            .label(confirm_label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.accept_confirmation(confirmation);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("schema-compare-cancel")
                            .secondary()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirmation = None;
                                cx.notify();
                            })),
                    ),
            ),
        )
    }
}

pub(super) fn section(title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_2()
        .child(Label::new(title).id(title).text_base())
}

pub(super) fn action_row() -> Div {
    div().flex().flex_wrap().items_end().gap_2()
}

pub(super) fn sql_preview(id: &'static str, sql: String, cx: &App) -> Div {
    div()
        .w_full()
        .min_w(px(0.))
        .p_3()
        .bg(cx.theme().muted)
        .rounded_md()
        .child(
            Label::new(sql)
                .id(id)
                .font_family("monospace")
                .text_sm()
                .text_color(cx.theme().foreground),
        )
}
