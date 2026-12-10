//! Multi-series line/area plot, series pivoting, and legend layout.

use crate::app::tokens;
use std::collections::HashMap;

use db_pro_core::domain::chart_engine::{ChartPoint, ChartProjection};
use gpui_kit::component::{
    plot::{
        scale::{Scale, ScaleLinear, ScalePoint},
        shape::{Area, Line},
        tooltip::{CrossLine, Dot, Tooltip, TooltipState},
        AxisLabelSide, AxisText, Curve, Grid, IntoPlot, Plot, PlotAxis,
    },
    ActiveTheme as _, Theme,
};
use gpui_kit::{
    div, point, px, AnyElement, App, Bounds, ElementId, Hsla, IntoElement as _, ParentElement as _, Pixels, Point,
    Styled as _, Window,
};

use super::scatter::{
    format_compact_number, linear_ticks, padded_extent, PLOT_BOTTOM_GUTTER, PLOT_LEFT_GUTTER, PLOT_RIGHT_PAD,
    PLOT_TOP_PAD,
};
use super::{series_palette, tick_stride};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SeriesRow {
    pub(crate) label: String,
    pub(crate) values: Vec<Option<f64>>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SeriesTable {
    pub(crate) series_names: Vec<String>,
    pub(crate) rows: Vec<SeriesRow>,
}

pub(crate) fn build_series_table(points: &[ChartPoint]) -> SeriesTable {
    let mut series_names = Vec::new();
    let mut series_index = HashMap::new();
    for p in points {
        let name = if p.series.is_empty() {
            "(default)"
        } else {
            p.series.as_str()
        };
        if !series_index.contains_key(name) {
            series_index.insert(name.to_owned(), series_names.len());
            series_names.push(name.to_owned());
        }
    }
    let mut occ_per_pair: HashMap<(String, usize), usize> = HashMap::new();
    let mut row_map: HashMap<(String, usize), usize> = HashMap::new();
    let mut rows = Vec::new();
    for p in points {
        let s_name = if p.series.is_empty() {
            "(default)"
        } else {
            p.series.as_str()
        };
        let s_idx = series_index[s_name];
        let occ_entry = occ_per_pair.entry((p.label.clone(), s_idx)).or_default();
        let occ = *occ_entry;
        *occ_entry += 1;
        let display_label = if occ == 0 {
            p.label.clone()
        } else {
            format!("{} ({})", p.label, occ + 1)
        };
        let row_idx = *row_map.entry((p.label.clone(), occ)).or_insert_with(|| {
            let idx = rows.len();
            rows.push(SeriesRow {
                label: display_label,
                values: vec![None; series_names.len()],
            });
            idx
        });
        rows[row_idx].values[s_idx] = Some(p.y);
    }
    SeriesTable { series_names, rows }
}

#[derive(IntoPlot)]
struct MultiSeriesPlot {
    id: ElementId,
    table: SeriesTable,
    colors: Vec<Hsla>,
    y_domain: (f64, f64),
    filled: bool,
    show_dots: bool,
}

impl MultiSeriesPlot {
    fn new(points: &[ChartPoint], filled: bool, theme: &Theme) -> Self {
        let table = build_series_table(points);
        let palette = series_palette(theme);
        let colors: Vec<Hsla> = (0..table.series_names.len())
            .map(|idx| palette[idx % palette.len()])
            .collect();
        let mut y_vals = table
            .rows
            .iter()
            .flat_map(|r| r.values.iter().flatten().copied())
            .filter(|v| v.is_finite())
            .peekable();
        let y_domain = if y_vals.peek().is_none() {
            (0.0, 1.0)
        } else {
            let (min_v, max_v) = y_vals.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
            let lo = if min_v >= 0.0 { 0.0 } else { min_v };
            padded_extent([lo, max_v].into_iter())
        };
        let show_dots = !filled && table.rows.len() <= 60;
        Self {
            id: ElementId::Name(if filled {
                "result-multi-area-plot".into()
            } else {
                "result-multi-line-plot".into()
            }),
            table,
            colors,
            y_domain,
            filled,
            show_dots,
        }
    }

    fn scales(&self, bounds: Bounds<Pixels>) -> (ScalePoint<String>, ScaleLinear<f64>, f32, f32) {
        let width = bounds.size.width.as_f32();
        let height = bounds.size.height.as_f32();
        let plot_left = PLOT_LEFT_GUTTER.min((width * 0.25).max(24.0));
        let plot_right = (width - PLOT_RIGHT_PAD).max(plot_left + 1.0);
        let plot_bottom = (height - PLOT_BOTTOM_GUTTER).max(PLOT_TOP_PAD + 1.0);
        let x_scale = ScalePoint::new(self.table.rows.iter().map(|r| r.label.clone()), [plot_left, plot_right]);
        let y_scale = ScaleLinear::new([self.y_domain.0, self.y_domain.1], [plot_bottom, PLOT_TOP_PAD]);
        (x_scale, y_scale, plot_left, plot_bottom)
    }

    fn paint_axes_and_grid(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let (x_scale, y_scale, plot_left, plot_bottom) = self.scales(bounds);
        let y_ticks = linear_ticks(self.y_domain, 5);
        let grid_y: Vec<Pixels> = y_ticks.iter().filter_map(|v| y_scale.tick(v)).map(px).collect();
        Grid::new()
            .y(grid_y)
            .stroke(cx.theme().chart_grid)
            .dash_array(&[px(3.), px(3.)])
            .paint(&bounds, window);

        let muted = cx.theme().muted_foreground;
        let stride = tick_stride(self.table.rows.len());
        let x_labels = self
            .table
            .rows
            .iter()
            .enumerate()
            .filter(|(i, _)| i % stride == 0)
            .filter_map(|(i, row)| {
                let pos = x_scale.tick_at(i)?;
                Some(AxisText::new(row.label.clone(), px(pos), muted).align(gpui_kit::TextAlign::Center))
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

impl Plot for MultiSeriesPlot {
    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        if self.table.rows.is_empty() {
            return;
        }
        self.paint_axes_and_grid(bounds, window, cx);
        let (x_scale, y_scale, _, plot_bottom) = self.scales(bounds);
        let y0 = y_scale.tick(&0.0).unwrap_or(plot_bottom).min(plot_bottom);
        for s_idx in 0..self.table.series_names.len() {
            let color = self.colors[s_idx % self.colors.len()];
            let pts: Vec<(usize, f64)> = self
                .table
                .rows
                .iter()
                .enumerate()
                .filter_map(|(i, r)| r.values.get(s_idx).copied().flatten().map(|v| (i, v)))
                .collect();
            if pts.is_empty() {
                continue;
            }
            let xs = x_scale.clone();
            let ys = y_scale.clone();
            if self.filled {
                Area::new()
                    .data(pts)
                    .x(move |(i, _)| xs.tick_at(*i))
                    .y0(y0)
                    .y1(move |(_, v)| ys.tick(v))
                    .stroke(color)
                    .fill(color.opacity(0.28))
                    .curve(Curve::Linear)
                    .paint(&bounds, window);
            } else {
                let mut line = Line::new()
                    .data(pts)
                    .x(move |(i, _)| xs.tick_at(*i))
                    .y(move |(_, v)| ys.tick(v))
                    .stroke(color)
                    .stroke_width(2.)
                    .curve(Curve::Linear);
                if self.show_dots {
                    line = line.dot().dot_size(6.).dot_fill(color);
                }
                line.paint(&bounds, window);
            }
        }
    }

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn tooltip_state(&self, position: Point<Pixels>, bounds: Bounds<Pixels>, _: &App) -> Option<TooltipState> {
        let (x_scale, y_scale, plot_left, plot_bottom) = self.scales(bounds);
        let cx_pos = position.x.as_f32();
        let cy_pos = position.y.as_f32();
        if cx_pos < plot_left || cy_pos > plot_bottom {
            return None;
        }
        let idx = x_scale.nearest_index(cx_pos);
        let row = self.table.rows.get(idx)?;
        let x_tick = x_scale.tick_at(idx)?;
        let dots = row
            .values
            .iter()
            .filter_map(|v| v.and_then(|val| y_scale.tick(&val)).map(|y| point(px(x_tick), px(y))))
            .collect();
        Some(TooltipState::new(idx, point(px(x_tick), position.y), dots))
    }

    fn tooltip(
        &self,
        state: &TooltipState,
        cursor: Point<Pixels>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let row = self.table.rows.get(state.index)?;
        let (_, _, _, plot_bottom) = self.scales(bounds);
        let mut tooltip = Tooltip::new(cursor, bounds.size)
            .gap(px(8.))
            .cross_line(CrossLine::new(state.cross_line).height(plot_bottom))
            .title(row.label.clone());
        let mut dot_iter = state.dots.iter();
        let mut dots = Vec::new();
        for (s_idx, name) in self.table.series_names.iter().enumerate() {
            if let Some(val) = row.values.get(s_idx).copied().flatten() {
                let color = self.colors[s_idx % self.colors.len()];
                tooltip = tooltip.row(color, name.clone(), format_compact_number(val));
                if let Some(pt) = dot_iter.next() {
                    dots.push(
                        Dot::new(*pt)
                            .size(px(8.))
                            .halo(px(16.))
                            .stroke(cx.theme().background)
                            .fill(color),
                    );
                }
            }
        }
        Some(tooltip.dots(dots).into_any_element())
    }
}

pub(super) fn render_multi_series_chart(projection: &ChartProjection, filled: bool, cx: &App) -> AnyElement {
    let plot = MultiSeriesPlot::new(&projection.points, filled, cx.theme());
    let legend_items: Vec<(String, usize)> = plot
        .table
        .series_names
        .iter()
        .enumerate()
        .map(|(i, name)| (name.clone(), i))
        .collect();
    wrap_with_series_legend(legend_items, plot.into_any_element(), cx)
}

pub(super) fn wrap_with_series_legend(legend_items: Vec<(String, usize)>, plot: AnyElement, cx: &App) -> AnyElement {
    if legend_items.is_empty() {
        return plot;
    }
    let palette = series_palette(cx.theme());
    let legend = legend_items.into_iter().take(8).fold(
        div().flex().flex_wrap().items_center().gap_3().px_2(),
        |row, (name, idx)| {
            let color = palette[idx % palette.len()];
            row.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().size_2().rounded_full().bg(color))
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child(name),
                    ),
            )
        },
    );
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .gap_1()
        .child(legend)
        .child(div().flex_1().min_h(px(0.)).child(plot))
        .into_any_element()
}
