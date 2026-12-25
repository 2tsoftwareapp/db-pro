//! Everything about staged changes that sits below the grid.

use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, Window};

use super::{table_data_preview::TableDataPreview, QueryWorkbench};

mod actions;
mod conflict;
mod insertion;
mod review;
mod status;

pub(super) fn prepare_editor(preview: &mut TableDataPreview, window: &mut Window, cx: &mut Context<QueryWorkbench>) {
    let Some(result) = &preview.result else {
        return;
    };
    let was_editing = preview.edit.editing_cell().is_some();
    preview
        .edit
        .prepare_editor(result, preview.table_info.as_ref(), window, cx);
    if was_editing && preview.edit.editing_cell().is_none() {
        // The edit was refused during this render, after the status bar said "Editing".
        let workbench = cx.entity();
        cx.defer(move |cx| workbench.update(cx, |_, cx| cx.notify()));
    }
}

pub(super) fn render_controls(
    preview: &TableDataPreview,
    driver: &str,
    read_only: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let can_change =
        !read_only && preview.table_info.is_some() && preview.request_id.is_none() && preview.edit.accepts_changes();
    let form = preview
        .edit
        .insert_form()
        .map(|form| insertion::render(form, !can_change, cx).into_any_element());
    let confirmation = preview.edit.delete_confirmation_open().then(|| {
        actions::render_delete_confirmation(
            &format!("{}.{}", preview.schema, preview.table),
            preview.edit.staged_delete_count(),
            cx,
        )
        .into_any_element()
    });
    let panel = if let Some(conflict) = preview.edit.conflict() {
        Some(conflict::render(preview, conflict, cx))
    } else if preview.edit.review_open {
        Some(review::render(preview, driver, read_only, cx))
    } else {
        None
    };
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .children(form)
        .children(status::render(preview, cx))
        .children(panel)
        .children(confirmation)
        .into_any_element()
}
