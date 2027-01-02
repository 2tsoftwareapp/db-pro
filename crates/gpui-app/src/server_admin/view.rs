use crate::app::tokens;
use crate::ui;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{label::Label, scroll::ScrollableElement as _, ActiveTheme as _, Icon};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

use super::ServerAdminPanel;

impl Render for ServerAdminPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);
        ui::panel_frame()
            .child(self.render_header(cx))
            .children(self.render_feedback(cx))
            .child(self.render_content(cx))
    }
}

impl ServerAdminPanel {
    fn render_header(&self, cx: &Context<Self>) -> AnyElement {
        ui::panel_header(
            "Server administration",
            self.connection.driver.clone(),
            format!("{} · session settings & CSV audit log", self.connection.name),
            None,
            cx,
        )
    }

    fn render_feedback(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let notice = self.notice.as_ref()?;
        Some(
            div()
                .text_size(tokens::text_caption())
                .child(Label::new(notice.clone()).text_color(cx.theme().muted_foreground))
                .into_any_element(),
        )
    }

    fn render_content(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.supports_postgres() {
            let reason = format!(
                "Server settings and CSV audit logs apply to PostgreSQL connections. {} is not supported.",
                self.connection.driver
            );
            return ui::unsupported_state(
                Icon::new(LucideIcon::Server).size(px(20.)),
                "PostgreSQL server required",
                reason,
            );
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
