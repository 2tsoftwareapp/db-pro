//! Inspector content for the rows that only report: statistics and inbound references.

use db_pro_core::domain::table_properties::{ColumnStatistics, CommonValue, TableProperties};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    ActiveTheme as _, Sizable as _,
};
use gpui_kit::{div, relative, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::format::{estimate, percent};
use super::forms::display_names;
use super::inspector::{field_label, inspector_title};
use super::model::{ObjectId, ObjectKey};
use super::rows::{reports::inbound_id, Cell, Tone};
use super::table_list::tone_color;
use super::QueryWorkbench;
use crate::app::{theme::surface_lowest, tokens};

/// Values shown as bars. The server keeps up to a hundred.
const SHOWN_VALUES: usize = 10;
const VALUE_TONES: [Tone; 5] = [Tone::Success, Tone::Primary, Tone::Warning, Tone::Danger, Tone::Info];

pub(super) fn render_distribution(
    table: &TableProperties,
    key: &ObjectKey,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let ObjectId::Existing(column) = &key.id else {
        return div().into_any_element();
    };
    let Some(statistics) = table.statistics.iter().find(|item| item.column == *column) else {
        return div().into_any_element();
    };
    let dash = || "—".to_owned();
    let null = statistics.null_fraction.map_or_else(dash, percent);
    let distinct = statistics.distinct.map_or_else(dash, estimate);
    let width = statistics.average_width.map_or_else(dash, |width| format!("{width} B"));
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(inspector_title(
            format!("Distribution: {column}"),
            &Cell::tag("SAMPLED", Tone::Primary),
        ))
        .child(
            div()
                .flex()
                .gap_4()
                .child(report_value("Nulls", null, cx))
                .child(report_value("Distinct", distinct, cx))
                .child(report_value("Avg Width", width, cx)),
        )
        .child(render_common_values(statistics, cx))
        .child(report_value("Histogram Bounds", histogram_text(statistics), cx))
        .into_any_element()
}

fn render_common_values(statistics: &ColumnStatistics, cx: &Context<QueryWorkbench>) -> AnyElement {
    if statistics.common_values.is_empty() {
        return report_value("Most Common Values", "None recorded".to_owned(), cx);
    }
    let bars = statistics.common_values.iter().take(SHOWN_VALUES).enumerate();
    let hidden = statistics.common_values.len().saturating_sub(SHOWN_VALUES);
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(field_label("Most Common Values", cx))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_2()
                .rounded(tokens::radius_sm())
                .border_1()
                .border_color(cx.theme().border)
                .bg(surface_lowest(cx.theme()))
                .children(bars.map(|(at, common)| render_bar(common, VALUE_TONES[at % VALUE_TONES.len()], cx))),
        )
        .children((hidden > 0).then(|| {
            div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child(format!("and {hidden} more"))
        }))
        .into_any_element()
}

fn render_bar(common: &CommonValue, tone: Tone, cx: &Context<QueryWorkbench>) -> AnyElement {
    let color = tone_color(tone, cx);
    // Drawing precision only.
    let share = common.fraction.clamp(0., 1.) as f32;
    div()
        .flex()
        .flex_col()
        .gap_1()
        .text_size(tokens::text_caption())
        .font_family(cx.theme().mono_font_family.clone())
        .child(
            div()
                .flex()
                .justify_between()
                .gap_2()
                .child(div().min_w_0().truncate().text_color(color).child(common.value.clone()))
                .child(percent(common.fraction)),
        )
        .child(
            div()
                .w_full()
                .h(tokens::properties_bar_height())
                .rounded(tokens::radius_xs())
                .bg(cx.theme().secondary)
                .child(div().h_full().w(relative(share)).rounded(tokens::radius_xs()).bg(color)),
        )
        .into_any_element()
}

fn histogram_text(statistics: &ColumnStatistics) -> String {
    match (&statistics.histogram_first, &statistics.histogram_last) {
        (Some(first), Some(last)) => {
            format!("{first} to {last}, {} buckets", statistics.histogram_buckets)
        }
        _ => "None recorded".to_owned(),
    }
}

fn report_value(label: &'static str, value: String, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .min_w_0()
        .child(field_label(label, cx))
        .child(
            div()
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .child(value),
        )
        .into_any_element()
}

pub(super) fn render_inbound(table: &TableProperties, key: &ObjectKey, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let found = table
        .inbound
        .iter()
        .find(|reference| matches!(&key.id, ObjectId::Existing(id) if *id == inbound_id(reference)));
    let Some(reference) = found else {
        return div().into_any_element();
    };
    let (schema, name) = (reference.schema.clone(), reference.table.clone());
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(inspector_title(
            reference.name.clone(),
            &Cell::tag("INBOUND", Tone::Primary),
        ))
        .child(report_value("Child Table", format!("{schema}.{name}"), cx))
        .child(report_value("Columns", display_names(&reference.columns), cx))
        .child(report_value(
            "Target Columns",
            display_names(&reference.ref_columns),
            cx,
        ))
        .child(report_value("On Delete", on_delete_text(&reference.on_delete), cx))
        .child(
            Button::new("properties-open-child")
                .secondary()
                .small()
                .label("Open Child Table")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_table_preview(schema.clone(), name.clone(), window, cx);
                    cx.notify();
                })),
        )
        .into_any_element()
}

/// What deleting a row here does to the rows that point at it.
fn on_delete_text(action: &str) -> String {
    let effect = match action {
        "CASCADE" => "child rows are deleted too",
        "SET NULL" => "the child columns become NULL",
        "SET DEFAULT" => "the child columns get their default",
        _ => "rows with children cannot be deleted",
    };
    format!("{action}: {effect}")
}
