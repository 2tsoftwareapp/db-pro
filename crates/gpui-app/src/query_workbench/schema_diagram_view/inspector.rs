//! Right-docked detail panel for the relationship selected in the structured
//! Relationships list: constraint name, both endpoints, and the `ON UPDATE` /
//! `ON DELETE` rules the provider reported for the foreign key.

use crate::app::tokens;
use db_pro_protocol::UiSchemaSummary;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::InteractiveElement as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::super::QueryWorkbench;
use super::layout::DiagramLayout;
use super::structured_list::{edge_cardinality, qualified_columns, Cardinality};

impl QueryWorkbench {
    pub(super) fn render_relationship_inspector(
        &self,
        summary: &UiSchemaSummary,
        layout: &DiagramLayout,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let edge_index = self.schema_diagram_selected_edge?;
        let edge = layout.edges.get(edge_index)?;
        let source = summary.table_details.get(edge.source_index)?;
        let cardinality = edge_cardinality(summary, edge);

        let body = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded(tokens::radius_sm())
                    .border_1()
                    .border_color(cx.theme().info.alpha(0.5))
                    .bg(cx.theme().info.alpha(0.1))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(label_caption("Selected edge", cx))
                            .child(mono_value(cardinality.label(), cx)),
                    )
                    .child(mono_value(&edge.name, cx))
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                Label::new(relationship_sentence(
                                    source.name.as_str(),
                                    &edge.target_table,
                                    cardinality,
                                ))
                                .text_color(cx.theme().muted_foreground),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(label_caption("Endpoints & key columns", cx))
                    .child(endpoint_card(
                        "Source (child)",
                        "FK",
                        &qualified_columns(&source.schema, &source.name, &edge.source_columns),
                        cx,
                    ))
                    .child(endpoint_card(
                        "Target (parent)",
                        "PK",
                        &qualified_columns(&edge.target_schema, &edge.target_table, &edge.target_columns),
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(label_caption("Constraint rules", cx))
                    .child(rule_row("ON UPDATE", &edge.on_update, cx))
                    .child(rule_row("ON DELETE", &edge.on_delete, cx)),
            );

        Some(
            div()
                .flex()
                .flex_col()
                .w(tokens::grid_inspector_width())
                .flex_shrink_0()
                .min_h(px(0.))
                .border_l_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().sidebar)
                .child(render_inspector_heading(cx))
                .child(div().flex_1().min_h(px(0.)).overflow_y_scrollbar().child(body))
                .into_any_element(),
        )
    }
}

fn render_inspector_heading(cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_shrink_0()
        .gap_2()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .text_size(tokens::text_ui())
                .font_semibold()
                .child(Icon::new(LucideIcon::Link).xsmall().text_color(cx.theme().info))
                .child("Relationship Inspector"),
        )
        .child(
            Button::new("close-relationship-inspector")
                .ghost()
                .xsmall()
                .icon(LucideIcon::X)
                .accessibility_label("Close relationship inspector")
                .tooltip("Close the relationship inspector")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.schema_diagram_selected_edge = None;
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn relationship_sentence(source_table: &str, target_table: &str, cardinality: Cardinality) -> String {
    if cardinality == Cardinality::OneToOne {
        format!("Each {source_table} row references at most one {target_table} row.")
    } else {
        format!("Many {source_table} rows can reference one {target_table} row.")
    }
}

/// The provider leaves `ON UPDATE`/`ON DELETE` empty when it does not report a rule
/// (e.g. an unset default); show that explicitly instead of a blank value.
fn display_rule(value: &str) -> &str {
    if value.trim().is_empty() {
        "Not reported"
    } else {
        value
    }
}

fn endpoint_card(title: &'static str, kind: &'static str, value: &str, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .id(title)
        .flex()
        .flex_col()
        .gap_1()
        .p_2()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(label_caption(title, cx))
                .child(mono_value(kind, cx)),
        )
        .child(mono_value(value, cx))
        .into_any_element()
}

fn rule_row(label: &'static str, value: &str, cx: &Context<QueryWorkbench>) -> AnyElement {
    let shown = display_rule(value);
    div()
        .id(label)
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_2()
        .py_1()
        .rounded(tokens::radius_xs())
        .border_1()
        .border_color(cx.theme().border)
        .child(label_caption(label, cx))
        .child(mono_value(shown, cx))
        .into_any_element()
}

#[track_caller]
fn label_caption(text: &'static str, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}

fn mono_value(text: &str, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .min_w_0()
        .truncate()
        .font_family(cx.theme().mono_font_family.clone())
        .text_color(cx.theme().foreground)
        .child(text.to_owned())
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/inspector_tests.rs"]
mod tests;
