//! Sidebar search bar, mode toggle, and persistent Include/Exclude filter modal view.

use db_pro_core::domain::history::{SidebarDensity, SidebarObjectInfoMode, SidebarTableNameFilter};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    tag::Tag,
    ActiveTheme as _, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _, KeyDownEvent,
    MouseButton, ParentElement as _, Styled as _, Window,
};

use super::sidebar_filter::{parse_filter_patterns, SidebarQueryMatcher};
use super::sidebar_model::SidebarRow;
use super::{QueryWorkbench, WorkbenchEvent};
use crate::app::tokens;

pub(super) struct PersistentFilterDialogState {
    pub(super) include_input: Entity<InputState>,
    pub(super) exclude_input: Entity<InputState>,
    pub(super) prefixes_input: Entity<InputState>,
}

impl QueryWorkbench {
    pub(super) fn render_sidebar_filter_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.sidebar_filter_text(cx);
        let matcher = SidebarQueryMatcher::compile(&query, self.sidebar.search_mode);
        let has_regex_err = matcher.regex_error.is_some();
        let has_persistent = !self.sidebar.persistent_filter.is_empty();

        let bar = div()
            .flex()
            .items_center()
            .gap_1()
            .children(self.render_filter_input(has_regex_err, cx))
            .child(self.render_search_mode_button(cx))
            .child(self.render_persistent_filter_button(has_persistent, cx));

        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(bar)
            .children(self.render_filter_status_strip(matcher.regex_error.as_deref(), has_persistent, cx))
            .into_any_element()
    }

    fn render_filter_input(&self, has_regex_err: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (filter, _) = self.sidebar.filter.as_ref()?;
        Some(
            div()
                .flex_1()
                .min_w(px(0.))
                .when(has_regex_err, |el| {
                    el.rounded(tokens::radius_sm())
                        .border_1()
                        .border_color(cx.theme().danger)
                })
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.handle_filter_input_key(event, window, cx);
                }))
                .child(Input::new(filter).xsmall())
                .into_any_element(),
        )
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

    fn render_search_mode_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let mode = self.sidebar.search_mode;
        Button::new("sidebar-search-mode")
            .ghost()
            .xsmall()
            .label(mode.badge())
            .tooltip(mode.tooltip())
            .on_click(cx.listener(|this, _, _, cx| {
                this.sidebar.search_mode = this.sidebar.search_mode.next();
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_persistent_filter_button(&self, active: bool, cx: &mut Context<Self>) -> AnyElement {
        Button::new("sidebar-persistent-filter")
            .ghost()
            .xsmall()
            .icon(LucideIcon::SlidersHorizontal)
            .tooltip(if active {
                "Table name filters active (click to edit)"
            } else {
                "Table name filters (Include / Exclude)"
            })
            .when(active, |btn| btn.text_color(cx.theme().primary))
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_table_filter_dialog(window, cx);
            }))
            .into_any_element()
    }

    fn render_filter_status_strip(
        &self,
        regex_error: Option<&str>,
        has_persistent: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if let Some(err) = regex_error {
            return Some(
                div()
                    .text_size(tokens::text_badge())
                    .text_color(cx.theme().danger)
                    .truncate()
                    .child(format!("Invalid regex: {err}"))
                    .into_any_element(),
            );
        }
        if !has_persistent {
            return None;
        }
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_1()
                .child(Tag::info().outline().xsmall().child("Filtered"))
                .child(
                    Button::new("sidebar-persistent-filter-clear")
                        .ghost()
                        .xsmall()
                        .label("Clear")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.apply_persistent_table_filter(SidebarTableNameFilter::default(), cx);
                        })),
                )
                .into_any_element(),
        )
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
        });
        cx.notify();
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

    pub(super) fn render_table_filter_dialog_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.sidebar.filter_dialog.as_ref()?;
        let card = self.render_filter_dialog_card(dialog, cx);
        Some(
            div()
                .id("sidebar-table-filter-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(cx.theme().background.opacity(0.62))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.close_table_filter_dialog(cx)),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_table_filter_dialog(cx);
                        cx.stop_propagation();
                    }
                }))
                .child(card)
                .into_any_element(),
        )
    }

    fn render_filter_dialog_card(&self, dialog: &PersistentFilterDialogState, cx: &mut Context<Self>) -> AnyElement {
        let density_label = match self.sidebar.preferences.density {
            SidebarDensity::Normal => "Density: Normal",
            SidebarDensity::Compact => "Density: Compact",
        };
        let info_label = match self.sidebar.preferences.info_mode {
            SidebarObjectInfoMode::RowCount => "Meta: Row Count",
            SidebarObjectInfoMode::ColumnCount => "Meta: Col Count",
            SidebarObjectInfoMode::Hidden => "Meta: Hidden",
        };
        div()
            .id("sidebar-table-filter-dialog")
            .w(px(440.))
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(tokens::radius_md())
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.render_filter_dialog_header(cx))
            .child(
                div()
                    .text_size(tokens::text_badge())
                    .text_color(cx.theme().muted_foreground)
                    .child("Comma-separated wildcard patterns (* or % for any text, ? or _ for one char)."),
            )
            .child(render_filter_field("Include patterns", &dialog.include_input))
            .child(render_filter_field("Exclude patterns", &dialog.exclude_input))
            .child(render_filter_field("Hide table prefixes", &dialog.prefixes_input))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("sidebar-opt-density")
                            .secondary()
                            .xsmall()
                            .label(density_label)
                            .on_click(cx.listener(|this, _, _, cx| this.cycle_sidebar_density(cx))),
                    )
                    .child(
                        Button::new("sidebar-opt-info")
                            .secondary()
                            .xsmall()
                            .label(info_label)
                            .on_click(cx.listener(|this, _, _, cx| this.cycle_sidebar_info_mode(cx))),
                    ),
            )
            .child(self.render_filter_dialog_actions(
                dialog.include_input.clone(),
                dialog.exclude_input.clone(),
                dialog.prefixes_input.clone(),
                cx,
            ))
            .into_any_element()
    }

    fn render_filter_dialog_header(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(tokens::text_ui())
                    .font_semibold()
                    .child("Table Name Filters"),
            )
            .child(
                Button::new("filter-dialog-close")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::X)
                    .on_click(cx.listener(|this, _, _, cx| this.close_table_filter_dialog(cx))),
            )
            .into_any_element()
    }

    fn render_filter_dialog_actions(
        &self,
        include_input: Entity<InputState>,
        exclude_input: Entity<InputState>,
        prefixes_input: Entity<InputState>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .pt_1()
            .child(
                Button::new("filter-dialog-clear")
                    .ghost()
                    .xsmall()
                    .label("Clear All")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_sidebar_preferences(|p| p.hidden_table_prefixes.clear(), cx);
                        this.apply_persistent_table_filter(SidebarTableNameFilter::default(), cx);
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("filter-dialog-cancel")
                            .secondary()
                            .xsmall()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.close_table_filter_dialog(cx))),
                    )
                    .child(
                        Button::new("filter-dialog-apply")
                            .primary()
                            .xsmall()
                            .label("Apply")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let prefixes = parse_filter_patterns(&prefixes_input.read(cx).value());
                                this.update_sidebar_preferences(|p| p.hidden_table_prefixes = prefixes, cx);
                                let filter = SidebarTableNameFilter {
                                    include: parse_filter_patterns(&include_input.read(cx).value()),
                                    exclude: parse_filter_patterns(&exclude_input.read(cx).value()),
                                };
                                this.apply_persistent_table_filter(filter, cx);
                            })),
                    ),
            )
            .into_any_element()
    }
}

fn render_filter_field(label: &'static str, input: &Entity<InputState>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_size(tokens::text_caption()).font_medium().child(label))
        .child(Input::new(input).xsmall())
        .into_any_element()
}
