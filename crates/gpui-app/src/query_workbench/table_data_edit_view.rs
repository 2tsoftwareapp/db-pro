use gpui_kit::{div, Context, IntoElement, ParentElement as _, Styled as _, Window};

use super::{table_data_preview::TableDataPreview, QueryWorkbench};

mod actions;
mod binary_editor;
mod insertion;
mod row_controls;
mod staged_changes;
mod status;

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
    let delete_confirmation_open = preview.edit.delete_confirmation_open();
    let insert_form = preview.edit.insert_form();
    let insert_form_open = insert_form.is_some();
    let mutation_allowed = !read_only
        && preview.table_info.is_some()
        && !preview.edit.outcome_unknown
        && !preview.edit.conflict_requires_discard
        && !preview.edit.is_pending();
    let row_controls_visible = preview.edit.editing_cell().map_or_else(
        || preview.edit.selected_cell().is_some(),
        |_| preview.edit.input_editor().is_some() || preview.edit.binary_editor().is_some(),
    );
    let mut controls = div().flex().flex_col().gap_2();

    if !insert_form_open && row_controls_visible {
        controls = controls.child(row_controls::render(preview, read_only, request_pending, cx));
    }

    if !insert_form_open {
        controls = controls.child(insertion::render_add_row_button(
            preview,
            read_only,
            request_pending,
            mutation_allowed,
            cx,
        ));
    }
    if let Some(form) = insert_form {
        controls = controls.child(insertion::render(form, !mutation_allowed || request_pending, cx));
    }

    if preview.edit.staged_count() > 0 {
        controls = controls.child(staged_changes::render(
            preview,
            !mutation_allowed || request_pending || insert_form_open || delete_confirmation_open,
            cx,
        ));
    }
    if delete_confirmation_open {
        controls = controls.child(actions::render_delete_confirmation(
            &format!("{}.{}", preview.schema, preview.table),
            preview.edit.staged_delete_count(),
            cx,
        ));
    }
    if preview.edit.error.is_some() || preview.edit.is_pending() || preview.edit.outcome_unknown {
        controls = controls.child(status::render(preview, cx));
    }
    controls.into_any_element()
}
