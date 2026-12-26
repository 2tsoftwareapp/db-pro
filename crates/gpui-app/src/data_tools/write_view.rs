//! Inline write confirmation card: exact target, exact SQL, explicit confirm.

use crate::app::tokens;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    label::Label,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::view::{muted, sql_preview_box};
use super::DataToolsPanel;

impl DataToolsPanel {
    pub(super) fn render_write_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = &self.pending_write else {
            return div().into_any_element();
        };
        let warn = "This runs the exact SQL above on the connected database. Review the target before confirming.";
        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().colors.table)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(Tag::warning().outline().xsmall().child(pending.kind_label))
                    .child(
                        div()
                            .text_size(tokens::text_body())
                            .font_semibold()
                            .child(Label::new("Review before running")),
                    ),
            )
            .child(muted(
                format!("Target: {} · {} rows", pending.target_label, pending.row_count),
                cx,
            ))
            .child(sql_preview_box(&pending.sql, px(160.), cx))
            .child(Alert::warning("dt-write-warning", warn).small())
            .child(self.render_write_confirmation_actions(cx))
            .into_any_element()
    }

    fn render_write_confirmation_actions(&self, cx: &mut Context<Self>) -> AnyElement {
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
            )
            .into_any_element()
    }
}
