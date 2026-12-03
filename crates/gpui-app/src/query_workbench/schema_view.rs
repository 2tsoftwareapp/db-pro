use gpui_kit::component::{
    ActiveTheme as _,
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
    select::Select,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div, px};

use super::QueryWorkbench;
use super::schema_relations_view::render_table_relations;

impl QueryWorkbench {
    pub(super) fn render_query_schema(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(self.render_schema_control(cx))
            .child(self.render_table_picker(cx))
            .child(self.render_table_columns(cx))
            .child(self.render_schema_overview_action(cx))
            .into_any_element()
    }

    fn render_schema_overview_action(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.active_tab().query_schema.summary.is_none() {
            return div().into_any_element();
        }
        div()
            .w(px(180.))
            .child(
                Button::new("open-schema-overview")
                    .secondary()
                    .label("Schema overview")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_schema_overview = true;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_schema_control(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let schema = &self.active_tab().query_schema;
        if let Some(selector) = &schema.selector {
            return div()
                .flex()
                .items_center()
                .gap_2()
                .child(Label::new("Schema"))
                .child(
                    Select::new(selector)
                        .placeholder("Connection default")
                        .accessibility_label("Query schema")
                        .cleanable(true)
                        .w(px(220.)),
                )
                .into_any_element();
        }
        if schema.request_id.is_some() {
            return schema_status("Loading schema…", cx.theme().muted_foreground).into_any_element();
        }
        if let Some(error) = &schema.error {
            return schema_status(&format!("Schema list unavailable: {error}"), cx.theme().danger).into_any_element();
        }
        if schema.schemas.as_ref().is_some_and(Vec::is_empty) {
            return schema_status("Using connection default.", cx.theme().muted_foreground).into_any_element();
        }
        div().into_any_element()
    }

    fn render_table_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let schema = &self.active_tab().query_schema;
        if let Some(selector) = &schema.table_selector {
            return div()
                .flex()
                .items_center()
                .gap_2()
                .child(Label::new("Browse table"))
                .child(
                    Select::new(selector)
                        .placeholder("Search tables")
                        .accessibility_label("Browse database tables")
                        .w(px(260.)),
                )
                .into_any_element();
        }
        if schema
            .summary
            .as_ref()
            .is_some_and(|summary| summary.table_details.is_empty())
        {
            return schema_status("No tables found on this connection.", cx.theme().muted_foreground)
                .into_any_element();
        }
        div().into_any_element()
    }

    fn render_table_columns(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(table) = self.active_tab().query_schema.selected_table(cx) else {
            return div().into_any_element();
        };
        let columns = table.columns.iter().fold(
            div().flex().flex_col().gap_1().max_h(px(112.)).overflow_y_scrollbar(),
            |rows, column| {
                let constraint = if column.is_primary_key {
                    "Primary key"
                } else if column.nullable {
                    "Nullable"
                } else {
                    "Required"
                };
                rows.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Label::new(column.name.clone()))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child(Label::new(format!("{} · {}", column.data_type, constraint))),
                        ),
                )
            },
        );
        let schema_name = table.schema.clone();
        let table_name = table.name.clone();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(self.render_table_header(schema_name, table_name, cx))
            .child(columns)
            .child(render_table_relations(table, cx))
            .into_any_element()
    }

    fn render_table_header(&self, schema: String, table: String, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(Label::new(format!("{schema}.{table}")))
            .child(
                Button::new("view-table-rows")
                    .secondary()
                    .label("View rows")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_table_preview(schema.clone(), table.clone(), window, cx);
                        cx.notify();
                    })),
            )
    }
}

fn schema_status(message: &str, color: gpui_kit::gpui::Hsla) -> impl IntoElement {
    div()
        .text_size(px(12.))
        .text_color(color)
        .child(Label::new(message.to_owned()))
}
