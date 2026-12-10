//! Context menu builder and action dispatcher for the schema explorer sidebar.

use std::collections::HashSet;

use db_pro_core::application::result_export::qualified_sql_name;
use db_pro_core::application::table_sql_templates::{
    format_table_structure_markdown, format_table_structure_tsv, generate_drop_index_sql,
    generate_table_maintenance_sql, generate_table_sql, TableMaintenanceKind, TableSqlTemplateKind,
    TableStructureColumnRef,
};
use db_pro_protocol::UiTableSummary;
use gpui_kit::component::{
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    Icon,
};
use gpui_kit::{AnyElement, ClipboardItem, Context, IntoElement as _, WeakEntity, Window};

use super::sidebar_model::{
    ask_agent_table_prompt, select_rows_sql, sidebar_menu_entries, SidebarMenuAction, SidebarMenuContext,
    SidebarMenuEntry, SidebarMenuTarget,
};
use super::sidebar_selection::{batch_ask_agent_prompt, batch_table_sql, format_batch_table_names, split_table_id};
use super::{QueryWorkbench, WorkbenchEvent};
use crate::app::notifications::FeedbackLevel;

/// The explorer row a context menu acts on.
#[derive(Clone)]
pub(super) struct SidebarMenuItem {
    pub(super) schema: String,
    pub(super) name: String,
    pub(super) column: Option<String>,
    pub(super) definition: Option<String>,
}

struct MenuBuildTarget<'a> {
    item: &'a SidebarMenuItem,
    workbench: &'a WeakEntity<QueryWorkbench>,
}

/// Attach the explorer context menu for `target`; entries come from `sidebar_menu_entries`.
pub(super) fn with_sidebar_menu(
    row: gpui_kit::Stateful<gpui_kit::Div>,
    target: SidebarMenuTarget,
    item: SidebarMenuItem,
    workbench: WeakEntity<QueryWorkbench>,
) -> AnyElement {
    row.context_menu(move |menu, window, cx| {
        let (driver, readonly, pinned, selected_count) = workbench
            .upgrade()
            .map(|wb| {
                let wb = wb.read(cx);
                let table_id = format!("{}.{}", item.schema, item.name);
                let selected_count = if target == SidebarMenuTarget::Table
                    && wb.sidebar.selection.is_multi()
                    && wb.sidebar.selection.contains(&table_id)
                {
                    wb.sidebar.selection.len()
                } else {
                    1
                };
                (
                    wb.connection.driver.clone(),
                    wb.connection.readonly,
                    wb.is_sidebar_table_pinned(&table_id),
                    selected_count,
                )
            })
            .unwrap_or_else(|| ("postgres".to_owned(), false, false, 1));
        let entries = sidebar_menu_entries(
            target,
            SidebarMenuContext {
                driver: &driver,
                readonly,
                pinned,
                selected_count,
            },
        );
        let ctx = MenuBuildTarget {
            item: &item,
            workbench: &workbench,
        };
        populate_menu(menu, entries, &ctx, (window, cx))
    })
    .into_any_element()
}

fn populate_menu(
    mut menu: PopupMenu,
    entries: Vec<SidebarMenuEntry>,
    target: &MenuBuildTarget<'_>,
    (window, cx): (&mut Window, &mut Context<PopupMenu>),
) -> PopupMenu {
    for entry in entries {
        match entry {
            SidebarMenuEntry::Separator => menu = menu.separator(),
            SidebarMenuEntry::Item { action, label, icon } => {
                let item = target.item.clone();
                let workbench = target.workbench.clone();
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
            SidebarMenuEntry::Submenu { label, icon, items } => {
                let item = target.item.clone();
                let workbench = target.workbench.clone();
                menu = menu.submenu_with_icon(Some(Icon::new(icon)), label, window, cx, move |sub, window, cx| {
                    let nested = MenuBuildTarget {
                        item: &item,
                        workbench: &workbench,
                    };
                    populate_menu(sub, items.clone(), &nested, (window, cx))
                });
            }
        }
    }
    menu
}

impl QueryWorkbench {
    pub(super) fn run_sidebar_menu_action(
        &mut self,
        action: SidebarMenuAction,
        item: &SidebarMenuItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let driver = self.connection.driver.clone();
        if item.column.is_none() && item.definition.is_none() {
            let table_id = format!("{}.{}", item.schema, item.name);
            let targets = self.effective_sidebar_targets(&table_id, cx);
            if targets.len() > 1 && self.run_batch_sidebar_action(action, &targets, window, cx) {
                cx.notify();
                return;
            }
        }
        match action {
            SidebarMenuAction::ViewData => {
                self.open_table_preview(item.schema.clone(), item.name.clone(), window, cx);
            }
            SidebarMenuAction::SelectRows => {
                self.open_sql(&select_rows_sql(&driver, &item.schema, &item.name), window, cx);
            }
            SidebarMenuAction::NewQuery => {
                self.open_sql("", window, cx);
            }
            SidebarMenuAction::PeekStructure => {
                self.open_peek_structure(item.schema.clone(), item.name.clone(), cx);
            }
            SidebarMenuAction::ErDiagram => self.open_schema_diagram(item.schema.clone(), item.name.clone()),
            SidebarMenuAction::ShowDdl => self.load_table_ddl(item.schema.clone(), item.name.clone()),
            SidebarMenuAction::GenerateSelect => {
                self.open_generated_table_sql(item, TableSqlTemplateKind::Select, window, cx);
            }
            SidebarMenuAction::GenerateInsert => {
                self.open_generated_table_sql(item, TableSqlTemplateKind::Insert, window, cx);
            }
            SidebarMenuAction::GenerateUpdate => {
                self.open_generated_table_sql(item, TableSqlTemplateKind::Update, window, cx);
            }
            SidebarMenuAction::GenerateDelete => {
                self.open_generated_table_sql(item, TableSqlTemplateKind::Delete, window, cx);
            }
            SidebarMenuAction::InsertName => {
                if let Some(column) = &item.column {
                    self.insert_sidebar_column(column, window, cx);
                }
            }
            SidebarMenuAction::JumpToTable => {
                let target = format!("{}.{}", item.schema, item.name);
                self.locate_table_by_id(&target, window, cx);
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
            SidebarMenuAction::CopyStructureTsv => {
                self.copy_table_structure(&item.schema, &item.name, false, cx);
            }
            SidebarMenuAction::CopyStructureMarkdown => {
                self.copy_table_structure(&item.schema, &item.name, true, cx);
            }
            SidebarMenuAction::TogglePin => {
                let table_id = format!("{}.{}", item.schema, item.name);
                self.toggle_sidebar_pin(&table_id, cx);
            }
            SidebarMenuAction::MoveToGroup => {
                let table_id = format!("{}.{}", item.schema, item.name);
                self.open_vgroup_dialog(vec![table_id], window, cx);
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
            SidebarMenuAction::MaintVacuum => {
                self.open_maintenance_sql(item, TableMaintenanceKind::Vacuum, window, cx);
            }
            SidebarMenuAction::MaintVacuumAnalyze => {
                self.open_maintenance_sql(item, TableMaintenanceKind::VacuumAnalyze, window, cx);
            }
            SidebarMenuAction::MaintVacuumFull => {
                self.open_maintenance_sql(item, TableMaintenanceKind::VacuumFull, window, cx);
            }
            SidebarMenuAction::MaintAnalyze => {
                self.open_maintenance_sql(item, TableMaintenanceKind::Analyze, window, cx);
            }
            SidebarMenuAction::MaintCheck => {
                self.open_maintenance_sql(item, TableMaintenanceKind::Check, window, cx);
            }
            SidebarMenuAction::MaintOptimize => {
                self.open_maintenance_sql(item, TableMaintenanceKind::Optimize, window, cx);
            }
            SidebarMenuAction::MaintAutoIncrement => {
                self.open_maintenance_sql(item, TableMaintenanceKind::SetAutoIncrement, window, cx);
            }
            SidebarMenuAction::RenameTable => {
                self.open_generated_table_sql(item, TableSqlTemplateKind::Rename, window, cx);
            }
            SidebarMenuAction::EmptyTable => {
                self.open_generated_table_sql(item, TableSqlTemplateKind::Empty, window, cx);
            }
            SidebarMenuAction::TruncateTable => {
                self.open_generated_table_sql(item, TableSqlTemplateKind::Truncate, window, cx);
            }
            SidebarMenuAction::DropTable => {
                self.open_generated_table_sql(item, TableSqlTemplateKind::Drop, window, cx);
            }
            SidebarMenuAction::DropIndex => {
                if let Some(index_name) = &item.column {
                    let sql = generate_drop_index_sql(&driver, &item.schema, &item.name, index_name);
                    self.open_sql(&sql, window, cx);
                }
            }
        }
        cx.notify();
    }

    fn effective_sidebar_targets(&self, fallback_id: &str, cx: &Context<Self>) -> Vec<(String, String)> {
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
        targets: &[(String, String)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let driver = self.connection.driver.clone();
        match action {
            SidebarMenuAction::CopyName => {
                let text = format_batch_table_names(&driver, targets, false);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.push_toast(
                    FeedbackLevel::Info,
                    "Copied names",
                    format!("Copied {} table names.", targets.len()),
                );
                true
            }
            SidebarMenuAction::CopyFullName => {
                let text = format_batch_table_names(&driver, targets, true);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.push_toast(
                    FeedbackLevel::Info,
                    "Copied qualified names",
                    format!("Copied {} qualified table names.", targets.len()),
                );
                true
            }
            SidebarMenuAction::TogglePin => {
                for (schema, name) in targets {
                    let id = format!("{schema}.{name}");
                    if !self.is_sidebar_table_pinned(&id) {
                        self.toggle_sidebar_pin(&id, cx);
                    }
                }
                true
            }
            SidebarMenuAction::MoveToGroup => {
                let ids: Vec<String> = targets.iter().map(|(s, n)| format!("{s}.{n}")).collect();
                self.open_vgroup_dialog(ids, window, cx);
                true
            }
            SidebarMenuAction::AskAgent => {
                cx.emit(WorkbenchEvent::AskAgent(batch_ask_agent_prompt(targets)));
                true
            }
            SidebarMenuAction::EmptyTable => {
                self.open_batch_table_sql(targets, TableSqlTemplateKind::Empty, window, cx);
                true
            }
            SidebarMenuAction::TruncateTable => {
                self.open_batch_table_sql(targets, TableSqlTemplateKind::Truncate, window, cx);
                true
            }
            SidebarMenuAction::DropTable => {
                self.open_batch_table_sql(targets, TableSqlTemplateKind::Drop, window, cx);
                true
            }
            _ => false,
        }
    }

    fn open_maintenance_sql(
        &mut self,
        item: &SidebarMenuItem,
        kind: TableMaintenanceKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let driver = self.connection.driver.clone();
        match generate_table_maintenance_sql(&driver, &item.schema, &item.name, kind) {
            Ok(sql) => self.open_sql(&sql, window, cx),
            Err(reason) => self.push_toast(FeedbackLevel::Warning, "Unsupported operation", reason),
        }
    }

    pub(super) fn open_batch_table_sql(
        &mut self,
        targets: &[(String, String)],
        kind: TableSqlTemplateKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let driver = self.connection.driver.clone();
        match batch_table_sql(&driver, targets, kind) {
            Ok(sql) => self.open_sql(&sql, window, cx),
            Err(reason) => self.push_toast(FeedbackLevel::Warning, "Unsupported operation", reason),
        }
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

    fn open_generated_table_sql(
        &mut self,
        item: &SidebarMenuItem,
        kind: TableSqlTemplateKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let driver = self.connection.driver.clone();
        let table = self.find_schema_table(&item.schema, &item.name);
        let col_names: Vec<String> = table
            .as_ref()
            .map(|t| t.columns.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default();
        let pk_names: Vec<String> = table
            .as_ref()
            .map(|t| {
                t.columns
                    .iter()
                    .filter(|c| c.is_primary_key)
                    .map(|c| c.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        let col_refs: Vec<&str> = col_names.iter().map(String::as_str).collect();
        let pk_refs: Vec<&str> = pk_names.iter().map(String::as_str).collect();
        match generate_table_sql(&driver, &item.schema, &item.name, &col_refs, &pk_refs, kind) {
            Ok(sql) => self.open_sql(&sql, window, cx),
            Err(reason) => {
                self.push_toast(FeedbackLevel::Warning, "Unsupported operation", reason);
            }
        }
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
