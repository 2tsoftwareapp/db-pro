use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    group_box::{GroupBox, GroupBoxVariants as _},
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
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
            .min_w(px(0.))
            .min_h(px(0.))
            .p_3()
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(self.render_confirmation(cx))
            .child(self.render_rls_preview(cx))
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
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.render_header_title(cx))
            .child(
                div()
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
                    ),
            )
            .into_any_element()
    }

    fn render_header_title(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .min_w(px(0.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(tokens::text_panel_title())
                            .font_semibold()
                            .child(Label::new("Security")),
                    )
                    .child(
                        Tag::secondary()
                            .outline()
                            .xsmall()
                            .child(self.connection.driver.clone()),
                    ),
            )
            .child(muted(
                format!("{} · roles, privileges & row-level security", self.connection.name),
                cx,
            ))
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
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
        feedback.into_any_element()
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = &self.confirmation else {
            return div().into_any_element();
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
        .into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.supports_security() {
            let msg = format!(
                "Role and privilege administration is PostgreSQL-only. {} connections are not supported.",
                self.connection.driver
            );
            return div()
                .flex()
                .flex_col()
                .gap_3()
                .pr_2()
                .child(Alert::warning("security-unsupported", msg).small())
                .child(render_unsupported_empty(cx))
                .child(self.render_rls(cx))
                .into_any_element();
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

fn render_unsupported_empty(cx: &Context<SecurityPanel>) -> AnyElement {
    Empty::new()
        .min_h(px(140.))
        .header(
            EmptyHeader::new()
                .media(
                    EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                        Icon::new(LucideIcon::Shield)
                            .size(px(20.))
                            .text_color(cx.theme().muted_foreground),
                    ),
                )
                .title(EmptyTitle::new().child(Label::new("PostgreSQL security required")))
                .description(EmptyDescription::new().child(Label::new(
                    "Role, privilege, and row-level security tools apply to PostgreSQL connections.",
                ))),
        )
        .into_any_element()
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
