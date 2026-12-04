use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

use super::SecurityPanel;

impl Render for SecurityPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.supports_security() {
            self.ensure_inputs(window, cx);
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(self.render_confirmation(cx))
            .child(self.render_rls_preview(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_body(cx)),
            )
    }
}

impl SecurityPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.users_request.is_some();
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(div().text_size(px(16.)).child(Label::new("Security")))
            .child(
                Button::new("security-refresh")
                    .secondary()
                    .label(if loading { "Refreshing…" } else { "Refresh roles" })
                    .disabled(loading || !self.supports_security())
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1();
        if let Some(error) = &self.error {
            feedback = feedback.child(
                div()
                    .text_color(cx.theme().danger)
                    .child(Label::new(error.clone()).text_color(cx.theme().danger)),
            );
        }
        if self.action_request.is_some() {
            feedback = feedback.child(muted("Applying security change…".to_owned(), cx));
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(muted(notice.clone(), cx));
        }
        feedback.into_any_element()
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = &self.confirmation else {
            return div().into_any_element();
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_1()
            .border_color(cx.theme().warning)
            .child(Label::new(pending.prompt()))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("security-confirm")
                            .danger()
                            .label(pending.confirm_label())
                            .disabled(self.action_request.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_action(cx))),
                    )
                    .child(
                        Button::new("security-dismiss")
                            .secondary()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_confirmation(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.supports_security() {
            let driver = &self.connection.driver;
            return div()
                .flex()
                .flex_col()
                .gap_4()
                .child(section("Security administration".to_owned()).child(muted(
                    format!(
                        "Role and privilege administration is PostgreSQL-only. {driver} connections are not supported."
                    ),
                    cx,
                )))
                .child(self.render_rls(cx))
                .into_any_element();
        }
        let selected = self.selected_role.clone();
        let mut body = div().flex().flex_col().gap_4().child(self.render_roles(cx));
        if let Some(role) = selected {
            body = body.child(self.render_role_details(&role, cx));
        } else {
            body = body.child(section("Role details".to_owned()).child(muted(
                "Select a role to manage its attributes, password, memberships and privileges.".to_owned(),
                cx,
            )));
        }
        body.child(self.render_rls(cx)).into_any_element()
    }
}

pub(super) fn section(title: String) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_size(px(14.)).child(Label::new(title)))
}

pub(super) fn muted(text: String, cx: &Context<SecurityPanel>) -> AnyElement {
    div()
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}
