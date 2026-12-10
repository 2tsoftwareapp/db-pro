use crate::app::tokens;
use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{label::Label, ActiveTheme as _};
use gpui_kit::{
    canvas, div, point, px, quad, size, BorderStyle, Bounds, Context, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, PathBuilder, Pixels, Point, Styled as _, Window,
};

use super::super::QueryWorkbench;
use super::layout::{DiagramLayout, CANVAS_HEIGHT, CANVAS_WIDTH, NODE_WIDTH};
use super::{current_viewport_size, set_diagram_pan};

pub(super) const MINIMAP_WIDTH: f32 = 180.;
pub(super) const MINIMAP_HEIGHT: f32 = 136.;
const MINIMAP_PADDING: f32 = 8.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MinimapProjection {
    pub(super) world_origin: (f32, f32),
    pub(super) scale: f32,
    pub(super) offset: (f32, f32),
}

impl MinimapProjection {
    pub(super) fn from_layout(layout: &DiagramLayout) -> Self {
        let mut min_x = 0.0_f32;
        let mut min_y = 0.0_f32;
        let mut max_x = CANVAS_WIDTH;
        let mut max_y = CANVAS_HEIGHT;

        for node in &layout.nodes {
            min_x = min_x.min(node.x);
            min_y = min_y.min(node.y);
            max_x = max_x.max(node.x + NODE_WIDTH);
            max_y = max_y.max(node.y + node.height);
        }

        let world_w = (max_x - min_x).max(1.);
        let world_h = (max_y - min_y).max(1.);
        let scale =
            ((MINIMAP_WIDTH - 2. * MINIMAP_PADDING) / world_w).min((MINIMAP_HEIGHT - 2. * MINIMAP_PADDING) / world_h);
        let offset_x = (MINIMAP_WIDTH - world_w * scale) * 0.5;
        let offset_y = (MINIMAP_HEIGHT - world_h * scale) * 0.5;

        Self {
            world_origin: (min_x, min_y),
            scale,
            offset: (offset_x, offset_y),
        }
    }

    pub(super) fn world_to_mini(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.offset.0 + (x - self.world_origin.0) * self.scale,
            self.offset.1 + (y - self.world_origin.1) * self.scale,
        )
    }

    pub(super) fn mini_to_world(self, mx: f32, my: f32) -> (f32, f32) {
        (
            self.world_origin.0 + (mx - self.offset.0) / self.scale,
            self.world_origin.1 + (my - self.offset.1) / self.scale,
        )
    }

    pub(super) fn viewport_rect(self, viewport: (f32, f32), zoom: f32, pan: (f32, f32)) -> (f32, f32, f32, f32) {
        let safe_zoom = zoom.max(0.1);
        let wx0 = -pan.0 / safe_zoom;
        let wy0 = -pan.1 / safe_zoom;
        let wx1 = wx0 + viewport.0 / safe_zoom;
        let wy1 = wy0 + viewport.1 / safe_zoom;

        let (mx0, my0) = self.world_to_mini(wx0, wy0);
        let (mx1, my1) = self.world_to_mini(wx1, wy1);

        let left = mx0.clamp(2., MINIMAP_WIDTH - 10.);
        let top = my0.clamp(2., MINIMAP_HEIGHT - 10.);
        let right = mx1.clamp(left + 8., MINIMAP_WIDTH - 2.);
        let bottom = my1.clamp(top + 8., MINIMAP_HEIGHT - 2.);
        (left, top, right - left, bottom - top)
    }
}

#[derive(Clone)]
struct MinimapSnapshot {
    nodes: Vec<(f32, f32, f32, bool)>,
    edges: Vec<((f32, f32), (f32, f32))>,
    projection: MinimapProjection,
    viewport_rect: (f32, f32, f32, f32),
}

#[derive(Clone, Copy)]
struct MinimapPalette {
    edge: Hsla,
    node_bg: Hsla,
    node_border: Hsla,
    focus_bg: Hsla,
    focus_border: Hsla,
    viewport_bg: Hsla,
    viewport_border: Hsla,
}

impl MinimapSnapshot {
    fn build(layout: &DiagramLayout, zoom: f32, pan: (f32, f32)) -> Self {
        let projection = MinimapProjection::from_layout(layout);
        let nodes = layout
            .nodes
            .iter()
            .map(|node| (node.x, node.y, node.height, node.table_index == layout.focus_index))
            .collect();
        let edges = layout
            .edges
            .iter()
            .filter_map(|edge| {
                let src = layout.node(edge.source_index)?;
                let tgt = layout.node(edge.target_index)?;
                Some((
                    (src.x + NODE_WIDTH * 0.5, src.y + src.height * 0.5),
                    (tgt.x + NODE_WIDTH * 0.5, tgt.y + tgt.height * 0.5),
                ))
            })
            .collect();
        let viewport_rect = projection.viewport_rect(current_viewport_size(), zoom, pan);
        Self {
            nodes,
            edges,
            projection,
            viewport_rect,
        }
    }
}

pub(super) fn render_minimap(
    layout: &DiagramLayout,
    zoom: f32,
    pan: (f32, f32),
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let snapshot = MinimapSnapshot::build(layout, zoom, pan);
    let projection = snapshot.projection;
    let palette = minimap_palette(cx);
    let bounds_cell: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
    let prepaint_bounds = Rc::clone(&bounds_cell);
    let down_bounds = Rc::clone(&bounds_cell);
    let move_bounds = Rc::clone(&bounds_cell);

    let plot = div()
        .w(px(MINIMAP_WIDTH))
        .h(px(MINIMAP_HEIGHT))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                pan_to_minimap_point(this, event.position, down_bounds.get(), projection);
                cx.stop_propagation();
                cx.notify();
            }),
        )
        .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            if event.pressed_button == Some(MouseButton::Left) {
                pan_to_minimap_point(this, event.position, move_bounds.get(), projection);
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .on_mouse_up(MouseButton::Left, cx.listener(|_, _, _, cx| cx.stop_propagation()))
        .child(
            canvas(
                move |bounds, _, _| prepaint_bounds.set(bounds),
                move |bounds, _, window, _| paint_minimap(&snapshot, palette, bounds.origin, window),
            )
            .w(px(MINIMAP_WIDTH))
            .h(px(MINIMAP_HEIGHT)),
        );

    div()
        .absolute()
        .right(px(12.))
        .bottom(px(12.))
        .flex()
        .flex_col()
        .rounded(tokens::radius_md())
        .overflow_hidden()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover.alpha(0.92))
        .shadow_md()
        .child(render_minimap_header(zoom, cx))
        .child(plot)
}

fn render_minimap_header(zoom: f32, cx: &Context<QueryWorkbench>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(8.))
        .py(px(4.))
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().table_head.alpha(0.7))
        .text_size(tokens::text_badge())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new("Minimap").text_color(cx.theme().muted_foreground))
        .child(Label::new(format!("{:.0}%", zoom * 100.)).text_color(cx.theme().muted_foreground))
}

fn minimap_palette(cx: &Context<QueryWorkbench>) -> MinimapPalette {
    MinimapPalette {
        edge: cx.theme().muted_foreground.alpha(0.35),
        node_bg: cx.theme().secondary,
        node_border: cx.theme().border,
        focus_bg: cx.theme().primary.alpha(0.85),
        focus_border: cx.theme().primary,
        viewport_bg: cx.theme().primary.alpha(0.12),
        viewport_border: cx.theme().primary.alpha(0.85),
    }
}

fn paint_minimap(snapshot: &MinimapSnapshot, palette: MinimapPalette, origin: Point<Pixels>, window: &mut Window) {
    let proj = snapshot.projection;
    let mut edge_path = PathBuilder::stroke(px(1.));
    for &(start, end) in &snapshot.edges {
        let (sx, sy) = proj.world_to_mini(start.0, start.1);
        let (ex, ey) = proj.world_to_mini(end.0, end.1);
        edge_path.move_to(origin + point(px(sx), px(sy)));
        edge_path.line_to(origin + point(px(ex), px(ey)));
    }
    if let Ok(path) = edge_path.build() {
        window.paint_path(path, palette.edge);
    }

    let mini_w = (NODE_WIDTH * proj.scale).max(6.);
    for &(nx, ny, nh, is_focus) in &snapshot.nodes {
        let (mx, my) = proj.world_to_mini(nx, ny);
        let mini_h = (nh * proj.scale).max(5.);
        let bounds = Bounds::new(origin + point(px(mx), px(my)), size(px(mini_w), px(mini_h)));
        let (bg, border) = if is_focus {
            (palette.focus_bg, palette.focus_border)
        } else {
            (palette.node_bg, palette.node_border)
        };
        window.paint_quad(quad(bounds, px(2.5), bg, px(1.), border, BorderStyle::Solid));
    }

    let (vx, vy, vw, vh) = snapshot.viewport_rect;
    let vp_bounds = Bounds::new(origin + point(px(vx), px(vy)), size(px(vw), px(vh)));
    window.paint_quad(quad(
        vp_bounds,
        px(3.),
        palette.viewport_bg,
        px(1.5),
        palette.viewport_border,
        BorderStyle::Solid,
    ));
}

fn pan_to_minimap_point(
    workbench: &mut QueryWorkbench,
    position: Point<Pixels>,
    bounds: Bounds<Pixels>,
    projection: MinimapProjection,
) {
    if bounds.size.width.as_f32() <= 1. || bounds.size.height.as_f32() <= 1. {
        return;
    }
    let mx = (position.x - bounds.origin.x).as_f32().clamp(0., MINIMAP_WIDTH);
    let my = (position.y - bounds.origin.y).as_f32().clamp(0., MINIMAP_HEIGHT);
    let (wx, wy) = projection.mini_to_world(mx, my);
    let viewport = current_viewport_size();
    let zoom = workbench.schema_diagram_zoom;
    let target_pan = (viewport.0 * 0.5 - wx * zoom, viewport.1 * 0.5 - wy * zoom);
    workbench.schema_diagram_pan.set_zoom(zoom);
    set_diagram_pan(&mut workbench.schema_diagram_pan, target_pan);
}
