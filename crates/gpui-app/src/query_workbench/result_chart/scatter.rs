//! Scatter plot rendering and linear-axis math helpers for result charts.

use db_pro_core::domain::chart_engine::ChartPoint;
use gpui_kit::component::{
    plot::{
        label::{TEXT_GAP, TEXT_SIZE},
        scale::{Scale, ScaleLinear},
        tooltip::{CrossLine, Dot, Tooltip, TooltipState},
        AxisLabelSide, AxisText, Grid, IntoPlot, Plot, PlotAxis,
    },
    ActiveTheme as _, Theme,
};
use gpui_kit::{
    point, px, quad, size, AnyElement, App, BorderStyle, Bounds, ElementId, Hsla, IntoElement as _, Pixels, Point,
    SharedString, Window,
};

use super::{series_color, series_index_map, series_palette};

pub(super) const PLOT_LEFT_GUTTER: f32 = 46.0;
pub(super) const PLOT_BOTTOM_GUTTER: f32 = TEXT_SIZE + TEXT_GAP * 4.0;
pub(super) const PLOT_TOP_PAD: f32 = 12.0;
pub(super) const PLOT_RIGHT_PAD: f32 = 14.0;

const SCATTER_DOT_SIZE: f32 = 8.0;
const SCATTER_HIT_RADIUS: f32 = 18.0;

#[derive(Clone)]
struct ScatterDatum {
    x: f64,
    y: f64,
    x_label: String,
    series: String,
    color: Hsla,
}

#[derive(IntoPlot)]
pub(super) struct ScatterPlot {
    id: ElementId,
    data: Vec<ScatterDatum>,
    x_domain: (f64, f64),
    y_domain: (f64, f64),
    x_name: SharedString,
    y_name: SharedString,
}

impl ScatterPlot {
    pub(super) fn new(
        points: &[ChartPoint],
        x_name: impl Into<SharedString>,
        y_name: impl Into<SharedString>,
        theme: &Theme,
    ) -> Self {
        let palette = series_palette(theme);
        let series_map = series_index_map(points);
        let data: Vec<ScatterDatum> = points
            .iter()
            .map(|p| ScatterDatum {
                x: p.x,
                y: p.y,
                x_label: p.label.clone(),
                series: p.series.clone(),
                color: series_color(&p.series, &palette, &series_map),
            })
            .collect();
        let x_domain = padded_extent(data.iter().map(|d| d.x));
        let y_domain = padded_extent(data.iter().map(|d| d.y));
        Self {
            id: ElementId::Name("result-scatter-plot".into()),
            data,
            x_domain,
            y_domain,
            x_name: x_name.into(),
            y_name: y_name.into(),
        }
    }

    fn scales(&self, bounds: Bounds<Pixels>) -> (ScaleLinear<f64>, ScaleLinear<f64>, f32, f32) {
        let width = bounds.size.width.as_f32();
        let height = bounds.size.height.as_f32();
        let plot_left = PLOT_LEFT_GUTTER.min((width * 0.25).max(24.0));
        let plot_right = (width - PLOT_RIGHT_PAD).max(plot_left + 1.0);
        let plot_bottom = (height - PLOT_BOTTOM_GUTTER).max(PLOT_TOP_PAD + 1.0);
        let x_scale = ScaleLinear::new([self.x_domain.0, self.x_domain.1], [plot_left, plot_right]);
        let y_scale = ScaleLinear::new([self.y_domain.0, self.y_domain.1], [plot_bottom, PLOT_TOP_PAD]);
        (x_scale, y_scale, plot_left, plot_bottom)
    }

    fn point_pixel(
        &self,
        d: &ScatterDatum,
        x_scale: &ScaleLinear<f64>,
        y_scale: &ScaleLinear<f64>,
    ) -> Option<Point<Pixels>> {
        let px_x = x_scale.tick(&d.x)?;
        let px_y = y_scale.tick(&d.y)?;
        Some(point(px(px_x), px(px_y)))
    }

    fn paint_axes_and_grid(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let (x_scale, y_scale, plot_left, plot_bottom) = self.scales(bounds);
        let x_ticks = linear_ticks(self.x_domain, 5);
        let y_ticks = linear_ticks(self.y_domain, 5);

        let grid_x: Vec<Pixels> = x_ticks.iter().filter_map(|v| x_scale.tick(v)).map(px).collect();
        let grid_y: Vec<Pixels> = y_ticks.iter().filter_map(|v| y_scale.tick(v)).map(px).collect();
        Grid::new()
            .x(grid_x)
            .y(grid_y)
            .stroke(cx.theme().chart_grid)
            .dash_array(&[px(3.), px(3.)])
            .paint(&bounds, window);

        let muted = cx.theme().muted_foreground;
        let x_labels = x_ticks.iter().filter_map(|v| {
            let pos = x_scale.tick(v)?;
            Some(AxisText::new(format_compact_number(*v), px(pos), muted).align(gpui_kit::TextAlign::Center))
        });
        let y_labels = y_ticks.iter().filter_map(|v| {
            let pos = y_scale.tick(v)?;
            Some(AxisText::new(format_compact_number(*v), px(pos), muted).align(gpui_kit::TextAlign::Right))
        });
        PlotAxis::new()
            .stroke(cx.theme().border)
            .x(px(plot_bottom))
            .x_label(x_labels)
            .y(px(plot_left))
            .y_axis(true)
            .y_label_side(AxisLabelSide::Start)
            .y_label(y_labels)
            .paint(&bounds, window, cx);
    }
}

impl Plot for ScatterPlot {
    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        if self.data.is_empty() {
            return;
        }
        self.paint_axes_and_grid(bounds, window, cx);
        let (x_scale, y_scale, _, _) = self.scales(bounds);
        let radius = px(SCATTER_DOT_SIZE / 2.0);
        let border = cx.theme().background;
        for d in &self.data {
            if let Some(pos) = self.point_pixel(d, &x_scale, &y_scale) {
                let top_left = bounds.origin + point(pos.x - radius, pos.y - radius);
                window.paint_quad(quad(
                    gpui_kit::bounds(top_left, size(px(SCATTER_DOT_SIZE), px(SCATTER_DOT_SIZE))),
                    radius,
                    d.color.opacity(0.85),
                    px(1.0),
                    border,
                    BorderStyle::default(),
                ));
            }
        }
    }

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn tooltip_state(&self, position: Point<Pixels>, bounds: Bounds<Pixels>, _: &App) -> Option<TooltipState> {
        let (x_scale, y_scale, plot_left, plot_bottom) = self.scales(bounds);
        let cursor_x = position.x.as_f32();
        let cursor_y = position.y.as_f32();
        if cursor_x < plot_left || cursor_y > plot_bottom {
            return None;
        }
        let max_dist_sq = SCATTER_HIT_RADIUS * SCATTER_HIT_RADIUS;
        let mut best: Option<(usize, f32, Point<Pixels>)> = None;
        for (idx, d) in self.data.iter().enumerate() {
            let Some(pt) = self.point_pixel(d, &x_scale, &y_scale) else {
                continue;
            };
            let dx = pt.x.as_f32() - cursor_x;
            let dy = pt.y.as_f32() - cursor_y;
            let dist_sq = dx * dx + dy * dy;
            if dist_sq <= max_dist_sq && best.is_none_or(|(_, best_d, _)| dist_sq < best_d) {
                best = Some((idx, dist_sq, pt));
            }
        }
        let (idx, _, pt) = best?;
        Some(TooltipState::new(idx, pt, vec![pt]))
    }

    fn tooltip(
        &self,
        state: &TooltipState,
        cursor: Point<Pixels>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let d = self.data.get(state.index)?;
        let dot = *state.dots.first()?;
        let (_, _, _, plot_bottom) = self.scales(bounds);
        let title = if d.series.is_empty() {
            format!("{}: {}", self.x_name, d.x_label)
        } else {
            format!("{} · {}", d.series, d.x_label)
        };
        Some(
            Tooltip::new(cursor, bounds.size)
                .gap(px(8.))
                .cross_line(CrossLine::new(state.cross_line).both().height(plot_bottom))
                .dots(Some(
                    Dot::new(dot)
                        .size(px(10.))
                        .halo(px(20.))
                        .stroke(cx.theme().background)
                        .fill(d.color),
                ))
                .title(title)
                .row(d.color, self.y_name.clone(), format_compact_number(d.y))
                .into_any_element(),
        )
    }
}

pub(super) fn padded_extent(values: impl Iterator<Item = f64>) -> (f64, f64) {
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in values {
        if v.is_finite() {
            min = min.min(v);
            max = max.max(v);
        }
    }
    if !min.is_finite() || !max.is_finite() {
        return (0.0, 1.0);
    }
    if (max - min).abs() < f64::EPSILON {
        let delta = if min.abs() > 1.0 { min.abs() * 0.1 } else { 1.0 };
        return (min - delta, max + delta);
    }
    let pad = (max - min) * 0.06;
    (min - pad, max + pad)
}

pub(super) fn linear_ticks((min, max): (f64, f64), count: usize) -> Vec<f64> {
    let steps = count.max(2) - 1;
    (0..=steps)
        .map(|i| min + (max - min) * (i as f64 / steps as f64))
        .collect()
}

pub(super) fn format_compact_number(value: f64) -> String {
    if (value - value.round()).abs() < 1e-6 && value.abs() < 1e12 {
        format!("{:.0}", value.round())
    } else if value.abs() >= 1000.0 || (value != 0.0 && value.abs() < 0.01) {
        format!("{value:.2e}")
    } else {
        format!("{value:.2}")
    }
}
