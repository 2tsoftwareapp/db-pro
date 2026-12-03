use db_pro_protocol::UiTableSummary;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div, px};

use super::super::QueryWorkbench;

pub(super) fn matching_table_indices(tables: &[UiTableSummary], query: &str) -> Vec<usize> {
    if query.is_empty() {
        return (0..tables.len()).collect();
    }
    tables
        .iter()
        .enumerate()
        .filter_map(|(index, table)| {
            (table.name.to_lowercase().contains(query) || table.schema.to_lowercase().contains(query)).then_some(index)
        })
        .collect()
}

impl QueryWorkbench {
    pub(super) fn render_table_search(&self, query: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let mut search = div().flex().items_center().gap_2().child(
            div()
                .w(px(360.))
                .child(Input::new(&self.schema_overview_filter).aria_label("Search tables")),
        );
        if !query.is_empty() {
            search = search.child(
                Button::new("clear-schema-table-search")
                    .secondary()
                    .label("Clear")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.schema_overview_filter
                            .update(cx, |input, cx| input.set_value("", window, cx));
                        cx.notify();
                    })),
            );
        }
        search.into_any_element()
    }
}
