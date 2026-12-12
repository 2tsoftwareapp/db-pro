//! DBX-style sidebar search bar (`Search…` with inline `.*` toggle, Locate, List Options)
//! and vertical checkmark dropdown menu.

use std::collections::HashSet;

use db_pro_core::domain::history::{SidebarDensity, SidebarObjectInfoMode, SidebarTableNameFilter};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    popover::Popover,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, Anchor, AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    KeyDownEvent, ParentElement as _, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
};

use super::sidebar_filter::{parse_filter_patterns, SidebarQueryMatcher, SidebarSearchMode};
use super::sidebar_model::{SidebarRow, SidebarSortOrder};
use super::sidebar_objects::ObjectKind;
use super::{QueryWorkbench, WorkbenchEvent};
use crate::app::tokens;

#[derive(Clone)]
pub(super) struct PersistentFilterDialogState {
    pub(super) include_input: Entity<InputState>,
    pub(super) exclude_input: Entity<InputState>,
    pub(super) prefixes_input: Entity<InputState>,
    pub(super) show_patterns: bool,
}

#[derive(Clone)]
struct FilterDropdownSnapshot {
    search_mode: SidebarSearchMode,
    sort_order: SidebarSortOrder,
    visible_kinds: HashSet<ObjectKind>,
    density: SidebarDensity,
    info_mode: SidebarObjectInfoMode,
    has_name_filters: bool,
}

impl QueryWorkbench {
    pub(super) fn render_sidebar_filter_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.sidebar_filter_text(cx);
        let matcher = SidebarQueryMatcher::compile(&query, self.sidebar.search_mode);
        let has_regex_err = matcher.regex_error.is_some();
        let has_active_filter = !self.sidebar.persistent_filter.is_empty()
            || !self.sidebar.visible_kinds.is_empty()
            || self.sidebar.sort_order != SidebarSortOrder::Default;

        let search_row = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .min_w(px(0.))
            .children(self.render_filter_input(matcher.regex_error.as_deref(), has_regex_err, cx))
            .child(self.render_locate_square_button(cx))
            .child(self.render_persistent_filter_button(has_active_filter, cx));

        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_1()
            .child(search_row)
            .child(self.render_search_mode_control(cx))
            .children(self.render_filter_status_strip(has_active_filter, cx))
            .into_any_element()
    }

    fn render_filter_input(
        &self,
        regex_error: Option<&str>,
        has_regex_err: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (filter, _) = self.sidebar.filter.as_ref()?;
        let colors = cx.theme().colors;
        Some(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .min_w(px(0.))
                .when(has_regex_err, |el| {
                    el.rounded(tokens::radius_sm()).border_1().border_color(colors.danger)
                })
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.handle_filter_input_key(event, window, cx);
                }))
                .child(
                    Input::new(filter).cleanable(true).prefix(
                        Icon::new(LucideIcon::Search)
                            .small()
                            .text_color(colors.muted_foreground),
                    ),
                )
                .when_some(regex_error, |el, error| {
                    el.child(
                        div()
                            .px_1()
                            .text_size(tokens::text_badge())
                            .text_color(colors.danger)
                            .truncate()
                            .child(format!("Invalid regex: {error}")),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_search_mode_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = match self.sidebar.search_mode {
            SidebarSearchMode::Contains => 0,
            SidebarSearchMode::Fuzzy => 1,
            SidebarSearchMode::Regex => 2,
        };
        TabBar::new("sidebar-search-mode")
            .segmented()
            .w_full()
            .min_w(px(0.))
            .max_width(px(90.))
            .selected_index(selected)
            .children([
                Tab::new()
                    .label("Text")
                    .aria_label("Contains text")
                    .flex_1()
                    .min_w(px(0.)),
                Tab::new().label("Fuzzy").flex_1().min_w(px(0.)),
                Tab::new().label("Regex").flex_1().min_w(px(0.)),
            ])
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                let mode = match index {
                    0 => SidebarSearchMode::Contains,
                    1 => SidebarSearchMode::Fuzzy,
                    2 => SidebarSearchMode::Regex,
                    _ => return,
                };
                this.set_sidebar_search_mode(mode, cx);
            }))
            .into_any_element()
    }

    fn handle_filter_input_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
            if self.open_first_matching_sidebar_table(window, cx) {
                cx.stop_propagation();
            }
        } else if event.keystroke.key == "escape" {
            if let Some(input) = self.sidebar.filter.as_ref().map(|(i, _)| i.clone()) {
                input.update(cx, |state, cx| state.set_value(String::new(), window, cx));
            }
            self.sidebar.tree_focus.focus(window, cx);
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn render_locate_square_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.active_tab().query_schema.request_id.is_some();
        Button::new("sidebar-locate-btn")
            .outline()
            .flex_shrink_0()
            .icon(LucideIcon::LocateFixed)
            .tooltip("Locate active tab")
            .on_click(cx.listener(move |this, _, window, cx| {
                if !loading {
                    this.locate_active_table_in_sidebar(window, cx);
                }
            }))
            .into_any_element()
    }

    fn render_persistent_filter_button(&self, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let is_open = self.sidebar.filter_dialog.is_some();
        let dialog = self.sidebar.filter_dialog.clone();
        let snapshot = FilterDropdownSnapshot {
            search_mode: self.sidebar.search_mode,
            sort_order: self.sidebar.sort_order,
            visible_kinds: self.sidebar.visible_kinds.clone(),
            density: self.sidebar.preferences.density,
            info_mode: self.sidebar.preferences.info_mode,
            has_name_filters: !self.sidebar.persistent_filter.is_empty()
                || !self.sidebar.preferences.hidden_table_prefixes.is_empty(),
        };
        let workbench = cx.weak_entity();
        let highlighted = active || is_open;
        let trigger = Button::new("sidebar-persistent-filter")
            .outline()
            .flex_shrink_0()
            .icon(LucideIcon::SlidersHorizontal)
            .tooltip("List & filter options")
            .when(highlighted, |btn| btn.text_color(cx.theme().primary));

        Popover::new("sidebar-filter-popover")
            .anchor(Anchor::TopLeft)
            .open(is_open)
            .on_open_change(cx.listener(|this, open, window, cx| {
                if *open {
                    this.open_table_filter_dialog(window, cx);
                } else {
                    this.close_table_filter_dialog(cx);
                }
            }))
            .trigger(trigger)
            .content(move |_, _, cx| {
                if let Some(dialog) = &dialog {
                    render_dbx_filter_menu(dialog, &snapshot, workbench.clone(), cx)
                } else {
                    div().into_any_element()
                }
            })
            .into_any_element()
    }

    fn render_filter_status_strip(&self, has_active_filter: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !has_active_filter {
            return None;
        }
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_1()
                .child(Tag::info().outline().child("Filtered"))
                .child(
                    Button::new("sidebar-persistent-filter-clear")
                        .ghost()
                        .label("Clear")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.clear_all_sidebar_filters(cx);
                        })),
                )
                .into_any_element(),
        )
    }

    pub(super) fn clear_all_sidebar_filters(&mut self, cx: &mut Context<Self>) {
        self.sidebar.visible_kinds.clear();
        self.sidebar.sort_order = SidebarSortOrder::Default;
        self.update_sidebar_preferences(|p| p.hidden_table_prefixes.clear(), cx);
        self.apply_persistent_table_filter(SidebarTableNameFilter::default(), cx);
    }

    fn open_first_matching_sidebar_table(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(summary) = self.active_tab().query_schema.summary.clone() else {
            return false;
        };
        let rows = self.sidebar_rows(&summary, cx);
        let Some(SidebarRow::Table { index, .. }) = rows.iter().find(|r| matches!(r, SidebarRow::Table { .. })) else {
            return false;
        };
        let Some(table) = summary.table_details.get(*index) else {
            return false;
        };
        self.open_table_preview(table.schema.clone(), table.name.clone(), window, cx);
        true
    }

    pub(super) fn open_table_filter_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let include_val = self.sidebar.persistent_filter.include.join(", ");
        let exclude_val = self.sidebar.persistent_filter.exclude.join(", ");
        let prefixes_val = self.sidebar.preferences.hidden_table_prefixes.join(", ");
        let include_input = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("e.g. ord*, cust*");
            state.set_value(include_val, window, cx);
            state
        });
        let exclude_input = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("e.g. *_bak, tmp_*");
            state.set_value(exclude_val, window, cx);
            state
        });
        let prefixes_input = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("e.g. tbl_, app_");
            state.set_value(prefixes_val, window, cx);
            state
        });
        self.sidebar.filter_dialog = Some(PersistentFilterDialogState {
            include_input,
            exclude_input,
            prefixes_input,
            show_patterns: false,
        });
        cx.notify();
    }

    pub(super) fn toggle_filter_patterns_section(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.sidebar.filter_dialog {
            dialog.show_patterns = !dialog.show_patterns;
            cx.notify();
        }
    }

    pub(super) fn close_table_filter_dialog(&mut self, cx: &mut Context<Self>) {
        self.sidebar.filter_dialog = None;
        cx.notify();
    }

    pub(super) fn apply_persistent_table_filter(&mut self, filter: SidebarTableNameFilter, cx: &mut Context<Self>) {
        self.sidebar.persistent_filter = filter.clone();
        self.sidebar.filter_dialog = None;
        cx.emit(WorkbenchEvent::SaveTableFilters {
            connection_id: self.connection.id.clone(),
            filter,
        });
        cx.notify();
    }
}

fn render_dbx_filter_menu(
    dialog: &PersistentFilterDialogState,
    snapshot: &FilterDropdownSnapshot,
    workbench: WeakEntity<QueryWorkbench>,
    cx: &App,
) -> AnyElement {
    div()
        .w(px(236.))
        .flex()
        .flex_col()
        .py_1()
        .child(render_search_matching_section(
            snapshot.search_mode,
            workbench.clone(),
            cx,
        ))
        .child(menu_divider(cx))
        .child(render_sort_section(snapshot.sort_order, workbench.clone(), cx))
        .child(menu_divider(cx))
        .child(render_type_filter_section(
            &snapshot.visible_kinds,
            workbench.clone(),
            cx,
        ))
        .child(menu_divider(cx))
        .child(render_display_section(dialog, snapshot, workbench, cx))
        .into_any_element()
}

fn menu_divider(cx: &App) -> AnyElement {
    div()
        .my_1()
        .h(px(1.))
        .w_full()
        .bg(cx.theme().border.opacity(0.7))
        .into_any_element()
}

fn menu_section_label(text: &'static str, cx: &App) -> AnyElement {
    div()
        .px_2p5()
        .py_1()
        .text_size(tokens::text_badge())
        .font_medium()
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

fn menu_check_row(
    id: String,
    checked: bool,
    icon: Option<LucideIcon>,
    label: &'static str,
    cx: &App,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let colors = cx.theme().colors;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .mx_1()
        .px_2()
        .h(px(30.))
        .rounded(tokens::radius_sm())
        .text_size(tokens::text_ui())
        .cursor_pointer()
        .when(checked, |row| row.bg(colors.secondary).text_color(colors.foreground))
        .when(!checked, |row| row.text_color(colors.foreground))
        .hover(|row| row.bg(colors.secondary_hover))
        .child(
            div()
                .w(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .when(checked, |slot| {
                    slot.child(Icon::new(LucideIcon::Check).small().text_color(colors.foreground))
                }),
        )
        .children(icon.map(|ic| Icon::new(ic).small().text_color(colors.muted_foreground)))
        .child(div().flex_1().truncate().child(label))
}

fn render_search_matching_section(
    mode: SidebarSearchMode,
    workbench: WeakEntity<QueryWorkbench>,
    cx: &App,
) -> AnyElement {
    let items = [
        ("Smart matching", SidebarSearchMode::Fuzzy),
        ("Contains text", SidebarSearchMode::Contains),
        ("Regex pattern", SidebarSearchMode::Regex),
    ];
    let mut section = div().flex().flex_col().child(menu_section_label("Search matching", cx));
    for (label, target) in items {
        let wb = workbench.clone();
        section = section.child(
            menu_check_row(format!("dbx-match-{label}"), mode == target, None, label, cx).on_click(move |_, _, cx| {
                let _ = wb.update(cx, |this, cx| this.set_sidebar_search_mode(target, cx));
            }),
        );
    }
    section.into_any_element()
}

fn render_sort_section(sort: SidebarSortOrder, workbench: WeakEntity<QueryWorkbench>, cx: &App) -> AnyElement {
    let items = [
        ("Manual order", LucideIcon::ListOrdered, SidebarSortOrder::Default),
        ("Name: A–Z", LucideIcon::ArrowDownAZ, SidebarSortOrder::Asc),
        ("Name: Z–A", LucideIcon::ArrowUpZA, SidebarSortOrder::Desc),
    ];
    let mut section = div().flex().flex_col().child(menu_section_label("Sort objects", cx));
    for (label, icon, target) in items {
        let wb = workbench.clone();
        section = section.child(
            menu_check_row(format!("dbx-sort-{label}"), sort == target, Some(icon), label, cx).on_click(
                move |_, _, cx| {
                    let _ = wb.update(cx, |this, cx| this.set_sidebar_sort_order(target, cx));
                },
            ),
        );
    }
    section.into_any_element()
}

fn render_type_filter_section(
    visible_kinds: &HashSet<ObjectKind>,
    workbench: WeakEntity<QueryWorkbench>,
    cx: &App,
) -> AnyElement {
    let items = [
        (ObjectKind::Tables, LucideIcon::Table, "Table"),
        (ObjectKind::Views, LucideIcon::Eye, "View"),
        (ObjectKind::Functions, LucideIcon::Braces, "Function"),
        (ObjectKind::Triggers, LucideIcon::Zap, "Trigger"),
    ];
    let mut section = div().flex().flex_col().child(menu_section_label("Filter by type", cx));
    for (kind, icon, label) in items {
        let wb = workbench.clone();
        section = section.child(
            menu_check_row(
                format!("dbx-type-{label}"),
                visible_kinds.contains(&kind),
                Some(icon),
                label,
                cx,
            )
            .on_click(move |_, _, cx| {
                let _ = wb.update(cx, |this, cx| this.toggle_sidebar_visible_kind(kind, cx));
            }),
        );
    }
    section.into_any_element()
}

fn render_display_section(
    dialog: &PersistentFilterDialogState,
    snapshot: &FilterDropdownSnapshot,
    workbench: WeakEntity<QueryWorkbench>,
    cx: &App,
) -> AnyElement {
    let wb_density = workbench.clone();
    let wb_meta = workbench.clone();
    let wb_patterns = workbench.clone();
    let meta_label = match snapshot.info_mode {
        SidebarObjectInfoMode::RowCount => "Meta: Row count",
        SidebarObjectInfoMode::ColumnCount => "Meta: Column count",
        SidebarObjectInfoMode::Hidden => "Meta: Hidden",
    };
    div()
        .flex()
        .flex_col()
        .child(
            menu_check_row(
                "dbx-compact-rows".into(),
                snapshot.density == SidebarDensity::Compact,
                None,
                "Compact rows",
                cx,
            )
            .on_click(move |_, _, cx| {
                let _ = wb_density.update(cx, |this, cx| this.cycle_sidebar_density(cx));
            }),
        )
        .child(
            menu_check_row("dbx-meta-mode".into(), false, None, meta_label, cx).on_click(move |_, _, cx| {
                let _ = wb_meta.update(cx, |this, cx| this.cycle_sidebar_info_mode(cx));
            }),
        )
        .child(
            menu_check_row(
                "dbx-name-filters".into(),
                snapshot.has_name_filters,
                Some(LucideIcon::ListFilter),
                "Table name filters…",
                cx,
            )
            .on_click(move |_, _, cx| {
                let _ = wb_patterns.update(cx, |this, cx| this.toggle_filter_patterns_section(cx));
            }),
        )
        .when(dialog.show_patterns, |section| {
            section.child(render_inline_patterns_editor(dialog, workbench, cx))
        })
        .into_any_element()
}

fn render_inline_patterns_editor(
    dialog: &PersistentFilterDialogState,
    workbench: WeakEntity<QueryWorkbench>,
    cx: &App,
) -> AnyElement {
    let wb_clear = workbench.clone();
    let wb_apply = workbench;
    let include_input = dialog.include_input.clone();
    let exclude_input = dialog.exclude_input.clone();
    let prefixes_input = dialog.prefixes_input.clone();
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .mx_2()
        .mt_1()
        .pt_2()
        .border_t_1()
        .border_color(cx.theme().border.opacity(0.6))
        .child(render_filter_field("Include", &dialog.include_input, cx))
        .child(render_filter_field("Exclude", &dialog.exclude_input, cx))
        .child(render_filter_field("Hide prefixes", &dialog.prefixes_input, cx))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pt_1()
                .child(
                    Button::new("filter-dropdown-clear")
                        .ghost()
                        .label("Clear")
                        .on_click(move |_, _, cx| {
                            let _ = wb_clear.update(cx, |this, cx| this.clear_all_sidebar_filters(cx));
                        }),
                )
                .child(
                    Button::new("filter-dropdown-apply")
                        .primary()
                        .label("Apply")
                        .on_click(move |_, _, cx| {
                            let _ = wb_apply.update(cx, |this, cx| {
                                let prefixes = parse_filter_patterns(&prefixes_input.read(cx).value());
                                this.update_sidebar_preferences(|p| p.hidden_table_prefixes = prefixes, cx);
                                let filter = SidebarTableNameFilter {
                                    include: parse_filter_patterns(&include_input.read(cx).value()),
                                    exclude: parse_filter_patterns(&exclude_input.read(cx).value()),
                                };
                                this.apply_persistent_table_filter(filter, cx);
                            });
                        }),
                ),
        )
        .into_any_element()
}

fn render_filter_field(label: &'static str, input: &Entity<InputState>, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(Input::new(input))
        .into_any_element()
}
