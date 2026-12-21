use crate::app::tokens;
use std::collections::HashMap;

use gpui_kit::component::{label::Label, ActiveTheme as _};
use gpui_kit::{
    canvas, div, point, px, size, AnyElement, Bounds, Context, Hsla, IntoElement, ParentElement as _, PathBuilder,
    Pixels, Point, Styled as _, Window,
};

use super::super::QueryWorkbench;
use super::layout::{DiagramLayout, RelationEdge, TableNode, CANVAS_HEIGHT, CANVAS_WIDTH, NODE_WIDTH};

pub(super) type CanvasPoint = (f32, f32);

#[derive(Clone, Debug, PartialEq)]
pub(super) struct EdgeRoute {
    pub(super) start: CanvasPoint,
    pub(super) end: CanvasPoint,
    pub(super) control_a: CanvasPoint,
    pub(super) control_b: CanvasPoint,
    pub(super) midpoint: CanvasPoint,
    pub(super) label: String,
}

#[derive(Clone, Copy)]
struct EdgeSlot {
    index: usize,
    count: usize,
}

#[derive(Clone, Copy)]
struct PaintTransform {
    origin: Point<Pixels>,
    zoom: f32,
    pan: (f32, f32),
}

impl PaintTransform {
    fn to_screen(self, pt: CanvasPoint) -> Point<Pixels> {
        self.origin + point(px(pt.0 * self.zoom + self.pan.0), px(pt.1 * self.zoom + self.pan.1))
    }
}

pub(super) fn compute_edge_routes(layout: &DiagramLayout) -> Vec<EdgeRoute> {
    let mut pair_totals: HashMap<(usize, usize), usize> = HashMap::new();
    for edge in &layout.edges {
        let key = unordered_pair(edge.source_index, edge.target_index);
        *pair_totals.entry(key).or_insert(0) += 1;
    }

    let mut pair_seen: HashMap<(usize, usize), usize> = HashMap::new();
    layout
        .edges
        .iter()
        .filter_map(|edge| {
            let key = unordered_pair(edge.source_index, edge.target_index);
            let index = *pair_seen.entry(key).or_insert(0);
            *pair_seen.get_mut(&key)? += 1;
            let count = pair_totals.get(&key).copied().unwrap_or(1);
            build_edge_route(layout, edge, EdgeSlot { index, count })
        })
        .collect()
}

#[derive(Clone, Copy)]
struct EdgePalette {
    color: Hsla,
    halo_bg: Hsla,
}

pub(super) fn render_relation_edges(
    routes: &[EdgeRoute],
    zoom: f32,
    pan: (f32, f32),
    cx: &Context<QueryWorkbench>,
) -> impl IntoElement {
    let owned_routes = routes.to_vec();
    let palette = EdgePalette {
        color: cx.theme().link,
        halo_bg: cx.theme().background,
    };
    canvas(
        |_, _, _| (),
        move |bounds, _, window: &mut Window, _| {
            let xform = PaintTransform {
                origin: bounds.origin,
                zoom,
                pan,
            };
            paint_edges(&owned_routes, palette, xform, window);
        },
    )
    .absolute()
    .left(px(0.))
    .top(px(0.))
    .w(px(CANVAS_WIDTH * zoom + pan.0.max(0.)))
    .h(px(CANVAS_HEIGHT * zoom + pan.1.max(0.)))
}

pub(super) fn render_edge_labels(
    routes: &[EdgeRoute],
    zoom: f32,
    pan: (f32, f32),
    cx: &Context<QueryWorkbench>,
) -> Vec<AnyElement> {
    let pill_bg = cx.theme().popover.alpha(0.92);
    let border_color = cx.theme().border;
    let text_color = cx.theme().muted_foreground;

    routes
        .iter()
        .enumerate()
        .map(|(index, route)| {
            let text_len = route.label.chars().count() as f32;
            let est_width = (text_len * 5.6 * zoom + 14. * zoom).clamp(48., 220.);
            let pill_height = (18. * zoom).max(14.);
            let left = route.midpoint.0 * zoom + pan.0 - est_width * 0.5;
            let top = route.midpoint.1 * zoom + pan.1 - pill_height * 0.5;

            div()
                .absolute()
                .left(px(left))
                .top(px(top))
                .px(px(6. * zoom))
                .py(px(1.5 * zoom))
                .rounded(tokens::radius_full())
                .border_1()
                .border_color(border_color)
                .bg(pill_bg)
                .shadow_sm()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(px((db_pro_design_tokens::FONT_SIZE_BADGE * zoom).max(8.5)))
                .text_color(text_color)
                .child(
                    Label::new(route.label.clone())
                        .id(format!("diagram-edge-label-{index}"))
                        .text_color(text_color),
                )
                .into_any_element()
        })
        .collect()
}

fn build_edge_route(layout: &DiagramLayout, edge: &RelationEdge, slot: EdgeSlot) -> Option<EdgeRoute> {
    let source = layout.node(edge.source_index)?;
    let target = layout.node(edge.target_index)?;
    let offset = (slot.index as f32 - (slot.count as f32 - 1.) * 0.5) * 24.;

    let (start, end, control_a, control_b) = if edge.source_index == edge.target_index {
        self_loop_geometry(source, slot.index)
    } else {
        between_nodes_geometry(source, target, offset)
    };

    let midpoint = cubic_midpoint(start, control_a, control_b, end);
    Some(EdgeRoute {
        start,
        end,
        control_a,
        control_b,
        midpoint,
        label: format_edge_label(edge),
    })
}

fn self_loop_geometry(node: TableNode, slot_index: usize) -> (CanvasPoint, CanvasPoint, CanvasPoint, CanvasPoint) {
    let shift = slot_index as f32 * 22.;
    let start = (node.x + NODE_WIDTH, node.y + node.height * 0.34 + shift * 0.25);
    let end = (node.x + NODE_WIDTH, node.y + node.height * 0.66 + shift * 0.25);
    let reach = 56. + shift;
    (
        start,
        end,
        (node.x + NODE_WIDTH + reach, start.1),
        (node.x + NODE_WIDTH + reach, end.1),
    )
}

fn between_nodes_geometry(
    source: TableNode,
    target: TableNode,
    offset: f32,
) -> (CanvasPoint, CanvasPoint, CanvasPoint, CanvasPoint) {
    let dx = target.x - source.x;
    let dy = target.y - source.y;
    if dx.abs() >= dy.abs() * 0.85 {
        let left_to_right = dx >= 0.;
        let start_x = if left_to_right { source.x + NODE_WIDTH } else { source.x };
        let end_x = if left_to_right { target.x } else { target.x + NODE_WIDTH };
        let start_y = (source.y + source.height * 0.5 + offset).clamp(source.y + 44., source.y + source.height - 24.);
        let end_y = (target.y + target.height * 0.5 + offset).clamp(target.y + 44., target.y + target.height - 24.);
        let handle = ((end_x - start_x).abs() * 0.45).clamp(38., 124.);
        let dir = if left_to_right { 1. } else { -1. };
        return (
            (start_x, start_y),
            (end_x, end_y),
            (start_x + dir * handle, start_y),
            (end_x - dir * handle, end_y),
        );
    }

    let top_to_bottom = dy >= 0.;
    let start_y = if top_to_bottom {
        source.y + source.height
    } else {
        source.y
    };
    let end_y = if top_to_bottom {
        target.y
    } else {
        target.y + target.height
    };
    let start_x = (source.x + NODE_WIDTH * 0.5 + offset).clamp(source.x + 28., source.x + NODE_WIDTH - 28.);
    let end_x = (target.x + NODE_WIDTH * 0.5 + offset).clamp(target.x + 28., target.x + NODE_WIDTH - 28.);
    let handle = ((end_y - start_y).abs() * 0.45).clamp(38., 124.);
    let dir = if top_to_bottom { 1. } else { -1. };
    (
        (start_x, start_y),
        (end_x, end_y),
        (start_x, start_y + dir * handle),
        (end_x, end_y - dir * handle),
    )
}

fn cubic_midpoint(p0: CanvasPoint, p1: CanvasPoint, p2: CanvasPoint, p3: CanvasPoint) -> CanvasPoint {
    (
        0.125 * p0.0 + 0.375 * p1.0 + 0.375 * p2.0 + 0.125 * p3.0,
        0.125 * p0.1 + 0.375 * p1.1 + 0.375 * p2.1 + 0.125 * p3.1,
    )
}

fn paint_edges(routes: &[EdgeRoute], palette: EdgePalette, xform: PaintTransform, window: &mut Window) {
    let mut strokes = PathBuilder::stroke(px(1.75 * xform.zoom));
    let mut arrows = PathBuilder::fill();

    for route in routes {
        let start = xform.to_screen(route.start);
        let end = xform.to_screen(route.end);
        strokes.move_to(start);
        strokes.cubic_bezier_to(end, xform.to_screen(route.control_a), xform.to_screen(route.control_b));
        append_arrow_triangle(&mut arrows, route.control_b, route.end, xform);
    }

    if let Ok(path) = strokes.build() {
        window.paint_path(path, palette.color.alpha(0.82));
    }
    if let Ok(arrow_path) = arrows.build() {
        window.paint_path(arrow_path, palette.color);
    }
    for route in routes {
        paint_source_anchor(route.start, palette, xform, window);
    }
}

fn append_arrow_triangle(arrows: &mut PathBuilder, control_b: CanvasPoint, end: CanvasPoint, xform: PaintTransform) {
    let tx = end.0 - control_b.0;
    let ty = end.1 - control_b.1;
    let len = (tx * tx + ty * ty).sqrt();
    let (ux, uy) = if len > 0.001 { (tx / len, ty / len) } else { (1., 0.) };
    let (px_n, py_n) = (-uy, ux);
    let arrow_len = 9.0;
    let arrow_half_w = 4.2;

    let tip = xform.to_screen(end);
    let left = xform.to_screen((
        end.0 - ux * arrow_len + px_n * arrow_half_w,
        end.1 - uy * arrow_len + py_n * arrow_half_w,
    ));
    let right = xform.to_screen((
        end.0 - ux * arrow_len - px_n * arrow_half_w,
        end.1 - uy * arrow_len - py_n * arrow_half_w,
    ));
    arrows.move_to(tip);
    arrows.line_to(left);
    arrows.line_to(right);
    arrows.line_to(tip);
}

fn paint_source_anchor(start: CanvasPoint, palette: EdgePalette, xform: PaintTransform, window: &mut Window) {
    let center = xform.to_screen(start);
    let r = 3.2 * xform.zoom;
    let bounds = Bounds::new(point(center.x - px(r), center.y - px(r)), size(px(r * 2.), px(r * 2.)));
    window.paint_quad(gpui_kit::quad(
        bounds,
        px(r),
        palette.halo_bg,
        px(1.5 * xform.zoom),
        palette.color,
        gpui_kit::BorderStyle::Solid,
    ));
}

fn format_edge_label(edge: &RelationEdge) -> String {
    if !edge.source_columns.is_empty() && !edge.target_columns.is_empty() {
        let from = compact_col_list(&edge.source_columns);
        let to = compact_col_list(&edge.target_columns);
        return format!("N:1 {from} → {to}");
    }
    truncate_label(&edge.name, 20)
}

fn compact_col_list(columns: &[String]) -> String {
    truncate_label(&columns.join(","), 14)
}

fn truncate_label(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

fn unordered_pair(a: usize, b: usize) -> (usize, usize) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}
