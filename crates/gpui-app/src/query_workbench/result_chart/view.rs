//! Result chart panel UI: toolbar, selectors, summary, and chart renderers.

use crate::app::tokens;
use db_pro_core::domain::chart_engine::{
    ChartAggregation, ChartConfig, ChartEngine, ChartKind, ChartPoint, ChartProjection,
};
use db_pro_protocol::UiQueryResult;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    chart::{AreaChart, BarChart, LineChart, PieChart},
    label::Label,
    searchable_list::SearchableVec,
    select::{Select, SelectState},
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Sizable as _, StyledExt as _, Theme,
};
use gpui_kit::{
    div, px, AnyElement, App, Context, Entity, Hsla, IntoElement as _, ParentElement as _, Pixels, Styled as _, Window,
};

use super::multi_series::{render_multi_series_chart, wrap_with_series_legend};
use super::scatter::{format_compact_number, ScatterPlot};
use super::{
    disambiguate_labels, numeric_columns, project_result, series_color, series_index_map, series_palette, tick_stride,
    ALL_AGGREGATIONS, ALL_KINDS,
};
use crate::query_workbench::QueryWorkbench;

impl QueryWorkbench {
    #[allow(dead_code)] // Wired in Wave 4B from results_view.
    pub(in crate::query_workbench) fn render_result_chart_panel(
        &mut self,
        result: &UiQueryResult,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.chart.ensure_controls(result, window, cx);
        self.render_result_chart(result, cx)
    }

    pub(in crate::query_workbench) fn render_result_chart(
        &self,
        result: &UiQueryResult,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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

        let mut projection = project_result(result, &config);
        let total_projected = projection.points.len();
        apply_chart_transform(&mut projection, self.chart.sort_mode, self.chart.limit);
        let truncated_by_limit = projection.points.len() < total_projected;
        let header = self.render_chart_toolbar(result, &config, cx);
        let summary = render_chart_summary(result, &config, &projection, truncated_by_limit, cx);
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
            let show_series = !matches!(config.chart_kind, ChartKind::Pie | ChartKind::Scatter);
            let mut row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(labeled_select("X", x_sel, px(130.), cx))
                .child(labeled_select("Y", y_sel, px(130.), cx));
            if show_series {
                row = row.child(labeled_select("Series", series_sel, px(120.), cx));
            }
            return row
                .child(labeled_select("Agg", agg_sel, px(110.), cx))
                .child(
                    Button::new("chart-cycle-sort")
                        .secondary()
                        .xsmall()
                        .label(self.chart.sort_mode.label())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.chart.sort_mode = this.chart.sort_mode.next();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("chart-cycle-limit")
                        .secondary()
                        .xsmall()
                        .label(self.chart.limit.label())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.chart.limit = this.chart.limit.next();
                            cx.notify();
                        })),
                )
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
                .text_size(tokens::text_caption())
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

fn apply_chart_transform(projection: &mut ChartProjection, sort_mode: super::ChartSortMode, limit: super::ChartLimit) {
    match sort_mode {
        super::ChartSortMode::Default => {}
        super::ChartSortMode::ValueDesc => {
            projection
                .points
                .sort_by(|a, b| b.y.partial_cmp(&a.y).unwrap_or(std::cmp::Ordering::Equal));
        }
        super::ChartSortMode::ValueAsc => {
            projection
                .points
                .sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));
        }
    }
    if let Some(max) = limit.max_points() {
        projection.points.truncate(max);
    }
}

fn render_chart_summary(
    result: &UiQueryResult,
    config: &ChartConfig,
    projection: &ChartProjection,
    truncated_by_limit: bool,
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
    let title = format!("{y_name} by {x_name}");
    let subtitle = format!("{} pts · {} rows{cap_note}", projection.points.len(), result.rows.len());

    let mut left = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_size(tokens::text_caption())
                .font_semibold()
                .child(Label::new(title)),
        )
        .child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child(Label::new(subtitle).text_color(cx.theme().muted_foreground)),
        );

    if projection.total_skipped_y() > 0 {
        let mut parts = Vec::new();
        if projection.skipped_null_y > 0 {
            parts.push(format!("{} NULL", projection.skipped_null_y));
        }
        if projection.skipped_non_numeric_y > 0 {
            parts.push(format!("{} non-numeric", projection.skipped_non_numeric_y));
        }
        left = left.child(
            Tag::warning()
                .outline()
                .xsmall()
                .child(format!("Skipped Y: {}", parts.join(" · "))),
        );
    }

    let mut row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(left);

    if let Some((sum, avg, min, max)) = compute_chart_stats(&projection.points) {
        let sum_label = if truncated_by_limit { "Shown Sum" } else { "Sum" };
        row = row.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(render_metric_pill(sum_label, format_compact_number(sum), cx))
                .child(render_metric_pill("Avg", format_compact_number(avg), cx))
                .child(render_metric_pill("Min", format_compact_number(min), cx))
                .child(render_metric_pill("Max", format_compact_number(max), cx)),
        );
    }
    row.into_any_element()
}

fn render_metric_pill(label: &'static str, value: String, cx: &App) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .py_0p5()
        .rounded(tokens::radius_sm())
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child(Label::new(label).text_color(cx.theme().muted_foreground)),
        )
        .child(
            div()
                .text_size(tokens::text_badge())
                .font_semibold()
                .text_color(cx.theme().foreground)
                .child(Label::new(value)),
        )
        .into_any_element()
}

fn compute_chart_stats(points: &[ChartPoint]) -> Option<(f64, f64, f64, f64)> {
    if points.is_empty() {
        return None;
    }
    let mut sum = 0.0_f64;
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut count = 0usize;
    for pt in points {
        if pt.y.is_finite() {
            sum += pt.y;
            min = min.min(pt.y);
            max = max.max(pt.y);
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    Some((sum, sum / count as f64, min, max))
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
