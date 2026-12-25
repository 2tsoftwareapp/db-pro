//! Context menu rendering and action dispatch for the schema explorer.

use std::collections::HashSet;

use db_pro_core::application::object_sql_templates::{
    alter_column_sql, call_routine_sql, column_stats_sql, create_index_sql, duplicate_routine_sql, new_function_sql,
    new_table_sql, new_view_sql, RoutineArgument, SqlObjectRef,
};
use db_pro_core::application::result_export::ExportFormat;
use db_pro_core::application::table_sql_templates::{
    format_table_structure_markdown, format_table_structure_tsv, generate_table_maintenance_sql, generate_table_sql,
    table_mutation_capabilities, TableSqlTemplateKind, TableStructureColumnRef,
};
use db_pro_protocol::{UiFunctionSummary, UiTableDataSort, UiTableSummary};
use gpui_kit::component::{
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    ActiveTheme as _, Icon, StyledExt as _,
};
use gpui_kit::{
    div, AnyElement, App, ClipboardItem, Context, Hsla, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, Styled as _, WeakEntity, Window,
};

use super::export_panel::ExportRequest;
use super::export_rows::ExportScope;
use super::sidebar_destroy_model::DestroyAction;
use super::sidebar_menu_model::{
    ask_agent_table_prompt, returns_trigger, select_rows_sql, sidebar_menu_entries, MenuTint, SidebarMenuAction,
    SidebarMenuContext, SidebarMenuEntry, SidebarMenuItem, SidebarMenuTarget,
};
use super::sidebar_model::table_id;
use super::sidebar_nav::SidebarCursor;
use super::sidebar_selection::{batch_ask_agent_prompt, format_batch_table_names, split_table_id};
use super::table_data_preview::TablePreviewMode;
use super::{QueryWorkbench, WorkbenchEvent};
use crate::app::notifications::FeedbackLevel;
use crate::app::theme::object_kind_color;
use crate::app::tokens;

/// An export chosen in the explorer, waiting for the rows of its table to load.
pub(super) struct PendingExport {
    table: super::table_tabs::TableTabKey,
    format: ExportFormat,
}

/// Attaches the context menu of `cursor`'s object. A right-click also moves the cursor there.
pub(super) fn with_sidebar_menu(
    row: gpui_kit::Stateful<gpui_kit::Div>,
    cursor: SidebarCursor,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let workbench = cx.weak_entity();
    let clicked = cursor.clone();
    row.on_mouse_down(
        MouseButton::Right,
        cx.listener(move |this, _, _, cx| {
            this.sidebar.cursor = Some(clicked.clone());
            cx.notify();
        }),
    )
    .context_menu(move |menu, window, cx| build_sidebar_menu(menu, &cursor, &workbench, (window, cx)))
    .into_any_element()
}

pub(super) fn build_sidebar_menu(
    menu: PopupMenu,
    cursor: &SidebarCursor,
    workbench: &WeakEntity<QueryWorkbench>,
    (window, cx): (&mut Window, &mut Context<PopupMenu>),
) -> PopupMenu {
    let Some(view) = workbench.upgrade() else {
        return menu;
    };
    let view = view.read(cx);
    let Some(target) = view.sidebar_target(cursor) else {
        return menu;
    };
    let selected_count = view.sidebar_menu_selection(cursor);
    let entries = view.sidebar_entries(&target, selected_count);
    let menu = menu
        .min_w(tokens::explorer_menu_width())
        .accessibility_label(format!("{} actions", target.title()));
    let menu = if selected_count > 1 {
        menu
    } else {
        menu.item(menu_header(&target, cx)).separator()
    };
    let ctx = MenuBuildTarget {
        target: &target,
        workbench,
    };
    populate_menu(menu, entries, &ctx, (window, cx))
}

struct MenuBuildTarget<'a> {
    target: &'a SidebarMenuTarget,
    workbench: &'a WeakEntity<QueryWorkbench>,
}

fn menu_header(target: &SidebarMenuTarget, cx: &App) -> PopupMenuItem {
    let (title, kind, icon, token) = (target.title(), target.kind_label(), target.icon(), target.token());
    let label = format!("{kind} {title}");
    PopupMenuItem::element(move |_, cx: &mut App| {
        let color = object_kind_color(token, cx.theme());
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_2()
            .text_size(tokens::text_caption())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_family(cx.theme().mono_font_family.clone())
                    .font_semibold()
                    .text_color(cx.theme().popover_foreground)
                    .child(title.clone()),
            )
            .child(div().flex_shrink_0().font_medium().text_color(color).child(kind))
    })
    .icon(Icon::new(icon).text_color(object_kind_color(token, cx.theme())))
    .accessibility_label(label)
    .disabled(true)
}

fn tint_color(tint: MenuTint, cx: &App) -> Hsla {
    match tint {
        MenuTint::Muted => cx.theme().muted_foreground,
        MenuTint::Success => cx.theme().success,
        MenuTint::Danger => cx.theme().danger,
        MenuTint::Kind(token) => object_kind_color(token, cx.theme()),
    }
}

fn populate_menu(
    mut menu: PopupMenu,
    entries: Vec<SidebarMenuEntry>,
    ctx: &MenuBuildTarget<'_>,
    (window, cx): (&mut Window, &mut Context<PopupMenu>),
) -> PopupMenu {
    for entry in entries {
        let target = ctx.target.clone();
        let workbench = ctx.workbench.clone();
        match entry {
            SidebarMenuEntry::Separator => menu = menu.separator(),
            SidebarMenuEntry::Item(item) => {
                let action = item.action;
                menu = menu.item(menu_item(item, cx).on_click(move |_, window, cx| {
                    let _ = workbench.update(cx, |this, cx| {
                        this.run_sidebar_menu_action(action, &target, window, cx);
                    });
                }));
            }
            SidebarMenuEntry::Submenu {
                label,
                icon,
                tint,
                items,
            } => {
                let icon = Icon::new(icon).text_color(tint_color(tint, cx));
                menu = menu.submenu_with_icon(Some(icon), label, window, cx, move |sub, window, cx| {
                    let nested = MenuBuildTarget {
                        target: &target,
                        workbench: &workbench,
                    };
                    populate_menu(sub, items.clone(), &nested, (window, cx))
                });
            }
        }
    }
    menu
}

/// Label on the left; on the right the shortcut, or why the item is unavailable.
fn menu_item(item: SidebarMenuItem, cx: &App) -> PopupMenuItem {
    let disabled = item.disabled.is_some();
    let hint = item
        .disabled
        .as_deref()
        .map(str::to_owned)
        .or_else(|| item.shortcut.map(|shortcut| shortcut.label(cfg!(target_os = "macos"))));
    let icon_color = tint_color(item.tint, cx);
    let icon_color = if disabled { icon_color.opacity(0.5) } else { icon_color };
    let is_danger = item.tint == MenuTint::Danger && !disabled;
    let label = item.label.to_string();
    let accessibility_label = match &item.disabled {
        Some(reason) => format!("{label}, unavailable: {reason}"),
        None => label.clone(),
    };
    PopupMenuItem::element(move |_, cx: &mut App| {
        let text = div().flex_1().whitespace_nowrap().child(label.clone());
        let text = if is_danger {
            text.text_color(cx.theme().danger)
        } else {
            text
        };
        div()
            .flex()
            .flex_1()
            .items_center()
            .gap_4()
            .child(text)
            .children(hint.clone().map(|hint| {
                div()
                    .flex_shrink_0()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(tokens::text_badge())
                    .text_color(cx.theme().muted_foreground)
                    .child(hint)
            }))
    })
    .icon(Icon::new(item.icon).text_color(icon_color))
    .accessibility_label(accessibility_label)
    .disabled(disabled)
}

/// Arguments of a call to `function`, as the SQL generator expects them.
fn routine_arguments(function: &UiFunctionSummary) -> Vec<RoutineArgument<'_>> {
    function
        .parameters
        .iter()
        .map(|parameter| RoutineArgument {
            name: &parameter.name,
            mode: &parameter.mode,
            has_default: parameter.has_default,
        })
        .collect()
}

/// Whether the generated call is complete, so it can run without the user filling anything in.
pub(super) fn runs_without_input(function: &UiFunctionSummary) -> bool {
    if returns_trigger(function) {
        return false;
    }
    let known_arguments = !function.parameters.is_empty() || function.identity_arguments.trim().is_empty();
    known_arguments
        && function.parameters.iter().all(|parameter| {
            parameter.has_default || matches!(parameter.mode.to_ascii_uppercase().as_str(), "OUT" | "TABLE")
        })
}

impl QueryWorkbench {
    pub(super) fn sidebar_target(&self, cursor: &SidebarCursor) -> Option<SidebarMenuTarget> {
        SidebarMenuTarget::of(cursor, self.active_tab().query_schema.summary.as_deref()?)
    }

    /// Tables a menu on `cursor` acts on: the whole selection when it includes that table.
    fn sidebar_menu_selection(&self, cursor: &SidebarCursor) -> usize {
        match cursor {
            SidebarCursor::Table(id) if self.sidebar.selection.is_multi() && self.sidebar.selection.contains(id) => {
                self.sidebar.selection.len()
            }
            _ => 1,
        }
    }

    pub(super) fn sidebar_entries(&self, target: &SidebarMenuTarget, selected_count: usize) -> Vec<SidebarMenuEntry> {
        let pinned = match target {
            SidebarMenuTarget::Table { schema, name } => self.is_sidebar_table_pinned(&table_id(schema, name)),
            _ => false,
        };
        sidebar_menu_entries(
            target,
            SidebarMenuContext {
                driver: &self.connection.driver,
                readonly: self.connection.readonly,
                pinned,
                selected_count,
            },
        )
    }

    pub(super) fn run_sidebar_menu_action(
        &mut self,
        action: SidebarMenuAction,
        target: &SidebarMenuTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let SidebarMenuTarget::Table { schema, name } = target {
            let tables = self.effective_sidebar_targets(&table_id(schema, name), cx);
            if tables.len() > 1 && self.run_batch_sidebar_action(action, &tables, window, cx) {
                cx.notify();
                return;
            }
        }
        match action {
            SidebarMenuAction::CopyName => cx.write_to_clipboard(ClipboardItem::new_string(target.copy_name())),
            SidebarMenuAction::CopyQualifiedName => {
                let name = target.qualified_name(&self.connection.driver);
                cx.write_to_clipboard(ClipboardItem::new_string(name));
            }
            SidebarMenuAction::OpenDefinition => self.open_sidebar_definition(target, window, cx),
            SidebarMenuAction::Refresh => self.reload_sidebar_schema(cx),
            SidebarMenuAction::Destroy => {
                let action = if table_mutation_capabilities(&self.connection.driver).truncate {
                    DestroyAction::Truncate
                } else {
                    DestroyAction::Empty
                };
                self.open_destroy_dialog(vec![target.clone()], action, window, cx);
            }
            _ => match target {
                SidebarMenuTarget::Schema { name } => self.run_schema_action(action, name, window, cx),
                SidebarMenuTarget::Table { schema, name } => {
                    self.run_relation_action(action, (schema, name), window, cx);
                }
                SidebarMenuTarget::View { schema, name, .. } if action == SidebarMenuAction::EditView => {
                    self.open_table_preview(schema.clone(), name.clone(), window, cx);
                    self.set_table_preview_mode(TablePreviewMode::Definition);
                }
                SidebarMenuTarget::View { schema, name, .. }
                    if action == SidebarMenuAction::RefreshMaterializedView =>
                {
                    self.open_table_preview(schema.clone(), name.clone(), window, cx);
                    self.set_table_preview_mode(TablePreviewMode::Refresh);
                }
                SidebarMenuTarget::View { schema, name, .. } => {
                    self.run_relation_action(action, (schema, name), window, cx);
                }
                SidebarMenuTarget::Column { .. } => self.run_column_action(action, target, window, cx),
                SidebarMenuTarget::Function(function) => self.run_routine_action(action, function, window, cx),
                SidebarMenuTarget::ForeignKey {
                    to_schema, to_table, ..
                } => self.locate_table_by_id(&table_id(to_schema, to_table), window, cx),
                SidebarMenuTarget::Index(_)
                | SidebarMenuTarget::Trigger { .. }
                | SidebarMenuTarget::Sequence { .. } => {}
            },
        }
        cx.notify();
    }

    /// Enter and double-click: open the rows, the definition or the referenced table.
    pub(super) fn activate_sidebar_object(
        &mut self,
        cursor: &SidebarCursor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.sidebar_target(cursor) else {
            return;
        };
        match &target {
            SidebarMenuTarget::Table { schema, name } | SidebarMenuTarget::View { schema, name, .. } => {
                self.open_table_preview(schema.clone(), name.clone(), window, cx);
            }
            SidebarMenuTarget::Column { name, .. } => self.insert_sidebar_column(name, window, cx),
            SidebarMenuTarget::ForeignKey {
                to_schema, to_table, ..
            } => self.locate_table_by_id(&table_id(to_schema, to_table), window, cx),
            SidebarMenuTarget::Schema { .. } => {}
            _ => self.open_sidebar_definition(&target, window, cx),
        }
        cx.notify();
    }

    fn open_sidebar_definition(&mut self, target: &SidebarMenuTarget, window: &mut Window, cx: &mut Context<Self>) {
        match target.definition() {
            Some(definition) => self.open_sql(definition, window, cx),
            None => self.push_toast(
                FeedbackLevel::Warning,
                "No definition",
                format!("The database returned no definition for {}.", target.title()),
            ),
        }
    }

    fn open_generated_sql(&mut self, sql: Result<String, String>, window: &mut Window, cx: &mut Context<Self>) {
        match sql {
            Ok(sql) => self.open_sql(&sql, window, cx),
            Err(reason) => self.push_toast(FeedbackLevel::Warning, "Unsupported operation", reason),
        }
    }

    /// Opens `sql` in a new tab and runs it there; does nothing more when the tab was refused.
    fn open_and_run_sql(&mut self, sql: &str, window: &mut Window, cx: &mut Context<Self>) {
        let tab_count = self.tabs.len();
        self.open_sql(sql, window, cx);
        if self.tabs.len() > tab_count {
            self.run_script(cx);
        }
    }

    fn run_schema_action(
        &mut self,
        action: SidebarMenuAction,
        schema: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let driver = self.connection.driver.clone();
        match action {
            SidebarMenuAction::NewTable => self.open_sql(&new_table_sql(&driver, schema), window, cx),
            SidebarMenuAction::NewView => self.open_sql(&new_view_sql(&driver, schema), window, cx),
            SidebarMenuAction::NewFunction => self.open_generated_sql(new_function_sql(&driver, schema), window, cx),
            SidebarMenuAction::ExportSchemaDdl => self.load_schema_ddl(schema.to_owned()),
            SidebarMenuAction::SchemaDiagram => self.open_schema_er(schema),
            _ => {}
        }
    }

    /// The diagram needs a table to start from: the one with the most relations.
    pub(super) fn open_schema_er(&mut self, schema: &str) {
        let table = self.active_tab().query_schema.summary.as_ref().and_then(|summary| {
            summary
                .table_details
                .iter()
                .filter(|table| table.schema == schema)
                .max_by_key(|table| table.foreign_keys.len())
                .map(|table| table.name.clone())
        });
        match table {
            Some(table) => self.open_schema_diagram(schema.to_owned(), table),
            None => self.push_toast(
                FeedbackLevel::Info,
                "Schema ER",
                format!("{schema} has no tables to draw."),
            ),
        }
    }

    /// Actions shared by tables and views.
    fn run_relation_action(
        &mut self,
        action: SidebarMenuAction,
        (schema, name): (&str, &str),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let driver = self.connection.driver.clone();
        let id = table_id(schema, name);
        match action {
            SidebarMenuAction::OpenData => {
                self.open_table_preview(schema.to_owned(), name.to_owned(), window, cx);
                self.set_table_preview_mode(TablePreviewMode::Data);
            }
            SidebarMenuAction::NewQuery => self.open_sql(&select_rows_sql(&driver, schema, name), window, cx),
            SidebarMenuAction::OpenDdl => self.open_table_ddl_preview(schema, name, window, cx),
            SidebarMenuAction::Generate(kind) => {
                let sql = self.generated_table_sql((schema, name), kind);
                self.open_generated_sql(sql, window, cx);
            }
            SidebarMenuAction::Export(format) => self.export_relation((schema, name), format, window, cx),
            SidebarMenuAction::PeekStructure => self.open_peek_structure(schema.to_owned(), name.to_owned(), cx),
            SidebarMenuAction::SchemaDiagram => self.open_schema_diagram(schema.to_owned(), name.to_owned()),
            SidebarMenuAction::CopyStructureTsv => self.copy_table_structure(schema, name, false, cx),
            SidebarMenuAction::CopyStructureMarkdown => self.copy_table_structure(schema, name, true, cx),
            SidebarMenuAction::TogglePin => self.toggle_sidebar_pin(&id, cx),
            SidebarMenuAction::MoveToGroup => self.open_vgroup_dialog(vec![id], window, cx),
            SidebarMenuAction::AskAgent => {
                cx.emit(WorkbenchEvent::AskAgent(ask_agent_table_prompt(schema, name)));
            }
            SidebarMenuAction::Maintain(kind) => {
                let sql = generate_table_maintenance_sql(&driver, schema, name, kind);
                self.open_generated_sql(sql, window, cx);
            }
            _ => {}
        }
    }

    fn run_column_action(
        &mut self,
        action: SidebarMenuAction,
        target: &SidebarMenuTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let SidebarMenuTarget::Column {
            schema,
            table,
            name,
            data_type,
        } = target
        else {
            return;
        };
        let driver = self.connection.driver.clone();
        let object = SqlObjectRef {
            driver: &driver,
            schema,
            name: table,
        };
        match action {
            SidebarMenuAction::FilterColumn => {
                if self.show_table_rows((schema, table), window, cx) {
                    if let Some(preview) = &self.table_preview {
                        preview.filter.focus_column(name, window, cx);
                    }
                }
            }
            SidebarMenuAction::SortAscending | SidebarMenuAction::SortDescending => {
                if self.show_table_rows((schema, table), window, cx) {
                    self.sort_table_preview(
                        Some(UiTableDataSort {
                            column: name.clone(),
                            descending: action == SidebarMenuAction::SortDescending,
                        }),
                        window,
                        cx,
                    );
                }
            }
            SidebarMenuAction::ColumnStats => {
                self.open_and_run_sql(&column_stats_sql(object, name, data_type), window, cx);
            }
            SidebarMenuAction::EditColumn => {
                self.open_generated_sql(alter_column_sql(object, name, data_type), window, cx);
            }
            SidebarMenuAction::CreateIndex => self.open_sql(&create_index_sql(object, name), window, cx),
            SidebarMenuAction::InsertName => self.insert_sidebar_column(name, window, cx),
            _ => {}
        }
    }

    /// Brings the rows of a table to the front; false when the open tab could not be left.
    fn show_table_rows(&mut self, (schema, name): (&str, &str), window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.open_table_preview(schema.to_owned(), name.to_owned(), window, cx);
        let shown = self.active_table_key() == Some((schema.to_owned(), name.to_owned()));
        if shown {
            self.set_table_preview_mode(TablePreviewMode::Data);
        }
        shown
    }

    fn run_routine_action(
        &mut self,
        action: SidebarMenuAction,
        function: &UiFunctionSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let driver = self.connection.driver.clone();
        let object = SqlObjectRef {
            driver: &driver,
            schema: &function.schema,
            name: &function.name,
        };
        match action {
            SidebarMenuAction::ExecuteRoutine | SidebarMenuAction::NewQuery => {
                let sql = call_routine_sql(object, &function.routine_type, &routine_arguments(function));
                if action == SidebarMenuAction::ExecuteRoutine && runs_without_input(function) {
                    self.open_and_run_sql(&sql, window, cx);
                } else {
                    self.open_sql(&sql, window, cx);
                }
            }
            SidebarMenuAction::DuplicateRoutine => {
                self.open_generated_sql(duplicate_routine_sql(object, &function.definition), window, cx);
            }
            _ => {}
        }
    }

    fn export_relation(
        &mut self,
        (schema, name): (&str, &str),
        format: ExportFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.show_table_rows((schema, name), window, cx) {
            self.sidebar.pending_export = Some(PendingExport {
                table: (schema.to_owned(), name.to_owned()),
                format,
            });
        }
    }

    /// Opens the export chosen in the explorer once the rows of its table are on screen.
    pub(super) fn run_pending_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = &self.sidebar.pending_export else {
            return;
        };
        let shown = self
            .table_preview
            .as_ref()
            .filter(|_| self.active_table_key().as_ref() == Some(&pending.table));
        if shown.is_some_and(|preview| preview.request_id.is_some()) {
            return;
        }
        let loaded = shown.is_some_and(|preview| preview.result.is_some());
        let format = pending.format;
        self.sidebar.pending_export = None;
        if loaded {
            let request = ExportRequest {
                format: Some(format),
                scope: Some(ExportScope::Complete),
            };
            // Changes made while drawing do not reach the status bar.
            cx.defer_in(window, move |this, window, cx| {
                this.open_export_panel(request, window, cx)
            });
        }
    }

    pub(super) fn effective_sidebar_targets(&self, fallback_id: &str, cx: &Context<Self>) -> Vec<(String, String)> {
        let visible = self.visible_sidebar_table_ids(cx);
        self.sidebar
            .selection
            .ordered_targets(&visible, fallback_id)
            .into_iter()
            .map(|id| split_table_id(&id))
            .collect()
    }

    fn run_batch_sidebar_action(
        &mut self,
        action: SidebarMenuAction,
        tables: &[(String, String)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match action {
            SidebarMenuAction::CopyName | SidebarMenuAction::CopyQualifiedName => {
                self.copy_table_names(tables, action == SidebarMenuAction::CopyQualifiedName, cx);
            }
            SidebarMenuAction::TogglePin => {
                for (schema, name) in tables {
                    let id = table_id(schema, name);
                    if !self.is_sidebar_table_pinned(&id) {
                        self.toggle_sidebar_pin(&id, cx);
                    }
                }
            }
            SidebarMenuAction::MoveToGroup => {
                let ids = tables.iter().map(|(schema, name)| table_id(schema, name)).collect();
                self.open_vgroup_dialog(ids, window, cx);
            }
            SidebarMenuAction::AskAgent => cx.emit(WorkbenchEvent::AskAgent(batch_ask_agent_prompt(tables))),
            SidebarMenuAction::Destroy => self.confirm_destroy_tables(tables, DestroyAction::Truncate, window, cx),
            _ => return false,
        }
        true
    }

    pub(super) fn confirm_destroy_tables(
        &mut self,
        tables: &[(String, String)],
        action: DestroyAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let targets = tables
            .iter()
            .map(|(schema, name)| SidebarMenuTarget::Table {
                schema: schema.clone(),
                name: name.clone(),
            })
            .collect();
        self.open_destroy_dialog(targets, action, window, cx);
    }

    pub(super) fn copy_table_names(&mut self, tables: &[(String, String)], qualified: bool, cx: &mut Context<Self>) {
        let text = format_batch_table_names(&self.connection.driver, tables, qualified);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.push_toast(
            FeedbackLevel::Info,
            "Copied",
            format!("Copied {} table name(s).", tables.len()),
        );
    }

    pub(super) fn find_schema_table(&self, schema: &str, name: &str) -> Option<UiTableSummary> {
        self.active_tab()
            .query_schema
            .summary
            .as_deref()?
            .table_details
            .iter()
            .find(|table| table.schema == schema && table.name == name)
            .cloned()
    }

    pub(super) fn generated_table_sql(
        &self,
        (schema, name): (&str, &str),
        kind: TableSqlTemplateKind,
    ) -> Result<String, String> {
        let table = self.find_schema_table(schema, name);
        let columns = table.as_ref().map(|table| table.columns.as_slice()).unwrap_or_default();
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        let keys: Vec<&str> = columns
            .iter()
            .filter(|column| column.is_primary_key)
            .map(|column| column.name.as_str())
            .collect();
        // cc-scan:allow HARD_PARAMS — a call, not a definition
        generate_table_sql(&self.connection.driver, schema, name, &names, &keys, kind)
    }

    pub(super) fn copy_table_structure(&mut self, schema: &str, name: &str, markdown: bool, cx: &mut Context<Self>) {
        let Some(table) = self.find_schema_table(schema, name) else {
            return;
        };
        let fk_cols: HashSet<&str> = table
            .foreign_keys
            .iter()
            .flat_map(|fk| fk.from_columns.iter().map(String::as_str))
            .collect();
        let cols: Vec<TableStructureColumnRef<'_>> = table
            .columns
            .iter()
            .map(|col| TableStructureColumnRef {
                name: &col.name,
                data_type: &col.data_type,
                nullable: col.nullable,
                is_primary_key: col.is_primary_key,
                is_foreign_key: fk_cols.contains(col.name.as_str()),
            })
            .collect();
        let text = if markdown {
            format_table_structure_markdown(&table.schema, &table.name, &cols)
        } else {
            format_table_structure_tsv(&table.schema, &table.name, &cols)
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let kind_label = if markdown { "Markdown" } else { "TSV" };
        self.push_toast(
            FeedbackLevel::Info,
            "Copied structure",
            format!("Copied {}.{} structure as {kind_label}.", table.schema, table.name),
        );
    }
}
