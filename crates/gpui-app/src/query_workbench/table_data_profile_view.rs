//! Page-sample column profiling for Table Data Preview (`Profile` tab).

use crate::app::tokens;
use std::collections::BTreeSet;

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, NaiveDateTime};
use db_pro_protocol::{UiCell, UiQueryResult};
use gpui_kit::component::{
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle},
    label::Label,
    scroll::ScrollableElement as _,
    table::{Column, DataTable, TableDelegate, TableState},
    tag::Tag,
    ActiveTheme as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, px, AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Styled as _, Window,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColumnPattern {
    AllNull,
    SingleValue,
    Unique,
    Constant,
    Repeated,
    Varied,
}

impl ColumnPattern {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::AllNull => "All null",
            Self::SingleValue => "Single value",
            Self::Unique => "Unique",
            Self::Constant => "Constant",
            Self::Repeated => "Repeated",
            Self::Varied => "Varied",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ColumnProfile {
    pub(crate) name: String,
    pub(crate) data_type: String,
    pub(crate) total_rows: usize,
    pub(crate) non_null_count: usize,
    pub(crate) non_null_rate: f64,
    pub(crate) null_count: usize,
    pub(crate) null_rate: f64,
    pub(crate) distinct_count: usize,
    pub(crate) distinct_rate: f64,
    pub(crate) pattern: ColumnPattern,
    pub(crate) min: Option<String>,
    pub(crate) max: Option<String>,
    pub(crate) sum: Option<f64>,
    pub(crate) avg: Option<f64>,
}

pub(crate) fn profile_result_columns(result: &UiQueryResult) -> Vec<ColumnProfile> {
    let total_rows = result.rows.len();
    let denom = total_rows.max(1) as f64;
    result
        .columns
        .iter()
        .enumerate()
        .map(|(col_idx, column)| profile_single_column(&result.rows, col_idx, &column.name, &column.data_type, denom))
        .collect()
}

fn profile_single_column(
    rows: &[Vec<UiCell>],
    col_idx: usize,
    name: &str,
    data_type: &str,
    denom: f64,
) -> ColumnProfile {
    let mut null_count = 0usize;
    let mut number_count = 0usize;
    let mut values = Vec::new();
    let mut numeric_values = Vec::new();

    for row in rows {
        match row.get(col_idx) {
            None | Some(UiCell::Null) => null_count += 1,
            Some(UiCell::Number(num_str)) => {
                number_count += 1;
                values.push(num_str.clone());
                if let Ok(val) = num_str.parse::<f64>() {
                    if val.is_finite() {
                        numeric_values.push(val);
                    }
                }
            }
            Some(cell) => values.push(cell_profile_text(cell)),
        }
    }

    let total_rows = rows.len();
    let non_null_count = total_rows.saturating_sub(null_count);
    let numeric_only = number_count > 0 && number_count == non_null_count;
    let numeric_ok = numeric_only && numeric_values.len() == number_count;
    let sum = numeric_ok.then(|| numeric_values.iter().sum());
    let avg = sum.map(|total| total / numeric_values.len() as f64);

    let distinct: BTreeSet<&String> = values.iter().collect();
    let distinct_count = distinct.len();
    let (min, max) = if number_count > 0 && !numeric_only {
        (None, None)
    } else {
        profile_extrema(&values, numeric_only)
    };
    let pattern = classify_pattern(non_null_count, null_count, distinct_count);

    ColumnProfile {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        total_rows,
        non_null_count,
        non_null_rate: non_null_count as f64 / denom,
        null_count,
        null_rate: null_count as f64 / denom,
        distinct_count,
        distinct_rate: distinct_count as f64 / denom,
        pattern,
        min,
        max,
        sum,
        avg,
    }
}

fn classify_pattern(non_null_count: usize, null_count: usize, distinct_count: usize) -> ColumnPattern {
    if non_null_count == 0 {
        ColumnPattern::AllNull
    } else if non_null_count == 1 {
        ColumnPattern::SingleValue
    } else if null_count == 0 && distinct_count == non_null_count {
        ColumnPattern::Unique
    } else if null_count == 0 && distinct_count == 1 {
        ColumnPattern::Constant
    } else if distinct_count < non_null_count {
        ColumnPattern::Repeated
    } else {
        ColumnPattern::Varied
    }
}

fn profile_extrema(values: &[String], is_numeric: bool) -> (Option<String>, Option<String>) {
    if is_numeric {
        let parsed = values
            .iter()
            .map(|value| value.parse::<BigDecimal>().map(|number| (value, number)))
            .collect::<Result<Vec<_>, _>>();
        let Ok(parsed) = parsed else {
            return (None, None);
        };
        let min = parsed
            .iter()
            .min_by(|a, b| a.1.cmp(&b.1))
            .map(|(value, _)| (*value).clone());
        let max = parsed
            .iter()
            .max_by(|a, b| a.1.cmp(&b.1))
            .map(|(value, _)| (*value).clone());
        return (min, max);
    }
    (values.iter().min().cloned(), values.iter().max().cloned())
}

fn cell_profile_text(cell: &UiCell) -> String {
    match cell {
        UiCell::Null => String::new(),
        UiCell::Boolean(value) => value.to_string(),
        UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => value.clone(),
    }
}

fn format_profile_extreme(value: &str, data_type: &str) -> String {
    let lower = data_type.to_ascii_lowercase();
    let is_date = lower == "date" || lower.starts_with("date ");
    let is_ts = lower.contains("timestamp") || lower.contains("datetime") || lower.starts_with("time ");
    if !is_date && !is_ts {
        return value.to_owned();
    }
    if let Some(formatted) = parse_timestamp_extreme(value) {
        return formatted;
    }
    if is_date {
        if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
            return date.format("%Y-%m-%d").to_string();
        }
    }
    value.to_owned()
}

fn parse_timestamp_extreme(value: &str) -> Option<String> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(value) {
        return Some(dt.format("%Y-%m-%d %H:%M:%S%.f %:z").to_string());
    }
    ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S%.f"]
        .into_iter()
        .find_map(|fmt| {
            NaiveDateTime::parse_from_str(value, fmt)
                .ok()
                .map(|dt| dt.format("%Y-%m-%d %H:%M:%S%.f").to_string())
        })
}

pub(crate) struct TableProfileTable {
    profiles: Vec<ColumnProfile>,
    show_numeric_summary: bool,
}

impl TableProfileTable {
    pub(crate) fn new(profiles: Vec<ColumnProfile>) -> Self {
        let show_numeric_summary = profiles.iter().any(|p| p.avg.is_some() || p.sum.is_some());
        Self {
            profiles,
            show_numeric_summary,
        }
    }

    pub(crate) fn profiles(&self) -> &[ColumnProfile] {
        &self.profiles
    }
}

pub(crate) fn create_profile_table_state(
    result: &UiQueryResult,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TableState<TableProfileTable>> {
    let profiles = profile_result_columns(result);
    cx.new(|cx| TableState::new(TableProfileTable::new(profiles), window, cx).col_resizable(true))
}

impl TableDelegate for TableProfileTable {
    fn columns_count(&self, _: &App) -> usize {
        if self.show_numeric_summary {
            8
        } else {
            7
        }
    }

    fn rows_count(&self, _: &App) -> usize {
        self.profiles.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let (title, width) = match col_ix {
            0 => ("Column", 170.),
            1 => ("Type", 110.),
            2 => ("Non-Null", 145.),
            3 => ("Null", 95.),
            4 => ("Distinct", 105.),
            5 => ("Pattern", 105.),
            6 => ("Min / Max", 220.),
            _ => ("Sum / Avg", 160.),
        };
        let mut col = Column::new(format!("profile-col-{col_ix}"), title);
        col.width = px(width);
        col
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(profile) = self.profiles.get(row_ix) else {
            return div().into_any_element();
        };
        render_profile_cell(profile, col_ix, cx)
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &App) -> Option<gpui_kit::SharedString> {
        let profile = self.profiles.get(row_ix)?;
        Some(profile_cell_text(profile, col_ix).into())
    }
}

fn profile_cell_text(profile: &ColumnProfile, col_ix: usize) -> String {
    match col_ix {
        0 => profile.name.clone(),
        1 => profile.data_type.clone(),
        2 => format!("{} ({:.0}%)", profile.non_null_count, profile.non_null_rate * 100.0),
        3 => format!("{} ({:.0}%)", profile.null_count, profile.null_rate * 100.0),
        4 => format!("{} ({:.0}%)", profile.distinct_count, profile.distinct_rate * 100.0),
        5 => profile.pattern.label().to_owned(),
        6 => format_range_text(profile),
        _ => format_numeric_summary(profile),
    }
}

fn format_range_text(profile: &ColumnProfile) -> String {
    match (profile.min.as_deref(), profile.max.as_deref()) {
        (Some(min), Some(max)) => format!(
            "{} -> {}",
            format_profile_extreme(min, &profile.data_type),
            format_profile_extreme(max, &profile.data_type)
        ),
        _ => "—".to_owned(),
    }
}

fn format_numeric_summary(profile: &ColumnProfile) -> String {
    match (profile.sum, profile.avg) {
        (Some(sum), Some(avg)) => format!("{sum:.1} / {avg:.2}"),
        _ => "—".to_owned(),
    }
}

fn render_profile_cell(profile: &ColumnProfile, col_ix: usize, cx: &App) -> AnyElement {
    let base = div()
        .w_full()
        .h_full()
        .px_2()
        .flex()
        .items_center()
        .text_size(tokens::text_caption());
    match col_ix {
        0 => base
            .font_semibold()
            .text_color(cx.theme().foreground)
            .truncate()
            .child(profile.name.clone())
            .into_any_element(),
        1 => base
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().muted_foreground)
            .truncate()
            .child(if profile.data_type.is_empty() {
                "—".to_owned()
            } else {
                profile.data_type.clone()
            })
            .into_any_element(),
        2 => render_completeness_cell(profile, cx),
        5 => base.child(pattern_tag(profile.pattern)).into_any_element(),
        _ => base
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().muted_foreground)
            .truncate()
            .child(profile_cell_text(profile, col_ix))
            .into_any_element(),
    }
}

fn render_completeness_cell(profile: &ColumnProfile, cx: &App) -> AnyElement {
    let fill_pct = profile.non_null_rate.clamp(0.0, 1.0) as f32;
    let bar_width = 48.0;
    div()
        .w_full()
        .h_full()
        .px_2()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(px(bar_width))
                .h(px(6.))
                .rounded(tokens::radius_xs())
                .bg(cx.theme().secondary)
                .child(
                    div()
                        .w(px(bar_width * fill_pct))
                        .h(px(6.))
                        .rounded(tokens::radius_xs())
                        .bg(cx.theme().primary),
                ),
        )
        .child(
            div()
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(cx.theme().foreground)
                .child(format!("{} ({:.0}%)", profile.non_null_count, fill_pct * 100.0)),
        )
        .into_any_element()
}

fn pattern_tag(pattern: ColumnPattern) -> AnyElement {
    let tag = match pattern {
        ColumnPattern::Unique => Tag::success().outline(),
        ColumnPattern::Repeated => Tag::info().outline(),
        ColumnPattern::AllNull => Tag::warning().outline(),
        ColumnPattern::Constant | ColumnPattern::SingleValue | ColumnPattern::Varied => Tag::secondary().outline(),
    };
    tag.xsmall().child(pattern.label()).into_any_element()
}

pub(crate) fn render_table_profile_view(
    result: Option<&UiQueryResult>,
    table_state: Option<&Entity<TableState<TableProfileTable>>>,
    cx: &App,
) -> AnyElement {
    let Some(result) = result else {
        return render_profile_empty(
            "No rows loaded",
            "Load a page in the Data tab to compute column statistics.",
        );
    };
    if result.columns.is_empty() {
        return render_profile_empty("No columns", "This table result has no columns to profile.");
    }
    if result.rows.is_empty() {
        return render_profile_empty(
            "No rows in current page",
            "Load a non-empty page of rows to calculate column profiles.",
        );
    }

    let computed_profiles;
    let profiles: &[ColumnProfile] = match table_state {
        Some(table) => table.read(cx).delegate().profiles(),
        None => {
            computed_profiles = profile_result_columns(result);
            &computed_profiles
        }
    };
    let header = render_profile_header(result, cx);
    let summary_cards = render_summary_cards(result, profiles, cx);
    let grid = match table_state {
        Some(table) => div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .child(DataTable::new(table).stripe(true).bordered(true))
            .into_any_element(),
        None => render_profile_fallback_list(profiles, cx),
    };

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .gap_3()
        .p_3()
        .child(header)
        .child(summary_cards)
        .child(grid)
        .into_any_element()
}

fn render_profile_empty(title: &'static str, description: &'static str) -> AnyElement {
    Empty::new()
        .flex_1()
        .min_h(px(0.))
        .header(
            EmptyHeader::new()
                .title(EmptyTitle::new().child(Label::new(title)))
                .description(EmptyDescription::new().child(Label::new(description))),
        )
        .into_any_element()
}

fn render_profile_header(result: &UiQueryResult, cx: &App) -> AnyElement {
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
                .child(
                    div()
                        .text_size(tokens::text_body())
                        .font_semibold()
                        .child("Column profile"),
                )
                .child(
                    div()
                        .text_size(tokens::text_caption())
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "{} loaded rows · {} columns",
                            result.rows.len(),
                            result.columns.len()
                        )),
                ),
        )
        .child(Tag::secondary().xsmall().child("Page sample"))
        .into_any_element()
}

fn render_summary_cards(result: &UiQueryResult, profiles: &[ColumnProfile], cx: &App) -> AnyElement {
    let nullable_cols = profiles.iter().filter(|p| p.null_count > 0).count();
    let numeric_cols = profiles.iter().filter(|p| p.sum.is_some()).count();
    let unique_cols = profiles.iter().filter(|p| p.pattern == ColumnPattern::Unique).count();

    div()
        .flex()
        .flex_wrap()
        .gap_2()
        .child(summary_card("Sampled rows", result.rows.len().to_string(), cx))
        .child(summary_card("Columns", profiles.len().to_string(), cx))
        .child(summary_card("With NULLs", nullable_cols.to_string(), cx))
        .child(summary_card("Numeric", numeric_cols.to_string(), cx))
        .child(summary_card("Unique", unique_cols.to_string(), cx))
        .into_any_element()
}

fn summary_card(label: &'static str, value: String, cx: &App) -> AnyElement {
    div()
        .min_w(px(110.))
        .px_3()
        .py_2()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().group_box)
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(
            div()
                .text_size(tokens::text_body())
                .font_semibold()
                .font_family(cx.theme().mono_font_family.clone())
                .child(value),
        )
        .into_any_element()
}

fn render_profile_fallback_list(profiles: &[ColumnProfile], cx: &App) -> AnyElement {
    div()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scrollbar()
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .flex()
        .flex_col()
        .children(profiles.iter().map(|profile| {
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py_1p5()
                .border_b_1()
                .border_color(cx.theme().table_row_border)
                .child(div().w(px(160.)).child(render_profile_cell(profile, 0, cx)))
                .child(div().w(px(100.)).child(render_profile_cell(profile, 1, cx)))
                .child(div().w(px(140.)).child(render_profile_cell(profile, 2, cx)))
                .child(div().w(px(100.)).child(render_profile_cell(profile, 4, cx)))
                .child(div().w(px(100.)).child(render_profile_cell(profile, 5, cx)))
                .child(div().flex_1().child(render_profile_cell(profile, 6, cx)))
        }))
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/table_data_profile_view_tests.rs"]
mod tests;
