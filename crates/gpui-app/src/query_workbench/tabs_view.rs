use super::QueryWorkbench;
use gpui_kit::component::{
    ActiveTheme as _,
    button::{Button, ButtonVariants},
    label::Label,
    tab::{Tab, TabBar},
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div};

impl QueryWorkbench {
    pub(super) fn render_query_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = self.tabs.iter().map(|tab| Tab::new().label(tab.title.clone()));
        TabBar::new("query-document-tabs")
            .folder()
            .menu(true)
            .max_width(gpui_kit::px(220.))
            .selected_index(self.active_tab_index)
            .children(tabs)
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                this.select_query_tab(*index);
                cx.notify();
            }))
            .suffix(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("close-query-tab")
                            .secondary()
                            .label("Close tab")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.request_close_active_tab(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("new-query-tab")
                            .secondary()
                            .label("+ New query")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_query_tab(window, cx);
                                cx.notify();
                            })),
                    ),
            )
    }

    pub(super) fn render_close_confirmation(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(id) = &self.close_confirmation else {
            return div().into_any_element();
        };
        let title = self
            .tabs
            .iter()
            .find(|tab| &tab.id == id)
            .map(|tab| tab.title.as_str())
            .unwrap_or("query");
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .p_2()
            .border_1()
            .border_color(cx.theme().warning)
            .child(Label::new(format!(
                "{title} has unsaved SQL changes. Close and discard them?"
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("discard-query-tab")
                            .danger()
                            .label("Discard and close")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.confirm_close_query_tab(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("keep-query-tab")
                            .secondary()
                            .label("Keep editing")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_close_query_tab();
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }
}
