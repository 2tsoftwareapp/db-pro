//! Left-hand schema explorer: filter, virtualized expandable table list and selected table details.

use crate::app::tokens;
use std::collections::HashSet;
use std::rc::Rc;

use db_pro_protocol::{UiSchemaColumn, UiSchemaSummary, UiTableSummary};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt as _, PopupMenuItem},
    scroll::{Scrollbar, ScrollbarMode},
    skeleton::Skeleton,
    tag::Tag,
    tooltip::Tooltip,
    v_virtual_list, ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, VirtualListScrollHandle,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, size, AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _, ScrollStrategy,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window,
};

use super::sidebar_model::{
    ask_agent_table_prompt, build_rows, column_badges, drop_table_sql, group_by_schema, object_icon, select_rows_sql,
    sidebar_key_effect, sidebar_menu_entries, ColumnBadge, SidebarCursor, SidebarKey, SidebarKeyEffect,
    SidebarMenuAction, SidebarMenuEntry, SidebarMenuTarget, SidebarRow,
};
use super::sidebar_objects::ObjectKind;
use super::{QueryWorkbench, WorkbenchEvent};
use crate::app::theme::{driver_accent_color, driver_short_tag, object_kind_color, ObjectKindToken};
use db_pro_core::application::result_export::qualified_sql_name;

const ROW_HEIGHT: f32 = 26.;
const COLUMN_ROW_HEIGHT: f32 = 24.;
/// Right padding inside explorer lists so row text stays clear of the scrollbar track.
pub(super) const SCROLLBAR_GUTTER: f32 = 10.;

pub(super) struct SchemaSidebar {
    pub(super) kind: ObjectKind,
    filter: Option<(Entity<InputState>, Subscription)>,
    pub(super) expanded_tables: HashSet<String>,
    pub(super) table_scroll: VirtualListScrollHandle,
    pub(super) object_scroll: VirtualListScrollHandle,
    /// Keyboard cursor in the table tree; table rows also drive the table selector.
    cursor: Option<SidebarCursor>,
    tree_focus: FocusHandle,
    /// Open schema groups; `None` until the user toggles one, so the default follows the schema
    /// selector.
    expanded_schemas: Option<HashSet<String>>,
}

impl SchemaSidebar {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            kind: ObjectKind::default(),
            filter: None,
            expanded_tables: HashSet::new(),
            table_scroll: VirtualListScrollHandle::new(),
            object_scroll: VirtualListScrollHandle::new(),
            cursor: None,
            tree_focus: cx.focus_handle(),
            expanded_schemas: None,
        }
    }
}

/// The explorer row a context menu acts on.
#[derive(Clone)]
pub(super) struct SidebarMenuItem {
    pub(super) schema: String,
    pub(super) name: String,
    pub(super) column: Option<String>,
    pub(super) definition: Option<String>,
}

impl QueryWorkbench {
    pub(super) fn ensure_sidebar_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar.filter.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter objects…"));
        let subscription = cx.subscribe(&input, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.sidebar.filter = Some((input, subscription));
    }

    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut sidebar = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .gap_2()
            .pr_2()
            .child(self.render_sidebar_header(cx))
            .child(self.render_object_kinds(cx));
        if let Some((filter, _)) = &self.sidebar.filter {
            sidebar = sidebar.child(Input::new(filter).xsmall());
        }
        sidebar = if self.sidebar.kind == ObjectKind::Tables {
            sidebar
                .child(self.render_table_list(cx))
                .child(self.render_table_columns(cx))
        } else {
            let sidebar = sidebar.child(self.render_object_list(&self.sidebar_filter_text(cx), cx));
            if self.sidebar.kind == ObjectKind::Functions {
                sidebar.child(self.render_routine_debug(cx))
            } else {
                sidebar
            }
        };
        sidebar.into_any_element()
    }

    fn render_sidebar_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.active_tab().query_schema.request_id.is_some();
        let driver = &self.connection.driver;
        let accent = driver_accent_color(driver, cx.theme());
        let title_row = div()
            .flex()
            .items_center()
            .gap_1p5()
            .h(px(ROW_HEIGHT))
            .child(
                Tag::custom(accent.opacity(0.12), accent, accent.opacity(0.35))
                    .xsmall()
                    .flex_shrink_0()
                    .child(driver_short_tag(driver)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(tokens::text_caption())
                    .font_semibold()
                    .id("sidebar-connection-name")
                    .child(self.connection.name.clone())
                    .tooltip({
                        let name = self.connection.name.clone();
                        move |_, cx| cx.new(|_| Tooltip::new(name.clone())).into()
                    }),
            )
            .child(
                Button::new("reload-schema")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::RefreshCw)
                    .tooltip(if loading { "Loading schema…" } else { "Reload schema" })
                    .disabled(loading)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let bridge = this.bridge.clone();
                        let connection = this.connection.clone();
                        this.active_tab_mut().query_schema.reload(&bridge, &connection);
                        cx.notify();
                    })),
            )
            .child(self.render_schema_overview_action(cx));
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(title_row)
            .when(self.schema_control_visible(), |header| {
                header.child(self.render_schema_control(cx))
            })
            .into_any_element()
    }

    fn sidebar_filter_text(&self, cx: &Context<Self>) -> String {
        self.sidebar
            .filter
            .as_ref()
            .map(|(filter, _)| filter.read(cx).value().trim().to_lowercase())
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
            let message = if summary.table_details.is_empty() {
                "No tables found"
            } else {
                "No matching tables"
            };
            return Empty::new()
                .header(
                    EmptyHeader::new()
                        .media(
                            EmptyMedia::new()
                                .with_variant(EmptyMediaVariant::Icon)
                                .child(Icon::new(LucideIcon::Table)),
                        )
                        .title(EmptyTitle::new().child(message))
                        .description(EmptyDescription::new().child("Try another filter or reload the schema.")),
                )
                .into_any_element();
        }
        let selected = self
            .active_tab()
            .query_schema
            .selected_table(cx)
            .map(|table| format!("{}.{}", table.schema, table.name));
        let expanded = self.sidebar.expanded_tables.clone();
        let cursor = self.sidebar.cursor.clone();
        let grouped = matches!(rows.first(), Some(SidebarRow::Schema { .. }));
        let indent = move |row: AnyElement| {
            if grouped {
                div().pl_3().child(row).into_any_element()
            } else {
                row
            }
        };
        let sizes = Rc::new(
            rows.iter()
                .map(|row| {
                    let height = match row {
                        SidebarRow::Schema { .. } | SidebarRow::Table { .. } => ROW_HEIGHT,
                        SidebarRow::Column { .. } => COLUMN_ROW_HEIGHT,
                    };
                    size(px(0.), px(height))
                })
                .collect::<Vec<_>>(),
        );
        // GPUI Kit Tree does not virtualize rows, so keep the virtual list for large schemas.
        let list = v_virtual_list(cx.entity(), "sidebar-tables", sizes, move |_, range, _, cx| {
            range
                .map(|row| match &rows[row] {
                    SidebarRow::Schema { name, table_count } => {
                        let is_open = matches!(rows.get(row + 1), Some(SidebarRow::Table { .. }));
                        let is_cursor = cursor.as_ref() == Some(&SidebarCursor::Schema(name.clone()));
                        render_sidebar_schema_row(name, *table_count, is_open, is_cursor, cx)
                    }
                    SidebarRow::Table { id, index } => {
                        let table = &summary.table_details[*index];
                        let is_selected = selected.as_deref() == Some(id.as_str());
                        let is_expanded = expanded.contains(id);
                        indent(render_sidebar_table_entry(
                            table,
                            id.clone(),
                            is_selected,
                            is_expanded,
                            cx,
                        ))
                    }
                    SidebarRow::Column {
                        table_id,
                        table_index,
                        column_index,
                    } => {
                        let table = &summary.table_details[*table_index];
                        let column = &table.columns[*column_index];
                        let is_fk = table
                            .foreign_keys
                            .iter()
                            .any(|fk| fk.from_columns.contains(&column.name));
                        let is_cursor = cursor
                            == Some(SidebarCursor::Column {
                                table_id: table_id.clone(),
                                column_index: *column_index,
                            });
                        indent(render_sidebar_column_row(
                            table_id,
                            *column_index,
                            column,
                            is_fk,
                            is_cursor,
                            cx,
                        ))
                    }
                })
                .collect::<Vec<_>>()
        })
        .pr(px(SCROLLBAR_GUTTER))
        .track_scroll(&self.sidebar.table_scroll);
        div()
            .id("sidebar-tree")
            .track_focus(&self.sidebar.tree_focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                if let Some(key) = SidebarKey::from_keystroke(&event.keystroke.key) {
                    this.on_sidebar_key(key, window, cx);
                    cx.stop_propagation();
                }
            }))
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .child(render_scrolling_list(
                list.into_any_element(),
                &self.sidebar.table_scroll,
            ))
            .into_any_element()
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
            SidebarKeyEffect::Activate(SidebarCursor::Table(id)) => {
                if let Some(table) = summary
                    .table_details
                    .iter()
                    .find(|table| format!("{}.{}", table.schema, table.name) == id)
                {
                    self.open_table_preview(table.schema.clone(), table.name.clone(), window, cx);
                }
            }
            SidebarKeyEffect::Activate(SidebarCursor::Column { table_id, column_index }) => {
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
            SidebarKeyEffect::Activate(SidebarCursor::Schema(_)) | SidebarKeyEffect::None => {}
        }
        cx.notify();
    }

    fn sidebar_rows(&self, summary: &UiSchemaSummary, cx: &Context<Self>) -> Vec<SidebarRow> {
        let query = self.sidebar_filter_text(cx);
        let rows = build_rows(&summary.table_details, &self.sidebar.expanded_tables, &query);
        let expanded_schemas = self.sidebar_expanded_schemas(summary, cx);
        group_by_schema(
            rows,
            &summary.table_details,
            &expanded_schemas,
            !query.trim().is_empty(),
        )
    }

    /// Until the user toggles a group, only the selected (or first) schema is open, so a
    /// connection that can see many schemas does not list every table at once.
    fn sidebar_expanded_schemas(&self, summary: &UiSchemaSummary, cx: &Context<Self>) -> HashSet<String> {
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

    fn toggle_sidebar_schema(&mut self, name: &str, summary: &UiSchemaSummary, cx: &mut Context<Self>) {
        let mut expanded = self.sidebar_expanded_schemas(summary, cx);
        if !expanded.remove(name) {
            expanded.insert(name.to_owned());
        }
        self.sidebar.expanded_schemas = Some(expanded);
        cx.notify();
    }

    /// Clicking a tree row moves the keyboard cursor there and gives the tree focus.
    fn place_sidebar_cursor(&mut self, cursor: SidebarCursor, window: &mut Window, cx: &mut Context<Self>) {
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
                        .xsmall()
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
        self.sidebar.kind = ObjectKind::Tables;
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

    pub(super) fn run_sidebar_menu_action(
        &mut self,
        action: SidebarMenuAction,
        item: &SidebarMenuItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let driver = self.connection.driver.clone();
        match action {
            SidebarMenuAction::ViewData => {
                self.open_table_preview(item.schema.clone(), item.name.clone(), window, cx);
            }
            SidebarMenuAction::SelectRows => {
                self.open_sql(&select_rows_sql(&driver, &item.schema, &item.name), window, cx);
            }
            SidebarMenuAction::ErDiagram => self.open_schema_diagram(item.schema.clone(), item.name.clone()),
            SidebarMenuAction::ShowDdl => self.load_table_ddl(item.schema.clone(), item.name.clone()),
            SidebarMenuAction::InsertName => {
                if let Some(column) = &item.column {
                    self.insert_sidebar_column(column, window, cx);
                }
            }
            SidebarMenuAction::OpenDefinition => match item.definition.as_deref().map(str::trim) {
                Some(definition) if !definition.is_empty() => self.open_sql(definition, window, cx),
                _ => self.active_tab_mut().error = Some("The database returned no definition.".to_owned()),
            },
            SidebarMenuAction::CopyName => {
                let name = item.column.clone().unwrap_or_else(|| item.name.clone());
                cx.write_to_clipboard(ClipboardItem::new_string(name));
            }
            SidebarMenuAction::CopyFullName => {
                let name = qualified_sql_name(&driver, &item.schema, &item.name);
                cx.write_to_clipboard(ClipboardItem::new_string(name));
            }
            SidebarMenuAction::ReloadSchema => {
                let bridge = self.bridge.clone();
                let connection = self.connection.clone();
                self.active_tab_mut().query_schema.reload(&bridge, &connection);
            }
            SidebarMenuAction::AskAgent => {
                cx.emit(WorkbenchEvent::AskAgent(ask_agent_table_prompt(
                    &item.schema,
                    &item.name,
                )));
            }
            SidebarMenuAction::DropTable => {
                self.open_sql(&drop_table_sql(&driver, &item.schema, &item.name), window, cx);
            }
        }
        cx.notify();
    }

    fn toggle_sidebar_table_expanded(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.sidebar.expanded_tables.remove(key) {
            self.sidebar.expanded_tables.insert(key.to_owned());
        }
        cx.notify();
    }

    fn insert_sidebar_column(&mut self, column_name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let escaped = column_name.replace('$', "\\$");
        self.insert_snippet_template(&escaped, window, cx);
    }
}

fn render_sidebar_schema_row(
    name: &str,
    table_count: usize,
    is_open: bool,
    is_cursor: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let colors = cx.theme().colors;
    let toggle_name = name.to_owned();
    let cursor = SidebarCursor::Schema(name.to_owned());
    div()
        .id(format!("sidebar-schema-{name}"))
        .flex()
        .items_center()
        .gap_1()
        .h(px(ROW_HEIGHT))
        .w_full()
        .px_1p5()
        .rounded(tokens::radius_sm())
        .text_size(tokens::text_badge())
        .font_semibold()
        .text_color(colors.muted_foreground)
        .cursor_pointer()
        .when(is_cursor, |row| row.bg(colors.list_active))
        .hover(|row| row.bg(colors.secondary_hover))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.place_sidebar_cursor(cursor.clone(), window, cx);
            if let Some(summary) = this.active_tab().query_schema.summary.clone() {
                this.toggle_sidebar_schema(&toggle_name, &summary, cx);
            }
        }))
        .child(
            Icon::new(if is_open {
                LucideIcon::ChevronDown
            } else {
                LucideIcon::ChevronRight
            })
            .xsmall(),
        )
        .child(Icon::new(LucideIcon::Database).xsmall())
        .child(div().flex_1().min_w(px(0.)).truncate().child(name.to_owned()))
        .child(
            div()
                .flex_shrink_0()
                .text_size(tokens::text_badge())
                .child(table_count.to_string()),
        )
        .into_any_element()
}

fn render_sidebar_table_entry(
    table: &UiTableSummary,
    key: String,
    is_selected: bool,
    is_expanded: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let toggle_key = key.clone();
    let select_key = key.clone();
    let menu_item = SidebarMenuItem {
        schema: table.schema.clone(),
        name: table.name.clone(),
        column: None,
        definition: None,
    };
    let preview_schema = table.schema.clone();
    let preview_name = table.name.clone();
    let colors = cx.theme().colors;
    let chevron = if is_expanded {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    };

    let header = div()
        .id(format!("sidebar-table-{key}"))
        .flex()
        .items_center()
        .gap_1()
        .h(px(ROW_HEIGHT))
        .w_full()
        .px_1p5()
        .rounded(tokens::radius_sm())
        .text_size(tokens::text_caption())
        .cursor_pointer()
        .when(is_selected, |row| row.bg(colors.list_active))
        .hover(|row| row.bg(colors.secondary_hover))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.place_sidebar_cursor(SidebarCursor::Table(select_key.clone()), window, cx);
            this.select_sidebar_table(&select_key, window, cx);
        }))
        .child(
            div()
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new(format!("toggle-table-cols-{key}"))
                        .ghost()
                        .xsmall()
                        .icon(chevron)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_sidebar_table_expanded(&toggle_key, cx);
                        })),
                ),
        )
        .child(
            Icon::new(object_icon(ObjectKind::Tables))
                .xsmall()
                .text_color(object_kind_color(ObjectKindToken::Table, cx.theme())),
        )
        .child(div().flex_1().min_w(px(0.)).truncate().child(table.name.clone()))
        .when_some(table.row_count, |row, count| {
            row.child(
                div()
                    .flex_shrink_0()
                    .text_size(tokens::text_badge())
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(colors.muted_foreground)
                    .child(format!("{count} rows")),
            )
        })
        .when(table.row_count.is_none(), |row| {
            row.child(
                div()
                    .flex_shrink_0()
                    .text_size(tokens::text_badge())
                    .text_color(colors.muted_foreground)
                    .child(format!("{} cols", table.columns.len())),
            )
        })
        .when(is_selected, |row| {
            row.child(
                div()
                    .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        Button::new(format!("sidebar-preview-{key}"))
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::Eye)
                            .tooltip("View rows")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_table_preview(preview_schema.clone(), preview_name.clone(), window, cx);
                                cx.notify();
                            })),
                    ),
            )
        });

    with_sidebar_menu(header, SidebarMenuTarget::Table, menu_item, cx.weak_entity())
}

fn render_sidebar_column_row(
    table_key: &str,
    index: usize,
    column: &UiSchemaColumn,
    is_fk: bool,
    is_cursor: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let col_name = column.name.clone();
    let cursor = SidebarCursor::Column {
        table_id: table_key.to_owned(),
        column_index: index,
    };
    let badges = column_badges(column, is_fk);
    let has_relation_icon = badges
        .iter()
        .any(|badge| matches!(badge, ColumnBadge::Pk | ColumnBadge::Fk));
    // Some drivers report a primary key column as nullable; a NULL tag on a key reads as a bug.
    let is_pk = badges.contains(&ColumnBadge::Pk);
    let (schema, table) = table_key.split_once('.').unwrap_or(("", table_key));
    let menu_item = SidebarMenuItem {
        schema: schema.to_owned(),
        name: table.to_owned(),
        column: Some(column.name.clone()),
        definition: None,
    };
    let row = div()
        .id(format!("sidebar-col-{table_key}-{index}"))
        .flex()
        .items_center()
        .justify_between()
        .gap_1p5()
        .h(px(COLUMN_ROW_HEIGHT))
        .w_full()
        .pl_8()
        .pr_1p5()
        .rounded(tokens::radius_xs())
        .text_size(tokens::text_badge())
        .cursor_pointer()
        .when(is_cursor, |row| row.bg(cx.theme().colors.list_active))
        .hover(|row| row.bg(cx.theme().colors.secondary_hover))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.place_sidebar_cursor(cursor.clone(), window, cx);
            this.insert_sidebar_column(&col_name, window, cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .min_w(px(0.))
                .flex_1()
                .when(!has_relation_icon, |row| {
                    row.child(
                        Icon::new(LucideIcon::Columns3)
                            .xsmall()
                            .text_color(cx.theme().muted_foreground),
                    )
                })
                .children(badges.into_iter().filter_map(|badge| {
                    match badge {
                        ColumnBadge::Pk => Some(
                            Icon::new(LucideIcon::KeyRound)
                                .xsmall()
                                .text_color(object_kind_color(ObjectKindToken::PrimaryKey, cx.theme()))
                                .into_any_element(),
                        ),
                        ColumnBadge::Fk => Some(
                            Icon::new(LucideIcon::Link2)
                                .xsmall()
                                .text_color(object_kind_color(ObjectKindToken::ForeignKey, cx.theme()))
                                .into_any_element(),
                        ),
                        ColumnBadge::Nullable => None,
                    }
                }))
                .child(
                    div()
                        .truncate()
                        .text_color(if column.nullable {
                            cx.theme().muted_foreground
                        } else {
                            cx.theme().foreground
                        })
                        .child(column.name.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap_1()
                .child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(cx.theme().muted_foreground)
                        .child(column.data_type.clone()),
                )
                .when(column.nullable && !is_pk, |row| {
                    row.child(Tag::secondary().outline().xsmall().child("NULL"))
                }),
        );
    with_sidebar_menu(row, SidebarMenuTarget::Column, menu_item, cx.weak_entity())
}

/// Attach the explorer context menu for `target`; entries come from `sidebar_menu_entries`.
pub(super) fn with_sidebar_menu(
    row: gpui_kit::Stateful<gpui_kit::Div>,
    target: SidebarMenuTarget,
    item: SidebarMenuItem,
    workbench: WeakEntity<QueryWorkbench>,
) -> AnyElement {
    row.context_menu(move |mut menu, _, _| {
        for entry in sidebar_menu_entries(target) {
            match entry {
                SidebarMenuEntry::Separator => menu = menu.separator(),
                SidebarMenuEntry::Item { action, label, icon } => {
                    let item = item.clone();
                    let workbench = workbench.clone();
                    let mut entry = PopupMenuItem::new(label).icon(icon);
                    if action.is_danger() {
                        entry = entry.danger();
                    }
                    menu = menu.item(entry.on_click(move |_, window, cx| {
                        let _ = workbench.update(cx, |this, cx| {
                            this.run_sidebar_menu_action(action, &item, window, cx);
                        });
                    }));
                }
            }
        }
        menu
    })
    .into_any_element()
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
