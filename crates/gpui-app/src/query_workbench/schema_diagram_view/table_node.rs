use crate::ui::scoped;
use gpui_kit::SharedString;
use std::collections::HashSet;

use db_pro_design_tokens as scale;
use db_pro_protocol::{UiSchemaColumn, UiTableSummary};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    ActiveTheme as _, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, Context, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _,
};

use super::super::QueryWorkbench;
use super::layout::{DiagramLayout, TableNode, NODE_WIDTH};

const MAX_VISIBLE_COLUMNS: usize = 5;

#[derive(Clone, Copy)]
pub(super) struct NodeRenderContext<'a> {
    pub(super) layout: &'a DiagramLayout,
    pub(super) focus: &'a UiTableSummary,
    pub(super) zoom: f32,
    pub(super) pan: (f32, f32),
}

impl QueryWorkbench {
    pub(super) fn render_schema_diagram_node(
        &self,
        table: &UiTableSummary,
        node: TableNode,
        context: NodeRenderContext<'_>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_focus = node.table_index == context.layout.focus_index;
        let zoom = context.zoom;
        let pan = context.pan;
        let table_key = format!("{}.{}", table.schema, table.name);
        let expanded = self.schema_diagram_expanded_tables.contains(&table_key);
        let border_idle = if is_focus {
            cx.theme().primary
        } else {
            cx.theme().border
        };
        let border_hover = if is_focus {
            cx.theme().primary_hover
        } else {
            cx.theme().primary.alpha(0.6)
        };

        let mut card = div()
            .absolute()
            .left(px(node.x * zoom + pan.0))
            .top(px(node.y * zoom + pan.1))
            .flex()
            .flex_col()
            .w(px(NODE_WIDTH * zoom))
            .min_h(px(node.height * zoom))
            .when(!expanded, |el| el.h(px(node.height * zoom)))
            .rounded(px(8. * zoom))
            .overflow_hidden()
            .border_1()
            .border_color(border_idle)
            .bg(cx.theme().table)
            .shadow_sm()
            .hover(move |style| style.border_color(border_hover).shadow_md());

        if is_focus {
            card = card.child(div().h(px(3. * zoom)).w_full().flex_shrink_0().bg(cx.theme().primary));
        }

        card.child(self.render_node_header(table, node, context, cx))
            .child(render_node_columns(table, zoom, expanded, cx))
    }

    fn render_node_header(
        &self,
        table: &UiTableSummary,
        node: TableNode,
        context: NodeRenderContext<'_>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_focus = node.table_index == context.layout.focus_index;
        let zoom = context.zoom;
        let schema = table.schema.clone();
        let name = table.name.clone();
        let focus_schema = context.focus.schema.clone();
        let focus_table = context.focus.name.clone();
        let drag_schema = schema.clone();
        let drag_name = name.clone();

        let header_bg = if is_focus {
            cx.theme().primary.alpha(if cx.theme().is_dark() { 0.2 } else { 0.1 })
        } else {
            cx.theme().table_head
        };
        let header_border = if is_focus {
            cx.theme().primary.alpha(0.32)
        } else {
            cx.theme().border
        };

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6. * zoom))
            .px(px(10. * zoom))
            .py(px(7. * zoom))
            .bg(header_bg)
            .border_b_1()
            .border_color(header_border)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .items_center()
                    .gap(px(5. * zoom))
                    .cursor_grab()
                    .on_mouse_down(
                        gpui_kit::gpui::MouseButton::Left,
                        cx.listener(move |this, event: &gpui_kit::gpui::MouseDownEvent, _, cx| {
                            this.schema_diagram_layout_load_request = None;
                            this.schema_diagram_nodes.begin_drag(
                                (&focus_schema, &focus_table),
                                (&drag_schema, &drag_name),
                                event.position,
                                (node.x, node.y),
                                this.schema_diagram_zoom,
                            );
                            cx.stop_propagation();
                        }),
                    )
                    .child(render_table_title(table, is_focus, zoom, cx)),
            )
            .child(
                Button::new(format!("diagram-view-rows-{schema}-{name}"))
                    .secondary()
                    .small()
                    .label("View rows")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_table_preview(schema.clone(), name.clone(), window, cx);
                        cx.notify();
                    })),
            )
    }
}

fn render_table_title(
    table: &UiTableSummary,
    is_focus: bool,
    zoom: f32,
    cx: &Context<QueryWorkbench>,
) -> impl IntoElement {
    let schema = table.schema.as_str();
    let name = table.name.as_str();
    let mut row = div().flex().items_center().gap(px(4. * zoom)).min_w(px(0.)).flex_1();
    if is_focus {
        row = row.child(
            div()
                .flex_shrink_0()
                .w(px(6. * zoom))
                .h(px(6. * zoom))
                .rounded(px(3. * zoom))
                .bg(cx.theme().primary),
        );
    }
    if !schema.is_empty() {
        row = row.child(
            div()
                .flex_shrink_0()
                .text_size(px(scale::FONT_SIZE_BADGE * zoom))
                .text_color(cx.theme().muted_foreground)
                .child(
                    Label::new(format!("{schema}."))
                        .id(format!("diagram-node-schema-{schema}-{name}"))
                        .text_color(cx.theme().muted_foreground),
                ),
        );
    }
    row.child(
        div()
            .min_w(px(0.))
            .flex_1()
            .truncate()
            .text_size(px(scale::FONT_SIZE_UI_LABEL * zoom))
            .font_semibold()
            .text_color(cx.theme().foreground)
            .child(Label::new(name.to_owned()).id(format!("diagram-node-title-{schema}-{name}"))),
    )
}

fn render_node_columns(
    table: &UiTableSummary,
    zoom: f32,
    expanded: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let fk_columns = fk_column_set(table);
    let column_count = table.columns.len();
    let mut list = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .px(px(6. * zoom))
        .py(px(6. * zoom))
        .gap(px(2. * zoom));

    let visible_limit = if expanded { column_count } else { MAX_VISIBLE_COLUMNS };
    for column in table.columns.iter().take(visible_limit) {
        let is_fk = fk_columns.contains(column.name.as_str());
        let row = render_column_row(table, column, (is_fk, zoom), cx);
        list = list.child(scoped(SharedString::from(column.name.clone()), row));
    }

    if column_count > MAX_VISIBLE_COLUMNS {
        let remaining = column_count - MAX_VISIBLE_COLUMNS;
        let toggle_key = format!("{}.{}", table.schema, table.name);
        let label = if expanded {
            "Show fewer columns".to_owned()
        } else {
            format!("+ {remaining} more columns")
        };
        list = list.child(
            div()
                .id(format!("diagram-toggle-cols-{}-{}", table.schema, table.name))
                .px(px(6. * zoom))
                .pt(px(2. * zoom))
                .text_size(px(scale::FONT_SIZE_BADGE * zoom))
                .text_color(cx.theme().link)
                .cursor_pointer()
                .on_mouse_down(gpui_kit::gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.schema_diagram_expanded_tables.remove(&toggle_key) {
                        this.schema_diagram_expanded_tables.insert(toggle_key.clone());
                    }
                    cx.notify();
                }))
                .child(label),
        );
    }
    list
}

fn render_column_row(
    table: &UiTableSummary,
    column: &UiSchemaColumn,
    (is_fk, zoom): (bool, f32),
    cx: &Context<QueryWorkbench>,
) -> impl IntoElement {
    let id_prefix = format!("{}-{}-{}", table.schema, table.name, column.name);
    let mut left = div().flex().items_center().gap(px(4. * zoom)).min_w(px(0.)).flex_1();
    if column.is_primary_key {
        left = left.child(constraint_pill(
            "PK",
            cx.theme().warning.alpha(0.18),
            cx.theme().warning,
            zoom,
        ));
    }
    if is_fk {
        left = left.child(constraint_pill(
            "FK",
            cx.theme().link.alpha(0.16),
            cx.theme().link,
            zoom,
        ));
    }
    if !column.nullable && !column.is_primary_key {
        left = left.child(constraint_pill(
            "NN",
            cx.theme().secondary,
            cx.theme().muted_foreground,
            zoom,
        ));
    }
    left = left.child(
        div()
            .min_w(px(0.))
            .flex_1()
            .truncate()
            .text_size(px(scale::FONT_SIZE_CAPTION * zoom))
            .text_color(cx.theme().foreground)
            .child(Label::new(column.name.clone()).id(format!("diagram-col-name-{id_prefix}"))),
    );

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(6. * zoom))
        .px(px(6. * zoom))
        .py(px(3. * zoom))
        .rounded(px(4. * zoom))
        .hover(|row| row.bg(cx.theme().table_hover))
        .child(left)
        .child(
            div()
                .flex_shrink_0()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(px(scale::FONT_SIZE_BADGE * zoom))
                .text_color(cx.theme().muted_foreground)
                .child(
                    Label::new(column.data_type.clone())
                        .id(format!("diagram-col-type-{id_prefix}"))
                        .text_color(cx.theme().muted_foreground),
                ),
        )
}

fn constraint_pill(text: &'static str, bg: Hsla, fg: Hsla, zoom: f32) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .px(px(4. * zoom))
        .py(px(1. * zoom))
        .rounded(px(3. * zoom))
        .bg(bg)
        .text_size(px((scale::FONT_SIZE_BADGE - 1.5) * zoom))
        .font_semibold()
        .text_color(fg)
        .child(text)
}

fn fk_column_set(table: &UiTableSummary) -> HashSet<&str> {
    table
        .foreign_keys
        .iter()
        .flat_map(|fk| fk.from_columns.iter().map(String::as_str))
        .collect()
}
