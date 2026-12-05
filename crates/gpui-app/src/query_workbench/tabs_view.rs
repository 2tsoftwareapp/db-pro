use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _};

use super::tab_state::QueryTab;
use super::QueryWorkbench;

impl QueryWorkbench {
    pub(super) fn render_query_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| build_query_tab_item(index, tab, self.tabs.len() > 1, cx));
        TabBar::new("query-document-tabs")
            .folder()
            .menu(true)
            .max_width(gpui_kit::px(210.))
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
                    .pr_1()
                    .when(!self.closed_tabs.is_empty(), |row| {
                        let tooltip = if cfg!(target_os = "macos") {
                            "Reopen closed tab (⌘⇧T)"
                        } else {
                            "Reopen closed tab (Ctrl+Shift+T)"
                        };
                        row.child(
                            Button::new("reopen-query-tab")
                                .ghost()
                                .xsmall()
                                .icon(LucideIcon::RotateCcw)
                                .tooltip(tooltip)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.reopen_closed_tab(window, cx);
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        Button::new("new-query-tab")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::Plus)
                            .tooltip("New query tab")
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
            .px_3()
            .py_1p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().group_box)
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
                            .xsmall()
                            .label("Discard and close")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.confirm_close_query_tab(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("keep-query-tab")
                            .secondary()
                            .xsmall()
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

fn build_query_tab_item(index: usize, tab: &QueryTab, allow_close: bool, cx: &mut Context<QueryWorkbench>) -> Tab {
    let mut item = Tab::new().label(tab.title.clone());
    if let Some(prefix) = tab_status_prefix(tab, cx) {
        item = item.prefix(prefix);
    }
    if allow_close {
        item = item.suffix(
            div()
                .ml_1()
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new(("close-query-tab-inline", index))
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::X)
                        .tooltip("Close tab")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_query_tab(index);
                            this.request_close_active_tab(window, cx);
                            cx.notify();
                        })),
                ),
        );
    }
    item
}

fn tab_status_prefix(tab: &QueryTab, cx: &Context<QueryWorkbench>) -> Option<AnyElement> {
    if tab.in_transaction || tab.pending_transaction.is_some() {
        return Some(Tag::warning().outline().xsmall().child("TX").into_any_element());
    }
    if tab.is_dirty(cx) {
        return Some(
            div()
                .size(px(6.))
                .rounded_full()
                .bg(cx.theme().primary)
                .into_any_element(),
        );
    }
    None
}
