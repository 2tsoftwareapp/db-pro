use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    menu::{PopupMenu, PopupMenuItem},
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Icon, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _};

use super::tab_state::QueryTab;
use super::table_tabs::{table_tab_labels, TableTabKey};
use super::QueryWorkbench;

impl QueryWorkbench {
    pub(super) fn render_query_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let order = super::tabs::ordered_tab_indices(self.tabs.iter().map(|tab| tab.pinned));
        let mut children = order
            .iter()
            .map(|&index| build_query_tab_item(index, &self.tabs[index], self.tabs.len() > 1, cx))
            .collect::<Vec<_>>();
        let labels = table_tab_labels(&self.table_tab_order);
        for (key, label) in self.table_tab_order.iter().zip(labels) {
            children.push(build_table_tab_item(key.clone(), label, cx));
        }
        let active_index = self
            .active_table_key()
            .and_then(|active| self.table_tab_order.iter().position(|key| *key == active))
            .map(|position| order.len() + position)
            .unwrap_or_else(|| {
                order
                    .iter()
                    .position(|index| *index == self.active_tab_index)
                    .unwrap_or(0)
            });
        let click_order = order.clone();
        let menu_order = order.clone();
        let pinned_tabs = self.tabs.iter().map(|tab| tab.pinned).collect::<Vec<_>>();
        let view = cx.entity().downgrade();
        let tab_bar = TabBar::new("query-document-tabs")
            .folder()
            .menu(true)
            .max_width(gpui_kit::px(210.))
            .selected_index(active_index)
            .children(children)
            .on_click(cx.listener(move |this, display_index: &usize, _, cx| {
                if let Some(index) = click_order.get(*display_index) {
                    this.activate_query_tab(*index);
                } else {
                    this.activate_table_tab_at(*display_index - click_order.len());
                }
                cx.notify();
            }))
            .context_menu(move |display_index, mut menu: PopupMenu, _, _| {
                let Some(&index) = menu_order.get(display_index) else {
                    return menu;
                };
                let pinned = pinned_tabs[index];
                let rename_view = view.clone();
                menu = menu.item(PopupMenuItem::new("Rename").on_click(move |_, window, cx| {
                    let _ = rename_view.update(cx, |this, cx| this.begin_rename_query_tab(index, window, cx));
                }));
                let pin_view = view.clone();
                menu = menu.item(
                    PopupMenuItem::new(if pinned { "Unpin" } else { "Pin" }).on_click(move |_, _, cx| {
                        let _ = pin_view.update(cx, |this, cx| {
                            if let Some(tab) = this.tabs.get_mut(index) {
                                tab.pinned = !tab.pinned;
                            }
                            cx.notify();
                        });
                    }),
                );
                let duplicate_view = view.clone();
                menu = menu.item(PopupMenuItem::new("Duplicate").on_click(move |_, window, cx| {
                    let _ = duplicate_view.update(cx, |this, cx| {
                        this.duplicate_query_tab(index, window, cx);
                        cx.notify();
                    });
                }));
                let close_view = view.clone();
                menu = menu.item(PopupMenuItem::new("Close").on_click(move |_, window, cx| {
                    let _ = close_view.update(cx, |this, cx| {
                        this.select_query_tab(index);
                        this.request_close_query_tab(window, cx);
                        cx.notify();
                    });
                }));
                let others_view = view.clone();
                let others_order = menu_order.clone();
                menu = menu.item(PopupMenuItem::new("Close Others").on_click(move |_, window, cx| {
                    let _ = others_view.update(cx, |this, cx| {
                        this.select_query_tab(index);
                        let ids = super::tabs::close_tab_indices(
                            display_index,
                            others_order.len(),
                            super::tabs::CloseTabScope::Others,
                        )
                        .into_iter()
                        .map(|i| this.tabs[others_order[i]].id.clone())
                        .collect();
                        this.close_query_tabs(ids, window, cx);
                        cx.notify();
                    });
                }));
                let right_view = view.clone();
                let right_order = menu_order.clone();
                menu.item(PopupMenuItem::new("Close to the Right").on_click(move |_, window, cx| {
                    let _ = right_view.update(cx, |this, cx| {
                        this.select_query_tab(index);
                        let ids = super::tabs::close_tab_indices(
                            display_index,
                            right_order.len(),
                            super::tabs::CloseTabScope::ToTheRight,
                        )
                        .into_iter()
                        .map(|i| this.tabs[right_order[i]].id.clone())
                        .collect();
                        this.close_query_tabs(ids, window, cx);
                        cx.notify();
                    });
                }))
            })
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
                                .small()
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
                            .small()
                            .icon(LucideIcon::Plus)
                            .tooltip("New query tab")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_query_tab(window, cx);
                                cx.notify();
                            })),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .w_full()
            .child(tab_bar)
            .when_some(self.rename_tab_id.as_ref(), |row, _| {
                row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .child(div().w(px(260.)).child(Input::new(&self.rename_query_name)))
                        .child(
                            Button::new("confirm-query-tab-rename")
                                .primary()
                                .label("Rename")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.finish_rename_query_tab(cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("cancel-query-tab-rename")
                                .ghost()
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.rename_tab_id = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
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

fn build_query_tab_item(index: usize, tab: &QueryTab, allow_close: bool, cx: &mut Context<QueryWorkbench>) -> Tab {
    let mut item = Tab::new().label(tab.title.clone());
    if let Some(prefix) = tab_status_prefix(tab) {
        item = item.prefix(prefix);
    }
    if allow_close || tab.is_dirty(cx) {
        item = item.suffix(
            div()
                .flex()
                .items_center()
                .gap_1()
                .ml_1()
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .when(tab.is_dirty(cx), |row| {
                    row.child(div().size(px(5.)).rounded_full().bg(cx.theme().primary))
                })
                .when(allow_close, |row| {
                    row.child(
                        Button::new(("close-query-tab-inline", index))
                            .ghost()
                            .small()
                            .icon(LucideIcon::X)
                            .tooltip("Close tab")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.select_query_tab(index);
                                this.request_close_query_tab(window, cx);
                                cx.notify();
                            })),
                    )
                }),
        );
    }
    item
}

fn build_table_tab_item(key: TableTabKey, label: String, cx: &mut Context<QueryWorkbench>) -> Tab {
    let close_id = format!("close-table-tab-{}.{}", key.0, key.1);
    Tab::new()
        .label(label)
        .prefix(
            Icon::new(LucideIcon::Table)
                .xsmall()
                .text_color(cx.theme().muted_foreground),
        )
        .suffix(
            div()
                .ml_1()
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new(close_id)
                        .ghost()
                        .small()
                        .icon(LucideIcon::X)
                        .tooltip("Close table")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.close_table_tab(&key);
                            cx.notify();
                        })),
                ),
        )
}

fn tab_status_prefix(tab: &QueryTab) -> Option<AnyElement> {
    if tab.pinned || tab.in_transaction || tab.pending_transaction.is_some() {
        return Some(
            div()
                .flex()
                .items_center()
                .gap_1()
                .when(tab.pinned, |row| {
                    row.child(gpui_kit::component::Icon::new(LucideIcon::Pin).into_any_element())
                })
                .when(tab.in_transaction || tab.pending_transaction.is_some(), |row| {
                    row.child(Tag::warning().outline().xsmall().child("TX"))
                })
                .into_any_element(),
        );
    }
    None
}
