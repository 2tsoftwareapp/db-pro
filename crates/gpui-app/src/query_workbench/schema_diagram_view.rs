use crate::app::tokens;
use std::cell::Cell;

use db_pro_protocol::UiCommand;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _,
};
use gpui_kit::{
    canvas, div, point, px, quad, size, AnyElement, BorderStyle, Bounds, Context, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Pixels, Styled as _, Window,
};

use super::QueryWorkbench;
use edges::{compute_edge_routes, render_edge_labels, render_relation_edges};
use layout::{focused_table, DiagramLayout, CANVAS_HEIGHT, CANVAS_WIDTH, NODE_HEIGHT, NODE_WIDTH};
use minimap::render_minimap;
use relations::render_relationships;
use table_node::NodeRenderContext;
use zoom::{adjust_zoom, scroll_zoom, DEFAULT_ZOOM, MAX_ZOOM, MIN_ZOOM};

mod edges;
mod layout;
mod minimap;
pub(in crate::query_workbench) mod node_drag;
pub(in crate::query_workbench) mod pan;
mod persistence;
mod relations;
mod table_node;
mod zoom;

#[cfg(test)]
#[path = "schema_diagram_view/tests/schema_diagram_view_tests.rs"]
mod tests;

const DOT_GRID_STEP: f32 = 24.;
const FIT_VIEW_PADDING: f32 = 40.;

thread_local! {
    static DIAGRAM_VIEWPORT_SIZE: Cell<(f32, f32)> = const { Cell::new((900., 540.)) };
}

fn current_viewport_size() -> (f32, f32) {
    DIAGRAM_VIEWPORT_SIZE.with(Cell::get)
}

fn record_viewport_size(bounds: Bounds<Pixels>) {
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    if width >= 100. && height >= 100. {
        DIAGRAM_VIEWPORT_SIZE.with(|cell| cell.set((width, height)));
    }
}

fn set_diagram_pan(pan: &mut pan::DiagramPan, offset: (f32, f32)) {
    pan.reset();
    pan.begin(point(px(0.), px(0.)));
    pan.drag(point(px(offset.0), px(offset.1)));
    pan.end();
}

struct DiagramCanvasLayers {
    dot_grid: AnyElement,
    edge_layer: AnyElement,
    edge_labels: Vec<AnyElement>,
    nodes: Vec<AnyElement>,
    minimap: AnyElement,
    canvas_size: (f32, f32),
}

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
        let layers = self.build_diagram_layers(summary, &layout, (zoom, pan), cx);
        let relationships = render_relationships(summary, &layout, cx);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_3()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key.eq_ignore_ascii_case("escape") {
                    this.schema_diagram_focus = None;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(self.render_diagram_header(&focus.schema, &focus.name, &layout, zoom, cx))
            .child(self.render_diagram_layout_status(cx))
            .child(self.render_diagram_canvas(layers, cx))
            .child(relationships)
            .into_any_element()
    }

    fn build_diagram_layers(
        &self,
        summary: &db_pro_protocol::UiSchemaSummary,
        layout: &DiagramLayout,
        (zoom, pan): (f32, (f32, f32)),
        cx: &mut Context<Self>,
    ) -> DiagramCanvasLayers {
        let focus = focused_table(summary, layout);
        let node_context = NodeRenderContext {
            layout,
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
        let routes = compute_edge_routes(layout);
        let viewport = current_viewport_size();
        let canvas_size = (
            (CANVAS_WIDTH * zoom + pan.0.max(0.)).max(viewport.0),
            (CANVAS_HEIGHT * zoom + pan.1.max(0.)).max(viewport.1),
        );

        DiagramCanvasLayers {
            dot_grid: render_dot_grid(canvas_size, zoom, pan, cx).into_any_element(),
            edge_layer: render_relation_edges(&routes, zoom, pan, cx).into_any_element(),
            edge_labels: render_edge_labels(&routes, zoom, pan, cx),
            nodes,
            minimap: if self.schema_diagram_show_minimap {
                render_minimap(layout, zoom, pan, cx).into_any_element()
            } else {
                div().into_any_element()
            },
            canvas_size,
        }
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
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(Label::new(format!("ER diagram · {schema}.{table}")))
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child(Label::new(helper).text_color(cx.theme().muted_foreground)),
                    ),
            )
            .child(self.render_diagram_controls(zoom, cx))
            .child(
                Button::new("back-to-schema-overview")
                    .secondary()
                    .xsmall()
                    .icon(IconName::ArrowLeft)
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
            .child(self.render_zoom_controls(zoom, cx))
            .child(div().h(px(16.)).w(px(1.)).bg(cx.theme().border).mx(px(4.)))
            .child(self.render_layout_controls(cx))
    }

    fn render_zoom_controls(&self, zoom: f32, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("diagram-zoom-out")
                    .secondary()
                    .xsmall()
                    .icon(IconName::Minus)
                    .accessibility_label("Zoom out")
                    .tooltip("Zoom out")
                    .disabled(zoom <= MIN_ZOOM)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_diagram_zoom = adjust_zoom(this.schema_diagram_zoom, -0.1);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("diagram-zoom-reset")
                    .secondary()
                    .xsmall()
                    .label(format!("{:.0}%", zoom * 100.))
                    .accessibility_label("Reset zoom")
                    .tooltip("Reset zoom to 100% · Middle-drag to pan · Drag a table header to move")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_diagram_zoom = DEFAULT_ZOOM;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("diagram-zoom-in")
                    .secondary()
                    .xsmall()
                    .icon(IconName::Plus)
                    .accessibility_label("Zoom in")
                    .tooltip("Zoom in")
                    .disabled(zoom >= MAX_ZOOM)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_diagram_zoom = adjust_zoom(this.schema_diagram_zoom, 0.1);
                        cx.notify();
                    })),
            )
    }

    fn render_layout_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("diagram-fit-view")
                    .secondary()
                    .xsmall()
                    .icon(IconName::Maximize)
                    .label("Fit view")
                    .tooltip("Fit all tables in the current viewport")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.fit_schema_diagram_to_view();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("diagram-reset-layout")
                    .secondary()
                    .xsmall()
                    .icon(IconName::RotateCw)
                    .label("Reset layout")
                    .tooltip("Reset node positions, zoom, and pan to default layout")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reset_schema_diagram_layout();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("diagram-toggle-minimap")
                    .ghost()
                    .xsmall()
                    .selected(self.schema_diagram_show_minimap)
                    .icon(IconName::Map)
                    .label("Minimap")
                    .tooltip("Toggle minimap overlay")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_diagram_show_minimap = !this.schema_diagram_show_minimap;
                        cx.notify();
                    })),
            )
    }

    fn fit_schema_diagram_to_view(&mut self) {
        let Some((schema, table)) = self.schema_diagram_focus.as_ref() else {
            return;
        };
        let Some(summary) = self.tabs[self.active_tab_index].query_schema.summary.as_ref() else {
            return;
        };
        let Some(mut layout) = DiagramLayout::build(summary, schema, table) else {
            return;
        };
        self.schema_diagram_nodes.restore(summary, &mut layout);
        let (zoom, pan) = compute_fit_view(&layout, current_viewport_size());
        self.schema_diagram_zoom = zoom;
        self.schema_diagram_pan.set_zoom(zoom);
        set_diagram_pan(&mut self.schema_diagram_pan, pan);
    }

    fn reset_schema_diagram_layout(&mut self) {
        let Some((schema, table)) = self.schema_diagram_focus.clone() else {
            return;
        };
        let Some(summary) = self.tabs[self.active_tab_index].query_schema.summary.as_ref() else {
            return;
        };
        let Some(default_layout) = DiagramLayout::build(summary, &schema, &table) else {
            return;
        };
        let positions_json = match node_drag::DiagramNodeLayout::positions_json(summary, &default_layout) {
            Ok(json) => json,
            Err(error) => {
                self.schema_diagram_error = Some(format!("Could not reset diagram layout: {error}"));
                return;
            }
        };
        self.schema_diagram_nodes
            .restore_saved((&schema, &table), summary, &positions_json);
        self.schema_diagram_zoom = DEFAULT_ZOOM;
        self.schema_diagram_pan.set_zoom(DEFAULT_ZOOM);
        self.schema_diagram_pan.reset();
        self.schema_diagram_nodes.end_drag();
        self.schema_diagram_layout_load_request = None;

        let request_id = self.bridge.next_request_id();
        self.schema_diagram_layout_save_request = Some(request_id);
        self.schema_diagram_error = None;
        if let Err(error) = self.bridge.send(UiCommand::SaveSchemaDiagramLayout {
            request_id,
            connection_id: self.connection.id.clone(),
            schema,
            focus_table: table,
            positions_json,
        }) {
            self.schema_diagram_layout_save_request = None;
            self.schema_diagram_error = Some(format!("Could not save diagram layout: {error}"));
        }
    }

    fn render_diagram_layout_status(&self, cx: &mut Context<Self>) -> AnyElement {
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

    fn render_diagram_canvas(&self, layers: DiagramCanvasLayers, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport_probe = canvas(move |bounds, _, _| record_viewport_size(bounds), |_, _, _, _| ())
            .absolute()
            .inset_0();
        let (canvas_width, canvas_height) = layers.canvas_size;
        let surface = div()
            .relative()
            .flex_shrink_0()
            .w(px(canvas_width))
            .h(px(canvas_height))
            .child(layers.dot_grid)
            .child(layers.edge_layer)
            .children(layers.edge_labels)
            .children(layers.nodes);

        let scroll_canvas = self
            .bind_canvas_interactions(div().size_full(), cx)
            .overflow_scrollbar()
            .child(surface);

        div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .rounded(tokens::radius_md())
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .overflow_hidden()
            .child(viewport_probe)
            .child(scroll_canvas)
            .child(layers.minimap)
    }

    fn bind_canvas_interactions(&self, canvas_div: gpui_kit::Div, cx: &mut Context<Self>) -> gpui_kit::Div {
        canvas_div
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
                    this.schema_diagram_pan.set_zoom(this.schema_diagram_zoom);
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
    }
}

fn render_dot_grid(
    (canvas_width, canvas_height): (f32, f32),
    zoom: f32,
    pan: (f32, f32),
    cx: &Context<QueryWorkbench>,
) -> impl IntoElement {
    let dot_alpha = if cx.theme().is_dark() { 0.16 } else { 0.18 };
    let dot_color = cx.theme().muted_foreground.alpha(dot_alpha);

    canvas(
        |_, _, _| (),
        move |bounds, _, window: &mut Window, _| paint_dot_grid(bounds, dot_color, (zoom, pan), window),
    )
    .absolute()
    .left(px(0.))
    .top(px(0.))
    .w(px(canvas_width))
    .h(px(canvas_height))
}

fn paint_dot_grid(
    bounds: Bounds<Pixels>,
    dot_color: gpui_kit::Hsla,
    (zoom, pan): (f32, (f32, f32)),
    window: &mut Window,
) {
    let step = (DOT_GRID_STEP * zoom).max(12.);
    let diameter = (1.8 * zoom).clamp(1.2, 2.6);
    let radius = diameter * 0.5;
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    let start_x = pan.0.rem_euclid(step);
    let start_y = pan.1.rem_euclid(step);

    let mut y = start_y;
    while y < height {
        let mut x = start_x;
        while x < width {
            let dot_bounds = Bounds::new(
                point(bounds.origin.x + px(x - radius), bounds.origin.y + px(y - radius)),
                size(px(diameter), px(diameter)),
            );
            window.paint_quad(quad(
                dot_bounds,
                px(radius),
                dot_color,
                px(0.),
                dot_color,
                BorderStyle::Solid,
            ));
            x += step;
        }
        y += step;
    }
}

fn compute_fit_view(layout: &DiagramLayout, viewport: (f32, f32)) -> (f32, (f32, f32)) {
    if layout.nodes.is_empty() {
        return (DEFAULT_ZOOM, (0., 0.));
    }
    let min_x = layout.nodes.iter().map(|node| node.x).fold(f32::INFINITY, f32::min);
    let min_y = layout.nodes.iter().map(|node| node.y).fold(f32::INFINITY, f32::min);
    let max_x = layout
        .nodes
        .iter()
        .map(|node| node.x + NODE_WIDTH)
        .fold(f32::NEG_INFINITY, f32::max);
    let max_y = layout
        .nodes
        .iter()
        .map(|node| node.y + NODE_HEIGHT)
        .fold(f32::NEG_INFINITY, f32::max);

    let content_w = (max_x - min_x).max(NODE_WIDTH);
    let content_h = (max_y - min_y).max(NODE_HEIGHT);
    let avail_w = (viewport.0 - 2. * FIT_VIEW_PADDING).max(200.);
    let avail_h = (viewport.1 - 2. * FIT_VIEW_PADDING).max(160.);
    let zoom = (avail_w / content_w).min(avail_h / content_h).clamp(MIN_ZOOM, MAX_ZOOM);

    let center_x = (min_x + max_x) * 0.5;
    let center_y = (min_y + max_y) * 0.5;
    let pan = (viewport.0 * 0.5 - center_x * zoom, viewport.1 * 0.5 - center_y * zoom);
    (zoom, pan)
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
