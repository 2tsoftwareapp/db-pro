use crate::app::tokens;
use db_pro_protocol::UiSchemaSummary;
use gpui_kit::component::{label::Label, ActiveTheme as _};
use gpui_kit::{div, Context, IntoElement, ParentElement as _, Styled as _};

use super::super::QueryWorkbench;
use super::layout::DiagramLayout;

pub(super) fn render_relationships(
    summary: &UiSchemaSummary,
    layout: &DiagramLayout,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    if layout.edges.is_empty() {
        return div()
            .text_size(tokens::text_caption())
            .text_color(cx.theme().muted_foreground)
            .child(
                Label::new("This table has no foreign-key links in the visible neighborhood.")
                    .text_color(cx.theme().muted_foreground),
            )
            .into_any_element();
    }

    let rows = layout.edges.iter().fold(div().flex().flex_col().gap_1(), |rows, edge| {
        let source = &summary.table_details[edge.source_index];
        rows.child(
            div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child(
                    Label::new(format!(
                        "{}.{} · {} ({}) → {}.{} ({})",
                        source.schema,
                        source.name,
                        edge.name,
                        edge.source_columns.join(", "),
                        edge.target_schema,
                        edge.target_table,
                        edge.target_columns.join(", ")
                    ))
                    .text_color(cx.theme().muted_foreground),
                ),
        )
    });
    let rows = if layout.omitted_edges > 0 {
        rows.child(
            div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child(
                    Label::new(format!("{} additional relationships omitted", layout.omitted_edges))
                        .text_color(cx.theme().muted_foreground),
                ),
        )
    } else {
        rows
    };
    rows.into_any_element()
}
