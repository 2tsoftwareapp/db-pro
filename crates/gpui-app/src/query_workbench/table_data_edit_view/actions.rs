use gpui_kit::component::{
    Disableable as _,
    button::{Button, ButtonVariants},
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div};

use super::super::QueryWorkbench;

pub(super) fn render_edit_actions(
    nullable: bool,
    stage_disabled: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            Button::new("stage-table-cell-edit")
                .primary()
                .label("Stage change")
                .disabled(stage_disabled)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stage_table_preview_cell_edit(cx);
                    cx.notify();
                })),
        )
        .child(if nullable {
            Button::new("stage-table-cell-null")
                .secondary()
                .label("Set NULL")
                .disabled(stage_disabled)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stage_table_preview_cell_as_null();
                    cx.notify();
                }))
                .into_any_element()
        } else {
            div().into_any_element()
        })
        .child(
            Button::new("cancel-table-cell-edit")
                .secondary()
                .label("Cancel")
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(preview) = &mut this.table_preview {
                        preview.edit.cancel_edit();
                    }
                    cx.notify();
                })),
        )
}
