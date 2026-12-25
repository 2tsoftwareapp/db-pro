use super::QueryWorkbench;
use crate::app::tokens;
use gpui_kit::component::{input::Input, label::Label, scroll::ScrollableElement as _, ActiveTheme as _};
use gpui_kit::{div, px, Context, IntoElement, ParentElement as _, Styled as _, Window};

impl QueryWorkbench {
    pub(super) fn sync_query_parameters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_tab();
        let tab_id = tab.id.clone();
        let sql = tab.editor.read(cx).value().to_string();
        let driver = self.connection.driver.clone();
        self.active_tab_mut()
            .query_parameters
            .sync(&sql, &driver, tab_id, window, cx);
    }

    pub(super) fn render_query_parameters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let parameters = &self.active_tab().query_parameters;
        if parameters.discovered().is_empty() {
            return div().into_any_element();
        }
        let mut rows = div().flex().flex_col().gap_2().max_h(px(96.)).overflow_y_scrollbar();
        for parameter in parameters.discovered() {
            let Some(state) = parameters.input(&parameter.name).cloned() else {
                continue;
            };
            let name = parameter.name.clone();
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().w(px(120.)).child(Label::new(name.clone())))
                    .child(div().w(px(320.)).child(Input::new(&state))),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .py_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Label::new("Parameters"))
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child(Label::new("Values are bound as text.").text_color(cx.theme().muted_foreground)),
                    ),
            )
            .child(rows)
            .into_any_element()
    }
}
