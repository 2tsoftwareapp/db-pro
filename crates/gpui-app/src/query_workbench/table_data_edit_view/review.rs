//! The staged changes and the exact statements that would run.

use db_pro_protocol::UiStatementPreview;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, StyledText};

use super::super::table_data_cells::staged_color;
use super::super::table_data_ddl_view::sql_highlights;
use super::super::table_data_edit::review::StagedEntry;
use super::super::table_data_edit_actions::preview_can_apply;
use super::super::{table_data_preview::TableDataPreview, QueryWorkbench};
use crate::app::theme::surface_lowest;
use crate::app::tokens;

/// Longer lists would make every frame slow; the statements below them stay complete.
const MAX_LISTED: usize = 200;

pub(super) fn render(
    preview: &TableDataPreview,
    driver: &str,
    read_only: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let entries = preview.edit.staged_entries();
    let hidden = entries.len().saturating_sub(MAX_LISTED);
    let locked = !preview.edit.accepts_changes();
    let rows: Vec<AnyElement> = entries
        .iter()
        .take(MAX_LISTED)
        .enumerate()
        .map(|(index, entry)| render_entry(index, entry, locked, cx))
        .collect();
    div()
        .flex()
        .flex_col()
        .h(tokens::grid_review_height())
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(render_header(preview, read_only, cx))
        .child(
            div().flex_1().min_h_0().overflow_y_scrollbar().px_4().pb_2().child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().flex().flex_col().children(rows))
                    .children((hidden > 0).then(|| {
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{hidden} more changes are not listed here."))
                    }))
                    .child(render_statements(preview, driver, cx)),
            ),
        )
        .into_any_element()
}

fn render_header(preview: &TableDataPreview, read_only: bool, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let count = preview.edit.staged_count();
    let pending = preview.edit.is_pending();
    let noun = if count == 1 { "change" } else { "changes" };
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_4()
        .py_2()
        .child(Icon::new(LucideIcon::GitCompare).small().text_color(cx.theme().warning))
        .child(
            div()
                .font_semibold()
                .text_size(tokens::text_ui())
                .child("Review changes"),
        )
        .child(
            Tag::warning()
                .outline()
                .small()
                .child(format!("{} · Not submitted", preview.edit.staged_summary())),
        )
        .child(div().flex_1())
        .child(
            Button::new("submit-table-changes")
                .primary()
                .small()
                .icon(LucideIcon::Upload)
                .label(format!("Submit {count} {noun}"))
                .tooltip("Runs every statement in one transaction")
                .loading(pending)
                .disabled(read_only || !preview_can_apply(preview))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit_table_preview_edits();
                    cx.notify();
                })),
        )
        .child(
            Button::new("close-table-review")
                .ghost()
                .small()
                .icon(LucideIcon::X)
                .tooltip("Close the review")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_table_review();
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_entry(index: usize, entry: &StagedEntry, locked: bool, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let target = entry.target;
    let colors = cx.theme().colors;
    let color = staged_color(target, cx);
    let before = entry.before.clone().map(|before| {
        div()
            .max_w_1_3()
            .truncate()
            .line_through()
            .text_color(colors.muted_foreground)
            .child(before)
    });
    let arrow = entry
        .before
        .is_some()
        .then(|| div().text_color(colors.muted_foreground).child("→"));
    div()
        .flex()
        .items_center()
        .gap_2()
        .py_0p5()
        .border_b_1()
        .border_color(colors.border)
        .text_size(tokens::text_caption())
        .font_family(cx.theme().mono_font_family.clone())
        .child(div().flex_shrink_0().text_color(color).child(target.verb()))
        .child(div().max_w_1_3().truncate().child(entry.title()))
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .children(before)
                .children(arrow)
                .children(
                    entry
                        .after
                        .clone()
                        .map(|after| div().min_w_0().truncate().text_color(color).child(after)),
                ),
        )
        .child(
            Button::new(("revert-staged-change", index))
                .ghost()
                .xsmall()
                .icon(LucideIcon::Undo2)
                .tooltip("Revert this change")
                .disabled(locked)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.revert_staged_change(target);
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_statements(preview: &TableDataPreview, driver: &str, cx: &Context<QueryWorkbench>) -> AnyElement {
    let frame = div()
        .flex()
        .flex_col()
        .gap_1()
        .p_2()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(cx.theme().border)
        .bg(surface_lowest(cx.theme()))
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(tokens::text_caption());
    let Some(shown) = &preview.edit.sql_preview else {
        return frame.into_any_element();
    };
    if shown.request.is_some() {
        return frame
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Spinner::new().xsmall())
                    .child("Building the statements…"),
            )
            .into_any_element();
    }
    match &shown.statements {
        Err(error) => frame
            .text_color(cx.theme().danger)
            .child(format!("The statements cannot be shown: {error}"))
            .into_any_element(),
        Ok(statements) => frame
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("-- One transaction: either every change is saved or none is."),
            )
            .children(
                statements
                    .iter()
                    .take(MAX_LISTED)
                    .map(|statement| render_statement(statement, driver, cx)),
            )
            .into_any_element(),
    }
}

fn render_statement(statement: &UiStatementPreview, driver: &str, cx: &Context<QueryWorkbench>) -> AnyElement {
    let text = statement_text(statement);
    let highlights = sql_highlights(&text, driver, cx);
    div()
        .child(StyledText::new(text).with_highlights(highlights))
        .into_any_element()
}

/// The statement, with its values in a comment on the same line.
fn statement_text(statement: &UiStatementPreview) -> String {
    if statement.params.is_empty() {
        return format!("{};", statement.sql);
    }
    let values: Vec<String> = statement
        .params
        .iter()
        .enumerate()
        // A line break would end the comment.
        .map(|(index, value)| format!("{} = {}", index + 1, value.replace(['\n', '\r'], " ")))
        .collect();
    format!("{}; -- {}", statement.sql, values.join(", "))
}

#[cfg(test)]
#[path = "../tests/table_review_view_tests.rs"]
mod tests;
