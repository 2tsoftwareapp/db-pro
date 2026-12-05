use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
    select::Select,
    ActiveTheme as _, Sizable as _,
};
use gpui_kit::{div, px, Context, IntoElement, ParentElement as _, Styled as _};

use super::schema_relations_view::render_table_relations;
use super::QueryWorkbench;

impl QueryWorkbench {
    pub(super) fn render_schema_overview_action(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.active_tab().query_schema.summary.is_none() {
            return div().into_any_element();
        }
        div()
            .flex_shrink_0()
            .child(
                Button::new("open-schema-overview")
                    .secondary()
                    .xsmall()
                    .icon(LucideIcon::Network)
                    .label("Overview")
                    .tooltip("Schema overview & ER diagram")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_schema_overview = true;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_ddl_action(&self, schema: String, table: String, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new("view-table-ddl")
            .ghost()
            .xsmall()
            .label("DDL")
            .on_click(cx.listener(move |this, _, _, cx| {
                this.load_table_ddl(schema.clone(), table.clone());
                cx.notify();
            }))
    }

    pub(super) fn render_schema_control(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let schema = &self.active_tab().query_schema;
        if let Some(selector) = &schema.selector {
            return div()
                .child(
                    Select::new(selector)
                        .placeholder("Connection default")
                        .accessibility_label("Query schema")
                        .cleanable(true)
                        .w_full(),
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
        div()
            .text_size(px(12.))
            .text_color(cx.theme().muted_foreground)
            .pl_1()
            .child(Label::new("Explorer").text_color(cx.theme().muted_foreground))
            .into_any_element()
    }

    pub(super) fn render_table_columns(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                            div().text_size(px(12.)).text_color(cx.theme().muted_foreground).child(
                                Label::new(format!("{} · {}", column.data_type, constraint))
                                    .text_color(cx.theme().muted_foreground),
                            ),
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
            .text_size(px(13.))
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
            .child(self.render_ddl_action(schema.clone(), table.clone(), cx))
            .child(
                Button::new("view-table-rows")
                    .secondary()
                    .xsmall()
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
        .child(Label::new(message.to_owned()).text_color(color))
}
