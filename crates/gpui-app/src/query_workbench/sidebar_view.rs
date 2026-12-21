//! Left-hand schema explorer: filter, virtualized expandable table list and selected table details.

use std::collections::HashSet;
use std::rc::Rc;

use db_pro_core::domain::history::{
    SidebarDensity, SidebarObjectInfoMode, SidebarPreferences, SidebarTableNameFilter, SidebarVirtualGroupConfig,
};
use db_pro_protocol::UiSchemaSummary;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    input::{InputEvent, InputState},
    scroll::{Scrollbar, ScrollbarMode},
    skeleton::Skeleton,
    v_virtual_list, ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, VirtualListScrollHandle,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, size, AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement as _, KeyDownEvent, Modifiers, ParentElement as _, ScrollStrategy,
    Styled as _, Subscription, Window,
};

use db_pro_core::application::table_sql_templates::TableSqlTemplateKind;

use super::sidebar_filter::{SidebarQueryMatcher, SidebarSearchMode};
use super::sidebar_filter_view::PersistentFilterDialogState;
use super::sidebar_model::{
    build_rows_filtered, build_unified_explorer_rows, group_by_schema, is_open_preview_click, sidebar_key_effect,
    SidebarCursor, SidebarKey, SidebarKeyEffect, SidebarRow, SidebarRowQuery, SidebarSortOrder, TableSectionKind,
    UnifiedExplorerOptions,
};
use super::sidebar_objects::{render_sidebar_object_group_row, render_sidebar_object_item_row, ObjectKind};
use super::sidebar_rows::{
    render_sidebar_column_row, render_sidebar_connection_root_row, render_sidebar_fk_row, render_sidebar_index_row,
    render_sidebar_schema_row, render_sidebar_table_entry, render_sidebar_table_section_row,
    render_sidebar_trigger_row, row_height_for, wrap_tree_row_with_guides, ColumnRowState, ConnectionRootRowState,
    SchemaRowState, TableRowState, TableSectionRowState,
};
use super::sidebar_selection::{format_batch_table_names, split_table_id, SidebarSelection};
use super::sidebar_vgroups::VirtualGroupDialogState;
use super::QueryWorkbench;
use crate::app::notifications::FeedbackLevel;
use crate::app::preferences::AppSettings;
use crate::app::tokens;

pub(super) const ROW_HEIGHT: f32 = 28.;
pub(super) const COLUMN_ROW_HEIGHT: f32 = 24.;
/// Right padding inside explorer lists so row text stays clear of the scrollbar track.
pub(super) const SCROLLBAR_GUTTER: f32 = 10.;

pub(super) struct SchemaSidebar {
    pub(super) filter: Option<(Entity<InputState>, Subscription)>,
    pub(super) expanded_tables: HashSet<String>,
    /// Open top-level object groups (`Tables` open by default; `Views`, `Functions`, `Triggers` toggleable).
    pub(super) expanded_groups: HashSet<ObjectKind>,
    /// `Columns` sub-folders explicitly collapsed by the user (open by default).
    pub(super) collapsed_table_sections: HashSet<String>,
    /// `Indexes`, `Foreign Keys`, and `Triggers` sub-folders opened by the user.
    pub(super) expanded_table_sections: HashSet<String>,
    pub(super) table_scroll: VirtualListScrollHandle,
    /// Keyboard cursor in the table tree; table rows also drive the table selector.
    cursor: Option<SidebarCursor>,
    pub(super) hovered_table: Option<String>,
    pub(super) tree_focus: FocusHandle,
    /// Whether the top-level connection root node is expanded in the explorer tree.
    pub(super) connection_expanded: bool,
    /// Open schema groups; `None` until the user toggles one, so the default follows the schema
    /// selector.
    pub(super) expanded_schemas: Option<HashSet<String>>,
    /// Pinned table ids (`schema.table`) for this connection.
    pub(super) pinned_tables: Vec<String>,
    pub(super) pinned_collapsed: bool,
    /// Active read-only "Peek Structure" modal target (`schema`, `table`).
    pub(super) peek_table: Option<(String, String)>,
    /// Active search matching mode (`Contains` / `Fuzzy` / `Regex`).
    pub(super) search_mode: SidebarSearchMode,
    /// Object sort order in the explorer tree (`Default` / `A→Z` / `Z→A`).
    pub(super) sort_order: SidebarSortOrder,
    /// Optional filter by object kind (empty = show all object kinds).
    pub(super) visible_kinds: HashSet<ObjectKind>,
    /// Persistent Include/Exclude wildcard table filters for this connection.
    pub(super) persistent_filter: SidebarTableNameFilter,
    /// Active modal state for editing persistent table name filters.
    pub(super) filter_dialog: Option<PersistentFilterDialogState>,
    /// Multi-selection state for batch table actions (`Shift+Click` / `Cmd+Click`).
    pub(super) selection: SidebarSelection,
    /// Table Virtual Groups for this connection.
    pub(super) vgroups: SidebarVirtualGroupConfig,
    pub(super) expanded_vgroups: HashSet<String>,
    pub(super) vgroup_dialog: Option<VirtualGroupDialogState>,
    /// Global sidebar display preferences (density, info mode, double-click, hidden prefixes).
    pub(super) preferences: SidebarPreferences,
}

impl SchemaSidebar {
    pub(super) fn new(connection_id: &str, cx: &mut App) -> Self {
        let (pinned_tables, persistent_filter, vgroups, preferences) = cx
            .try_global::<AppSettings>()
            .map(|settings| {
                (
                    settings.0.pinned_tables.get(connection_id).cloned().unwrap_or_default(),
                    settings
                        .0
                        .sidebar_table_filters
                        .get(connection_id)
                        .cloned()
                        .unwrap_or_default(),
                    settings
                        .0
                        .sidebar_virtual_groups
                        .get(connection_id)
                        .cloned()
                        .unwrap_or_default(),
                    settings.0.sidebar_preferences.clone(),
                )
            })
            .unwrap_or_default();
        let expanded_vgroups = vgroups.groups.iter().map(|g| g.id.clone()).collect();
        let expanded_groups = HashSet::from([ObjectKind::Tables]);
        Self {
            filter: None,
            expanded_tables: HashSet::new(),
            expanded_groups,
            collapsed_table_sections: HashSet::new(),
            expanded_table_sections: HashSet::new(),
            table_scroll: VirtualListScrollHandle::new(),
            cursor: None,
            hovered_table: None,
            tree_focus: cx.focus_handle(),
            connection_expanded: true,
            expanded_schemas: None,
            pinned_tables,
            pinned_collapsed: false,
            peek_table: None,
            search_mode: SidebarSearchMode::default(),
            sort_order: SidebarSortOrder::default(),
            visible_kinds: HashSet::new(),
            persistent_filter,
            filter_dialog: None,
            selection: SidebarSelection::default(),
            vgroups,
            expanded_vgroups,
            vgroup_dialog: None,
            preferences,
        }
    }
}

struct TableListRenderContext {
    summary: Rc<UiSchemaSummary>,
    rows: Vec<SidebarRow>,
    selected: Option<String>,
    hovered_table: Option<String>,
    selection: SidebarSelection,
    expanded: HashSet<String>,
    expanded_groups: HashSet<ObjectKind>,
    collapsed_sections: HashSet<String>,
    expanded_sections: HashSet<String>,
    cursor: Option<SidebarCursor>,
    matcher: Rc<SidebarQueryMatcher>,
    preferences: SidebarPreferences,
    grouped: bool,
    has_connection_root: bool,
    connection_expanded: bool,
}

impl QueryWorkbench {
    pub(super) fn ensure_sidebar_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar.filter.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search…"));
        let subscription = cx.subscribe(&input, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.sidebar.filter = Some((input, subscription));
    }

    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .gap_0()
            .child(self.render_sidebar_header(cx))
            .child(self.render_sidebar_filter_bar(cx))
            .children(self.render_pinned_tables(cx))
            .children(self.render_virtual_groups(cx))
            .children(self.render_selection_strip(cx))
            .child(self.render_table_list(cx))
            .when(
                self.sidebar.expanded_groups.contains(&ObjectKind::Functions),
                |sidebar| sidebar.child(self.render_routine_debug(cx)),
            )
            .into_any_element()
    }

    fn render_sidebar_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let title_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
            .px_2()
            .pt_1p5()
            .pb_1()
            .border_b_1()
            .border_color(colors.border)
            .child(
                div()
                    .flex_1()
                    .min_w(px(140.))
                    .truncate()
                    .text_size(tokens::text_ui())
                    .font_semibold()
                    .text_color(colors.foreground)
                    .child("Database Explorer"),
            )
            .child(self.render_sidebar_header_actions(cx));
        let schema_row = div()
            .flex()
            .items_center()
            .gap_1p5()
            .w_full()
            .min_w(px(0.))
            .px_2()
            .py_1()
            .child(
                Icon::new(LucideIcon::Database)
                    .small()
                    .flex_shrink_0()
                    .text_color(colors.muted_foreground),
            )
            .child(self.render_schema_header_slot(cx));
        div()
            .flex()
            .flex_col()
            .gap_0()
            .border_b_1()
            .border_color(colors.border)
            .child(title_row)
            .child(self.render_explorer_toolbar(cx))
            .child(schema_row)
            .children(self.render_schema_error_banner(cx))
            .into_any_element()
    }

    fn render_sidebar_header_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.active_tab().query_schema.request_id.is_some();
        let all_collapsed = self.sidebar.expanded_tables.is_empty()
            && self.sidebar.expanded_table_sections.is_empty()
            && self.sidebar.expanded_groups.len() == 1
            && self.sidebar.expanded_groups.contains(&ObjectKind::Tables);
        div()
            .flex()
            .items_center()
            .gap_0p5()
            .flex_shrink_0()
            .child(
                Button::new("locate-active-tab-header")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::LocateFixed)
                    .tooltip("Locate active table")
                    .disabled(loading)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.locate_active_table_in_sidebar(window, cx);
                    })),
            )
            .child(
                Button::new("toggle-all-sidebar")
                    .ghost()
                    .xsmall()
                    .icon(if all_collapsed {
                        LucideIcon::ChevronsUpDown
                    } else {
                        LucideIcon::ChevronsDownUp
                    })
                    .tooltip(if all_collapsed { "Expand all" } else { "Collapse all" })
                    .disabled(loading)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_all_sidebar_nodes(cx);
                    })),
            )
            .child(self.render_schema_overview_action(cx))
            .into_any_element()
    }

    pub(super) fn reload_sidebar_schema(&mut self, cx: &mut Context<Self>) {
        let bridge = self.bridge.clone();
        let connection = self.connection.clone();
        self.active_tab_mut().query_schema.reload(&bridge, &connection);
        cx.notify();
    }

    pub(super) fn sidebar_filter_text(&self, cx: &Context<Self>) -> String {
        self.sidebar
            .filter
            .as_ref()
            .map(|(filter, _)| filter.read(cx).value().trim().to_owned())
            .unwrap_or_default()
    }

    fn render_table_list(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.active_tab().query_schema.error.is_some() || self.active_tab().query_schema.request_id.is_some() {
            return self.render_sidebar_status(cx);
        }
        let Some(summary) = self.active_tab().query_schema.summary.clone() else {
            return self.render_sidebar_status(cx);
        };
        let rows = self.sidebar_rows(&summary, cx);
        if rows.is_empty() {
            return render_empty_table_list(summary.table_details.is_empty(), cx);
        }
        let sticky_schema = self.sticky_schema_header(&rows, cx);
        let sizes = Rc::new(rows.iter().map(row_size).collect::<Vec<_>>());
        let grouped = rows.iter().any(|r| matches!(r, SidebarRow::Schema { .. }));
        let has_connection_root = rows.iter().any(|r| matches!(r, SidebarRow::ConnectionRoot { .. }));
        let list_ctx = Rc::new(TableListRenderContext {
            summary,
            grouped,
            has_connection_root,
            connection_expanded: self.sidebar.connection_expanded,
            rows,
            selected: self
                .active_tab()
                .query_schema
                .selected_table(cx)
                .map(|table| format!("{}.{}", table.schema, table.name)),
            hovered_table: self.sidebar.hovered_table.clone(),
            selection: self.sidebar.selection.clone(),
            expanded: self.sidebar.expanded_tables.clone(),
            expanded_groups: self.sidebar.expanded_groups.clone(),
            collapsed_sections: self.sidebar.collapsed_table_sections.clone(),
            expanded_sections: self.sidebar.expanded_table_sections.clone(),
            cursor: self.sidebar.cursor.clone(),
            matcher: Rc::new(SidebarQueryMatcher::compile(
                &self.sidebar_filter_text(cx),
                self.sidebar.search_mode,
            )),
            preferences: self.sidebar.preferences.clone(),
        });
        let list = v_virtual_list(cx.entity(), "sidebar-tables", sizes, move |_, range, _, cx| {
            range
                .map(|idx| render_virtual_table_row(&list_ctx, idx, cx))
                .collect::<Vec<_>>()
        })
        .pr(px(SCROLLBAR_GUTTER))
        .track_scroll(&self.sidebar.table_scroll);
        self.wrap_focusable_tree(sticky_schema, list.into_any_element(), cx)
    }

    fn sticky_schema_header(&self, rows: &[SidebarRow], cx: &Context<Self>) -> Option<AnyElement> {
        if !rows.iter().any(|row| matches!(row, SidebarRow::Schema { .. })) {
            return None;
        }
        let scrolled_y = -f32::from(self.sidebar.table_scroll.base_handle().offset().y);
        let density = self.sidebar.preferences.density;
        if scrolled_y <= row_height_for(density) {
            return None;
        }
        let mut y = 0.0f32;
        let mut current: Option<(&str, usize)> = None;
        for row in rows {
            if let SidebarRow::Schema { name, table_count } = row {
                current = Some((name.as_str(), *table_count));
            }
            y += f32::from(row_size(row).height);
            if y >= scrolled_y {
                break;
            }
        }
        let (name, count) = current?;
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_1p5()
                .py_0p5()
                .rounded(tokens::radius_xs())
                .bg(cx.theme().secondary)
                .text_size(tokens::text_badge())
                .font_semibold()
                .text_color(cx.theme().muted_foreground)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(Icon::new(LucideIcon::Database).xsmall())
                        .child(name.to_owned()),
                )
                .child(count.to_string())
                .into_any_element(),
        )
    }

    fn wrap_focusable_tree(
        &self,
        sticky_schema: Option<AnyElement>,
        list: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id("sidebar-tree")
            .track_focus(&self.sidebar.tree_focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.handle_sidebar_tree_key(event, window, cx);
            }))
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .children(sticky_schema)
            .child(render_scrolling_list(list, &self.sidebar.table_scroll))
            .into_any_element()
    }

    fn render_selection_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.sidebar.selection.is_multi() {
            return None;
        }
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_1p5()
                .py_0p5()
                .rounded(tokens::radius_xs())
                .bg(cx.theme().secondary)
                .text_size(tokens::text_badge())
                .child(format!("{} tables selected", self.sidebar.selection.len()))
                .child(
                    Button::new("sidebar-selection-clear")
                        .ghost()
                        .small()
                        .label("Clear")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sidebar.selection.clear();
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    pub(super) fn visible_sidebar_table_ids(&self, cx: &Context<Self>) -> Vec<String> {
        let Some(summary) = self.active_tab().query_schema.summary.as_deref() else {
            return Vec::new();
        };
        self.sidebar_rows(summary, cx)
            .into_iter()
            .filter_map(|row| match row {
                SidebarRow::Table { id, .. } => Some(id),
                _ => None,
            })
            .collect()
    }

    pub(super) fn click_sidebar_table(
        &mut self,
        table_id: &str,
        (schema, name): (&str, &str),
        modifiers: Modifiers,
        click_count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let toggle_mod = if cfg!(target_os = "macos") {
            modifiers.platform
        } else {
            modifiers.control
        };
        self.place_sidebar_cursor(SidebarCursor::Table(table_id.to_owned()), window, cx);
        if modifiers.shift {
            let visible = self.visible_sidebar_table_ids(cx);
            self.sidebar.selection.select_range(&visible, table_id);
            cx.notify();
            return;
        }
        if toggle_mod {
            self.sidebar.selection.toggle(table_id);
            cx.notify();
            return;
        }
        self.sidebar.selection.select_single(table_id);
        self.select_sidebar_table(table_id, window, cx);
        // The first click of a double-click expanded/collapsed the row; toggling again here
        // restores it before the preview opens.
        self.toggle_sidebar_table_expanded(table_id, cx);
        if is_open_preview_click(click_count, modifiers) {
            self.open_table_preview(schema.to_owned(), name.to_owned(), window, cx);
        }
    }

    fn handle_sidebar_tree_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mods = &event.keystroke.modifiers;
        let primary_mod = if cfg!(target_os = "macos") {
            mods.platform && !mods.control
        } else {
            mods.control && !mods.platform
        };
        if primary_mod && !mods.alt && event.keystroke.key.eq_ignore_ascii_case("c") {
            if self.copy_selected_sidebar_tables(mods.shift, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if mods.modified() {
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" if self.sidebar.selection.len() > 0 => {
                self.sidebar.selection.clear();
                cx.stop_propagation();
                cx.notify();
            }
            "f2" if !self.connection.readonly => {
                if self.trigger_selected_sidebar_sql(TableSqlTemplateKind::Rename, true, window, cx) {
                    cx.stop_propagation();
                }
            }
            "delete" | "backspace" if !self.connection.readonly => {
                if self.trigger_selected_sidebar_sql(TableSqlTemplateKind::Drop, false, window, cx) {
                    cx.stop_propagation();
                }
            }
            key => {
                if let Some(nav) = SidebarKey::from_keystroke(key) {
                    self.on_sidebar_key(nav, window, cx);
                    cx.stop_propagation();
                }
            }
        }
    }

    fn selected_table_targets(&self, cx: &Context<Self>) -> Vec<(String, String)> {
        let visible = self.visible_sidebar_table_ids(cx);
        let selected = self.sidebar.selection.selected_in_order(&visible);
        if !selected.is_empty() {
            return selected.iter().map(|id| split_table_id(id)).collect();
        }
        if let Some(SidebarCursor::Table(id)) = &self.sidebar.cursor {
            return vec![split_table_id(id)];
        }
        Vec::new()
    }

    fn copy_selected_sidebar_tables(&mut self, qualified: bool, cx: &mut Context<Self>) -> bool {
        let targets = self.selected_table_targets(cx);
        if targets.is_empty() {
            return false;
        }
        let text = format_batch_table_names(&self.connection.driver, &targets, qualified);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.push_toast(
            FeedbackLevel::Info,
            "Copied",
            format!("Copied {} table name(s).", targets.len()),
        );
        cx.notify();
        true
    }

    fn trigger_selected_sidebar_sql(
        &mut self,
        kind: TableSqlTemplateKind,
        single_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let targets = self.selected_table_targets(cx);
        if targets.is_empty() || (single_only && targets.len() != 1) {
            return false;
        }
        self.open_batch_table_sql(&targets, kind, window, cx);
        cx.notify();
        true
    }

    fn on_sidebar_key(&mut self, key: SidebarKey, window: &mut Window, cx: &mut Context<Self>) {
        let Some(summary) = self.active_tab().query_schema.summary.clone() else {
            return;
        };
        let rows = self.sidebar_rows(&summary, cx);
        match sidebar_key_effect(&rows, &self.sidebar.expanded_tables, self.sidebar.cursor.as_ref(), key) {
            SidebarKeyEffect::Move(cursor, index) => {
                if let SidebarCursor::Table(id) = &cursor {
                    self.select_sidebar_table(id, window, cx);
                }
                self.sidebar.cursor = Some(cursor);
                self.sidebar.table_scroll.scroll_to_item(index, ScrollStrategy::Nearest);
            }
            SidebarKeyEffect::Expand(id) | SidebarKeyEffect::Collapse(id) => {
                self.toggle_sidebar_table_expanded(&id, cx);
            }
            SidebarKeyEffect::ToggleSchema(name) => self.toggle_sidebar_schema(&name, &summary, cx),
            SidebarKeyEffect::ToggleConnection => self.toggle_sidebar_connection(cx),
            SidebarKeyEffect::ToggleGroup(kind) => self.toggle_sidebar_object_group(kind, cx),
            SidebarKeyEffect::ToggleTableSection(table_id, section) => {
                self.toggle_sidebar_table_section(&table_id, section, cx);
            }
            SidebarKeyEffect::Activate(cursor) => self.activate_sidebar_cursor(cursor, &summary, window, cx),
            SidebarKeyEffect::None => return,
        }
        cx.notify();
    }

    fn activate_sidebar_cursor(
        &mut self,
        cursor: SidebarCursor,
        summary: &UiSchemaSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match cursor {
            SidebarCursor::Table(id) => {
                if let Some(table) = summary
                    .table_details
                    .iter()
                    .find(|table| format!("{}.{}", table.schema, table.name) == id)
                {
                    self.open_table_preview(table.schema.clone(), table.name.clone(), window, cx);
                }
            }
            SidebarCursor::Column { table_id, column_index } => {
                let column = summary
                    .table_details
                    .iter()
                    .find(|table| format!("{}.{}", table.schema, table.name) == table_id)
                    .and_then(|table| table.columns.get(column_index))
                    .map(|column| column.name.clone());
                if let Some(column) = column {
                    self.insert_sidebar_column(&column, window, cx);
                }
            }
            SidebarCursor::ForeignKey { table_id, fk_index } => {
                let target = summary
                    .table_details
                    .iter()
                    .find(|table| format!("{}.{}", table.schema, table.name) == table_id)
                    .and_then(|table| table.foreign_keys.get(fk_index))
                    .map(|fk| format!("{}.{}", fk.to_schema, fk.to_table));
                if let Some(target) = target {
                    self.locate_table_by_id(&target, window, cx);
                }
            }
            SidebarCursor::Trigger { trigger_index, .. } => {
                if let Some(trigger) = summary.triggers.get(trigger_index) {
                    if trigger.definition.trim().is_empty() {
                        self.active_tab_mut().error = Some("The database returned no definition.".to_owned());
                    } else {
                        self.open_sql(&trigger.definition, window, cx);
                    }
                }
            }
            SidebarCursor::ObjectItem { kind, index } => {
                if let Some((_, def, _)) = kind.item_meta(summary, index) {
                    if def.trim().is_empty() {
                        self.active_tab_mut().error = Some("The database returned no definition.".to_owned());
                    } else {
                        self.open_sql(&def, window, cx);
                    }
                }
            }
            SidebarCursor::ConnectionRoot
            | SidebarCursor::ObjectGroup(_)
            | SidebarCursor::TableSection { .. }
            | SidebarCursor::Index { .. }
            | SidebarCursor::Schema(_) => {}
        }
    }

    pub(super) fn sidebar_rows(&self, summary: &UiSchemaSummary, cx: &Context<Self>) -> Vec<SidebarRow> {
        let query = self.sidebar_filter_text(cx);
        let matcher = SidebarQueryMatcher::compile(&query, self.sidebar.search_mode);
        let active_schema = self.active_tab().query_schema.selected(cx);
        let hidden_table_ids = self.wrapped_virtual_group_table_ids(summary, active_schema.as_deref());
        let table_rows = build_rows_filtered(&SidebarRowQuery {
            tables: &summary.table_details,
            indexes: &summary.indexes,
            triggers: &summary.triggers,
            expanded_ids: &self.sidebar.expanded_tables,
            collapsed_sections: &self.sidebar.collapsed_table_sections,
            expanded_sections: &self.sidebar.expanded_table_sections,
            sort_order: self.sidebar.sort_order,
            matcher: &matcher,
            persistent: &self.sidebar.persistent_filter,
            active_schema: active_schema.as_deref(),
            hidden_table_ids: &hidden_table_ids,
        });
        let expanded_schemas = self.sidebar_expanded_schemas(summary, cx);
        let grouped_tables = if active_schema.is_some() {
            table_rows
        } else {
            group_by_schema(
                table_rows,
                &summary.table_details,
                &expanded_schemas,
                !query.trim().is_empty() || !self.sidebar.persistent_filter.is_empty(),
            )
        };
        let explorer_rows = build_unified_explorer_rows(
            summary,
            grouped_tables,
            &UnifiedExplorerOptions {
                expanded_groups: &self.sidebar.expanded_groups,
                visible_kinds: &self.sidebar.visible_kinds,
                sort_order: self.sidebar.sort_order,
                matcher: &matcher,
                active_schema: active_schema.as_deref(),
            },
        );
        self.wrap_with_connection_root(summary, explorer_rows, active_schema.as_deref(), &query, cx)
    }

    fn wrap_with_connection_root(
        &self,
        summary: &UiSchemaSummary,
        explorer_rows: Vec<SidebarRow>,
        active_schema: Option<&str>,
        query: &str,
        cx: &Context<Self>,
    ) -> Vec<SidebarRow> {
        let mut rows = vec![SidebarRow::ConnectionRoot {
            name: self.connection.name.clone(),
            database: self.connection.database.clone(),
            driver: self.connection.driver.clone(),
        }];
        let filtering = !query.trim().is_empty();
        if !self.sidebar.connection_expanded && !filtering {
            return rows;
        }
        let single_schema = active_schema.map(str::to_owned).or_else(|| {
            (!explorer_rows.iter().any(|r| matches!(r, SidebarRow::Schema { .. })))
                .then(|| summary.schemas.first().cloned())
                .flatten()
        });
        if let Some(schema_name) = single_schema {
            let table_count = explorer_rows
                .iter()
                .filter(|r| matches!(r, SidebarRow::Table { .. }))
                .count();
            let expanded = self.sidebar_expanded_schemas(summary, cx);
            rows.push(SidebarRow::Schema {
                name: schema_name.clone(),
                table_count,
            });
            if filtering || expanded.contains(&schema_name) {
                rows.extend(explorer_rows);
            }
        } else {
            rows.extend(explorer_rows);
        }
        rows
    }

    pub(super) fn toggle_sidebar_connection(&mut self, cx: &mut Context<Self>) {
        self.sidebar.connection_expanded = !self.sidebar.connection_expanded;
        cx.notify();
    }

    pub(super) fn toggle_all_sidebar_nodes(&mut self, cx: &mut Context<Self>) {
        let all_collapsed = self.sidebar.expanded_tables.is_empty()
            && self.sidebar.expanded_table_sections.is_empty()
            && self.sidebar.expanded_groups.len() == 1
            && self.sidebar.expanded_groups.contains(&ObjectKind::Tables);
        if all_collapsed {
            self.sidebar.expanded_tables = self.visible_sidebar_table_ids(cx).into_iter().collect();
            self.sidebar.expanded_groups.extend([
                ObjectKind::Tables,
                ObjectKind::Views,
                ObjectKind::Functions,
                ObjectKind::Triggers,
            ]);
        } else {
            self.sidebar.expanded_tables.clear();
            self.sidebar.expanded_table_sections.clear();
            self.sidebar.collapsed_table_sections.clear();
            self.sidebar.expanded_groups.retain(|kind| *kind == ObjectKind::Tables);
        }
        cx.notify();
    }

    pub(super) fn set_sidebar_search_mode(&mut self, mode: SidebarSearchMode, cx: &mut Context<Self>) {
        self.sidebar.search_mode = mode;
        cx.notify();
    }

    pub(super) fn set_sidebar_sort_order(&mut self, order: SidebarSortOrder, cx: &mut Context<Self>) {
        self.sidebar.sort_order = order;
        cx.notify();
    }

    pub(super) fn toggle_sidebar_visible_kind(&mut self, kind: ObjectKind, cx: &mut Context<Self>) {
        if !self.sidebar.visible_kinds.remove(&kind) {
            self.sidebar.visible_kinds.insert(kind);
        }
        cx.notify();
    }

    pub(super) fn toggle_sidebar_object_group(&mut self, kind: ObjectKind, cx: &mut Context<Self>) {
        if !self.sidebar.expanded_groups.remove(&kind) {
            self.sidebar.expanded_groups.insert(kind);
        }
        cx.notify();
    }

    pub(super) fn toggle_sidebar_table_section(
        &mut self,
        table_id: &str,
        section: TableSectionKind,
        cx: &mut Context<Self>,
    ) {
        let key = section.key_for(table_id);
        if section == TableSectionKind::Columns {
            if !self.sidebar.collapsed_table_sections.remove(&key) {
                self.sidebar.collapsed_table_sections.insert(key);
            }
        } else if !self.sidebar.expanded_table_sections.remove(&key) {
            self.sidebar.expanded_table_sections.insert(key);
        }
        cx.notify();
    }

    pub(super) fn update_sidebar_preferences(
        &mut self,
        update: impl FnOnce(&mut SidebarPreferences),
        cx: &mut Context<Self>,
    ) {
        update(&mut self.sidebar.preferences);
        cx.emit(super::WorkbenchEvent::SaveSidebarPreferences(
            self.sidebar.preferences.clone(),
        ));
        cx.notify();
    }

    pub(super) fn cycle_sidebar_density(&mut self, cx: &mut Context<Self>) {
        self.update_sidebar_preferences(
            |prefs| {
                prefs.density = match prefs.density {
                    SidebarDensity::Normal => SidebarDensity::Compact,
                    SidebarDensity::Compact => SidebarDensity::Normal,
                };
            },
            cx,
        );
    }

    pub(super) fn cycle_sidebar_info_mode(&mut self, cx: &mut Context<Self>) {
        self.update_sidebar_preferences(
            |prefs| {
                prefs.info_mode = match prefs.info_mode {
                    SidebarObjectInfoMode::RowCount => SidebarObjectInfoMode::ColumnCount,
                    SidebarObjectInfoMode::ColumnCount => SidebarObjectInfoMode::Hidden,
                    SidebarObjectInfoMode::Hidden => SidebarObjectInfoMode::RowCount,
                };
            },
            cx,
        );
    }

    /// Until the user toggles a group, only the selected (or first) schema is open, so a
    /// connection that can see many schemas does not list every table at once.
    pub(super) fn sidebar_expanded_schemas(&self, summary: &UiSchemaSummary, cx: &Context<Self>) -> HashSet<String> {
        if let Some(expanded) = &self.sidebar.expanded_schemas {
            return expanded.clone();
        }
        self.active_tab()
            .query_schema
            .selected(cx)
            .or_else(|| summary.table_details.first().map(|table| table.schema.clone()))
            .into_iter()
            .collect()
    }

    pub(super) fn toggle_sidebar_schema(&mut self, name: &str, summary: &UiSchemaSummary, cx: &mut Context<Self>) {
        let mut expanded = self.sidebar_expanded_schemas(summary, cx);
        if !expanded.remove(name) {
            expanded.insert(name.to_owned());
        }
        self.sidebar.expanded_schemas = Some(expanded);
        cx.notify();
    }

    /// Clicking a tree row moves the keyboard cursor there and gives the tree focus.
    pub(super) fn place_sidebar_cursor(&mut self, cursor: SidebarCursor, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar.cursor = Some(cursor);
        self.sidebar.tree_focus.focus(window, cx);
    }

    pub(super) fn render_sidebar_status(&self, cx: &mut Context<Self>) -> AnyElement {
        let schema = &self.active_tab().query_schema;
        if schema.request_id.is_some() {
            return div()
                .flex_1()
                .flex()
                .flex_col()
                .gap_2()
                .pt_2()
                .children((0..7).map(|_| Skeleton::new().h(px(ROW_HEIGHT))))
                .into_any_element();
        }
        if let Some(error) = &schema.error {
            return div()
                .flex_1()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    Empty::new().header(
                        EmptyHeader::new()
                            .media(
                                EmptyMedia::new()
                                    .with_variant(EmptyMediaVariant::Icon)
                                    .child(Icon::new(LucideIcon::CircleAlert)),
                            )
                            .title(EmptyTitle::new().child("Schema unavailable"))
                            .description(EmptyDescription::new().child(error.clone())),
                    ),
                )
                .child(
                    Button::new("retry-schema")
                        .ghost()
                        .small()
                        .label("Retry")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let bridge = this.bridge.clone();
                            let connection = this.connection.clone();
                            this.active_tab_mut().query_schema.reload(&bridge, &connection);
                            cx.notify();
                        })),
                )
                .into_any_element();
        }
        div().flex_1().into_any_element()
    }

    pub(super) fn select_sidebar_table(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(selector) = self.active_tab().query_schema.table_selector.clone() {
            let value = name.to_owned();
            selector.update(cx, |selector, cx| selector.set_selected_value(&value, window, cx));
            cx.notify();
        }
    }

    /// Capture harness: expand one table (`schema.name`) in the explorer.
    pub(crate) fn expand_capture_sidebar_table(&mut self, key: &str, cx: &mut Context<Self>) {
        self.sidebar.expanded_groups.insert(ObjectKind::Tables);
        self.sidebar.expanded_tables.insert(key.to_owned());
        cx.notify();
    }

    /// Capture harness: type `text` into the explorer filter.
    pub(crate) fn set_capture_sidebar_filter(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_sidebar_filter(window, cx);
        if let Some((filter, _)) = &self.sidebar.filter {
            let text = text.to_owned();
            filter.update(cx, |input, cx| input.set_value(text, window, cx));
        }
        cx.notify();
    }

    pub(super) fn toggle_sidebar_table_expanded(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.sidebar.expanded_tables.remove(key) {
            self.sidebar.expanded_tables.insert(key.to_owned());
        }
        cx.notify();
    }

    pub(super) fn insert_sidebar_column(&mut self, column_name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let escaped = column_name.replace('$', "\\$");
        self.insert_snippet_template(&escaped, window, cx);
    }
}

fn row_size(row: &SidebarRow) -> gpui_kit::Size<gpui_kit::Pixels> {
    let height = match row {
        SidebarRow::ConnectionRoot { .. }
        | SidebarRow::ObjectGroup { .. }
        | SidebarRow::Schema { .. }
        | SidebarRow::Table { .. } => ROW_HEIGHT,
        SidebarRow::ObjectItem { .. }
        | SidebarRow::TableSection { .. }
        | SidebarRow::Column { .. }
        | SidebarRow::Index { .. }
        | SidebarRow::ForeignKey { .. }
        | SidebarRow::Trigger { .. } => COLUMN_ROW_HEIGHT,
    };
    size(px(0.), px(height))
}

fn render_empty_table_list(no_tables: bool, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let message = if no_tables {
        "No tables found"
    } else {
        "No matching tables"
    };
    Empty::new()
        .header(
            EmptyHeader::new()
                .media(
                    EmptyMedia::new()
                        .with_variant(EmptyMediaVariant::Icon)
                        .child(Icon::new(LucideIcon::Table)),
                )
                .title(EmptyTitle::new().child(message))
                .description(EmptyDescription::new().child(if no_tables {
                    "Reload the schema to check for tables."
                } else {
                    "Try another filter or reload the schema."
                })),
        )
        .child(
            Button::new("empty-reload-schema")
                .secondary()
                .small()
                .label("Reload")
                .on_click(cx.listener(|this, _, _, cx| this.reload_sidebar_schema(cx))),
        )
        .into_any_element()
}

fn render_virtual_table_row(
    list: &TableListRenderContext,
    row_index: usize,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let density = list.preferences.density;
    let base = usize::from(list.has_connection_root);
    let schema_above_groups = list.has_connection_root && matches!(list.rows.get(1), Some(SidebarRow::Schema { .. }));
    let group_depth = base + usize::from(schema_above_groups);
    let table_depth = if list.grouped && !schema_above_groups {
        group_depth + 2
    } else {
        group_depth + 1
    };
    match &list.rows[row_index] {
        SidebarRow::ConnectionRoot { name, database, driver } => render_sidebar_connection_root_row(
            ConnectionRootRowState {
                name,
                database,
                driver,
                is_open: list.connection_expanded || !list.matcher.is_empty(),
                is_cursor: list.cursor.as_ref() == Some(&SidebarCursor::ConnectionRoot),
                density,
            },
            cx,
        ),
        SidebarRow::ObjectGroup { kind, count } => wrap_tree_row_with_guides(
            group_depth,
            render_sidebar_object_group_row(
                *kind,
                *count,
                (
                    !list.matcher.is_empty() || list.expanded_groups.contains(kind),
                    list.cursor.as_ref() == Some(&SidebarCursor::ObjectGroup(*kind)),
                    density,
                ),
                cx,
            ),
            cx,
        ),
        SidebarRow::ObjectItem { kind, index } => wrap_tree_row_with_guides(
            group_depth + 1,
            render_sidebar_object_item_row(
                *kind,
                *index,
                &list.summary,
                (
                    list.cursor
                        == Some(SidebarCursor::ObjectItem {
                            kind: *kind,
                            index: *index,
                        }),
                    density,
                ),
                cx,
            ),
            cx,
        ),
        SidebarRow::Schema { name, table_count } => wrap_tree_row_with_guides(
            if schema_above_groups { base } else { group_depth + 1 },
            render_sidebar_schema_row(
                SchemaRowState {
                    name,
                    table_count: *table_count,
                    is_open: list
                        .rows
                        .get(row_index + 1)
                        .is_some_and(|next| matches!(next, SidebarRow::Table { .. } | SidebarRow::ObjectGroup { .. })),
                    is_cursor: list.cursor.as_ref() == Some(&SidebarCursor::Schema(name.clone())),
                    density,
                },
                cx,
            ),
            cx,
        ),
        SidebarRow::Table { id, index } => {
            let table = &list.summary.table_details[*index];
            let spans = list.matcher.highlight_spans(&table.name);
            wrap_tree_row_with_guides(
                table_depth,
                render_sidebar_table_entry(
                    TableRowState {
                        table,
                        key: id.clone(),
                        is_selected: list.selection.contains(id)
                            || (!list.selection.is_multi() && list.selected.as_deref() == Some(id.as_str())),
                        is_hovered: list.hovered_table.as_deref() == Some(id.as_str()),
                        is_expanded: list.expanded.contains(id),
                        highlight_spans: spans.as_deref(),
                        preferences: &list.preferences,
                    },
                    cx,
                ),
                cx,
            )
        }
        row @ SidebarRow::TableSection { .. } => {
            wrap_tree_row_with_guides(table_depth + 1, render_table_member_row(list, row, cx), cx)
        }
        row => wrap_tree_row_with_guides(table_depth + 2, render_table_member_row(list, row, cx), cx),
    }
}

fn render_table_member_row(
    list: &TableListRenderContext,
    row: &SidebarRow,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let density = list.preferences.density;
    match row {
        SidebarRow::TableSection {
            table_id,
            section,
            count,
            ..
        } => {
            let key = section.key_for(table_id);
            let is_open = if *section == TableSectionKind::Columns {
                !list.collapsed_sections.contains(&key)
            } else {
                list.expanded_sections.contains(&key)
            };
            render_sidebar_table_section_row(
                TableSectionRowState {
                    table_id,
                    section: *section,
                    count: *count,
                    is_open,
                    is_cursor: list.cursor
                        == Some(SidebarCursor::TableSection {
                            table_id: table_id.clone(),
                            section: *section,
                        }),
                    density,
                },
                cx,
            )
        }
        SidebarRow::Column {
            table_id,
            table_index,
            column_index,
        } => {
            let table = &list.summary.table_details[*table_index];
            let column = &table.columns[*column_index];
            let spans = list.matcher.highlight_spans(&column.name);
            render_sidebar_column_row(
                ColumnRowState {
                    table_key: table_id,
                    index: *column_index,
                    column,
                    is_fk: table
                        .foreign_keys
                        .iter()
                        .any(|fk| fk.from_columns.contains(&column.name)),
                    is_cursor: list.cursor
                        == Some(SidebarCursor::Column {
                            table_id: table_id.clone(),
                            column_index: *column_index,
                        }),
                    highlight_spans: spans.as_deref(),
                    density,
                },
                cx,
            )
        }
        SidebarRow::Index {
            table_id, index_pos, ..
        } => render_sidebar_index_row(
            table_id,
            *index_pos,
            &list.summary.indexes[*index_pos],
            (
                list.cursor
                    == Some(SidebarCursor::Index {
                        table_id: table_id.clone(),
                        index_pos: *index_pos,
                    }),
                density,
            ),
            cx,
        ),
        SidebarRow::ForeignKey {
            table_id,
            table_index,
            fk_index,
        } => render_sidebar_fk_row(
            table_id,
            *fk_index,
            &list.summary.table_details[*table_index].foreign_keys[*fk_index],
            (
                list.cursor
                    == Some(SidebarCursor::ForeignKey {
                        table_id: table_id.clone(),
                        fk_index: *fk_index,
                    }),
                density,
            ),
            cx,
        ),
        SidebarRow::Trigger {
            table_id,
            trigger_index,
            ..
        } => render_sidebar_trigger_row(
            table_id,
            *trigger_index,
            &list.summary.triggers[*trigger_index],
            (
                list.cursor
                    == Some(SidebarCursor::Trigger {
                        table_id: table_id.clone(),
                        trigger_index: *trigger_index,
                    }),
                density,
            ),
            cx,
        ),
        _ => div().into_any_element(),
    }
}

/// A virtual list with a visible vertical scrollbar, so long schemas show where you are.
pub(super) fn render_scrolling_list(list: AnyElement, scroll: &VirtualListScrollHandle) -> AnyElement {
    div()
        .relative()
        .flex_1()
        .min_h(px(80.))
        .child(list)
        .child(Scrollbar::vertical(scroll).mode(ScrollbarMode::Always))
        .into_any_element()
}
