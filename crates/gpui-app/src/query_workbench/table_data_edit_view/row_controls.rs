use crate::app::tokens;
use std::collections::BTreeSet;

use db_pro_protocol::{UiCell, UiTableForeignKey};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    date_picker::DatePicker,
    input::Input,
    label::Label,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Styled as _,
};

use super::super::table_data_edit::values::{now_iso_timestamp, today_iso_date, CellEditorHint};
use super::super::{table_data_preview::TableDataPreview, QueryWorkbench};
use super::{actions, binary_editor};

pub(super) fn render(
    preview: &TableDataPreview,
    read_only: bool,
    request_pending: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let selected_cell = preview.edit.selected_cell();
    let editing_cell = preview.edit.editing_cell();
    let insert_form_open = preview.edit.insert_form().is_some();
    let mut controls = div().flex().flex_col().gap_2();

    if !insert_form_open {
        if let Some((row, column)) = editing_cell {
            controls = controls.child(render_editing_cell(
                preview,
                row,
                column,
                row_writable(preview, read_only),
                request_pending,
                cx,
            ));
        } else if selected_cell.is_some() {
            controls = controls.child(render_selected_actions(
                preview,
                read_only,
                row_writable(preview, read_only),
                request_pending,
                cx,
            ));
        }
    }
    controls.into_any_element()
}

fn render_editing_cell(
    preview: &TableDataPreview,
    row: usize,
    column: usize,
    row_writable: bool,
    request_pending: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let col_name = preview
        .result
        .as_ref()
        .and_then(|r| r.columns.get(column))
        .map(|c| c.name.clone())
        .unwrap_or_default();
    let nullable = preview
        .table_info
        .as_ref()
        .and_then(|info| info.columns.iter().find(|c| c.name == col_name))
        .is_some_and(|c| c.nullable);
    let label = if col_name.is_empty() {
        "Edit cell".to_owned()
    } else {
        format!("Edit {col_name} · row {}", preview.offset + row as u64 + 1)
    };
    let disabled = !row_writable || request_pending;
    if let Some(editor) = preview.edit.binary_editor() {
        return binary_editor::render(editor, label, nullable, disabled, cx).into_any_element();
    }
    let Some(editor) = preview.edit.input_editor() else {
        return div().into_any_element();
    };
    let hint = preview.edit.editor_hint();
    let fk = find_column_fk(preview, &col_name);
    let suggestions = distinct_text_suggestions(preview, column, hint);

    let mut main_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_size(tokens::text_badge())
                .font_semibold()
                .child(Label::new(label)),
        )
        .child(div().w(px(240.)).child(Input::new(editor).small()));

    if let Some(picker) = preview.edit.date_picker() {
        let is_datetime = hint == CellEditorHint::DateTime;
        main_row = main_row
            .child(div().w(px(160.)).child(DatePicker::new(picker).small()))
            .child(
                Button::new("cell-edit-today-now")
                    .secondary()
                    .small()
                    .label(if is_datetime { "Now" } else { "Today" })
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(preview) = &this.table_preview {
                            let val = if is_datetime {
                                now_iso_timestamp()
                            } else {
                                today_iso_date()
                            };
                            preview.edit.set_editor_text(val, window, cx);
                        }
                        cx.notify();
                    })),
            );
    }

    if hint == CellEditorHint::Boolean {
        main_row = main_row.child(render_boolean_pills(disabled, cx));
    }

    if hint == CellEditorHint::Json {
        main_row = main_row.child(
            Button::new("cell-edit-inspect-json")
                .secondary()
                .small()
                .icon(LucideIcon::Braces)
                .label("JSON viewer")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_table_preview_cell_inspector(row, column, window, cx);
                    cx.notify();
                })),
        );
    }

    main_row = main_row.child(actions::render_edit_actions(nullable, disabled, cx));

    let mut wrapper = div()
        .flex()
        .flex_col()
        .gap_1p5()
        .p_2()
        .rounded(tokens::radius_md())
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "enter" && !disabled {
                this.stage_table_preview_cell_edit(cx);
                cx.stop_propagation();
                cx.notify();
            } else if event.keystroke.key == "escape" {
                if let Some(preview) = &mut this.table_preview {
                    preview.edit.cancel_edit();
                }
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .child(main_row);

    if let Some(helper) = render_editor_helpers(fk, &suggestions, disabled, cx) {
        wrapper = wrapper.child(helper);
    }
    wrapper.into_any_element()
}

fn render_boolean_pills(disabled: bool, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(
            Button::new("cell-edit-bool-true")
                .secondary()
                .xsmall()
                .label("true")
                .disabled(disabled)
                .on_click(cx.listener(|this, _, window, cx| {
                    if let Some(preview) = &this.table_preview {
                        preview.edit.set_editor_text("true".to_owned(), window, cx);
                    }
                    cx.notify();
                })),
        )
        .child(
            Button::new("cell-edit-bool-false")
                .secondary()
                .xsmall()
                .label("false")
                .disabled(disabled)
                .on_click(cx.listener(|this, _, window, cx| {
                    if let Some(preview) = &this.table_preview {
                        preview.edit.set_editor_text("false".to_owned(), window, cx);
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_editor_helpers(
    fk: Option<&UiTableForeignKey>,
    suggestions: &[String],
    disabled: bool,
    cx: &mut Context<QueryWorkbench>,
) -> Option<AnyElement> {
    if fk.is_none() && suggestions.is_empty() {
        return None;
    }
    let mut row = div().flex().flex_wrap().items_center().gap_1p5();
    if let Some(fk) = fk {
        let target_schema = fk.to_schema.clone();
        let target_table = fk.to_table.clone();
        let target_cols = fk.to_columns.join(", ");
        let fk_label = format!("FK → {target_table}({target_cols})");
        row = row
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(tokens::text_badge())
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(LucideIcon::Link2).xsmall())
                    .child(Label::new(fk_label).text_color(cx.theme().muted_foreground)),
            )
            .child(
                Button::new("cell-edit-open-fk-table")
                    .ghost()
                    .xsmall()
                    .label(format!("Peek {target_table}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_table_preview(target_schema.clone(), target_table.clone(), window, cx);
                        cx.notify();
                    })),
            );
    }
    if !suggestions.is_empty() {
        row = row.child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child(Label::new("Suggestions:").text_color(cx.theme().muted_foreground)),
        );
        for (idx, val) in suggestions.iter().enumerate() {
            let value = val.clone();
            row = row.child(
                Button::new(("cell-suggest", idx))
                    .secondary()
                    .xsmall()
                    .label(val.clone())
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(preview) = &this.table_preview {
                            preview.edit.set_editor_text(value.clone(), window, cx);
                        }
                        cx.notify();
                    })),
            );
        }
    }
    Some(row.into_any_element())
}

fn find_column_fk<'a>(preview: &'a TableDataPreview, col_name: &str) -> Option<&'a UiTableForeignKey> {
    preview
        .table_info
        .as_ref()?
        .foreign_keys
        .iter()
        .find(|fk| fk.from_columns.iter().any(|c| c == col_name))
}

fn distinct_text_suggestions(preview: &TableDataPreview, column: usize, hint: CellEditorHint) -> Vec<String> {
    if hint != CellEditorHint::Plain {
        return Vec::new();
    }
    let Some(result) = preview.result.as_ref() else {
        return Vec::new();
    };
    let mut values = BTreeSet::new();
    for row in &result.rows {
        let Some(UiCell::Text(text)) = row.get(column) else {
            continue;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.len() > 24 || trimmed.contains('\n') {
            return Vec::new();
        }
        values.insert(trimmed.to_owned());
        if values.len() > 6 {
            return Vec::new();
        }
    }
    if values.len() >= 2 {
        values.into_iter().collect()
    } else {
        Vec::new()
    }
}

fn render_selected_actions(
    preview: &TableDataPreview,
    read_only: bool,
    row_writable: bool,
    request_pending: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let metadata_ready = preview.table_info.is_some();
    let table_has_key = preview
        .table_info
        .as_ref()
        .and_then(|info| info.primary_key.as_ref())
        .is_some_and(|columns| !columns.is_empty());
    let delete_staged = match (
        preview.edit.selected_cell(),
        preview.result.as_ref(),
        preview.table_info.as_ref(),
    ) {
        (Some((row, _)), Some(result), Some(info)) => preview.edit.is_row_delete_staged(result, info, row),
        _ => false,
    };
    let selected = preview.edit.selected_cell();
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            Button::new("edit-selected-table-cell")
                .secondary()
                .small()
                .label("Edit cell")
                .disabled(!row_writable || request_pending)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.begin_table_preview_cell_edit();
                    cx.notify();
                })),
        )
        .child(
            Button::new("inspect-selected-table-row")
                .secondary()
                .small()
                .label("Inspect row")
                .disabled(selected.is_none())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let (Some(preview), Some((row, _))) = (&mut this.table_preview, selected) {
                        preview.record_inspector_row = if preview.record_inspector_row == Some(row) {
                            None
                        } else {
                            Some(row)
                        };
                    }
                    cx.notify();
                })),
        )
        .child(
            Button::new("inspect-selected-table-cell")
                .ghost()
                .small()
                .label("Inspect value")
                .disabled(selected.is_none())
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some((row, col)) = selected {
                        this.open_table_preview_cell_inspector(row, col, window, cx);
                    }
                    cx.notify();
                })),
        )
        .child(
            Button::new("toggle-delete-selected-table-row")
                .secondary()
                .small()
                .label(if delete_staged { "Undo delete" } else { "Stage delete" })
                .disabled(!row_writable || request_pending || preview.edit.delete_confirmation_open())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_table_preview_selected_row_delete();
                    cx.notify();
                })),
        )
        .child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child(
                    Label::new(if read_only {
                        "This connection is read-only."
                    } else if !metadata_ready {
                        "Loading table structure…"
                    } else if !table_has_key {
                        "Row edits need a primary key."
                    } else {
                        "Double-click any cell to edit, or inspect the selected row."
                    })
                    .text_color(cx.theme().muted_foreground),
                ),
        )
}

fn row_writable(preview: &TableDataPreview, read_only: bool) -> bool {
    !read_only
        && preview.table_info.is_some()
        && preview
            .table_info
            .as_ref()
            .and_then(|info| info.primary_key.as_ref())
            .is_some_and(|columns| !columns.is_empty())
        && !preview.edit.outcome_unknown
        && !preview.edit.conflict_requires_discard
        && !preview.edit.is_pending()
}
