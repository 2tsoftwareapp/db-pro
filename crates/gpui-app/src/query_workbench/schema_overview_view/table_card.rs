use crate::app::tokens;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    ActiveTheme as _,
};
use gpui_kit::{div, px, Context, IntoElement, ParentElement as _, Styled as _};

use super::super::QueryWorkbench;

impl QueryWorkbench {
    pub(super) fn render_schema_table_row(
        &mut self,
        table: &db_pro_protocol::UiTableSummary,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let schema = table.schema.clone();
        let table_name = table.name.clone();
        let preview_schema = schema.clone();
        let preview_table = table_name.clone();
        let metadata = format!(
            "{} columns · {} relationships · {}",
            table.columns.len(),
            table.foreign_keys.len(),
            table
                .row_count
                .map_or_else(|| "row count unavailable".to_owned(), |count| format!("{count} rows"))
        );
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .h(px(72.))
            .w_full()
            .px_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Label::new(format!("{schema}.{table_name}")))
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child(Label::new(metadata).text_color(cx.theme().muted_foreground)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new(format!("view-overview-{schema}-{table_name}"))
                            .secondary()
                            .label("View rows")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_table_preview(preview_schema.clone(), preview_table.clone(), window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new(format!("diagram-overview-{schema}-{table_name}"))
                            .secondary()
                            .label("Diagram")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_schema_diagram(schema.clone(), table_name.clone());
                                cx.notify();
                            })),
                    ),
            )
    }
}
