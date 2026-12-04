use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    Disableable as _,
};
use gpui_kit::{div, px, Context, IntoElement, ParentElement as _, Styled as _};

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
    let nullable = preview
        .result
        .as_ref()
        .and_then(|result| result.columns.get(column))
        .and_then(|result_column| {
            preview
                .table_info
                .as_ref()?
                .columns
                .iter()
                .find(|column| column.name == result_column.name)
        })
        .is_some_and(|column| column.nullable);
    let label = preview
        .result
        .as_ref()
        .and_then(|result| result.columns.get(column))
        .map(|column| format!("Edit {} · row {}", column.name, preview.offset + row as u64 + 1))
        .unwrap_or_else(|| "Edit cell".to_owned());
    if let Some(editor) = preview.edit.binary_editor() {
        return binary_editor::render(editor, label, nullable, !row_writable || request_pending, cx).into_any_element();
    }
    if let Some(editor) = preview.edit.input_editor() {
        return div()
            .flex()
            .items_center()
            .gap_2()
            .child(Label::new(label))
            .child(div().w(px(300.)).child(Input::new(editor)))
            .child(actions::render_edit_actions(
                nullable,
                !row_writable || request_pending,
                cx,
            ))
            .into_any_element();
    }
    div().into_any_element()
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
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            Button::new("edit-selected-table-cell")
                .secondary()
                .label("Edit cell")
                .disabled(!row_writable || request_pending)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.begin_table_preview_cell_edit();
                    cx.notify();
                })),
        )
        .child(
            Button::new("toggle-delete-selected-table-row")
                .secondary()
                .label(if delete_staged { "Undo delete" } else { "Stage delete" })
                .disabled(!row_writable || request_pending || preview.edit.delete_confirmation_open())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_table_preview_selected_row_delete();
                    cx.notify();
                })),
        )
        .child(Label::new(if read_only {
            "This connection is read-only."
        } else if !metadata_ready {
            "Loading table structure…"
        } else if !table_has_key {
            "Row edits need a primary key."
        } else {
            "Select a cell to edit its value or stage its row for deletion."
        }))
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
