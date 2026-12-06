//! Result chart state, projection helpers, and palette utilities.

mod multi_series;
mod scatter;
mod view;

use std::collections::HashMap;

use db_pro_core::domain::chart_engine::{
    ChartAggregation, ChartCell, ChartColumn, ChartConfig, ChartEngine, ChartKind, ChartPoint, ChartProjection,
};
use db_pro_protocol::{UiCell, UiQueryResult};
use gpui_kit::component::{
    searchable_list::SearchableVec,
    select::{SelectEvent, SelectState},
    IndexPath, Theme,
};
use gpui_kit::{AppContext as _, Context, Entity, Hsla, Subscription, Window};

#[allow(unused_imports)]
pub(crate) use self::multi_series::{build_series_table, SeriesRow, SeriesTable};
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

#[allow(dead_code)] // Public alias for Wave 4B wiring.
pub(crate) type ResultChartState = ResultChart;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ChartSortMode {
    #[default]
    Default,
    ValueDesc,
    ValueAsc,
}

impl ChartSortMode {
    pub(super) fn next(self) -> Self {
        match self {
            Self::Default => Self::ValueDesc,
            Self::ValueDesc => Self::ValueAsc,
            Self::ValueAsc => Self::Default,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Default => "Sort: Default",
            Self::ValueDesc => "Sort: Value ↓",
            Self::ValueAsc => "Sort: Value ↑",
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ChartLimit {
    #[default]
    All,
    Top5,
    Top10,
    Top20,
}

impl ChartLimit {
    pub(super) fn next(self) -> Self {
        match self {
            Self::All => Self::Top5,
            Self::Top5 => Self::Top10,
            Self::Top10 => Self::Top20,
            Self::Top20 => Self::All,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "Limit: All",
            Self::Top5 => "Top 5",
            Self::Top10 => "Top 10",
            Self::Top20 => "Top 20",
        }
    }

    pub(super) fn max_points(self) -> Option<usize> {
        match self {
            Self::All => None,
            Self::Top5 => Some(5),
            Self::Top10 => Some(10),
            Self::Top20 => Some(20),
        }
    }
}

#[derive(Default)]
pub(super) struct ResultChart {
    pub(super) visible: bool,
    pub(crate) config: ChartConfig,
    pub(super) sort_mode: ChartSortMode,
    pub(super) limit: ChartLimit,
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

fn tick_stride(point_count: usize) -> usize {
    if point_count > 16 {
        (point_count / 12).max(1)
    } else {
        1
    }
}

#[cfg(test)]
#[path = "tests/result_chart_tests.rs"]
mod tests;
