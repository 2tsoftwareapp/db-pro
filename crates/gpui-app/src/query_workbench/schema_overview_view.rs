use crate::app::tokens;
use crate::ui::scoped;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    v_virtual_list, ActiveTheme as _,
};
use gpui_kit::{div, px, size, Context, IntoElement, ParentElement as _, Styled as _};
use std::rc::Rc;

mod table_card;

use super::QueryWorkbench;

mod table_search;

impl QueryWorkbench {
    pub(super) fn render_schema_overview(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(summary) = self.active_tab().query_schema.summary.as_ref() else {
            return div().into_any_element();
        };
        let table_count = summary.table_details.len();
        let view_count = summary.views.len();
        let query = self.schema_overview_filter.read(cx).value().trim().to_lowercase();
        let visible_table_indices = table_search::matching_table_indices(&summary.table_details, &query);
        let visible_count = visible_table_indices.len();
        let no_tables = table_count == 0;
        let no_matches = !no_tables && visible_count == 0;
        let summary = summary.clone();
        let item_sizes = Rc::new(vec![size(px(0.), px(72.)); visible_count]);
        let rows = v_virtual_list(
            cx.entity(),
            "schema-overview-rows",
            item_sizes,
            move |this, visible, _window, cx| {
                visible
                    .map(|index| {
                        let table_index = visible_table_indices[index];
                        let row = this.render_schema_table_row(&summary.table_details[table_index], cx);
                        scoped(("schema-table", table_index), row)
                    })
                    .collect::<Vec<_>>()
            },
        );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_3()
            .child(render_overview_header(
                table_count,
                visible_count,
                view_count,
                query.is_empty(),
                cx,
            ))
            .child(self.render_table_search(&query, cx))
            .child(render_overview_body(rows, no_tables, no_matches, &query, cx))
            .into_any_element()
    }
}

fn render_overview_header(
    table_count: usize,
    visible_count: usize,
    view_count: usize,
    is_unfiltered: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let table_summary = if is_unfiltered {
        format!("{table_count} tables · {view_count} views")
    } else {
        format!("Showing {visible_count} of {table_count} tables · {view_count} views")
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(Label::new("Schema overview"))
                .child(
                    div()
                        .text_size(tokens::text_caption())
                        .text_color(cx.theme().muted_foreground)
                        .child(Label::new(table_summary).text_color(cx.theme().muted_foreground)),
                ),
        )
        .child(
            Button::new("back-to-query-schema")
                .secondary()
                .label("Back to query")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_schema_overview = false;
                    cx.notify();
                })),
        )
}

fn render_overview_body(
    rows: impl IntoElement,
    no_tables: bool,
    no_matches: bool,
    query: &str,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    if no_tables {
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .text_color(cx.theme().muted_foreground)
            .child(Label::new("No accessible tables found.").text_color(cx.theme().muted_foreground))
            .into_any_element()
    } else if no_matches {
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .text_color(cx.theme().muted_foreground)
            .child(Label::new(format!("No tables match ‘{query}’.")).text_color(cx.theme().muted_foreground))
            .into_any_element()
    } else {
        div().flex_1().min_h(px(0.)).child(rows).into_any_element()
    }
}
