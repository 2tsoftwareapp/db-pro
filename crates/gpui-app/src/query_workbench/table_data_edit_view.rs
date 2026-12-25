//! Everything about staged changes that sits below the grid.

use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, Window};

use super::{table_data_preview::TableDataPreview, QueryWorkbench};

mod actions;
mod conflict;
mod review;
mod status;

pub(super) fn prepare_editor(preview: &mut TableDataPreview, window: &mut Window, cx: &mut Context<QueryWorkbench>) {
    let Some(result) = &preview.result else {
        return;
    };
    preview.edit.prepare_delete_confirmation(window, cx);
    if let Some(info) = &preview.table_info {
        preview.edit.apply_fill_answer(&info.columns, window, cx);
    }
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
    referencing: &[String],
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let confirmation = preview
        .edit
        .delete_confirmation_open()
        .then(|| actions::render_delete_confirmation(preview, referencing, cx).into_any_element());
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
        .children(status::render(preview, cx))
        .children(panel)
        .children(confirmation)
        .into_any_element()
}
