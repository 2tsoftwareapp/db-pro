use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, px, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _};

mod edges;
mod layout;
pub(in crate::query_workbench) mod node_drag;
pub(in crate::query_workbench) mod pan;
mod persistence;
mod relations;
mod table_node;
mod zoom;

use super::QueryWorkbench;
use edges::render_relation_edges;
use layout::{focused_table, DiagramLayout, CANVAS_HEIGHT, CANVAS_WIDTH};
use relations::render_relationships;
use table_node::NodeRenderContext;
use zoom::{adjust_zoom, scroll_zoom, DEFAULT_ZOOM, MAX_ZOOM, MIN_ZOOM};

impl QueryWorkbench {
    pub(super) fn render_schema_diagram(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((schema, table_name)) = self.schema_diagram_focus.as_ref() else {
            return div().into_any_element();
        };
        let Some(summary) = self.active_tab().query_schema.summary.as_ref() else {
            return div().into_any_element();
        };
        let Some(mut layout) = DiagramLayout::build(summary, schema, table_name) else {
            return div().into_any_element();
        };
        self.schema_diagram_nodes.restore(summary, &mut layout);
        let zoom = self.schema_diagram_zoom;
        let pan = self.schema_diagram_pan.offset();
        let focus = focused_table(summary, &layout);
        let node_context = NodeRenderContext {
            layout: &layout,
            focus,
            zoom,
            pan,
        };
        let nodes = layout
            .nodes
            .iter()
            .map(|node| {
                self.render_schema_diagram_node(&summary.table_details[node.table_index], *node, node_context, cx)
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        let edge_layer = render_relation_edges(&layout, zoom, pan, cx);
        let relationships = render_relationships(summary, &layout, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_3()
            .child(self.render_diagram_header(&focus.schema, &focus.name, &layout, zoom, cx))
            .child(self.render_diagram_layout_status(cx))
            .child(self.render_diagram_canvas(edge_layer, nodes, zoom, pan, cx))
            .child(relationships)
            .into_any_element()
    }

    fn render_diagram_header(
        &self,
        schema: &str,
        table: &str,
        layout: &DiagramLayout,
        zoom: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let helper = diagram_summary(layout);
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Label::new(format!("ER diagram · {schema}.{table}")))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(cx.theme().muted_foreground)
                            .child(Label::new(helper).text_color(cx.theme().muted_foreground)),
                    ),
            )
            .child(self.render_diagram_controls(zoom, cx))
            .child(
                Button::new("back-to-schema-overview")
                    .secondary()
                    .label("Table directory")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_diagram_focus = None;
                        cx.notify();
                    })),
            )
    }

    fn render_diagram_controls(&self, zoom: f32, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("diagram-zoom-out")
                    .secondary()
                    .label("−")
                    .accessibility_label("Zoom out")
                    .disabled(zoom <= MIN_ZOOM)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_diagram_zoom = adjust_zoom(this.schema_diagram_zoom, -0.1);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("diagram-zoom-reset")
                    .secondary()
                    .label(format!("{:.0}%", zoom * 100.))
                    .accessibility_label("Reset zoom")
                    .tooltip("Reset zoom · Middle-drag to pan · Drag a table name to move it")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_diagram_zoom = DEFAULT_ZOOM;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("diagram-zoom-in")
                    .secondary()
                    .label("+")
                    .accessibility_label("Zoom in")
                    .disabled(zoom >= MAX_ZOOM)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_diagram_zoom = adjust_zoom(this.schema_diagram_zoom, 0.1);
                        cx.notify();
                    })),
            )
    }

    fn render_diagram_layout_status(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        if let Some(error) = &self.schema_diagram_error {
            return div()
                .text_color(cx.theme().danger)
                .child(Label::new(error.clone()).text_color(cx.theme().danger))
                .into_any_element();
        }
        if self.schema_diagram_layout_save_request.is_some() {
            return div()
                .text_color(cx.theme().muted_foreground)
                .child(Label::new("Saving layout…").text_color(cx.theme().muted_foreground))
                .into_any_element();
        }
        if self.schema_diagram_layout_load_request.is_some() {
            return div()
                .text_color(cx.theme().muted_foreground)
                .child(Label::new("Loading saved layout…").text_color(cx.theme().muted_foreground))
                .into_any_element();
        }
        div().into_any_element()
    }

    fn render_diagram_canvas(
        &self,
        edge_layer: impl IntoElement,
        nodes: Vec<gpui_kit::AnyElement>,
        zoom: f32,
        pan: (f32, f32),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let canvas_width = CANVAS_WIDTH * zoom + pan.0.max(0.);
        let canvas_height = CANVAS_HEIGHT * zoom + pan.1.max(0.);
        div()
            .flex_1()
            .min_h(px(0.))
            .overflow_scrollbar()
            .on_pinch(cx.listener(|this, event: &gpui_kit::gpui::PinchEvent, _, cx| {
                this.schema_diagram_zoom = adjust_zoom(this.schema_diagram_zoom, event.delta);
                cx.notify();
            }))
            .on_scroll(cx.listener(|this, event: &gpui_kit::gpui::ScrollEvent, _, cx| {
                if event.modifiers.control || event.modifiers.platform {
                    let delta = event.delta.pixel_delta(px(16.)).y.as_f32();
                    this.schema_diagram_zoom = scroll_zoom(this.schema_diagram_zoom, delta);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_down(
                gpui_kit::gpui::MouseButton::Middle,
                cx.listener(|this, event: &gpui_kit::gpui::MouseDownEvent, _, cx| {
                    this.schema_diagram_pan.begin(event.position);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_up_out(
                gpui_kit::gpui::MouseButton::Middle,
                cx.listener(|this, _, _, _| this.schema_diagram_pan.end()),
            )
            .on_mouse_up(
                gpui_kit::gpui::MouseButton::Left,
                cx.listener(|this, _, _, _| this.finish_schema_diagram_drag()),
            )
            .on_mouse_up_out(
                gpui_kit::gpui::MouseButton::Left,
                cx.listener(|this, _, _, _| this.finish_schema_diagram_drag()),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui_kit::gpui::MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(gpui_kit::gpui::MouseButton::Middle) {
                    this.schema_diagram_pan.drag(event.position);
                    cx.notify();
                } else if event.pressed_button == Some(gpui_kit::gpui::MouseButton::Left)
                    && this.schema_diagram_nodes.drag(event.position)
                {
                    cx.notify();
                } else {
                    this.schema_diagram_pan.end();
                    this.finish_schema_diagram_drag();
                }
            }))
            .child(
                div().flex().justify_center().w_full().min_w(px(canvas_width)).child(
                    div()
                        .relative()
                        .flex_shrink_0()
                        .w(px(canvas_width))
                        .h(px(canvas_height))
                        .child(edge_layer)
                        .children(nodes),
                ),
            )
    }
}

fn diagram_summary(layout: &DiagramLayout) -> String {
    if layout.edges.is_empty() {
        return "No foreign-key relationships in this schema".to_owned();
    }
    let related_tables = layout.nodes.len().saturating_sub(1);
    if layout.omitted_tables > 0 || layout.omitted_edges > 0 {
        return format!(
            concat!("Showing {} links across {} tables · ", "omitted: {} tables, {} links"),
            layout.edges.len(),
            related_tables,
            layout.omitted_tables,
            layout.omitted_edges,
        );
    }
    format!("{} relationships · {related_tables} related tables", layout.edges.len())
}
