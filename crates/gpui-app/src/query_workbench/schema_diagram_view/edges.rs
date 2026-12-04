use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{canvas, point, px, Context, IntoElement, PathBuilder, Styled as _, Window};

use super::super::QueryWorkbench;
use super::layout::{DiagramLayout, NODE_HEIGHT, NODE_WIDTH};

type CanvasPoint = (f32, f32);

struct EdgePath {
    start: CanvasPoint,
    end: CanvasPoint,
    control_a: CanvasPoint,
    control_b: CanvasPoint,
}

pub(super) fn render_relation_edges(
    layout: &DiagramLayout,
    zoom: f32,
    pan: (f32, f32),
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let paths = layout
        .edges
        .iter()
        .filter_map(|edge| edge_path(layout, edge))
        .collect::<Vec<_>>();
    let color = cx.theme().link;
    canvas(
        |_, _, _| (),
        move |bounds, _, window: &mut Window, _| paint_edges(&paths, color, bounds.origin, zoom, pan, window),
    )
    .absolute()
    .left(px(0.))
    .top(px(0.))
    .w(px(1100. * zoom + pan.0.max(0.)))
    .h(px(830. * zoom + pan.1.max(0.)))
}

fn edge_path(layout: &DiagramLayout, edge: &super::layout::RelationEdge) -> Option<EdgePath> {
    let source = layout.node(edge.source_index)?;
    let target = layout.node(edge.target_index)?;
    if edge.source_index == edge.target_index {
        return Some(EdgePath {
            start: (source.x + NODE_WIDTH, source.y + NODE_HEIGHT * 0.35),
            end: (target.x + NODE_WIDTH, target.y + NODE_HEIGHT * 0.65),
            control_a: (source.x + NODE_WIDTH + 44., source.y + NODE_HEIGHT * 0.35),
            control_b: (target.x + NODE_WIDTH + 44., target.y + NODE_HEIGHT * 0.65),
        });
    }
    let dx = target.x - source.x;
    let dy = target.y - source.y;
    if dx.abs() > dy.abs() {
        let source_is_left = dx > 0.;
        let start = (
            if source_is_left {
                source.x + NODE_WIDTH
            } else {
                source.x
            },
            source.y + NODE_HEIGHT / 2.,
        );
        let end = (
            if source_is_left {
                target.x
            } else {
                target.x + NODE_WIDTH
            },
            target.y + NODE_HEIGHT / 2.,
        );
        let middle_x = (start.0 + end.0) / 2.;
        Some(EdgePath {
            start,
            end,
            control_a: (middle_x, start.1),
            control_b: (middle_x, end.1),
        })
    } else {
        let source_is_above = dy > 0.;
        let start = (
            source.x + NODE_WIDTH / 2.,
            if source_is_above {
                source.y + NODE_HEIGHT
            } else {
                source.y
            },
        );
        let end = (
            target.x + NODE_WIDTH / 2.,
            if source_is_above {
                target.y
            } else {
                target.y + NODE_HEIGHT
            },
        );
        let middle_y = (start.1 + end.1) / 2.;
        Some(EdgePath {
            start,
            end,
            control_a: (start.0, middle_y),
            control_b: (end.0, middle_y),
        })
    }
}

fn paint_edges(
    paths: &[EdgePath],
    color: gpui_kit::Hsla,
    origin: gpui_kit::Point<gpui_kit::Pixels>,
    zoom: f32,
    pan: (f32, f32),
    window: &mut Window,
) {
    let mut path = PathBuilder::stroke(px(2. * zoom));
    for edge in paths {
        let start = origin + point(px(edge.start.0 * zoom + pan.0), px(edge.start.1 * zoom + pan.1));
        let end = origin + point(px(edge.end.0 * zoom + pan.0), px(edge.end.1 * zoom + pan.1));
        path.move_to(start);
        path.cubic_bezier_to(
            end,
            origin + point(px(edge.control_a.0 * zoom + pan.0), px(edge.control_a.1 * zoom + pan.1)),
            origin + point(px(edge.control_b.0 * zoom + pan.0), px(edge.control_b.1 * zoom + pan.1)),
        );
        paint_arrow_head(&mut path, origin, edge.start, edge.end, zoom, pan);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn paint_arrow_head(
    path: &mut PathBuilder,
    origin: gpui_kit::Point<gpui_kit::Pixels>,
    start: CanvasPoint,
    end: CanvasPoint,
    zoom: f32,
    pan: (f32, f32),
) {
    let wing_y = if end.1 >= start.1 { -7. } else { 7. };
    let tip = origin + point(px(end.0 * zoom + pan.0), px(end.1 * zoom + pan.1));
    for offset in [-5., 5.] {
        path.move_to(tip);
        path.line_to(origin + point(px((end.0 + offset) * zoom + pan.0), px((end.1 + wing_y) * zoom + pan.1)));
    }
}
