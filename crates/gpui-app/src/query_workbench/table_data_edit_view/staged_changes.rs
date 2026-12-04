use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    label::Label,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div};

use super::super::{QueryWorkbench, table_data_preview::TableDataPreview};

pub(super) fn render(
    preview: &TableDataPreview,
    apply_disabled: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let staged_cell_count = preview.edit.staged_cell_count();
    let staged_delete_count = preview.edit.staged_delete_count();
    let staged_insert_count = preview.edit.staged_insert_count();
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
                .disabled(apply_disabled)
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
        )
        .into_any_element()
}
