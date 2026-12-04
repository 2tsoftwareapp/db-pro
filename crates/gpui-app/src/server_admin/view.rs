use gpui_kit::component::{label::Label, scroll::ScrollableElement as _, ActiveTheme as _};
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
            .min_h(px(0.))
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(
                div().flex_1().min_h(px(0.)).overflow_y_scrollbar().child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_5()
                        .child(super::settings_view::render_settings(self, cx))
                        .child(super::audit_view::render_audit(self, cx)),
                ),
            )
    }
}

impl ServerAdminPanel {
    fn render_header(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(div().text_size(px(16.)).child(Label::new("Server administration")))
            .child(
                div().text_size(px(12.)).text_color(cx.theme().muted_foreground).child(
                    Label::new(format!("{} · {}", self.connection.driver, self.connection.name))
                        .text_color(cx.theme().muted_foreground),
                ),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let Some(notice) = &self.notice else {
            return div().into_any_element();
        };
        div()
            .text_color(cx.theme().muted_foreground)
            .child(Label::new(notice.clone()).text_color(cx.theme().muted_foreground))
            .into_any_element()
    }
}
