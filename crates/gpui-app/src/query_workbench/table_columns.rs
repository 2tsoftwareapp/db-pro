//! Which columns the grid shows, and the menu that hides them.

use std::collections::BTreeSet;

use db_pro_protocol::UiColumn;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    popover::Popover,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, Anchor, AnyElement, App, Context, IntoElement as _, ParentElement as _, Styled as _, WeakEntity};

use super::table_data_preview::TableDataPreview;
use super::QueryWorkbench;
use crate::app::tokens;

/// Hidden columns by name, so they stay hidden when the rows are read again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct HiddenColumns(BTreeSet<String>);

impl HiddenColumns {
    /// Positions of the columns on screen. All of them, should every one be hidden:
    /// that happens when a table lost the columns that were still shown.
    pub(super) fn shown(&self, columns: &[UiColumn]) -> Vec<usize> {
        let shown: Vec<usize> = (0..columns.len())
            .filter(|index| !self.0.contains(&columns[*index].name))
            .collect();
        if shown.is_empty() {
            (0..columns.len()).collect()
        } else {
            shown
        }
    }

    /// Flips one column. The last one on screen stays.
    pub(super) fn toggle(&mut self, name: &str, columns: &[UiColumn]) {
        if self.0.remove(name) {
            return;
        }
        if self.shown(columns).len() > 1 {
            self.0.insert(name.to_owned());
        }
    }

    pub(super) fn show_all(&mut self) {
        self.0.clear();
    }
}

impl QueryWorkbench {
    pub(super) fn toggle_table_column(&mut self, name: &str, cx: &mut Context<Self>) {
        self.change_table_columns(cx, |hidden, columns| hidden.toggle(name, columns));
    }

    fn change_table_columns(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut HiddenColumns, &[UiColumn])) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let Some(result) = &preview.result else {
            return;
        };
        change(&mut preview.hidden_columns, &result.columns);
        // The focused cell must stay on screen: Delete and F2 act on it.
        let shown = preview.hidden_columns.shown(&result.columns);
        if let Some((row, column)) = preview.edit.selected_cell() {
            if !shown.contains(&column) {
                let nearest = shown.iter().rev().find(|shown| **shown < column).or(shown.first());
                let column = nearest.copied().unwrap_or(0);
                preview.edit.select_cell(row, column);
                preview.selection.select_cell(row, column, false, false);
            }
        }
        preview.table_state = None;
        cx.notify();
    }

    pub(super) fn render_columns_menu(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        let columns = preview
            .result
            .as_ref()
            .map_or(&[][..], |result| result.columns.as_slice());
        let shown = preview.visible_columns();
        let label = if shown.len() == columns.len() {
            format!("Columns ({})", columns.len())
        } else {
            format!("Columns ({}/{})", shown.len(), columns.len())
        };
        let entries: Vec<ColumnEntry> = columns
            .iter()
            .enumerate()
            .map(|(index, column)| ColumnEntry {
                name: column.name.clone(),
                data_type: column.data_type.clone(),
                shown: shown.contains(&index),
                last_shown: shown == [index],
            })
            .collect();
        let workbench = cx.weak_entity();
        Popover::new("table-columns-popover")
            .anchor(Anchor::TopLeft)
            .trigger(
                Button::new("table-columns")
                    .ghost()
                    .small()
                    .icon(LucideIcon::Columns3)
                    .label(label)
                    .disabled(columns.is_empty() || preview.edit.has_open_draft()),
            )
            .content(move |_, _, cx| render_column_list(&entries, &workbench, cx))
            .into_any_element()
    }
}

struct ColumnEntry {
    name: String,
    data_type: String,
    shown: bool,
    last_shown: bool,
}

fn render_column_list(entries: &[ColumnEntry], workbench: &WeakEntity<QueryWorkbench>, cx: &App) -> AnyElement {
    let all = workbench.clone();
    let everything_shown = entries.iter().all(|entry| entry.shown);
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w(tokens::grid_menu_width())
        .text_size(tokens::text_ui())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().font_semibold().child("Columns"))
                .child(
                    Button::new("show-all-columns")
                        .link()
                        .xsmall()
                        .label("Show all")
                        .disabled(everything_shown)
                        .on_click(move |_, _, cx| {
                            let _ = all.update(cx, |this, cx| {
                                this.change_table_columns(cx, |hidden, _| hidden.show_all());
                            });
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .max_h(tokens::grid_menu_height())
                .overflow_y_scrollbar()
                .children(entries.iter().map(|entry| render_column_entry(entry, workbench, cx))),
        )
        .into_any_element()
}

fn render_column_entry(entry: &ColumnEntry, workbench: &WeakEntity<QueryWorkbench>, cx: &App) -> AnyElement {
    let workbench = workbench.clone();
    let name = entry.name.clone();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            Checkbox::new(format!("show-column-{}", entry.name))
                .label(entry.name.clone())
                .checked(entry.shown)
                .disabled(entry.last_shown)
                .on_change(move |_, _, cx| {
                    let _ = workbench.update(cx, |this, cx| this.toggle_table_column(&name, cx));
                }),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(cx.theme().muted_foreground)
                .child(entry.data_type.clone()),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/table_columns_tests.rs"]
mod tests;
