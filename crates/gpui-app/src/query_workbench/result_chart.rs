//! Bar, line or area chart over the fetched rows: one text label column against one numeric column.

use std::collections::HashMap;

use db_pro_protocol::{UiCell, UiQueryResult};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    chart::{AreaChart, BarChart, LineChart},
    label::Label,
    ActiveTheme as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::QueryWorkbench;

const MAX_BARS: usize = 40;

#[derive(Clone, Copy, Default, PartialEq)]
enum ChartKind {
    #[default]
    Bar,
    Line,
    Area,
}

impl ChartKind {
    fn next(self) -> Self {
        match self {
            Self::Bar => Self::Line,
            Self::Line => Self::Area,
            Self::Area => Self::Bar,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Bar => "Type: Bar",
            Self::Line => "Type: Line",
            Self::Area => "Type: Area",
        }
    }

    fn render(self, data: Vec<(String, f64)>) -> AnyElement {
        let name = |point: &(String, f64)| point.0.clone();
        let value = |point: &(String, f64)| point.1;
        match self {
            Self::Bar => BarChart::new(data).band(name).value(value).into_any_element(),
            Self::Line => LineChart::new(data).x(name).y(value).linear().into_any_element(),
            Self::Area => AreaChart::new(data).x(name).y(value).linear().into_any_element(),
        }
    }
}

#[derive(Default)]
pub(super) struct ResultChart {
    kind: ChartKind,
    pub(super) visible: bool,
    /// Position within the numeric columns.
    value: usize,
}

fn number(cell: &UiCell) -> Option<f64> {
    match cell {
        UiCell::Number(value) => value.parse::<f64>().ok().filter(|value| value.is_finite()),
        _ => None,
    }
}

/// Columns whose non-NULL cells are all numbers.
fn numeric_columns(result: &UiQueryResult) -> Vec<usize> {
    (0..result.columns.len())
        .filter(|&column| {
            let mut cells = result
                .rows
                .iter()
                .filter_map(|row| row.get(column))
                .filter(|cell| !matches!(cell, UiCell::Null))
                .peekable();
            cells.peek().is_some() && cells.all(|cell| number(cell).is_some())
        })
        .collect()
}

/// Up to `MAX_BARS` labelled values; rows with no number are skipped and repeated labels
/// are numbered so each keeps its own bar.
fn points(result: &UiQueryResult, label: usize, value: usize) -> Vec<(String, f64)> {
    let mut seen = HashMap::<String, usize>::new();
    result
        .rows
        .iter()
        .filter_map(|row| {
            let height = number(row.get(value)?)?;
            let name = match row.get(label)? {
                UiCell::Null => "NULL".to_owned(),
                UiCell::Boolean(flag) => flag.to_string(),
                UiCell::Number(text) | UiCell::Text(text) | UiCell::Json(text) | UiCell::Bytes(text) => text.clone(),
            };
            Some((name, height))
        })
        .take(MAX_BARS)
        .map(|(name, height)| {
            let count = seen.entry(name.clone()).or_default();
            *count += 1;
            let name = if *count > 1 { format!("{name} ({count})") } else { name };
            (name, height)
        })
        .collect()
}

impl QueryWorkbench {
    pub(super) fn render_result_chart(&self, result: &UiQueryResult, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let numeric = numeric_columns(result);
        if numeric.is_empty() {
            return div()
                .flex_1()
                .child(Label::new("A chart needs a numeric column in this result.").text_color(muted))
                .into_any_element();
        }
        let value = numeric[self.chart.value % numeric.len()];
        let label = (0..result.columns.len())
            .find(|column| !numeric.contains(column))
            .unwrap_or_else(|| if value == 0 { result.columns.len() - 1 } else { 0 });
        let data = points(result, label, value);
        let note = format!(
            "{} by {} · first {} of {} rows",
            result.columns[value].name,
            result.columns[label].name,
            data.len(),
            result.rows.len()
        );
        let mut header = div()
            .flex()
            .items_center()
            .gap_2()
            .child(Label::new(note).text_color(muted))
            .child(
                Button::new("chart-type")
                    .secondary()
                    .label(self.chart.kind.label())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.chart.kind = this.chart.kind.next();
                        cx.notify();
                    })),
            );
        if numeric.len() > 1 {
            header = header.child(
                Button::new("chart-next-value")
                    .secondary()
                    .label("Next value column")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.chart.value += 1;
                        cx.notify();
                    })),
            );
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_2()
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h(px(120.))
                    .w_full()
                    .child(self.chart.kind.render(data)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/result_chart_tests.rs"]
mod tests;
