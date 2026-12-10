use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    label::Label,
    scroll::ScrollableElement as _,
    tag::Tag,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

use super::ServerAdminPanel;

impl Render for ServerAdminPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);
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
            .child(self.render_content(cx))
    }
}

impl ServerAdminPanel {
    fn render_header(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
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
                                    .child(Label::new("Server administration")),
                            )
                            .child(
                                Tag::secondary()
                                    .outline()
                                    .xsmall()
                                    .child(self.connection.driver.clone()),
                            ),
                    )
                    .child(
                        div().text_size(tokens::text_caption()).child(
                            Label::new(format!("{} · session settings & CSV audit log", self.connection.name))
                                .text_color(cx.theme().muted_foreground),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let Some(notice) = &self.notice else {
            return div().into_any_element();
        };
        div()
            .text_size(tokens::text_caption())
            .child(Label::new(notice.clone()).text_color(cx.theme().muted_foreground))
            .into_any_element()
    }

    fn render_content(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.supports_postgres() {
            let msg = format!(
                "Server settings and CSV audit logs are PostgreSQL-only. {} connections are not supported.",
                self.connection.driver
            );
            return div()
                .flex()
                .flex_col()
                .gap_3()
                .child(Alert::warning("server-admin-unsupported", msg).small())
                .child(
                    Empty::new().min_h(px(180.)).header(
                        EmptyHeader::new()
                            .media(
                                EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                                    Icon::new(LucideIcon::Server)
                                        .size(px(20.))
                                        .text_color(cx.theme().muted_foreground),
                                ),
                            )
                            .title(EmptyTitle::new().child(Label::new("PostgreSQL server required")))
                            .description(EmptyDescription::new().child(Label::new(
                                "Connect to a PostgreSQL server to inspect settings and audit logs.",
                            ))),
                    ),
                )
                .into_any_element();
        }
        div()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .overflow_y_scrollbar()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .pr_2()
                    .child(super::settings_view::render_settings(self, cx))
                    .child(super::audit_view::render_audit(self, cx)),
            )
            .into_any_element()
    }
}
