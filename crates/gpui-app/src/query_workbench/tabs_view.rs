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
use gpui_kit::{
    div, px, AnyElement, App, Context, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    Window,
};

use super::tab_state::QueryTab;
use super::table_tabs::{table_tab_labels, TableTabKey};
use super::tabs::{close_tab_indices, CloseTabScope};
use super::QueryWorkbench;
use crate::app::{theme::error_accent, tokens};

type TabMenuAction = fn(&mut QueryWorkbench, usize, &mut Window, &mut Context<QueryWorkbench>);

impl QueryWorkbench {
    pub(super) fn render_query_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let order = super::tabs::ordered_tab_indices(self.tabs.iter().map(|tab| tab.pinned));
        let mut children = order
            .iter()
            .map(|&index| build_query_tab_item(index, &self.tabs[index], self.tabs.len() > 1, cx))
            .collect::<Vec<_>>();
        let labels = table_tab_labels(&self.table_tab_order);
        for (key, label) in self.table_tab_order.iter().zip(labels) {
            children.push(build_table_tab_item(key.clone(), label, self.shows_ddl(key), cx));
        }
        if self.history.is_open() {
            children.push(build_history_tab_item(&self.connection.name, cx));
        }
        let click_order = order.clone();
        let table_count = self.table_tab_order.len();
        let tab_bar = TabBar::new("query-document-tabs")
            .folder()
            .menu(true)
            .max_width(px(210.))
            .selected_index(self.active_display_index(&order))
            .children(children)
            .on_click(cx.listener(move |this, display_index: &usize, _, cx| {
                if let Some(index) = click_order.get(*display_index) {
                    this.activate_query_tab(*index);
                } else if *display_index < click_order.len() + table_count {
                    this.activate_table_tab_at(*display_index - click_order.len());
                } else {
                    this.open_history();
                }
                cx.notify();
            }))
            .context_menu(self.query_tab_context_menu(order, cx))
            .suffix(self.render_tab_bar_actions(cx));
        div()
            .flex()
            .flex_col()
            .w_full()
            .child(tab_bar)
            .when(self.rename_tab_id.is_some(), |column| {
                column.child(self.render_tab_rename_form(cx))
            })
    }

    /// Position of the active tab in the bar: query tabs in display order, then table tabs,
    /// then the history.
    fn active_display_index(&self, order: &[usize]) -> usize {
        if self.shows_history() {
            return order.len() + self.table_tab_order.len();
        }
        let table_position = self
            .active_table_key()
            .and_then(|active| self.table_tab_order.iter().position(|key| *key == active));
        match table_position {
            Some(position) => order.len() + position,
            None => order
                .iter()
                .position(|index| *index == self.active_tab_index)
                .unwrap_or(0),
        }
    }

    fn query_tab_context_menu(
        &self,
        order: Vec<usize>,
        cx: &mut Context<Self>,
    ) -> impl Fn(usize, PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let pinned_tabs = self.tabs.iter().map(|tab| tab.pinned).collect::<Vec<_>>();
        let view = cx.entity().downgrade();
        move |display_index, menu, _, _| {
            let Some(&index) = order.get(display_index) else {
                return menu;
            };
            let item = |label: &'static str, action: TabMenuAction| {
                let view = view.clone();
                PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        action(this, index, window, cx);
                        cx.notify();
                    });
                })
            };
            let close_item = |label: &'static str, scope: CloseTabScope| {
                let view = view.clone();
                let closing = close_tab_indices(display_index, order.len(), scope)
                    .into_iter()
                    .map(|position| order[position])
                    .collect::<Vec<_>>();
                PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.select_query_tab(index);
                        let ids = closing.iter().map(|&closing| this.tabs[closing].id.clone()).collect();
                        this.close_query_tabs(ids, window, cx);
                        cx.notify();
                    });
                })
            };
            let pin_label = if pinned_tabs[index] { "Unpin" } else { "Pin" };
            menu.item(item("Rename", |this, index, window, cx| {
                this.begin_rename_query_tab(index, window, cx);
            }))
            .item(item(pin_label, |this, index, _, _| {
                if let Some(tab) = this.tabs.get_mut(index) {
                    tab.pinned = !tab.pinned;
                }
            }))
            .item(item("Duplicate", |this, index, window, cx| {
                this.duplicate_query_tab(index, window, cx);
            }))
            .item(item("Close", |this, index, window, cx| {
                this.select_query_tab(index);
                this.request_close_query_tab(window, cx);
            }))
            .item(close_item("Close Others", CloseTabScope::Others))
            .item(close_item("Close to the Right", CloseTabScope::ToTheRight))
        }
    }

    /// What the script holds, or what its latest run is doing.
    fn tab_bar_summary(&self, cx: &App) -> Option<(String, Hsla)> {
        if let Some(preview) = &self.table_preview {
            preview.result.as_ref()?;
            let rows = super::table_pages::grouped(preview.total_rows);
            let noun = if preview.total_rows == 1 { "row" } else { "rows" };
            return Some((format!("{rows} {noun}"), cx.theme().muted_foreground));
        }
        if self.shows_history() {
            return Some(("User-run queries only".to_owned(), cx.theme().info));
        }
        let tab = self.active_tab();
        if let Some((index, total)) = tab.script_progress() {
            let text = match tab.executed_section_number(index) {
                Some(number) if total == 1 => format!("Executing §{number}"),
                _ => format!("Executing {} of {total}", index + 1),
            };
            return Some((text, cx.theme().blue));
        }
        if let Some(failure) = &tab.failure {
            let place = failure
                .section
                .map_or_else(String::new, |section| format!(" in §{section}"));
            return Some((format!("1 error{place}"), error_accent(cx.theme())));
        }
        let count = tab.sections.len();
        (count > 0).then(|| {
            let noun = if count == 1 { "statement" } else { "statements" };
            (
                format!("{count} {noun} · {}", self.connection.driver),
                cx.theme().muted_foreground,
            )
        })
    }

    fn render_tab_bar_actions(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_1()
            .pr_1()
            .children(self.tab_bar_summary(cx).map(|(text, color)| {
                div()
                    .px_2()
                    .text_size(tokens::text_caption())
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(color)
                    .whitespace_nowrap()
                    .child(text)
            }))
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
            )
    }

    fn render_tab_rename_form(&self, cx: &Context<Self>) -> impl IntoElement {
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
            .mx_4()
            .my_2()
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
    if let Some(prefix) = tab_status_prefix(tab, cx) {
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

fn build_table_tab_item(key: TableTabKey, label: String, shows_ddl: bool, cx: &mut Context<QueryWorkbench>) -> Tab {
    let (icon, label) = if shows_ddl {
        (LucideIcon::Code, format!("{label} · DDL"))
    } else {
        (LucideIcon::Table, label)
    };
    let close_id = format!("close-table-tab-{}.{}", key.0, key.1);
    Tab::new()
        .label(label)
        .prefix(Icon::new(icon).xsmall().text_color(cx.theme().muted_foreground))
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
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.request_close_table_tab(&key, window, cx);
                            cx.notify();
                        })),
                ),
        )
}

fn build_history_tab_item(connection: &str, cx: &mut Context<QueryWorkbench>) -> Tab {
    Tab::new()
        .label(format!("Query History · {connection}"))
        .prefix(Icon::new(LucideIcon::Clock).xsmall().text_color(cx.theme().info))
        .suffix(
            div()
                .ml_1()
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new("close-history-tab")
                        .ghost()
                        .small()
                        .icon(LucideIcon::X)
                        .tooltip("Close history")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_history();
                            cx.notify();
                        })),
                ),
        )
}

fn tab_status_prefix(tab: &QueryTab, cx: &App) -> Option<AnyElement> {
    let color = if tab.running_request.is_some() {
        cx.theme().blue
    } else if tab.failure.is_some() {
        error_accent(cx.theme())
    } else {
        cx.theme().muted_foreground
    };
    Some(
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(Icon::new(LucideIcon::FileCode).xsmall().text_color(color))
            .when(tab.pinned, |row| row.child(Icon::new(LucideIcon::Pin).xsmall()))
            .when(
                (tab.in_transaction || tab.pending_transaction.is_some()) && !tab.tx_ledger.has_failed(),
                |row| row.child(Tag::warning().outline().xsmall().child("TX")),
            )
            .when(tab.tx_ledger.has_failed(), |row| {
                row.child(Tag::danger().outline().xsmall().child("TX failed"))
            })
            .into_any_element(),
    )
}
