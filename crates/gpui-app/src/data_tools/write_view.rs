//! Inline write confirmation card: exact target, exact SQL, explicit confirm.

use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::view::muted;
use super::DataToolsPanel;

impl DataToolsPanel {
    pub(super) fn render_write_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = &self.pending_write else {
            return div().into_any_element();
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_1()
            .border_color(cx.theme().warning)
            .child(Label::new(format!("{} — review before running", pending.kind_label)).text_color(cx.theme().warning))
            .child(muted(format!("Target: {}", pending.target_label), cx))
            .child(muted(format!("Rows: {}", pending.row_count), cx))
            .child(
                div()
                    .max_h(px(160.))
                    .p_2()
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_y_scrollbar()
                    .child(Label::new(pending.sql.clone()).text_color(cx.theme().foreground)),
            )
            .child(
                Label::new(
                    "This runs the exact SQL above on the connected database. Review the target before confirming.",
                )
                .text_color(cx.theme().warning),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("data-tools-confirm-write")
                            .danger()
                            .label("Run write")
                            .disabled(self.write_request.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_write(cx))),
                    )
                    .child(
                        Button::new("data-tools-cancel-write")
                            .secondary()
                            .label("Cancel")
                            .disabled(self.write_request.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_write(cx))),
                    ),
            )
            .into_any_element()
    }
}
