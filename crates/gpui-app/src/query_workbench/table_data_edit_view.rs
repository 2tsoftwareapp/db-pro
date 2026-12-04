use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, Window, div, px};

use super::{QueryWorkbench, table_data_preview::TableDataPreview};

mod actions;
mod binary_editor;
mod insertion;

pub(super) fn prepare_editor(preview: &mut TableDataPreview, window: &mut Window, cx: &mut Context<QueryWorkbench>) {
    if let Some(result) = &preview.result {
        preview
            .edit
            .prepare_editor(result, preview.table_info.as_ref(), window, cx);
    }
}

pub(super) fn render_controls(
    preview: &TableDataPreview,
    read_only: bool,
    request_pending: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let staged_count = preview.edit.staged_count();
    let staged_cell_count = preview.edit.staged_cell_count();
    let staged_delete_count = preview.edit.staged_delete_count();
    let staged_insert_count = preview.edit.staged_insert_count();
    let selected_cell = preview.edit.selected_cell();
    let editing_cell = preview.edit.editing_cell();
    let delete_confirmation_open = preview.edit.delete_confirmation_open();
    let insert_form = preview.edit.insert_form();
    let insert_form_open = insert_form.is_some();
    let metadata_ready = preview.table_info.is_some();
    let table_has_key = preview
        .table_info
        .as_ref()
        .and_then(|info| info.primary_key.as_ref())
        .is_some_and(|columns| !columns.is_empty());
    let mutation_allowed = !read_only
        && metadata_ready
        && !preview.edit.outcome_unknown
        && !preview.edit.conflict_requires_discard
        && !preview.edit.is_pending();
    let row_writable = mutation_allowed && table_has_key;
    let selected_row_delete_staged = match (selected_cell, preview.result.as_ref(), preview.table_info.as_ref()) {
        (Some((row, _)), Some(result), Some(info)) => preview.edit.is_row_delete_staged(result, info, row),
        _ => false,
    };
    let mut controls = div().flex().flex_col().gap_2();

    if let Some((row, column)) = editing_cell.filter(|_| !insert_form_open) {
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
            controls = controls.child(binary_editor::render(
                editor,
                label,
                nullable,
                !row_writable || request_pending,
                cx,
            ));
        } else if let Some(editor) = preview.edit.input_editor() {
            controls = controls.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Label::new(label))
                    .child(div().w(px(300.)).child(Input::new(editor)))
                    .child(actions::render_edit_actions(
                        nullable,
                        !row_writable || request_pending,
                        cx,
                    )),
            );
        }
    } else if selected_cell.is_some() && !insert_form_open {
        controls = controls.child(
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
                        .label(if selected_row_delete_staged {
                            "Undo delete"
                        } else {
                            "Stage delete"
                        })
                        .disabled(!row_writable || request_pending || delete_confirmation_open)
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
                })),
        );
    }

    if !insert_form_open {
        controls = controls.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("open-table-preview-insert")
                        .secondary()
                        .label("Add row")
                        .disabled(
                            !mutation_allowed || request_pending || editing_cell.is_some() || delete_confirmation_open,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.begin_table_preview_insert(window, cx);
                            cx.notify();
                        })),
                )
                .child(Label::new(if read_only {
                    "This connection is read-only."
                } else if !metadata_ready {
                    "Loading table structure…"
                } else {
                    "Generated and identity columns are filled by the database."
                })),
        );
    }
    if let Some(form) = insert_form {
        controls = controls.child(insertion::render(form, !mutation_allowed || request_pending, cx));
    }

    if staged_count > 0 {
        let mut summary = Vec::new();
        if staged_cell_count > 0 {
            summary.push(format!("{staged_cell_count} cell change(s)"));
        }
        if staged_delete_count > 0 {
            summary.push(format!("{staged_delete_count} row(s) to delete"));
        }
        if staged_insert_count > 0 {
            summary.push(format!("{staged_insert_count} row(s) to insert"));
        }
        controls = controls.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Label::new(summary.join(" · ")).text_color(if staged_delete_count > 0 {
                    cx.theme().danger
                } else {
                    cx.theme().muted_foreground
                }))
                .child(
                    Button::new("apply-table-cell-edits")
                        .primary()
                        .label("Apply changes")
                        .disabled(!mutation_allowed || request_pending || insert_form_open || delete_confirmation_open)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.apply_table_preview_edits();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("discard-table-cell-edits")
                        .secondary()
                        .label("Discard")
                        .disabled(
                            preview.edit.is_pending()
                                || (preview.edit.outcome_unknown && !preview.edit.refreshed_after_unknown),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.discard_table_preview_edits();
                            cx.notify();
                        })),
                ),
        );
    }
    if delete_confirmation_open {
        controls = controls.child(actions::render_delete_confirmation(
            &format!("{}.{}", preview.schema, preview.table),
            staged_delete_count,
            cx,
        ));
    }
    if let Some(error) = &preview.edit.error {
        controls = controls.child(div().text_color(cx.theme().danger).child(Label::new(error.clone())));
    } else if preview.edit.is_pending() {
        controls = controls.child(
            div()
                .text_color(cx.theme().muted_foreground)
                .child(Label::new("Applying staged changes…")),
        );
    } else if preview.edit.outcome_unknown {
        let message = if preview.edit.refreshed_after_unknown {
            "Live rows were reloaded. Discard staged values after reviewing them."
        } else {
            "The database outcome is unknown. Reload the live rows before discarding."
        };
        controls = controls.child(div().text_color(cx.theme().danger).child(Label::new(message)));
    }
    controls.into_any_element()
}
