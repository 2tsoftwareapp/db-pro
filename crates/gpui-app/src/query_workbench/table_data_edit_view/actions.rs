use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, Context, IntoElement, ParentElement as _, Styled as _};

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

pub(super) fn render_delete_confirmation(
    table: &str,
    row_count: usize,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_2()
        .border_1()
        .border_color(cx.theme().danger)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(Label::new(format!("Apply staged changes to {table}?")))
                .child(
                    Label::new(format!("{row_count} row(s) will be permanently deleted."))
                        .text_color(cx.theme().danger),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("confirm-table-preview-delete")
                        .danger()
                        .label("Apply and delete")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirm_table_preview_edits();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("cancel-table-preview-delete")
                        .secondary()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_table_preview_delete_confirmation();
                            cx.notify();
                        })),
                ),
        )
}
