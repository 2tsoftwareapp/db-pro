//! Result chart projection and visualization: Bar, Line, Area, Scatter, and Pie.

use std::collections::HashMap;

use db_pro_core::domain::chart_engine::{
    ChartAggregation, ChartCell, ChartColumn, ChartConfig, ChartEngine, ChartKind, ChartPoint, ChartProjection,
};
use db_pro_protocol::{UiCell, UiQueryResult};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    chart::{AreaChart, BarChart, LineChart, PieChart},
    label::Label,
    plot::{
        label::{TEXT_GAP, TEXT_SIZE},
        scale::{Scale, ScaleLinear, ScalePoint},
        shape::{Area, Line},
        tooltip::{CrossLine, Dot, Tooltip, TooltipState},
        AxisLabelSide, AxisText, Curve, Grid, IntoPlot, Plot, PlotAxis,
    },
    searchable_list::SearchableVec,
    select::{Select, SelectEvent, SelectState},
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, IndexPath, Sizable as _, Theme,
};
use gpui_kit::{
    div, point, px, quad, size, AnyElement, App, AppContext as _, BorderStyle, Bounds, Context, ElementId, Entity,
    Hsla, IntoElement as _, ParentElement as _, Pixels, Point, SharedString, Styled as _, Subscription, Window,
};

use super::QueryWorkbench;

const ALL_KINDS: [ChartKind; 5] = [
    ChartKind::Bar,
    ChartKind::Line,
    ChartKind::Area,
    ChartKind::Scatter,
    ChartKind::Pie,
];

const ALL_AGGREGATIONS: [ChartAggregation; 6] = [
    ChartAggregation::None,
    ChartAggregation::Count,
    ChartAggregation::Sum,
    ChartAggregation::Average,
    ChartAggregation::Min,
    ChartAggregation::Max,
];

#[allow(dead_code)] // Used by Select controls wired in Wave 4B.
const NONE_SERIES_OPTION: &str = "(None)";
const SCATTER_DOT_SIZE: f32 = 8.0;
const SCATTER_HIT_RADIUS: f32 = 18.0;
const SCATTER_LEFT_GUTTER: f32 = 46.0;
const SCATTER_BOTTOM_GUTTER: f32 = TEXT_SIZE + TEXT_GAP * 4.0;
const SCATTER_TOP_PAD: f32 = 12.0;
const SCATTER_RIGHT_PAD: f32 = 14.0;

#[allow(dead_code)] // Public alias for Wave 4B wiring.
pub(crate) type ResultChartState = ResultChart;

#[derive(Default)]
pub(super) struct ResultChart {
    pub(super) visible: bool,
    pub(crate) config: ChartConfig,
    x_selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    y_selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    series_selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    agg_selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    #[allow(dead_code)] // Wired in Wave 4B via ensure_controls.
    selector_signature: Option<Vec<(String, String)>>,
    #[allow(dead_code)] // Wired in Wave 4B via ensure_controls.
    subscriptions: Vec<Subscription>,
}

impl ResultChart {
    pub(crate) fn resolved_config(&self, result: &UiQueryResult) -> ChartConfig {
        let mut resolved = self.config.clone();
        if result.columns.is_empty() {
            return resolved;
        }
        let cols: Vec<ChartColumn<'_>> = result
            .columns
            .iter()
            .map(|c| ChartColumn {
                name: c.name.as_str(),
                data_type: c.data_type.as_str(),
            })
            .collect();
        let x_idx = resolved
            .x_column
            .filter(|&idx| idx < cols.len())
            .unwrap_or_else(|| default_x_index(result, &cols));
        let y_idx = resolved
            .y_column
            .filter(|&idx| idx < cols.len())
            .unwrap_or_else(|| default_y_index(result, &cols, x_idx));
        resolved.x_column = Some(x_idx);
        resolved.y_column = Some(y_idx);
        resolved.series_column = resolved.series_column.filter(|&idx| idx < cols.len());
        resolved
    }

    #[allow(dead_code)] // Wired in Wave 4B when window is passed from results_view.
    pub(crate) fn ensure_controls(
        &mut self,
        result: &UiQueryResult,
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) {
        let signature: Vec<(String, String)> = result
            .columns
            .iter()
            .map(|c| (c.name.clone(), c.data_type.clone()))
            .collect();
        if self.selector_signature.as_ref() == Some(&signature) && self.x_selector.is_some() {
            return;
        }
        self.selector_signature = Some(signature);
        self.subscriptions.clear();
        if result.columns.is_empty() {
            self.x_selector = None;
            self.y_selector = None;
            self.series_selector = None;
            self.agg_selector = None;
            return;
        }

        let resolved = self.resolved_config(result);
        self.config.x_column = resolved.x_column;
        self.config.y_column = resolved.y_column;
        self.config.series_column = resolved.series_column;

        let col_names: Vec<String> = result.columns.iter().map(|c| c.name.clone()).collect();
        let x_sel = build_select(&col_names, resolved.x_column, window, cx);
        let y_sel = build_select(&col_names, resolved.y_column, window, cx);

        let mut series_options = vec![NONE_SERIES_OPTION.to_owned()];
        series_options.extend(col_names);
        let series_idx = Some(resolved.series_column.map_or(0, |idx| idx + 1));
        let series_sel = build_select(&series_options, series_idx, window, cx);

        let agg_options: Vec<String> = ALL_AGGREGATIONS.iter().map(|a| a.to_string()).collect();
        let agg_idx = ALL_AGGREGATIONS.iter().position(|a| *a == resolved.aggregation);
        let agg_sel = build_select(&agg_options, agg_idx, window, cx);

        self.subscribe_selectors(&x_sel, &y_sel, &series_sel, &agg_sel, cx);
        self.x_selector = Some(x_sel);
        self.y_selector = Some(y_sel);
        self.series_selector = Some(series_sel);
        self.agg_selector = Some(agg_sel);
    }

    #[allow(dead_code)] // Wired in Wave 4B via ensure_controls.
    fn subscribe_selectors(
        &mut self,
        x_sel: &Entity<SelectState<SearchableVec<String>>>,
        y_sel: &Entity<SelectState<SearchableVec<String>>>,
        series_sel: &Entity<SelectState<SearchableVec<String>>>,
        agg_sel: &Entity<SelectState<SearchableVec<String>>>,
        cx: &mut Context<QueryWorkbench>,
    ) {
        self.subscriptions.push(
            cx.subscribe(x_sel, |this, state, _: &SelectEvent<SearchableVec<String>>, cx| {
                this.chart.config.x_column = state.read(cx).selected_index(cx).map(|p| p.row);
                cx.notify();
            }),
        );
        self.subscriptions.push(
            cx.subscribe(y_sel, |this, state, _: &SelectEvent<SearchableVec<String>>, cx| {
                this.chart.config.y_column = state.read(cx).selected_index(cx).map(|p| p.row);
                cx.notify();
            }),
        );
        self.subscriptions.push(
            cx.subscribe(series_sel, |this, state, _: &SelectEvent<SearchableVec<String>>, cx| {
                let row = state.read(cx).selected_index(cx).map(|p| p.row).unwrap_or(0);
                this.chart.config.series_column = row.checked_sub(1);
                cx.notify();
            }),
        );
        self.subscriptions.push(
            cx.subscribe(agg_sel, |this, state, _: &SelectEvent<SearchableVec<String>>, cx| {
                if let Some(idx) = state.read(cx).selected_index(cx).map(|p| p.row) {
                    if let Some(agg) = ALL_AGGREGATIONS.get(idx).copied() {
                        this.chart.config.aggregation = agg;
                        cx.notify();
                    }
                }
            }),
        );
    }
}

#[allow(dead_code)] // Wired in Wave 4B via ensure_controls.
fn build_select(
    items: &[String],
    selected: Option<usize>,
    window: &mut Window,
    cx: &mut Context<QueryWorkbench>,
) -> Entity<SelectState<SearchableVec<String>>> {
    let items = items.to_vec();
    cx.new(|cx| SelectState::new(SearchableVec::new(items), selected.map(IndexPath::new), window, cx).searchable(true))
}

pub(crate) fn ui_cell_to_chart_cell(cell: &UiCell) -> ChartCell<'_> {
    match cell {
        UiCell::Null => ChartCell::Null,
        UiCell::Boolean(value) => ChartCell::Bool(*value),
        UiCell::Number(value) => ChartCell::DecimalStr(value.as_str()),
        UiCell::Text(value) => ChartCell::Text(value.as_str()),
        UiCell::Json(value) => ChartCell::Json(value.as_str()),
        UiCell::Bytes(value) => ChartCell::Bytes(value.as_str()),
    }
}

pub(crate) fn project_result(result: &UiQueryResult, config: &ChartConfig) -> ChartProjection {
    let columns: Vec<ChartColumn<'_>> = result
        .columns
        .iter()
        .map(|col| ChartColumn {
            name: col.name.as_str(),
            data_type: col.data_type.as_str(),
        })
        .collect();
    let rows: Vec<Vec<ChartCell<'_>>> = result
        .rows
        .iter()
        .map(|row| row.iter().map(ui_cell_to_chart_cell).collect())
        .collect();
    ChartEngine::project(&columns, &rows, config)
}

/// Columns whose non-NULL cells can all be parsed as finite numbers.
pub(crate) fn numeric_columns(result: &UiQueryResult) -> Vec<usize> {
    (0..result.columns.len())
        .filter(|&column| {
            let mut cells = result
                .rows
                .iter()
                .filter_map(|row| row.get(column))
                .filter(|cell| !matches!(cell, UiCell::Null))
                .peekable();
            cells.peek().is_some()
                && cells.all(|cell| ChartEngine::cell_to_numeric(&ui_cell_to_chart_cell(cell)).is_some())
        })
        .collect()
}

fn default_x_index(result: &UiQueryResult, cols: &[ChartColumn<'_>]) -> usize {
    let numeric = numeric_columns(result);
    (0..cols.len()).find(|idx| !numeric.contains(idx)).unwrap_or(0)
}

fn default_y_index(result: &UiQueryResult, cols: &[ChartColumn<'_>], x_idx: usize) -> usize {
    let numeric = numeric_columns(result);
    numeric
        .iter()
        .copied()
        .find(|&idx| idx != x_idx)
        .or_else(|| numeric.first().copied())
        .unwrap_or_else(|| ChartEngine::default_y_index(cols, x_idx))
}

/// Keeps repeated category labels distinguishable when rendering unaggregated Bar/Line/Area charts.
pub(crate) fn disambiguate_labels(points: Vec<ChartPoint>) -> Vec<ChartPoint> {
    let mut seen = HashMap::<String, usize>::new();
    points
        .into_iter()
        .map(|mut point| {
            let key = if point.series.is_empty() {
                point.label.clone()
            } else {
                format!("{} · {}", point.series, point.label)
            };
            let count = seen.entry(key.clone()).or_default();
            *count += 1;
            if *count > 1 {
                point.label = format!("{key} ({count})");
            } else {
                point.label = key;
            }
            point
        })
        .collect()
}

fn series_palette(theme: &Theme) -> [Hsla; 6] {
    [
        theme.chart_1,
        theme.chart_2,
        theme.chart_3,
        theme.chart_4,
        theme.chart_5,
        theme.primary,
    ]
}

fn series_color(series: &str, palette: &[Hsla; 6], series_index: &HashMap<String, usize>) -> Hsla {
    let idx = series_index.get(series).copied().unwrap_or(0);
    palette[idx % palette.len()]
}

fn series_index_map(points: &[ChartPoint]) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    for point in points {
        if !point.series.is_empty() && !map.contains_key(&point.series) {
            let next = map.len();
            map.insert(point.series.clone(), next);
        }
    }
    map
}

#[derive(Clone)]
struct ScatterDatum {
    x: f64,
    y: f64,
    x_label: String,
    series: String,
    color: Hsla,
}

#[derive(IntoPlot)]
struct ScatterPlot {
    id: ElementId,
    data: Vec<ScatterDatum>,
    x_domain: (f64, f64),
    y_domain: (f64, f64),
    x_name: SharedString,
    y_name: SharedString,
}

impl ScatterPlot {
    fn new(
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
        let plot_left = SCATTER_LEFT_GUTTER.min((width * 0.25).max(24.0));
        let plot_right = (width - SCATTER_RIGHT_PAD).max(plot_left + 1.0);
        let plot_bottom = (height - SCATTER_BOTTOM_GUTTER).max(SCATTER_TOP_PAD + 1.0);
        let x_scale = ScaleLinear::new([self.x_domain.0, self.x_domain.1], [plot_left, plot_right]);
        let y_scale = ScaleLinear::new([self.y_domain.0, self.y_domain.1], [plot_bottom, SCATTER_TOP_PAD]);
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

fn padded_extent(values: impl Iterator<Item = f64>) -> (f64, f64) {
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

fn linear_ticks((min, max): (f64, f64), count: usize) -> Vec<f64> {
    let steps = count.max(2) - 1;
    (0..=steps)
        .map(|i| min + (max - min) * (i as f64 / steps as f64))
        .collect()
}

fn format_compact_number(value: f64) -> String {
    if (value - value.round()).abs() < 1e-6 && value.abs() < 1e12 {
        format!("{:.0}", value.round())
    } else if value.abs() >= 1000.0 || (value != 0.0 && value.abs() < 0.01) {
        format!("{value:.2e}")
    } else {
        format!("{value:.2}")
    }
}

impl QueryWorkbench {
    #[allow(dead_code)] // Wired in Wave 4B from results_view.
    pub(super) fn render_result_chart_panel(
        &mut self,
        result: &UiQueryResult,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.chart.ensure_controls(result, window, cx);
        self.render_result_chart(result, cx)
    }

    pub(super) fn render_result_chart(&self, result: &UiQueryResult, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        if result.columns.is_empty() {
            return div()
                .flex_1()
                .p_3()
                .child(Label::new("No columns in result to chart.").text_color(muted))
                .into_any_element();
        }
        let numeric = numeric_columns(result);
        let config = self.chart.resolved_config(result);
        if numeric.is_empty() && config.aggregation != ChartAggregation::Count {
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .gap_2()
                .p_2()
                .child(self.render_chart_toolbar(result, &config, cx))
                .child(Label::new("A chart needs a numeric column (or switch Aggregation to Count).").text_color(muted))
                .into_any_element();
        }

        let projection = project_result(result, &config);
        let header = self.render_chart_toolbar(result, &config, cx);
        let summary = render_chart_summary(result, &config, &projection, cx);
        let chart_body = render_chart_visualization(result, &config, &projection, cx);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_2()
            .child(header)
            .child(summary)
            .child(div().flex_1().min_h(px(160.)).w_full().child(chart_body))
            .into_any_element()
    }

    fn render_chart_toolbar(&self, result: &UiQueryResult, config: &ChartConfig, cx: &mut Context<Self>) -> AnyElement {
        let kind_index = ALL_KINDS.iter().position(|k| *k == config.chart_kind).unwrap_or(0);
        let kind_tabs = TabBar::new("chart-kind-tabs")
            .segmented()
            .xsmall()
            .selected_index(kind_index)
            .children(ALL_KINDS.into_iter().map(|kind| Tab::new().label(kind.to_string())))
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let Some(kind) = ALL_KINDS.get(*index).copied() {
                    this.chart.config.chart_kind = kind;
                    cx.notify();
                }
            }));

        let selectors = self.render_chart_selectors(result, config, cx);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(kind_tabs)
            .child(selectors)
            .into_any_element()
    }

    fn render_chart_selectors(
        &self,
        result: &UiQueryResult,
        config: &ChartConfig,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let (Some(x_sel), Some(y_sel), Some(series_sel), Some(agg_sel)) = (
            &self.chart.x_selector,
            &self.chart.y_selector,
            &self.chart.series_selector,
            &self.chart.agg_selector,
        ) {
            return div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(labeled_select("X", x_sel, px(130.), cx))
                .child(labeled_select("Y", y_sel, px(130.), cx))
                .child(labeled_select("Series", series_sel, px(120.), cx))
                .child(labeled_select("Agg", agg_sel, px(110.), cx))
                .into_any_element();
        }
        render_fallback_cyclers(result, config, cx)
    }
}

fn labeled_select(
    label: &'static str,
    selector: &Entity<SelectState<SearchableVec<String>>>,
    width: Pixels,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(
            div()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(div().w(width).child(Select::new(selector).xsmall()))
        .into_any_element()
}

fn render_fallback_cyclers(
    result: &UiQueryResult,
    config: &ChartConfig,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let col_count = result.columns.len().max(1);
    let x_idx = config.x_column.unwrap_or(0) % col_count;
    let y_idx = config.y_column.unwrap_or(0) % col_count;
    let x_name = result.columns.get(x_idx).map_or("?", |c| c.name.as_str());
    let y_name = result.columns.get(y_idx).map_or("?", |c| c.name.as_str());
    let series_name = config
        .series_column
        .and_then(|idx| result.columns.get(idx))
        .map_or("None", |c| c.name.as_str());

    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        .child(cycle_button(
            "chart-cycle-x",
            format!("X: {x_name}"),
            cx.listener(move |this, _, _, cx| {
                this.chart.config.x_column = Some((x_idx + 1) % col_count);
                cx.notify();
            }),
        ))
        .child(cycle_button(
            "chart-cycle-y",
            format!("Y: {y_name}"),
            cx.listener(move |this, _, _, cx| {
                this.chart.config.y_column = Some((y_idx + 1) % col_count);
                cx.notify();
            }),
        ))
        .child(cycle_button(
            "chart-cycle-series",
            format!("Series: {series_name}"),
            cx.listener(move |this, _, _, cx| {
                this.chart.config.series_column = match this.chart.config.series_column {
                    None => Some(0),
                    Some(idx) if idx + 1 < col_count => Some(idx + 1),
                    Some(_) => None,
                };
                cx.notify();
            }),
        ))
        .child(cycle_button(
            "chart-cycle-agg",
            format!("Agg: {}", config.aggregation),
            cx.listener(|this, _, _, cx| {
                let current = ALL_AGGREGATIONS
                    .iter()
                    .position(|a| *a == this.chart.config.aggregation)
                    .unwrap_or(0);
                this.chart.config.aggregation = ALL_AGGREGATIONS[(current + 1) % ALL_AGGREGATIONS.len()];
                cx.notify();
            }),
        ))
        .into_any_element()
}

fn cycle_button(
    id: &'static str,
    label: String,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    Button::new(id).secondary().xsmall().label(label).on_click(on_click)
}

fn render_chart_summary(
    result: &UiQueryResult,
    config: &ChartConfig,
    projection: &ChartProjection,
    cx: &App,
) -> AnyElement {
    let x_name = config
        .x_column
        .and_then(|i| result.columns.get(i))
        .map_or("X", |c| c.name.as_str());
    let y_name = config
        .y_column
        .and_then(|i| result.columns.get(i))
        .map_or("Y", |c| c.name.as_str());
    let cap_note = if projection.points.len() >= ChartEngine::MAX_POINTS {
        format!(" (capped at {})", ChartEngine::MAX_POINTS)
    } else {
        String::new()
    };
    let summary_text = format!(
        "{y_name} by {x_name} · {} pts from {} rows{cap_note}",
        projection.points.len(),
        result.rows.len()
    );

    let mut row = div().flex().flex_wrap().items_center().gap_2().child(
        div()
            .text_size(px(12.))
            .text_color(cx.theme().muted_foreground)
            .child(summary_text),
    );

    if projection.total_skipped_y() > 0 {
        let mut parts = Vec::new();
        if projection.skipped_null_y > 0 {
            parts.push(format!("{} NULL", projection.skipped_null_y));
        }
        if projection.skipped_non_numeric_y > 0 {
            parts.push(format!("{} non-numeric", projection.skipped_non_numeric_y));
        }
        row = row.child(
            Tag::warning()
                .outline()
                .xsmall()
                .child(format!("Skipped Y: {}", parts.join(" · "))),
        );
    }
    row.into_any_element()
}

fn render_chart_visualization(
    result: &UiQueryResult,
    config: &ChartConfig,
    projection: &ChartProjection,
    cx: &App,
) -> AnyElement {
    if projection.points.is_empty() {
        return div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_color(cx.theme().muted_foreground)
            .child(
                Label::new("No plottable numeric points for the selected columns.")
                    .text_color(cx.theme().muted_foreground),
            )
            .into_any_element();
    }

    match config.chart_kind {
        ChartKind::Bar => render_bar_chart(projection, config, cx),
        ChartKind::Line => render_line_chart(projection, config, cx),
        ChartKind::Area => render_area_chart(projection, config, cx),
        ChartKind::Pie => render_pie_chart(projection, cx),
        ChartKind::Scatter => render_scatter_chart(result, config, projection, cx),
    }
}

fn tick_stride(point_count: usize) -> usize {
    if point_count > 16 {
        (point_count / 12).max(1)
    } else {
        1
    }
}

fn render_bar_chart(projection: &ChartProjection, config: &ChartConfig, cx: &App) -> AnyElement {
    let data = if config.aggregation == ChartAggregation::None {
        disambiguate_labels(projection.points.clone())
    } else {
        projection.points.clone()
    };
    let stride = tick_stride(data.len());
    let palette = series_palette(cx.theme());
    let series_map = series_index_map(&data);
    let has_series = !series_map.is_empty();
    let mut chart = BarChart::new(data)
        .band(|p| p.label.clone())
        .value(|p| p.y)
        .value_axis(true)
        .tick_margin(stride)
        .tooltip_value(|_, v| format_compact_number(v).into());
    if has_series {
        chart = chart.fill(move |p, _, _, _| series_color(&p.series, &palette, &series_map));
    }
    chart.into_any_element()
}

fn render_line_chart(projection: &ChartProjection, config: &ChartConfig, cx: &App) -> AnyElement {
    let series_map = series_index_map(&projection.points);
    if !series_map.is_empty() {
        return render_multi_series_chart(projection, false, cx);
    }
    let data = if config.aggregation == ChartAggregation::None {
        disambiguate_labels(projection.points.clone())
    } else {
        projection.points.clone()
    };
    let stride = tick_stride(data.len());
    let show_dots = data.len() <= 60;
    let mut chart = LineChart::new(data)
        .x(|p| p.label.clone())
        .y(|p| p.y)
        .linear()
        .y_axis(true)
        .tick_margin(stride)
        .tooltip_value(|_, v| format_compact_number(v).into());
    if show_dots {
        chart = chart.dot();
    }
    chart.into_any_element()
}

fn render_area_chart(projection: &ChartProjection, config: &ChartConfig, cx: &App) -> AnyElement {
    let series_map = series_index_map(&projection.points);
    if !series_map.is_empty() {
        return render_multi_series_chart(projection, true, cx);
    }
    let data = if config.aggregation == ChartAggregation::None {
        disambiguate_labels(projection.points.clone())
    } else {
        projection.points.clone()
    };
    let stride = tick_stride(data.len());
    AreaChart::new(data)
        .x(|p| p.label.clone())
        .y(|p| p.y)
        .linear()
        .y_axis(true)
        .tick_margin(stride)
        .tooltip_value(|_, _, v| format_compact_number(v).into())
        .into_any_element()
}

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
        let plot_left = SCATTER_LEFT_GUTTER.min((width * 0.25).max(24.0));
        let plot_right = (width - SCATTER_RIGHT_PAD).max(plot_left + 1.0);
        let plot_bottom = (height - SCATTER_BOTTOM_GUTTER).max(SCATTER_TOP_PAD + 1.0);
        let x_scale = ScalePoint::new(self.table.rows.iter().map(|r| r.label.clone()), [plot_left, plot_right]);
        let y_scale = ScaleLinear::new([self.y_domain.0, self.y_domain.1], [plot_bottom, SCATTER_TOP_PAD]);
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

fn render_multi_series_chart(projection: &ChartProjection, filled: bool, cx: &App) -> AnyElement {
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

fn wrap_with_series_legend(legend_items: Vec<(String, usize)>, plot: AnyElement, cx: &App) -> AnyElement {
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
                            .text_size(px(12.))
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

fn pie_palette(theme: &Theme) -> [Hsla; 10] {
    [
        theme.chart_1,
        theme.chart_2,
        theme.chart_3,
        theme.chart_4,
        theme.chart_5,
        theme.primary,
        theme.info,
        theme.success,
        theme.warning,
        theme.danger,
    ]
}

fn render_pie_chart(projection: &ChartProjection, cx: &App) -> AnyElement {
    let positive: Vec<(usize, ChartPoint)> = projection
        .points
        .iter()
        .filter(|p| p.y > 0.0 && p.y.is_finite())
        .cloned()
        .enumerate()
        .collect();
    if positive.is_empty() {
        return div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_color(cx.theme().muted_foreground)
            .child(Label::new("Pie chart requires positive numeric values.").text_color(cx.theme().muted_foreground))
            .into_any_element();
    }
    let palette = pie_palette(cx.theme());
    PieChart::new(positive)
        .value(|(_, p)| p.y as f32)
        .label(|(_, p)| p.label.clone().into())
        .tooltip_name(|(_, p)| p.label.clone().into())
        .tooltip_value(|(_, _), val, share| format!("{} ({share:.1}%)", format_compact_number(val as f64)).into())
        .color(move |(idx, _)| palette[*idx % palette.len()])
        .into_any_element()
}

fn render_scatter_chart(
    result: &UiQueryResult,
    config: &ChartConfig,
    projection: &ChartProjection,
    cx: &App,
) -> AnyElement {
    let x_name = config
        .x_column
        .and_then(|i| result.columns.get(i))
        .map_or("X", |c| c.name.as_str());
    let y_name = config
        .y_column
        .and_then(|i| result.columns.get(i))
        .map_or("Y", |c| c.name.as_str());
    let plot = ScatterPlot::new(&projection.points, x_name.to_owned(), y_name.to_owned(), cx.theme());
    let series_map = series_index_map(&projection.points);
    if series_map.is_empty() {
        return plot.into_any_element();
    }
    let mut legend_items: Vec<(String, usize)> = series_map.into_iter().collect();
    legend_items.sort_by_key(|(_, idx)| *idx);
    wrap_with_series_legend(legend_items, plot.into_any_element(), cx)
}

#[cfg(test)]
#[path = "tests/result_chart_tests.rs"]
mod tests;
