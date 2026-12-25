//! Panel beside the grid: the focused row, its links and its focused cell.

use db_pro_protocol::{UiCell, UiQueryResult, UiTableColumn};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, AnyElement, ClipboardItem, Context, Hsla, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window,
};

use super::cell_inspector_view::pretty_json;
use super::table_data_cells::{key_icon, staged_color};
use super::table_data_edit::review::RowState;
use super::table_data_edit::values::format_cell_preview;
use super::table_data_preview::{preview_cell_text, TableDataPreview};
use super::table_links::{row_links, LinkKind, RowLink};
use super::table_review_actions::PickedValue;
use super::QueryWorkbench;
use crate::app::notifications::FeedbackLevel;
use crate::app::theme::surface_lowest;
use crate::app::tokens;

const MAX_QUEUED: usize = 20;

/// The focused row as loaded, plus what is staged on top of it.
struct InspectedRow<'a> {
    preview: &'a TableDataPreview,
    result: &'a UiQueryResult,
    row: usize,
    column: usize,
}

impl<'a> InspectedRow<'a> {
    fn new(preview: &'a TableDataPreview) -> Option<Self> {
        let (row, column) = preview.edit.selected_cell()?;
        let result = preview.result.as_ref()?;
        result.rows.get(row)?.get(column)?;
        Some(Self {
            preview,
            result,
            row,
            column,
        })
    }

    fn loaded(&self, column: usize) -> &'a UiCell {
        &self.result.rows[self.row][column]
    }

    fn staged(&self, column: usize) -> Option<&'a UiCell> {
        let info = self.preview.table_info.as_ref()?;
        self.preview
            .edit
            .staged_cell(self.result, info, (self.row, column))
            .map(|(_, _, staged)| staged)
    }

    fn state(&self) -> RowState {
        self.preview.table_info.as_ref().map_or(RowState::Clean, |info| {
            self.preview.edit.row_state(self.result, info, self.row)
        })
    }

    fn column_info(&self) -> Option<&'a UiTableColumn> {
        let name = &self.result.columns[self.column].name;
        self.preview
            .table_info
            .as_ref()?
            .columns
            .iter()
            .find(|column| column.name == *name)
    }
}

/// Values a click can set, for columns with few of them.
fn quick_values(column: &UiTableColumn) -> Vec<String> {
    if column.is_primary_key || column.is_generated || column.is_identity {
        Vec::new()
    } else if !column.enum_labels.is_empty() {
        column.enum_labels.clone()
    } else if column.data_type.to_ascii_lowercase().starts_with("bool") {
        vec!["true".to_owned(), "false".to_owned()]
    } else {
        Vec::new()
    }
}

impl QueryWorkbench {
    /// Opens the row a foreign key cell points at.
    pub(super) fn open_foreign_row(&mut self, row: usize, column: usize, window: &mut Window, cx: &mut Context<Self>) {
        let link = self.table_preview.as_ref().and_then(|preview| {
            let (result, info) = (preview.result.as_ref()?, preview.table_info.as_ref()?);
            let name = &result.columns.get(column)?.name;
            row_links(result, row, info, None)
                .into_iter()
                .find(|link| link.columns.contains(name))
        });
        if let Some(link) = link {
            self.open_row_link(&link, window, cx);
        }
    }

    fn open_row_link(&mut self, link: &RowLink, window: &mut Window, cx: &mut Context<Self>) {
        let key = (link.schema.clone(), link.table.clone());
        self.open_table_rows(key, Some(&link.filter), window, cx);
        cx.notify();
    }

    fn copy_inspected_value(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.push_toast(FeedbackLevel::Info, "Copied", "Copied the value to the clipboard.");
        cx.notify();
    }

    pub(super) fn render_table_inspector(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        let inspected = InspectedRow::new(preview);
        let body = match &inspected {
            None => render_no_row(preview, cx),
            Some(inspected) => div()
                .flex()
                .flex_col()
                .gap_3()
                .children(self.render_links(inspected, cx))
                .child(self.render_focused_cell(inspected, cx))
                .child(render_row_fields(inspected, cx))
                .into_any_element(),
        };
        let queue = (preview.edit.staged_count() > 0).then(|| render_queue(preview, cx));
        div()
            .flex()
            .flex_col()
            .w(tokens::grid_inspector_width())
            .flex_shrink_0()
            .min_h_0()
            .border_l_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .text_size(tokens::text_caption())
            .child(render_heading(inspected.as_ref(), cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .px_3()
                    .pb_3()
                    .child(div().flex().flex_col().gap_3().child(body).children(queue)),
            )
            .into_any_element()
    }

    fn render_links(&self, inspected: &InspectedRow<'_>, cx: &mut Context<Self>) -> Option<AnyElement> {
        let info = inspected.preview.table_info.as_ref()?;
        let summary = self.active_tab().query_schema.summary.as_deref();
        let links = row_links(inspected.result, inspected.row, info, summary);
        if links.is_empty() {
            return None;
        }
        let rows: Vec<AnyElement> = links
            .into_iter()
            .enumerate()
            .map(|(index, link)| render_link(index, link, cx))
            .collect();
        Some(framed(cx).children(rows).into_any_element())
    }

    fn render_focused_cell(&self, inspected: &InspectedRow<'_>, cx: &mut Context<Self>) -> AnyElement {
        let preview = inspected.preview;
        let column = &inspected.result.columns[inspected.column];
        let loaded = inspected.loaded(inspected.column);
        let staged = inspected.staged(inspected.column);
        let is_editing = preview.edit.editing_cell() == Some((inspected.row, inspected.column));
        let buffer = is_editing.then(|| preview.edit.editor_value(cx)).flatten();
        let shown = staged.unwrap_or(loaded);
        let json = json_text(shown);
        let mut card = framed(cx).gap_2().p_2().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(div().min_w_0().truncate().font_semibold().child(format!(
                    "{} ({})",
                    column.name,
                    column.data_type.to_ascii_lowercase()
                )))
                .children(cell_tag(staged.is_some(), is_editing)),
        );
        if staged.is_some() || buffer.is_some() {
            card = card.child(value_line("Original", loaded, cx.theme().muted_foreground, cx));
            if let Some(staged) = staged {
                card = card.child(value_line("Staged", staged, cx.theme().warning, cx));
            }
            if let Some(buffer) = buffer {
                card = card.child(value_line("Editing", &UiCell::Text(buffer), cx.theme().cyan, cx));
            }
        } else if json.is_none() {
            card = card.child(value_block(preview_cell_text(shown), cx));
        }
        card.children(json.map(|json| value_block(json, cx)))
            .child(self.render_cell_actions(inspected, shown, cx))
            .into_any_element()
    }

    fn render_cell_actions(&self, inspected: &InspectedRow<'_>, shown: &UiCell, cx: &mut Context<Self>) -> AnyElement {
        let edit = &inspected.preview.edit;
        let blocked = self.row_edit_blocker(inspected.preview).is_some()
            || edit.has_open_draft()
            || inspected.state() == RowState::Deleted;
        let text = json_text(shown).unwrap_or_else(|| preview_cell_text(shown));
        let copy_label = if matches!(shown, UiCell::Json(_)) {
            "Copy JSON"
        } else {
            "Copy"
        };
        let staged_cell = inspected.staged(inspected.column).is_some();
        div()
            .flex()
            .flex_wrap()
            .gap_1p5()
            .children(render_value_picker(inspected, blocked, cx))
            .child(
                Button::new("inspector-copy-value")
                    .outline()
                    .xsmall()
                    .icon(LucideIcon::Copy)
                    .label(copy_label)
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_inspected_value(text.clone(), cx))),
            )
            .child(
                Button::new("inspector-view-value")
                    .outline()
                    .xsmall()
                    .icon(LucideIcon::Maximize2)
                    .tooltip("View the whole value")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.inspect_active_preview_cell(window, cx);
                        cx.notify();
                    })),
            )
            .when(staged_cell, |row| {
                row.child(
                    Button::new("inspector-revert-cell")
                        .outline()
                        .xsmall()
                        .label("Revert cell")
                        .disabled(!edit.accepts_changes())
                        .on_click(cx.listener(|this, _, _, cx| this.revert_inspected_cell(cx))),
                )
            })
            .when(inspected.state() != RowState::Clean, |row| {
                row.child(
                    Button::new("inspector-revert-row")
                        .danger()
                        .outline()
                        .xsmall()
                        .label("Revert row")
                        .disabled(!edit.accepts_changes())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.revert_selected_table_row();
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    fn revert_inspected_cell(&mut self, cx: &mut Context<Self>) {
        let target = self.table_preview.as_ref().and_then(|preview| {
            let (result, info) = (preview.result.as_ref()?, preview.table_info.as_ref()?);
            let cell = preview.edit.selected_cell()?;
            preview
                .edit
                .staged_cell(result, info, cell)
                .map(|(target, _, _)| target)
        });
        if let Some(target) = target {
            self.revert_staged_change(target);
        }
        cx.notify();
    }
}

fn json_text(cell: &UiCell) -> Option<String> {
    match cell {
        UiCell::Json(json) => Some(pretty_json(json).unwrap_or_else(|| json.clone())),
        _ => None,
    }
}

fn cell_tag(is_staged: bool, is_editing: bool) -> Option<Tag> {
    if is_editing {
        Some(Tag::info().outline().xsmall().child("Editing"))
    } else {
        is_staged.then(|| Tag::warning().outline().xsmall().child("Modified"))
    }
}

fn framed(cx: &Context<QueryWorkbench>) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(cx.theme().border)
        .bg(surface_lowest(cx.theme()))
}

fn render_heading(inspected: Option<&InspectedRow<'_>>, cx: &Context<QueryWorkbench>) -> AnyElement {
    let row = inspected.map(|inspected| {
        let number = inspected.preview.offset + inspected.row as u64 + 1;
        div()
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().muted_foreground)
            .child(format!("Row #{number}"))
    });
    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_shrink_0()
        .gap_2()
        .px_3()
        .py_2()
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .text_size(tokens::text_ui())
                .font_semibold()
                .child(Icon::new(LucideIcon::ListTree).xsmall().text_color(cx.theme().blue))
                .child("Row & Cell Inspector"),
        )
        .children(row)
        .into_any_element()
}

fn render_no_row(preview: &TableDataPreview, cx: &Context<QueryWorkbench>) -> AnyElement {
    let empty_filter =
        preview.result.as_ref().is_some_and(|result| result.rows.is_empty()) && preview.filter.condition().is_some();
    let hint = if empty_filter {
        "The filter matches no rows, so there is nothing to inspect."
    } else {
        "Click a cell to see its value, its row and the rows it links to."
    };
    framed(cx)
        .gap_1()
        .p_3()
        .child(div().font_semibold().child("No row selected"))
        .child(div().text_color(cx.theme().muted_foreground).child(hint))
        .into_any_element()
}

fn render_link(index: usize, link: RowLink, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let (mark, icon, color) = match link.kind {
        LinkKind::References => ("FK →", LucideIcon::Link, cx.theme().blue),
        LinkKind::ReferencedBy => ("PK ←", LucideIcon::GitBranch, cx.theme().warning),
    };
    let target = format!("{}.{}", link.schema, link.table);
    let value = link.value.clone();
    Button::new(("row-link", index))
        .ghost()
        .small()
        .w_full()
        .tooltip(format!("Open {target} WHERE {}", link.filter))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .w_full()
                .text_size(tokens::text_caption())
                .child(Icon::new(icon).xsmall().text_color(color))
                .child(div().flex_shrink_0().child(mark))
                .child(div().flex_1().min_w_0().truncate().child(target))
                .child(
                    div()
                        .max_w_1_3()
                        .truncate()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(color)
                        .child(value),
                ),
        )
        .on_click(cx.listener(move |this, _, window, cx| this.open_row_link(&link, window, cx)))
        .into_any_element()
}

fn value_line(label: &'static str, value: &UiCell, color: Hsla, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_2()
        .py_1()
        .rounded(tokens::radius_xs())
        .border_1()
        .border_color(color.alpha(0.4))
        .child(div().flex_shrink_0().text_color(color).child(label))
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_family(cx.theme().mono_font_family.clone())
                .when(label == "Original", |value| value.line_through())
                .child(format_cell_preview(value)),
        )
        .into_any_element()
}

fn value_block(text: String, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .max_h(tokens::grid_json_height())
        .overflow_y_scrollbar()
        .font_family(cx.theme().mono_font_family.clone())
        .child(text)
        .into_any_element()
}

/// A list for columns with few values, otherwise a button that opens the cell editor.
fn render_value_picker(
    inspected: &InspectedRow<'_>,
    blocked: bool,
    cx: &mut Context<QueryWorkbench>,
) -> Option<AnyElement> {
    let column = inspected.column_info()?;
    if column.is_primary_key || column.is_generated || column.is_identity {
        return None;
    }
    let mut choices: Vec<(String, bool)> = quick_values(column).into_iter().map(|value| (value, false)).collect();
    if choices.is_empty() {
        return Some(
            Button::new("inspector-edit-cell")
                .outline()
                .xsmall()
                .icon(LucideIcon::Pencil)
                .label("Edit")
                .tooltip("Edit this cell (F2)")
                .disabled(blocked)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.begin_table_preview_cell_edit();
                    cx.notify();
                }))
                .into_any_element(),
        );
    }
    if column.nullable {
        choices.push(("NULL".to_owned(), true));
    }
    let workbench = cx.weak_entity();
    Some(
        Button::new("inspector-pick-value")
            .outline()
            .xsmall()
            .label("Set value")
            .dropdown_caret(true)
            .disabled(blocked)
            .dropdown_menu(move |menu: PopupMenu, _, _| {
                choices.iter().fold(menu, |menu, (label, is_null)| {
                    let workbench = workbench.clone();
                    let (label, is_null) = (label.clone(), *is_null);
                    menu.item(PopupMenuItem::new(label.clone()).on_click(move |_, _, cx| {
                        let value = if is_null {
                            PickedValue::Null
                        } else {
                            PickedValue::Text(label.clone())
                        };
                        let _ = workbench.update(cx, |this, cx| {
                            this.stage_picked_value(&value);
                            cx.notify();
                        });
                    }))
                })
            })
            .into_any_element(),
    )
}

fn render_row_fields(inspected: &InspectedRow<'_>, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let info = inspected.preview.table_info.as_ref();
    let row = inspected.row;
    let fields: Vec<AnyElement> = inspected
        .preview
        .visible_columns()
        .into_iter()
        .map(|index| {
            let name = inspected.result.columns[index].name.clone();
            let staged = inspected.staged(index);
            let is_primary_key = info
                .and_then(|info| info.primary_key.as_ref())
                .is_some_and(|key| key.contains(&name));
            let is_foreign_key =
                info.is_some_and(|info| info.foreign_keys.iter().any(|key| key.from_columns.contains(&name)));
            let color = if staged.is_some() {
                cx.theme().warning
            } else {
                cx.theme().foreground
            };
            div()
                .id(("inspector-field", index))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(cx.theme().border)
                .cursor_pointer()
                .when(index == inspected.column, |field| {
                    field.bg(cx.theme().primary.alpha(0.14))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .max_w_1_2()
                        .flex_shrink_0()
                        .text_color(cx.theme().muted_foreground)
                        .children(key_icon(is_primary_key, is_foreign_key, cx))
                        .child(div().min_w_0().truncate().child(name)),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(color)
                        .child(format_cell_preview(staged.unwrap_or(inspected.loaded(index)))),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_table_preview_cell(row, index, cx);
                    if let Some(preview) = &mut this.table_preview {
                        preview.table_state = None;
                    }
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();
    section("Row fields", framed(cx).children(fields).into_any_element(), cx)
}

fn section(title: &'static str, content: AnyElement, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_color(cx.theme().muted_foreground).child(title))
        .child(content)
        .into_any_element()
}

/// Every staged change; clicking the list opens the review.
fn render_queue(preview: &TableDataPreview, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let entries = preview.edit.staged_entries();
    let hidden = entries.len().saturating_sub(MAX_QUEUED);
    let rows: Vec<AnyElement> = entries
        .iter()
        .take(MAX_QUEUED)
        .map(|entry| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().min_w_0().truncate().child(entry.title()))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(staged_color(entry.target, cx))
                        .child(entry.target.verb()),
                )
                .into_any_element()
        })
        .collect();
    let count = entries.len();
    let noun = if count == 1 { "change" } else { "changes" };
    let content = div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            framed(cx)
                .children(rows)
                .children((hidden > 0).then(|| div().px_2().py_1().child(format!("and {hidden} more")))),
        )
        .children(
            (!preview.edit.review_open && preview.edit.conflict().is_none()).then(|| {
                Button::new("inspector-review-changes")
                    .warning()
                    .outline()
                    .small()
                    .w_full()
                    .icon(LucideIcon::GitCompare)
                    .label(format!("Review {count} staged {noun}"))
                    .disabled(preview.edit.has_open_draft())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.save_table_preview_edits();
                        cx.notify();
                    }))
            }),
        )
        .into_any_element();
    section("Staged changes", content, cx)
}

#[cfg(test)]
#[path = "tests/table_inspector_view_tests.rs"]
mod tests;
