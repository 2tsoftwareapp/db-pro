use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    ActiveTheme as _,
};
use gpui_kit::{div, Context, IntoElement, ParentElement as _, Styled as _};

use super::super::QueryWorkbench;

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
