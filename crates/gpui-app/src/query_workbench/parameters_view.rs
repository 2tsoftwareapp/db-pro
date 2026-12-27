use super::parameters::ValueKind;
use super::QueryWorkbench;
use crate::app::tokens;
use crate::ui::keyed_label;
use gpui_kit::component::{
    button::Button, input::Input, label::Label, scroll::ScrollableElement as _, ActiveTheme as _,
};
use gpui_kit::{div, px, Context, IntoElement, ParentElement as _, SharedString, Styled as _, Window};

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
            let kind = parameters.kind(&name);
            let kind_name = name.clone();
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().w(px(120.)).child(keyed_label(name.clone())))
                    .child(
                        div()
                            .w(px(320.))
                            .child(Input::new(&state).disabled(kind == ValueKind::Null)),
                    )
                    .child(
                        Button::new(SharedString::from(format!("parameter-kind-{name}")))
                            .outline()
                            .label(kind.label())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.active_tab_mut().query_parameters.cycle_kind(&kind_name);
                                cx.notify();
                            })),
                    ),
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
                            .child(
                                Label::new("Choose how each value is bound. Enter runs the query.")
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    ),
            )
            .child(rows)
            .into_any_element()
    }
}
