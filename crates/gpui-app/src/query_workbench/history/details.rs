//! Query Details: outcome, full SQL and the two ways to take the SQL to an editor.

use db_pro_core::domain::sql_syntax::{tokenize_sql, SqlSyntaxDialect};
use db_pro_protocol::UiQueryHistoryStatus;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, AnyElement, ClipboardItem, Context, Hsla, IntoElement as _, ParentElement as _, Styled as _, StyledText,
};

use super::model::{duration_label, has_masked_secret, outcome_label, prefix, source_label, HistoryRow};
use super::view::outcome_color;
use crate::app::{
    notifications::FeedbackLevel,
    theme::{error_accent, surface_lowest},
    tokens,
};
use crate::query_workbench::{highlighter::build_highlight_runs, QueryWorkbench};

/// SQL is laid out again on every frame, so a very long script shows only its start.
const SQL_PREVIEW_BYTES: usize = 16 * 1_024;

impl QueryWorkbench {
    pub(super) fn render_history_details(&self, cx: &mut Context<Self>) -> AnyElement {
        let row = self.history.selected_row();
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .bg(cx.theme().sidebar)
            .child(render_details_title(cx))
            .child(
                div().flex_1().min_h_0().child(match row {
                    Some(row) => self.render_entry(row, cx),
                    None => caption("Select a query to see its details.", cx.theme().muted_foreground)
                        .p_3()
                        .into_any_element(),
                }),
            )
            .when(row.is_some(), |panel| panel.child(render_details_actions(cx)))
            .into_any_element()
    }

    fn render_entry(&self, row: &HistoryRow, cx: &mut Context<Self>) -> AnyElement {
        let content = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .child(render_run_facts(row, cx))
            .children(render_error(row, cx))
            .child(render_sql_heading(cx))
            .when(has_masked_secret(&row.entry.sql), |column| {
                column.child(caption(
                    "Secrets were replaced with *** when this query was saved. Fill them in before you run it.",
                    cx.theme().warning,
                ))
            })
            .child(self.render_full_sql(&row.entry.sql, cx));
        div()
            .size_full()
            .overflow_y_scrollbar()
            .child(content)
            .into_any_element()
    }

    fn render_full_sql(&self, sql: &str, cx: &Context<Self>) -> AnyElement {
        let shown = prefix(sql, SQL_PREVIEW_BYTES);
        let tokens = tokenize_sql(shown, SqlSyntaxDialect::from_driver_name(&self.connection.driver));
        let runs = build_highlight_runs(&tokens, &(0..shown.len()), cx.theme().highlight_theme.as_ref());
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                card(cx)
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(tokens::text_caption())
                    .child(StyledText::new(shown.to_owned()).with_highlights(runs)),
            )
            .when(shown.len() < sql.len(), |column| {
                column.child(caption(
                    "Only the start is shown. Copy, insert and open use the whole script.",
                    cx.theme().muted_foreground,
                ))
            })
            .into_any_element()
    }
}

fn render_details_title(cx: &mut Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .px_3()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(Icon::new(LucideIcon::Clock).xsmall().text_color(cx.theme().info))
        .child(
            div()
                .flex_1()
                .text_size(tokens::text_ui())
                .font_semibold()
                .child("Query Details"),
        )
        .child(
            Button::new("collapse-history-details")
                .outline()
                .xsmall()
                .icon(LucideIcon::ChevronRight)
                .accessibility_label("Collapse query details")
                .tooltip("Collapse query details")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.history.details_hidden = true;
                    this.history.focus.focus(window, cx);
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_run_facts(row: &HistoryRow, cx: &Context<QueryWorkbench>) -> AnyElement {
    let text = cx.theme().foreground;
    let ran_at = row.started_at.map_or_else(
        || row.entry.started_at.clone(),
        |at| at.format("%Y-%m-%d %H:%M:%S").to_string(),
    );
    card(cx)
        .child(fact("Outcome", outcome_label(&row.entry), outcome_color(row, cx), cx))
        .child(fact("Ran at", ran_at, text, cx))
        .child(fact("Duration", duration_label(&row.entry), text, cx))
        .children(row.entry.schema.clone().map(|schema| fact("Schema", schema, text, cx)))
        .child(fact(
            "Source",
            source_label(row.entry.source).to_owned(),
            cx.theme().info,
            cx,
        ))
        .into_any_element()
}

fn fact(label: &'static str, value: String, color: Hsla, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .items_start()
        .justify_between()
        .gap_3()
        .child(caption(label, cx.theme().muted_foreground).flex_none())
        .child(
            caption(value, color)
                .min_w_0()
                .font_family(cx.theme().mono_font_family.clone()),
        )
        .into_any_element()
}

/// The message of a failure, or what is unknown about a cancelled statement.
fn render_error(row: &HistoryRow, cx: &Context<QueryWorkbench>) -> Option<AnyElement> {
    let message = row.entry.error_summary.clone()?;
    let color = match row.entry.status {
        UiQueryHistoryStatus::Failed => error_accent(cx.theme()),
        _ => cx.theme().warning,
    };
    Some(
        card(cx)
            .border_color(color.opacity(0.5))
            .font_family(cx.theme().mono_font_family.clone())
            .child(caption(message, color))
            .into_any_element(),
    )
}

fn render_sql_heading(cx: &mut Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(caption("FULL SQL", cx.theme().muted_foreground))
        .child(
            Button::new("copy-history-sql")
                .ghost()
                .xsmall()
                .icon(LucideIcon::Copy)
                .accessibility_label("Copy SQL")
                .tooltip("Copy SQL")
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(row) = this.history.selected_row() {
                        cx.write_to_clipboard(ClipboardItem::new_string(row.entry.sql.clone()));
                        this.push_toast(FeedbackLevel::Info, "Copied", "Copied SQL to clipboard.");
                        cx.notify();
                    }
                })),
        )
        .into_any_element()
}

fn render_details_actions(cx: &mut Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_2()
        .p_3()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(caption("Inserts SQL without running it.", cx.theme().muted_foreground))
        .child(
            Button::new("insert-history-sql")
                .primary()
                .small()
                .w_full()
                .icon(LucideIcon::TextCursorInput)
                .label("Insert into editor")
                .on_click(cx.listener(|this, _, window, cx| this.insert_history_entry(window, cx))),
        )
        .child(
            Button::new("open-history-sql")
                .outline()
                .small()
                .w_full()
                .icon(LucideIcon::SquarePlus)
                .label("Open as new tab")
                .on_click(cx.listener(|this, _, window, cx| this.open_history_entry(window, cx))),
        )
        .into_any_element()
}

fn card(cx: &Context<QueryWorkbench>) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .p_2p5()
        .rounded(tokens::radius_md())
        .border_1()
        .border_color(cx.theme().border)
        .bg(surface_lowest(cx.theme()))
        .overflow_hidden()
}

fn caption(text: impl Into<gpui_kit::SharedString>, color: Hsla) -> gpui_kit::Div {
    div()
        .text_size(tokens::text_caption())
        .text_color(color)
        .child(text.into())
}
