use crate::app::tokens;
use db_pro_core::application::MigrationPlanner;
use db_pro_core::domain::migration::{MigrationPlan, MigrationRisk};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    group_box::{GroupBox, GroupBoxVariants as _},
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, ClipboardItem, Context, Div, IntoElement, ParentElement as _, Render, Styled as _, Window,
};

use super::snapshot::SchemaComparison;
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
            .min_w(px(0.))
            .min_h(px(0.))
            .p_3()
            .gap_3()
            .child(self.render_header(cx));
        if provider(&self.connection).is_none() {
            let msg = format!(
                "Schema and row comparison are unavailable for {}. Use PostgreSQL or SQLite.",
                self.connection.driver
            );
            return root
                .child(Alert::warning("schema-compare-unsupported", msg).small())
                .child(render_unsupported_empty(cx));
        }
        self.ensure_data_inputs(window, cx);
        if let Some(confirmation) = self.render_confirmation(cx) {
            root = root.child(confirmation);
        }
        root.child(
            div().flex_1().min_w(px(0.)).min_h(px(0.)).overflow_y_scrollbar().child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .pr_2()
                    .child(self.render_schema(cx))
                    .child(
                        GroupBox::new()
                            .outline()
                            .title("Row comparison")
                            .child(self.render_data(cx)),
                    ),
            ),
        )
    }
}

impl SchemaComparePanel {
    fn render_header(&self, cx: &Context<Self>) -> AnyElement {
        let title_row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(tokens::text_panel_title())
                    .font_semibold()
                    .child(Label::new("Schema compare")),
            )
            .child(
                Tag::secondary()
                    .outline()
                    .xsmall()
                    .child(self.connection.driver.clone()),
            );
        let sub = Label::new(connection_label(&self.connection)).text_color(cx.theme().muted_foreground);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .min_w(px(0.))
                    .child(title_row)
                    .child(div().text_size(tokens::text_caption()).child(sub)),
            )
            .into_any_element()
    }

    fn render_schema(&self, cx: &mut Context<Self>) -> AnyElement {
        let locked = self.schema_request.is_some() || self.confirmation.is_some();
        let mut group = GroupBox::new()
            .outline()
            .title("Schema snapshot")
            .child(self.render_schema_controls(locked, cx));
        group = self.append_schema_status(group, cx);
        if let Some(diff) = &self.comparison {
            group = group.child(self.render_schema_diff(diff, locked, cx));
        }
        if let Some(migration) = self.render_migration(cx) {
            group = group.child(migration);
        }
        group.into_any_element()
    }

    fn render_schema_controls(&self, locked: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut controls = action_row()
            .child(
                Button::new("schema-compare-snapshot")
                    .secondary()
                    .small()
                    .icon(LucideIcon::Camera)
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
                    .icon(LucideIcon::GitCompare)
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
        controls.into_any_element()
    }

    fn append_schema_status(&self, mut group: GroupBox, cx: &Context<Self>) -> GroupBox {
        if let Some((_, request)) = self.schema_request {
            let message = match request {
                SchemaRequest::Load => "Loading schema…",
                SchemaRequest::Compare => "Refreshing live schema for comparison…",
            };
            group = group.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Spinner::new().xsmall().color(cx.theme().primary))
                    .child(Label::new(message).text_color(cx.theme().muted_foreground)),
            );
        }
        if let Some(error) = &self.schema_error {
            group = group.child(Alert::error("schema-compare-error", error.clone()).small());
        }
        if let Some(snapshot) = &self.snapshot {
            group = group.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(Tag::info().outline().xsmall().child("Snapshot"))
                    .child(
                        Label::new(format!(
                            "Captured {} · {} tables",
                            snapshot.captured_at,
                            snapshot.schema.table_details.len()
                        ))
                        .text_color(cx.theme().muted_foreground),
                    ),
            );
        } else if self.schema.is_some() {
            group = group.child(
                Label::new("Take a snapshot to compare against a fresh live schema.")
                    .text_color(cx.theme().muted_foreground),
            );
        }
        group
    }

    fn render_schema_diff(&self, diff: &SchemaComparison, locked: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap_2();
        if diff.removed.is_empty() && diff.added.is_empty() && diff.changed.is_empty() {
            body = body.child(Alert::success("schema-diff-clean", "No schema differences found.").small());
        } else {
            body = body.child(render_side_by_side_diff(diff, cx));
        }
        if let Some(blocker) = &diff.migration_blocker {
            body = body.child(Alert::warning("schema-diff-blocker", blocker.clone()).small());
        }
        body.child(
            div().flex().child(
                Button::new("schema-compare-plan")
                    .secondary()
                    .small()
                    .label("Generate migration plan")
                    .disabled(locked || diff.migration_blocker.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.generate_migration();
                        cx.notify();
                    })),
            ),
        )
        .into_any_element()
    }

    fn render_migration(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let plan = self.migration.as_ref()?;
        let mut body =
            div()
                .flex()
                .flex_col()
                .gap_2()
                .pt_2()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .text_size(tokens::text_body())
                        .font_semibold()
                        .child(Label::new("Migration plan")),
                )
                .child(Label::new(format!(
                    "Restore snapshot on {}",
                    connection_label(&self.connection)
                )))
                .child(
                    Label::new(format!("{} operations · {}", plan.operations.len(), plan.fingerprint))
                        .text_color(cx.theme().muted_foreground),
                )
                .children(plan.warnings.iter().enumerate().map(|(index, warning)| {
                    Alert::warning(("schema-migration-warning", index), warning.clone()).small()
                }));
        if plan.operations.is_empty() {
            return Some(
                body.child(Label::new("No migration SQL available.").text_color(cx.theme().muted_foreground))
                    .into_any_element(),
            );
        }
        body = append_migration_operations(body, plan, cx);
        Some(self.append_migration_actions(body, plan, cx))
    }

    fn append_migration_actions(&self, body: Div, plan: &MigrationPlan, cx: &mut Context<Self>) -> AnyElement {
        let can_send = self.migration_sql().is_some();
        body.child(sql_preview(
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
                        .small()
                        .icon(LucideIcon::Copy)
                        .label("Copy SQL")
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
                        .primary()
                        .small()
                        .icon(LucideIcon::Code)
                        .label("Open in Query Console")
                        .disabled(!can_send || self.confirmation.is_some())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.request_migration_sql();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let confirmation = self.confirmation?;
        let (prompt, confirm_label) = self.confirmation_copy(confirmation)?;
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().colors.table)
            .child(Label::new(prompt).text_color(cx.theme().warning));
        if confirmation == Confirmation::MigrationSql {
            body = body.child(self.destructive_sql_preview(cx)?);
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
            )
            .into_any_element(),
        )
    }

    fn confirmation_copy(&self, confirmation: Confirmation) -> Option<(String, &'static str)> {
        Some(match confirmation {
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
        })
    }

    fn destructive_sql_preview(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let plan = self.migration.as_ref()?;
        let targets = plan
            .operations
            .iter()
            .filter(|op| op.provider_supported && op.risk == MigrationRisk::Destructive)
            .map(|op| op.sql.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        Some(
            div()
                .max_h(px(120.))
                .overflow_y_scrollbar()
                .child(sql_preview("schema-confirm-sql-preview", targets, cx))
                .into_any_element(),
        )
    }
}

fn render_unsupported_empty(cx: &Context<SchemaComparePanel>) -> AnyElement {
    Empty::new()
        .min_h(px(180.))
        .header(
            EmptyHeader::new()
                .media(
                    EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                        Icon::new(LucideIcon::GitCompare)
                            .size(px(20.))
                            .text_color(cx.theme().muted_foreground),
                    ),
                )
                .title(EmptyTitle::new().child(Label::new("Comparison unavailable")))
                .description(EmptyDescription::new().child(Label::new(
                    "Schema and row comparison require a PostgreSQL or SQLite connection.",
                ))),
        )
        .into_any_element()
}

fn render_side_by_side_diff(diff: &SchemaComparison, cx: &Context<SchemaComparePanel>) -> AnyElement {
    let left_pane = render_diff_pane(
        "Baseline Snapshot",
        [
            (0, "Only in baseline", &diff.removed, Tag::danger().outline().xsmall()),
            (
                1,
                "Baseline column drift",
                &diff.changed,
                Tag::warning().outline().xsmall(),
            ),
        ],
        cx,
    );
    let right_pane = render_diff_pane(
        "Live Schema",
        [
            (2, "Added in live", &diff.added, Tag::success().outline().xsmall()),
            (3, "Live column drift", &diff.changed, Tag::warning().outline().xsmall()),
        ],
        cx,
    );
    div()
        .flex()
        .flex_row()
        .gap_3()
        .w_full()
        .min_w(px(0.))
        .child(left_pane)
        .child(right_pane)
        .into_any_element()
}

fn render_diff_pane(
    heading: &'static str,
    groups: [(usize, &'static str, &Vec<String>, Tag); 2],
    cx: &Context<SchemaComparePanel>,
) -> AnyElement {
    let has_items = groups.iter().any(|(_, _, items, _)| !items.is_empty());
    let mut pane = div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap_2()
        .p_2()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().colors.table)
        .child(
            div()
                .text_size(tokens::text_caption())
                .font_semibold()
                .text_color(cx.theme().foreground)
                .child(Label::new(heading)),
        );
    for (index, title, items, tag) in groups {
        if !items.is_empty() {
            pane = pane.child(render_diff_group(index, title, items, tag, cx));
        }
    }
    if !has_items {
        pane = pane.child(
            div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child("No differences on this side."),
        );
    }
    pane.into_any_element()
}

fn render_diff_group(
    index: usize,
    title: &str,
    items: &[String],
    tag: Tag,
    cx: &Context<SchemaComparePanel>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .p_2()
        .rounded(cx.theme().radius)
        .bg(cx.theme().secondary)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(tag.child(format!("{}", items.len())))
                .child(Label::new(title.to_owned()).id(("schema-compare-group-title", index))),
        )
        .children(items.iter().enumerate().map(|(row, item)| {
            div()
                .text_size(tokens::text_caption())
                .font_family("monospace")
                .child(Label::new(item.clone()).id(format!("schema-compare-group-{index}-row-{row}")))
        }))
        .into_any_element()
}

fn append_migration_operations(mut body: Div, plan: &MigrationPlan, cx: &Context<SchemaComparePanel>) -> Div {
    body = body.children(plan.operations.iter().enumerate().map(|(index, op)| {
        let tag = match op.risk {
            MigrationRisk::Safe => Tag::success().outline().xsmall().child("Safe"),
            MigrationRisk::Mutating => Tag::warning().outline().xsmall().child("Mutating"),
            MigrationRisk::Destructive => Tag::danger().outline().xsmall().child("Destructive"),
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(tag)
            .child(
                div()
                    .font_family("monospace")
                    .text_size(tokens::text_caption())
                    .child(Label::new(format!("{} · {}", op.id, op.sql)).id(("schema-migration-operation", index))),
            )
    }));
    body
}

pub(super) fn section(title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_2()
        .w_full()
        .min_w(px(0.))
        .child(
            div()
                .text_size(tokens::text_body())
                .font_semibold()
                .child(Label::new(title).id(title)),
        )
}

pub(super) fn action_row() -> Div {
    div().flex().flex_wrap().items_end().gap_2()
}

pub(super) fn sql_preview(id: &'static str, sql: String, cx: &App) -> Div {
    div()
        .w_full()
        .min_w(px(0.))
        .p_2p5()
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .child(
            Label::new(sql)
                .id(id)
                .font_family("monospace")
                .text_size(tokens::text_caption())
                .text_color(cx.theme().foreground),
        )
}
