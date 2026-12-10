//! Read-only "Peek Structure" modal overlay for inspecting a table's columns, keys, and triggers.

use std::collections::HashSet;

use db_pro_protocol::{UiSchemaForeignKey, UiTableSummary, UiTriggerSummary};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    tag::Tag,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, KeyDownEvent, MouseButton,
    ParentElement as _, Styled as _,
};

use super::QueryWorkbench;
use crate::app::theme::{object_kind_color, ObjectKindToken};
use crate::app::tokens;

impl QueryWorkbench {
    pub(super) fn open_peek_structure(&mut self, schema: String, name: String, cx: &mut Context<Self>) {
        self.sidebar.peek_table = Some((schema, name));
        cx.notify();
    }

    pub(super) fn close_peek_structure(&mut self, cx: &mut Context<Self>) {
        self.sidebar.peek_table = None;
        cx.notify();
    }

    pub(super) fn render_peek_structure_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (schema, name) = self.sidebar.peek_table.as_ref()?;
        let summary = self.active_tab().query_schema.summary.as_deref()?;
        let table = summary
            .table_details
            .iter()
            .find(|t| t.schema == *schema && t.name == *name)?;
        let triggers: Vec<&UiTriggerSummary> = summary
            .triggers
            .iter()
            .filter(|tr| tr.schema == table.schema && tr.table_name == table.name)
            .collect();

        let dialog = render_peek_card(table, &triggers, cx);
        let backdrop = div()
            .id("peek-structure-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().background.opacity(0.62))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close_peek_structure(cx)),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.close_peek_structure(cx);
                    cx.stop_propagation();
                }
            }))
            .child(dialog);
        Some(backdrop.into_any_element())
    }
}

fn render_peek_card(
    table: &UiTableSummary,
    triggers: &[&UiTriggerSummary],
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let qualified = if table.schema.is_empty() {
        table.name.clone()
    } else {
        format!("{}.{}", table.schema, table.name)
    };
    let fk_cols: HashSet<&str> = table
        .foreign_keys
        .iter()
        .flat_map(|fk| fk.from_columns.iter().map(String::as_str))
        .collect();
    let subtitle = match table.row_count {
        Some(rows) => format!("{} columns · ~{rows} rows", table.columns.len()),
        None => format!("{} columns", table.columns.len()),
    };

    div()
        .id("peek-structure-dialog")
        .w(px(560.))
        .max_w(px(680.))
        .max_h(px(520.))
        .flex()
        .flex_col()
        .rounded(tokens::radius_md())
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .shadow_lg()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(render_peek_header(&qualified, &subtitle, table, cx))
        .child(render_peek_body(table, &fk_cols, triggers, cx))
        .into_any_element()
}

fn render_peek_header(
    qualified: &str,
    subtitle: &str,
    table: &UiTableSummary,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let schema = table.schema.clone();
    let name = table.name.clone();
    let schema_md = schema.clone();
    let name_md = name.clone();
    let schema_data = schema.clone();
    let name_data = name.clone();

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3p5()
        .py_2p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w(px(0.))
                .child(
                    Icon::new(LucideIcon::Table)
                        .small()
                        .text_color(object_kind_color(ObjectKindToken::Table, cx.theme())),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w(px(0.))
                        .child(
                            div()
                                .text_size(tokens::text_ui())
                                .font_semibold()
                                .truncate()
                                .child(qualified.to_owned()),
                        )
                        .child(
                            div()
                                .text_size(tokens::text_badge())
                                .text_color(cx.theme().muted_foreground)
                                .child(subtitle.to_owned()),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .child(
                    Button::new("peek-copy-tsv")
                        .ghost()
                        .xsmall()
                        .label("TSV")
                        .tooltip("Copy structure as TSV")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_table_structure(&schema, &name, false, cx);
                        })),
                )
                .child(
                    Button::new("peek-copy-md")
                        .ghost()
                        .xsmall()
                        .label("Markdown")
                        .tooltip("Copy structure as Markdown")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_table_structure(&schema_md, &name_md, true, cx);
                        })),
                )
                .child(
                    Button::new("peek-open-data")
                        .secondary()
                        .xsmall()
                        .label("View Data")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.close_peek_structure(cx);
                            this.open_table_preview(schema_data.clone(), name_data.clone(), window, cx);
                        })),
                )
                .child(
                    Button::new("peek-close")
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::X)
                        .tooltip("Close (Esc)")
                        .on_click(cx.listener(|this, _, _, cx| this.close_peek_structure(cx))),
                ),
        )
        .into_any_element()
}

fn render_peek_body(
    table: &UiTableSummary,
    fk_cols: &HashSet<&str>,
    triggers: &[&UiTriggerSummary],
    cx: &Context<QueryWorkbench>,
) -> AnyElement {
    let mut body = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .p_3()
        .gap_3()
        .overflow_y_scrollbar();

    let mut col_rows = div().flex().flex_col().gap_1();
    for column in &table.columns {
        let is_fk = fk_cols.contains(column.name.as_str());
        col_rows = col_rows.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(tokens::radius_xs())
                .bg(cx.theme().secondary.opacity(0.35))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .min_w(px(0.))
                        .flex_1()
                        .when(column.is_primary_key, |row| {
                            row.child(Tag::warning().outline().xsmall().child("PK"))
                        })
                        .when(is_fk, |row| row.child(Tag::success().outline().xsmall().child("FK")))
                        .child(
                            div()
                                .text_size(tokens::text_caption())
                                .font_medium()
                                .truncate()
                                .child(column.name.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .flex_shrink_0()
                        .child(
                            div()
                                .font_family(cx.theme().mono_font_family.clone())
                                .text_size(tokens::text_badge())
                                .text_color(cx.theme().muted_foreground)
                                .child(column.data_type.clone()),
                        )
                        .child(Tag::secondary().outline().xsmall().child(if column.nullable {
                            "NULL"
                        } else {
                            "NOT NULL"
                        })),
                ),
        );
    }
    body = body.child(col_rows);

    if !table.foreign_keys.is_empty() {
        body = body.child(render_peek_foreign_keys(&table.foreign_keys, cx));
    }
    if !triggers.is_empty() {
        body = body.child(render_peek_triggers(triggers, cx));
    }
    body.into_any_element()
}

fn render_peek_foreign_keys(fks: &[UiSchemaForeignKey], cx: &Context<QueryWorkbench>) -> AnyElement {
    let mut list = div().flex().flex_col().gap_1().child(
        div()
            .text_size(tokens::text_badge())
            .font_semibold()
            .text_color(cx.theme().muted_foreground)
            .child(format!("Foreign Keys ({})", fks.len())),
    );
    for fk in fks {
        let detail = format!(
            "{} → {}.{}({})",
            fk.from_columns.join(", "),
            fk.to_schema,
            fk.to_table,
            fk.to_columns.join(", ")
        );
        list = list.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(tokens::radius_xs())
                .text_size(tokens::text_badge())
                .child(div().truncate().child(fk.name.clone()))
                .child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(cx.theme().muted_foreground)
                        .truncate()
                        .child(detail),
                ),
        );
    }
    list.into_any_element()
}

fn render_peek_triggers(triggers: &[&UiTriggerSummary], cx: &Context<QueryWorkbench>) -> AnyElement {
    let mut list = div().flex().flex_col().gap_1().child(
        div()
            .text_size(tokens::text_badge())
            .font_semibold()
            .text_color(cx.theme().muted_foreground)
            .child(format!("Triggers ({})", triggers.len())),
    );
    for trigger in triggers {
        list = list.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(tokens::radius_xs())
                .text_size(tokens::text_badge())
                .child(div().truncate().child(trigger.name.clone()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{} {}", trigger.timing, trigger.event)),
                        )
                        .when(!trigger.enabled, |row| {
                            row.child(Tag::secondary().outline().xsmall().child("DISABLED"))
                        }),
                ),
        );
    }
    list.into_any_element()
}
