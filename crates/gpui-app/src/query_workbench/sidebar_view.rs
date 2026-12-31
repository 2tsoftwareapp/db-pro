//! Left-hand schema explorer: filter, virtualized expandable table list and selected table details.

use std::collections::HashSet;
use std::rc::Rc;

use db_pro_core::domain::history::{
    SidebarDensity, SidebarObjectInfoMode, SidebarPreferences, SidebarTableNameFilter, SidebarVirtualGroupConfig,
};
use db_pro_protocol::{UiEvent, UiSchemaSummary};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    input::{InputEvent, InputState},
    scroll::{Scrollbar, ScrollbarMode},
    skeleton::Skeleton,
    v_virtual_list, ActiveTheme as _, Icon, Sizable as _, StyledExt as _, VirtualListScrollHandle,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, size, AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement as _, KeyDownEvent, Modifiers, ParentElement as _, ScrollStrategy,
    Styled as _, Subscription, Window,
};

use db_pro_core::application::table_sql_templates::TableSqlTemplateKind;

use super::routine_run::RoutineRunDialog;
use super::routines_browser::RoutinesBrowserDialog;
use super::sidebar_destroy::{DestroyDialog, DestroyRun};
use super::sidebar_destroy_model::DestroyAction;
use super::sidebar_filter::{SidebarQueryMatcher, SidebarSearchMode};
use super::sidebar_filter_view::PersistentFilterDialogState;
use super::sidebar_menu::PendingExport;
use super::sidebar_menu_model::{find_menu_item, SidebarMenuAction, SidebarMenuTarget};
use super::sidebar_model::{
    build_explorer_rows, is_group_open, is_open_preview_click, is_open_row, table_id, ExplorerTreeQuery, SidebarRow,
    SidebarSortOrder,
};
use super::sidebar_nav::{sidebar_key_effect, SidebarCursor, SidebarKey, SidebarKeyEffect};
use super::sidebar_objects::ObjectKind;
use super::sidebar_rows::{
    render_sidebar_column_row, render_sidebar_fk_row, render_sidebar_group_row, render_sidebar_index_row,
    render_sidebar_object_row, render_sidebar_schema_row, render_sidebar_section_row, render_sidebar_table_row,
    render_sidebar_trigger_row, row_height_for, sub_row_height_for, wrap_tree_row_with_guides, ColumnRowState,
    RowState, TableRowState,
};
use super::sidebar_selection::SidebarSelection;
use super::sidebar_vgroups::VirtualGroupDialogState;
use super::QueryWorkbench;
use crate::app::preferences::AppSettings;
use crate::app::tokens;

/// Right padding inside explorer lists so row text stays clear of the scrollbar track.
pub(super) const SCROLLBAR_GUTTER: f32 = 10.;

pub(super) struct SchemaSidebar {
    pub(super) filter: Option<(Entity<InputState>, Subscription)>,
    pub(super) expanded_tables: HashSet<String>,
    /// Tables collapsed by the user while their matching columns were shown by the text filter.
    collapsed_column_matches: HashSet<String>,
    /// Object groups flipped away from their default, by schema.
    pub(super) toggled_groups: HashSet<(String, ObjectKind)>,
    /// `Indexes`, `Foreign Keys`, and `Triggers` sub-folders opened by the user.
    pub(super) expanded_table_sections: HashSet<String>,
    pub(super) table_scroll: VirtualListScrollHandle,
    /// Keyboard cursor in the table tree; table rows also drive the table selector.
    pub(super) cursor: Option<SidebarCursor>,
    pub(super) hovered_table: Option<String>,
    pub(super) tree_focus: FocusHandle,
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
    /// Empty / truncate / drop confirmation on screen.
    pub(super) destroy_dialog: Option<DestroyDialog>,
    /// Confirmed statement whose outcome is still unknown.
    pub(super) destroy_run: Option<DestroyRun>,
    pub(super) pending_export: Option<PendingExport>,
    /// Global sidebar display preferences (density, info mode, double-click, hidden prefixes).
    pub(super) preferences: SidebarPreferences,
    /// Searchable catalog of this connection's functions and procedures.
    pub(super) routines_browser: Option<RoutinesBrowserDialog>,
    /// Argument form, preflight and result of running one function or procedure.
    pub(super) routine_run_dialog: Option<RoutineRunDialog>,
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
        Self {
            filter: None,
            expanded_tables: HashSet::new(),
            collapsed_column_matches: HashSet::new(),
            toggled_groups: HashSet::new(),
            expanded_table_sections: HashSet::new(),
            table_scroll: VirtualListScrollHandle::new(),
            cursor: None,
            hovered_table: None,
            tree_focus: cx.focus_handle(),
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
            destroy_dialog: None,
            destroy_run: None,
            pending_export: None,
            preferences,
            routines_browser: None,
            routine_run_dialog: None,
        }
    }
}

struct TableListRenderContext {
    summary: Rc<UiSchemaSummary>,
    rows: Vec<SidebarRow>,
    hovered_table: Option<String>,
    selection: SidebarSelection,
    cursor: Option<SidebarCursor>,
    matcher: SidebarQueryMatcher,
    preferences: SidebarPreferences,
}

impl QueryWorkbench {
    pub(super) fn ensure_sidebar_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar.filter.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter objects…"));
        let subscription = cx.subscribe(&input, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.sidebar.collapsed_column_matches.clear();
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
            .when(self.is_routine_selected(), |sidebar| {
                sidebar.child(self.render_routine_debug(cx))
            })
            .into_any_element()
    }

    fn render_sidebar_header(&self, cx: &mut Context<Self>) -> AnyElement {
        // With one schema the tree already names it, so the picker would only repeat it.
        let has_picker = self.active_tab().query_schema.available_schemas().len() > 1;
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(self.render_explorer_title(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .px_2()
                    .pt_2()
                    .pb_0p5()
                    .child(self.render_connection_card(cx))
                    .when(has_picker, |header| {
                        header.child(div().flex().child(self.render_schema_header_slot(cx)))
                    }),
            )
            .children(self.render_schema_error_banner(cx))
            .into_any_element()
    }

    /// The routine debugger check only makes sense next to a routine.
    fn is_routine_selected(&self) -> bool {
        matches!(
            self.sidebar.cursor,
            Some(SidebarCursor::ObjectItem {
                kind: ObjectKind::Functions,
                ..
            })
        )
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
        let nothing_to_show = summary.schemas.len() <= 1 && ObjectKind::ALL.iter().all(|kind| kind.len(&summary) == 0);
        if rows.is_empty() || nothing_to_show {
            return self.render_empty_tree(nothing_to_show, cx);
        }
        let density = self.sidebar.preferences.density;
        let sticky_schema = self.sticky_schema_header(&rows, cx);
        let sizes = Rc::new(rows.iter().map(|row| row_size(row, density)).collect::<Vec<_>>());
        let list_ctx = Rc::new(TableListRenderContext {
            summary,
            rows,
            hovered_table: self.sidebar.hovered_table.clone(),
            selection: self.sidebar.selection.clone(),
            cursor: self.sidebar.cursor.clone(),
            matcher: self.sidebar_matcher(cx),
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

    fn sidebar_matcher(&self, cx: &Context<Self>) -> SidebarQueryMatcher {
        SidebarQueryMatcher::compile(&self.sidebar_filter_text(cx), self.sidebar.search_mode)
    }

    fn render_empty_tree(&self, no_objects: bool, cx: &mut Context<Self>) -> AnyElement {
        let (title, hint) = if no_objects {
            ("No objects yet", "Create a table, or refresh the schema.")
        } else {
            ("No matching objects", "Try another filter or refresh the schema.")
        };
        let schema = self
            .current_sidebar_schema(cx)
            .filter(|_| no_objects && !self.connection.readonly);
        let show_clear_filter = !no_objects && !self.sidebar_filter_text(cx).is_empty();
        crate::ui::empty_state(Some(Icon::new(LucideIcon::Table)), title, hint)
            .children(schema.map(|name| {
                Button::new("empty-new-table")
                    .primary()
                    .small()
                    .label("New Table…")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let target = SidebarMenuTarget::Schema { name: name.clone() };
                        this.run_sidebar_menu_action(SidebarMenuAction::NewTable, &target, window, cx);
                    }))
            }))
            .when(show_clear_filter, |empty| {
                empty.child(
                    Button::new("empty-clear-filter")
                        .secondary()
                        .small()
                        .label("Clear filter")
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some((filter, _)) = &this.sidebar.filter {
                                filter.update(cx, |input, cx| {
                                    input.set_value("", window, cx);
                                    input.focus_handle(cx).focus(window, cx);
                                });
                                this.sidebar.collapsed_column_matches.clear();
                                cx.notify();
                            }
                        })),
                )
            })
            .child(
                Button::new("empty-reload-schema")
                    .secondary()
                    .small()
                    .label("Refresh")
                    .on_click(cx.listener(|this, _, _, cx| this.reload_sidebar_schema(cx))),
            )
            .into_any_element()
    }

    /// Name of the schema whose rows are on screen, once its own row has scrolled away.
    fn sticky_schema_header(&self, rows: &[SidebarRow], cx: &Context<Self>) -> Option<AnyElement> {
        let scrolled_y = -f32::from(self.sidebar.table_scroll.base_handle().offset().y);
        let density = self.sidebar.preferences.density;
        if scrolled_y <= row_height_for(density) {
            return None;
        }
        let mut bottom = 0.0f32;
        let mut current: Option<&str> = None;
        for row in rows {
            if let SidebarRow::Schema { name } = row {
                current = Some(name);
            }
            bottom += f32::from(row_size(row, density).height);
            if bottom >= scrolled_y {
                break;
            }
        }
        Some(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .px_1p5()
                .py_0p5()
                .rounded(tokens::radius_xs())
                .bg(cx.theme().secondary)
                .text_size(tokens::text_badge())
                .font_semibold()
                .text_color(cx.theme().muted_foreground)
                .child(Icon::new(LucideIcon::FolderOpen).xsmall())
                .child(current?.to_owned())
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
        (modifiers, click_count): (Modifiers, usize),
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
        if is_open_preview_click(click_count, modifiers) {
            self.open_table_preview(schema.to_owned(), name.to_owned(), window, cx);
        }
        cx.notify();
    }

    fn handle_sidebar_tree_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mods = &event.keystroke.modifiers;
        let primary_mod = if cfg!(target_os = "macos") {
            mods.platform && !mods.control
        } else {
            mods.control && !mods.platform
        };
        let key = event.keystroke.key.to_ascii_lowercase();
        let handled = match key.as_str() {
            "c" if primary_mod && !mods.alt => self.copy_sidebar_names(mods.shift, cx),
            "r" if primary_mod && !mods.alt && !mods.shift => {
                self.reload_sidebar_schema(cx);
                true
            }
            _ if mods.modified() => false,
            "escape" if self.sidebar.selection.len() > 0 => {
                self.sidebar.selection.clear();
                true
            }
            "f2" => self.rename_sidebar_table(window, cx),
            "delete" | "backspace" => self.destroy_sidebar_objects(window, cx),
            key => SidebarKey::from_keystroke(key).is_some_and(|key| {
                self.on_sidebar_key(key, window, cx);
                true
            }),
        };
        if handled {
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// Tables a shortcut acts on: the one under the cursor, or the whole multi-selection it is in.
    /// Empty when the cursor is on anything else, so a shortcut never hits a table picked earlier.
    fn selected_table_targets(&self, cx: &Context<Self>) -> Vec<(String, String)> {
        match &self.sidebar.cursor {
            Some(SidebarCursor::Table(id)) => self.effective_sidebar_targets(id, cx),
            _ => Vec::new(),
        }
    }

    /// Copies the selected tables, or the name of whatever object the cursor is on.
    fn copy_sidebar_names(&mut self, qualified: bool, cx: &mut Context<Self>) -> bool {
        let tables = self.selected_table_targets(cx);
        if !tables.is_empty() {
            self.copy_table_names(&tables, qualified, cx);
            return true;
        }
        let Some(target) = self.cursor_target() else {
            return false;
        };
        let name = if qualified {
            target.qualified_name(&self.connection.driver)
        } else {
            target.copy_name()
        };
        cx.write_to_clipboard(ClipboardItem::new_string(name));
        true
    }

    pub(super) fn forget_shifted_cursor(&mut self, event: &UiEvent) {
        if matches!(event, UiEvent::SchemaLoaded { .. }) {
            self.sidebar.cursor = self.sidebar.cursor.take().filter(SidebarCursor::survives_reload);
        }
    }

    fn cursor_target(&self) -> Option<SidebarMenuTarget> {
        self.sidebar_target(self.sidebar.cursor.as_ref()?)
    }

    fn rename_sidebar_table(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let tables = self.selected_table_targets(cx);
        let [(schema, name)] = tables.as_slice() else {
            return false;
        };
        if self.connection.readonly {
            return false;
        }
        let target = SidebarMenuTarget::Table {
            schema: schema.clone(),
            name: name.clone(),
        };
        let rename = SidebarMenuAction::Generate(TableSqlTemplateKind::Rename);
        self.run_sidebar_menu_action(rename, &target, window, cx);
        true
    }

    /// Delete key: the same confirmation as the menu, and only when the menu would allow it.
    fn destroy_sidebar_objects(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let tables = self.selected_table_targets(cx);
        if !tables.is_empty() {
            if self.connection.readonly {
                return false;
            }
            self.confirm_destroy_tables(&tables, DestroyAction::Drop, window, cx);
            return true;
        }
        let Some(target) = self.cursor_target() else {
            return false;
        };
        let entries = self.sidebar_entries(&target, 1);
        let allowed = find_menu_item(&entries, SidebarMenuAction::Destroy).is_some_and(|item| item.disabled.is_none());
        if allowed {
            self.open_destroy_dialog(vec![target], DestroyAction::Drop, window, cx);
        }
        allowed
    }

    fn on_sidebar_key(&mut self, key: SidebarKey, window: &mut Window, cx: &mut Context<Self>) {
        let Some(summary) = self.active_tab().query_schema.summary.clone() else {
            return;
        };
        let rows = self.sidebar_rows(&summary, cx);
        let filtering = !self.sidebar_filter_text(cx).is_empty();
        match sidebar_key_effect(&rows, filtering, self.sidebar.cursor.as_ref(), key) {
            SidebarKeyEffect::Move(cursor, index) => {
                if let SidebarCursor::Table(id) = &cursor {
                    self.select_sidebar_table(id, window, cx);
                }
                self.sidebar.cursor = Some(cursor);
                self.sidebar.table_scroll.scroll_to_item(index, ScrollStrategy::Nearest);
            }
            SidebarKeyEffect::Toggle(cursor) => self.toggle_sidebar_node(&cursor, cx),
            SidebarKeyEffect::Activate(cursor) => self.activate_sidebar_object(&cursor, window, cx),
            SidebarKeyEffect::None => return,
        }
        cx.notify();
    }

    /// Opens or closes a schema, group, table or table section.
    pub(super) fn toggle_sidebar_node(&mut self, cursor: &SidebarCursor, cx: &mut Context<Self>) {
        match cursor {
            SidebarCursor::Schema(name) => {
                let mut open = self.open_sidebar_schemas(cx);
                toggle_entry(&mut open, name.clone());
                self.sidebar.expanded_schemas = Some(open);
            }
            SidebarCursor::ObjectGroup { schema, kind } => {
                toggle_entry(&mut self.sidebar.toggled_groups, (schema.clone(), *kind));
            }
            SidebarCursor::Table(id) => {
                let matcher = self.sidebar_matcher(cx);
                let column_match = !matcher.is_empty()
                    && self.active_tab().query_schema.summary.as_ref().is_some_and(|summary| {
                        summary.table_details.iter().any(|table| {
                            table_id(&table.schema, &table.name) == *id
                                && !matcher.matches_table(&table.schema, &table.name)
                        })
                    });
                let toggled = if column_match {
                    &mut self.sidebar.collapsed_column_matches
                } else {
                    &mut self.sidebar.expanded_tables
                };
                toggle_entry(toggled, id.clone());
            }
            SidebarCursor::TableSection { table_id, section } => {
                toggle_entry(&mut self.sidebar.expanded_table_sections, section.key_for(table_id));
            }
            _ => return,
        }
        cx.notify();
    }

    pub(super) fn click_sidebar_folder(&mut self, cursor: &SidebarCursor, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar.selection.clear();
        self.place_sidebar_cursor(cursor.clone(), window, cx);
        self.toggle_sidebar_node(cursor, cx);
    }

    pub(super) fn sidebar_rows(&self, summary: &UiSchemaSummary, cx: &Context<Self>) -> Vec<SidebarRow> {
        let active_schema = self.active_tab().query_schema.selected(cx);
        let hidden_table_ids = self.wrapped_virtual_group_table_ids(summary, active_schema.as_deref());
        build_explorer_rows(&ExplorerTreeQuery {
            summary,
            open_schemas: &self.open_sidebar_schemas(cx),
            toggled_groups: &self.sidebar.toggled_groups,
            expanded_tables: &self.sidebar.expanded_tables,
            collapsed_column_matches: &self.sidebar.collapsed_column_matches,
            expanded_sections: &self.sidebar.expanded_table_sections,
            visible_kinds: &self.sidebar.visible_kinds,
            sort_order: self.sidebar.sort_order,
            matcher: &self.sidebar_matcher(cx),
            persistent: &self.sidebar.persistent_filter,
            active_schema: active_schema.as_deref(),
            hidden_table_ids: &hidden_table_ids,
        })
    }

    pub(super) fn sidebar_all_collapsed(&self) -> bool {
        self.sidebar.expanded_tables.is_empty()
            && self.sidebar.expanded_table_sections.is_empty()
            && self.sidebar.toggled_groups.is_empty()
    }

    /// Opens every schema, group and table, or goes back to the default tree.
    pub(super) fn toggle_all_sidebar_nodes(&mut self, cx: &mut Context<Self>) {
        if !self.sidebar_all_collapsed() {
            self.sidebar.expanded_tables.clear();
            self.sidebar.expanded_table_sections.clear();
            self.sidebar.toggled_groups.clear();
            self.sidebar.expanded_schemas = None;
            cx.notify();
            return;
        }
        let Some(summary) = self.active_tab().query_schema.summary.clone() else {
            return;
        };
        self.sidebar.expanded_schemas = Some(summary.schemas.iter().cloned().collect());
        for schema in &summary.schemas {
            for kind in ObjectKind::ALL {
                self.open_sidebar_group(schema, kind);
            }
        }
        self.sidebar.expanded_tables = self.visible_sidebar_table_ids(cx).into_iter().collect();
        self.sidebar.collapsed_column_matches.clear();
        cx.notify();
    }

    pub(super) fn open_sidebar_group(&mut self, schema: &str, kind: ObjectKind) {
        if !is_group_open(&self.sidebar.toggled_groups, schema, kind) {
            toggle_entry(&mut self.sidebar.toggled_groups, (schema.to_owned(), kind));
        }
    }

    pub(super) fn set_sidebar_search_mode(&mut self, mode: SidebarSearchMode, cx: &mut Context<Self>) {
        self.sidebar.search_mode = mode;
        self.sidebar.collapsed_column_matches.clear();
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

    /// Until the user toggles a schema only the current one is open, so a connection that can see
    /// many schemas does not list every table at once.
    pub(super) fn open_sidebar_schemas(&self, cx: &Context<Self>) -> HashSet<String> {
        match &self.sidebar.expanded_schemas {
            Some(open) => open.clone(),
            None => self.current_sidebar_schema(cx).into_iter().collect(),
        }
    }

    /// The picked schema, else the first one that has tables, else the first one.
    pub(super) fn current_sidebar_schema(&self, cx: &Context<Self>) -> Option<String> {
        let schema = &self.active_tab().query_schema;
        schema.selected(cx).or_else(|| {
            let summary = schema.summary.as_deref()?;
            summary
                .table_details
                .first()
                .map(|table| &table.schema)
                .or(summary.schemas.first())
                .cloned()
        })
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
                .children((0..7).map(|_| Skeleton::new().h(px(tokens::EXPLORER_ROW_HEIGHT))))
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
        self.sidebar.expanded_tables.insert(key.to_owned());
        self.sidebar.cursor = Some(SidebarCursor::Table(key.to_owned()));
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

    pub(super) fn insert_sidebar_column(&mut self, column_name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let escaped = column_name.replace('$', "\\$");
        self.insert_snippet_template(&escaped, window, cx);
    }
}

fn toggle_entry<T: Eq + std::hash::Hash>(entries: &mut HashSet<T>, entry: T) {
    if !entries.remove(&entry) {
        entries.insert(entry);
    }
}

/// Table members sit closer together than the objects above them.
fn row_size(row: &SidebarRow, density: SidebarDensity) -> gpui_kit::Size<gpui_kit::Pixels> {
    let height = if row.depth() > 2 {
        sub_row_height_for(density)
    } else {
        row_height_for(density)
    };
    size(px(0.), px(height))
}

fn render_virtual_table_row(
    list: &TableListRenderContext,
    row_index: usize,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let row = &list.rows[row_index];
    let is_cursor = list.cursor.as_ref() == Some(&SidebarCursor::of(row));
    let state = RowState {
        active: is_cursor,
        open: is_open_row(&list.rows, row_index),
        density: list.preferences.density,
    };
    let element = match row {
        SidebarRow::Schema { name } => render_sidebar_schema_row(name, state, cx),
        SidebarRow::ObjectGroup { schema, kind, count } => render_sidebar_group_row(schema, *kind, *count, state, cx),
        SidebarRow::ObjectItem { kind, index } => render_sidebar_object_row(*kind, *index, &list.summary, state, cx),
        SidebarRow::Table { id, index } => {
            let table = &list.summary.table_details[*index];
            let spans = list.matcher.highlight_spans(&table.name);
            render_sidebar_table_row(
                TableRowState {
                    table,
                    key: id.clone(),
                    row: RowState {
                        active: is_cursor || (list.selection.is_multi() && list.selection.contains(id)),
                        ..state
                    },
                    is_hovered: list.hovered_table.as_ref() == Some(id),
                    highlight_spans: spans.as_deref(),
                    preferences: &list.preferences,
                },
                cx,
            )
        }
        _ => render_table_member_row(list, row, state, cx),
    };
    // Schemas and their groups start at the left edge; everything below is one step in.
    wrap_tree_row_with_guides(row.depth().saturating_sub(1), element, cx)
}

fn render_table_member_row(
    list: &TableListRenderContext,
    row: &SidebarRow,
    state: RowState,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let summary = &list.summary;
    match row {
        SidebarRow::TableSection {
            table_id,
            section,
            count,
        } => render_sidebar_section_row(table_id, *section, *count, state, cx),
        SidebarRow::Column {
            table_id,
            table_index,
            column_index,
        } => {
            let table = &summary.table_details[*table_index];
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
                        .any(|key| key.from_columns.contains(&column.name)),
                    row: state,
                    highlight_spans: spans.as_deref(),
                },
                cx,
            )
        }
        SidebarRow::Index { table_id, index_pos } => {
            render_sidebar_index_row((table_id, *index_pos), &summary.indexes[*index_pos], state, cx)
        }
        SidebarRow::ForeignKey {
            table_id,
            table_index,
            fk_index,
        } => {
            let key = &summary.table_details[*table_index].foreign_keys[*fk_index];
            render_sidebar_fk_row((table_id, *fk_index), key, state, cx)
        }
        SidebarRow::Trigger {
            table_id,
            trigger_index,
        } => render_sidebar_trigger_row((table_id, *trigger_index), &summary.triggers[*trigger_index], state, cx),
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
