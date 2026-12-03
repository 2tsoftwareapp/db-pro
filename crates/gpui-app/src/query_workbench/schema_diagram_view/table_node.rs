use gpui_kit::component::{
    ActiveTheme as _,
    button::{Button, ButtonVariants},
    label::Label,
};
use gpui_kit::{Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, div, px};

use super::super::QueryWorkbench;
use super::layout::{DiagramLayout, NODE_HEIGHT, NODE_WIDTH, TableNode};

#[derive(Clone, Copy)]
pub(super) struct NodeRenderContext<'a> {
    pub(super) layout: &'a DiagramLayout,
    pub(super) focus: &'a db_pro_protocol::UiTableSummary,
    pub(super) zoom: f32,
    pub(super) pan: (f32, f32),
}

impl QueryWorkbench {
    pub(super) fn render_schema_diagram_node(
        &self,
        table: &db_pro_protocol::UiTableSummary,
        node: TableNode,
        context: NodeRenderContext<'_>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let NodeRenderContext {
            layout,
            focus,
            zoom,
            pan,
        } = context;
        let schema = table.schema.clone();
        let name = table.name.clone();
        let focus_schema = focus.schema.clone();
        let focus_table = focus.name.clone();
        let drag_schema = schema.clone();
        let drag_name = name.clone();
        let column_count = table.columns.len();
        let mut fields = table
            .columns
            .iter()
            .take(5)
            .fold(div().flex().flex_col().gap_1(), |fields, column| {
                let key = if column.is_primary_key { " · PK" } else { "" };
                fields.child(
                    div()
                        .flex()
                        .justify_between()
                        .gap_2()
                        .child(Label::new(column.name.clone()))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child(Label::new(format!("{}{key}", column.data_type))),
                        ),
                )
            });
        if column_count > 5 {
            fields = fields.child(
                div()
                    .text_size(px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new(format!("+ {} more columns", column_count - 5))),
            );
        }
        let is_focus = node.table_index == layout.focus_index;
        div()
            .absolute()
            .left(px(node.x * zoom + pan.0))
            .top(px(node.y * zoom + pan.1))
            .flex()
            .flex_col()
            .gap(px(8. * zoom))
            .p(px(12. * zoom))
            .text_size(px(14. * zoom))
            .w(px(NODE_WIDTH * zoom))
            .h(px(NODE_HEIGHT * zoom))
            .border_1()
            .border_color(if is_focus { cx.theme().accent } else { cx.theme().border })
            .bg(cx.theme().background)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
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
                            .child(Label::new(format!("{schema}.{name}"))),
                    )
                    .child(
                        Button::new(format!("diagram-view-rows-{schema}-{name}"))
                            .secondary()
                            .label("View rows")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_table_preview(schema.clone(), name.clone(), window, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(fields)
    }
}
