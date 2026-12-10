use crate::app::tokens;
use db_pro_protocol::UiTableSummary;
use gpui_kit::component::{label::Label, scroll::ScrollableElement as _, ActiveTheme as _};
use gpui_kit::{div, px, Context, IntoElement, ParentElement as _, Styled as _};

use super::QueryWorkbench;

pub(super) fn render_table_relations(table: &UiTableSummary, cx: &mut Context<QueryWorkbench>) -> impl IntoElement {
    if table.foreign_keys.is_empty() {
        return div().into_any_element();
    }

    let rows = table.foreign_keys.iter().fold(
        div().flex().flex_col().gap_1().max_h(px(72.)).overflow_y_scrollbar(),
        |rows, foreign_key| {
            let target = if foreign_key.to_schema.is_empty() {
                foreign_key.to_table.clone()
            } else {
                format!("{}.{}", foreign_key.to_schema, foreign_key.to_table)
            };
            rows.child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        Label::new(format!(
                            "{} → {} ({})",
                            foreign_key.from_columns.join(", "),
                            target,
                            foreign_key.to_columns.join(", ")
                        ))
                        .text_color(cx.theme().muted_foreground),
                    ),
            )
        },
    );

    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(Label::new(format!("Foreign keys ({})", table.foreign_keys.len())))
        .child(rows)
        .into_any_element()
}
