use crate::app::tokens;
use crate::ui;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    group_box::{GroupBox, GroupBoxVariants as _},
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

use super::SecurityPanel;

impl Render for SecurityPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.supports_security() {
            self.ensure_inputs(window, cx);
        }
        ui::panel_frame()
            .child(self.render_header(cx))
            .children(self.render_feedback(cx))
            .children(self.render_confirmation(cx))
            .children(self.render_rls_preview(cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_body(cx)),
            )
    }
}

impl SecurityPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.users_request.is_some();
        let actions = div()
            .flex()
            .items_center()
            .gap_2()
            .when(loading, |row| {
                row.child(Spinner::new().xsmall().color(cx.theme().primary))
            })
            .child(
                Button::new("security-refresh")
                    .secondary()
                    .small()
                    .icon(LucideIcon::RefreshCw)
                    .label(if loading { "Refreshing…" } else { "Refresh roles" })
                    .disabled(loading || !self.supports_security())
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            );
        ui::panel_header(
            "Security",
            self.connection.driver.clone(),
            format!("{} · roles, privileges & row-level security", self.connection.name),
            Some(actions.into_any_element()),
            cx,
        )
    }

    fn render_feedback(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if self.error.is_none() && self.action_request.is_none() && self.notice.is_none() {
            return None;
        }
        let mut feedback = div().flex().flex_col().gap_1p5();
        if let Some(error) = &self.error {
            feedback = feedback.child(Alert::error("security-error", error.clone()).small());
        }
        if self.action_request.is_some() {
            feedback = feedback.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Spinner::new().xsmall().color(cx.theme().primary))
                    .child(muted("Applying security change…".to_owned(), cx)),
            );
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(muted(notice.clone(), cx));
        }
        Some(feedback.into_any_element())
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(pending) = &self.confirmation else {
            return None;
        };
        let is_grant_preflight = pending.grant_preview_sql().is_some();
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().colors.table)
            .child(Label::new(pending.prompt()).text_color(cx.theme().warning));
        if let Some(sql) = pending.grant_preview_sql() {
            card = card.child(
                div()
                    .p_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .font_family("monospace")
                    .child(Label::new(sql)),
            );
        }
        if is_grant_preflight {
            card = card.child(muted(
                "Server permissions are authoritative; PostgreSQL rejects the statement (SQLSTATE 42501) if the \
                 current connection lacks grant authority on this object."
                    .to_owned(),
                cx,
            ));
        }
        Some(
            card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child({
                        let button = Button::new("security-confirm")
                            .label(pending.confirm_label())
                            .disabled(self.action_request.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_action(cx)));
                        if is_grant_preflight {
                            button.primary()
                        } else {
                            button.danger()
                        }
                    })
                    .child(
                        Button::new("security-dismiss")
                            .secondary()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_confirmation(cx))),
                    ),
            )
            .into_any_element(),
        )
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.supports_security() {
            let reason = format!(
                "Role, privilege and row-level security tools apply to PostgreSQL connections. {} is not supported.",
                self.connection.driver
            );
            return ui::unsupported_state(
                Icon::new(LucideIcon::Shield).size(px(20.)),
                "PostgreSQL security required",
                reason,
            );
        }
        let selected = self.selected_role.clone();
        let mut body = div().flex().flex_col().gap_3().pr_2().child(self.render_roles(cx));
        if let Some(role) = selected {
            body = body.child(self.render_role_details(&role, cx));
        } else {
            body = body.child(section("Role details".to_owned()).child(muted(
                "Select a role above to manage attributes, password, memberships, and privileges.".to_owned(),
                cx,
            )));
        }
        body.child(self.render_rls(cx)).into_any_element()
    }
}

pub(super) fn section(title: String) -> GroupBox {
    GroupBox::new().outline().title(title)
}

#[track_caller]
pub(super) fn muted(text: String, cx: &Context<SecurityPanel>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}
