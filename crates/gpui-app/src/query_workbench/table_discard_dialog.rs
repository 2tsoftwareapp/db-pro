//! Asks before staged grid changes are thrown away.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, AnyElement, Context, FocusHandle, InteractiveElement as _, IntoElement as _, KeyDownEvent, MouseButton,
    ParentElement as _, Styled as _, Window,
};

use super::table_data_cells::staged_color;
use super::table_data_edit::review::{StagedEntry, StagedRef};
use super::table_data_preview::TableDataPreview;
use super::table_tabs::TableTabKey;
use super::QueryWorkbench;
use crate::app::theme::surface_lowest;
use crate::app::tokens;

/// More would not be read before clicking; the count above the list is complete.
const MAX_LISTED: usize = 50;

pub(super) struct TableDiscardDialog {
    key: TableTabKey,
    closes_tab: bool,
    focus: FocusHandle,
}

impl QueryWorkbench {
    pub(super) fn open_table_discard_dialog(&mut self, closes_tab: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.active_table_key() else {
            return;
        };
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.table_discard_dialog = Some(TableDiscardDialog { key, closes_tab, focus });
        cx.notify();
    }

    fn close_table_discard_dialog(&mut self, cx: &mut Context<Self>) {
        self.table_discard_dialog = None;
        if let Some(preview) = &mut self.table_preview {
            preview.edit.return_focus = true;
            preview.table_state = None;
        }
        cx.notify();
    }

    fn confirm_table_discard(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.table_discard_dialog.take() else {
            return;
        };
        // A submit that started meanwhile owns the changes now.
        let same_table = self.active_table_key().as_ref() == Some(&dialog.key);
        let pending = self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.edit.is_pending());
        if same_table && !pending {
            self.discard_table_preview_edits();
            if dialog.closes_tab {
                self.close_table_tab(&dialog.key);
            }
        }
        cx.notify();
    }

    pub(super) fn render_table_discard_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.table_discard_dialog.as_ref()?;
        let preview = self.table_preview.as_ref()?;
        Some(
            div()
                .id("table-discard-backdrop")
                .track_focus(&dialog.focus)
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .bg(cx.theme().background.opacity(0.62))
                .occlude()
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    // Enter is the default button, which keeps the changes.
                    if matches!(event.keystroke.key.as_str(), "escape" | "enter") {
                        this.close_table_discard_dialog(cx);
                    }
                    cx.stop_propagation();
                }))
                .child(render_card(dialog, preview, &self.connection.driver, cx))
                .into_any_element(),
        )
    }
}

fn render_card(
    dialog: &TableDiscardDialog,
    preview: &TableDataPreview,
    driver: &str,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let count = preview.edit.staged_count();
    let noun = if count == 1 { "change" } else { "changes" };
    let colors = cx.theme().colors;
    let entries = preview.edit.staged_entries();
    div()
        .id("table-discard-dialog")
        .flex()
        .flex_col()
        .gap_3()
        .w(tokens::grid_dialog_width())
        .max_w_full()
        .p_4()
        .rounded(tokens::radius_md())
        .border_1()
        .border_color(colors.border)
        .bg(colors.popover)
        .text_color(colors.popover_foreground)
        .text_size(tokens::text_ui())
        .shadow_lg()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Icon::new(LucideIcon::TriangleAlert).small().text_color(colors.warning))
                .child(div().font_semibold().child(format!("Discard {count} pending {noun}?"))),
        )
        .child(lead(dialog, preview))
        .child(render_entries(&entries, cx))
        .child(
            div()
                .p_2()
                .rounded(tokens::radius_sm())
                .border_1()
                .border_color(colors.blue.alpha(0.4))
                .bg(colors.blue.alpha(0.08))
                .child(consequence(preview.edit.outcome_unknown, driver)),
        )
        .child(render_buttons(cx))
        .into_any_element()
}

fn lead(dialog: &TableDiscardDialog, preview: &TableDataPreview) -> String {
    let (schema, table) = &dialog.key;
    let summary = preview.edit.staged_summary();
    if dialog.closes_tab {
        format!("Closing {schema}.{table} throws these changes away: {summary}.")
    } else {
        format!("This takes back every staged change in {schema}.{table}: {summary}.")
    }
}

fn consequence(outcome_unknown: bool, driver: &str) -> String {
    if outcome_unknown {
        format!("The last submit may have reached {driver}. Discarding does not undo what it saved.")
    } else {
        format!("None of these changes was submitted. The data in {driver} stays as it is.")
    }
}

fn render_entries(entries: &[StagedEntry], cx: &Context<QueryWorkbench>) -> AnyElement {
    let hidden = entries.len().saturating_sub(MAX_LISTED);
    let rows = entries.iter().take(MAX_LISTED).map(|entry| {
        let title = match (&entry.target, &entry.after) {
            (StagedRef::Insert(_), Some(values)) => format!("{} · {values}", entry.title()),
            _ => entry.title(),
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().min_w_0().truncate().child(title))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(staged_color(entry.target, cx))
                    .child(entry.target.verb()),
            )
    });
    div()
        .max_h(tokens::grid_dialog_list_height())
        .overflow_y_scrollbar()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(cx.theme().border)
        .bg(surface_lowest(cx.theme()))
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(tokens::text_caption())
        .children(rows)
        .children((hidden > 0).then(|| div().px_2().py_1().child(format!("and {hidden} more"))))
        .into_any_element()
}

fn render_buttons(cx: &mut Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap_2()
        .child(
            Button::new("discard-table-changes")
                .danger()
                .outline()
                .small()
                .icon(LucideIcon::Trash)
                .label("Discard changes")
                .on_click(cx.listener(|this, _, _, cx| this.confirm_table_discard(cx))),
        )
        .child(
            Button::new("keep-table-changes")
                .primary()
                .small()
                .label("Keep editing")
                .on_click(cx.listener(|this, _, _, cx| this.close_table_discard_dialog(cx))),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/table_discard_dialog_tests.rs"]
mod tests;
