//! Pure row projection for the schema explorer.

use std::collections::HashSet;

use db_pro_core::application::result_export::qualified_sql_name;
use db_pro_core::domain::connection::DriverType;
use db_pro_protocol::{UiSchemaColumn, UiTableSummary};
use gpui_kit::assets::IconName;

use super::sidebar_objects::ObjectKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ColumnBadge {
    Pk,
    Fk,
    Nullable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SidebarRow {
    /// Shown only when the tables span more than one schema.
    Schema {
        name: String,
        table_count: usize,
    },
    Table {
        id: String,
        index: usize,
    },
    Column {
        table_id: String,
        table_index: usize,
        column_index: usize,
    },
}

pub(super) fn object_icon(kind: ObjectKind) -> IconName {
    match kind {
        ObjectKind::Tables => IconName::Table,
        ObjectKind::Views => IconName::PanelsTopLeft,
        ObjectKind::Functions => IconName::Braces,
        ObjectKind::Triggers => IconName::Zap,
    }
}

pub(super) fn column_badges(column: &UiSchemaColumn, is_fk: bool) -> Vec<ColumnBadge> {
    let mut badges = Vec::new();
    if column.is_primary_key {
        badges.push(ColumnBadge::Pk);
    }
    if is_fk {
        badges.push(ColumnBadge::Fk);
    }
    if column.nullable {
        badges.push(ColumnBadge::Nullable);
    }
    badges
}

pub(super) fn build_rows(tables: &[UiTableSummary], expanded_ids: &HashSet<String>, filter: &str) -> Vec<SidebarRow> {
    let query = filter.trim().to_lowercase();
    let mut rows = Vec::new();
    for (index, table) in tables.iter().enumerate() {
        let id = format!("{}.{}", table.schema, table.name);
        let parent_matches = id.to_lowercase().contains(&query);
        let matching_columns = if parent_matches {
            Vec::new()
        } else {
            table
                .columns
                .iter()
                .enumerate()
                .filter(|(_, column)| column.name.to_lowercase().contains(&query))
                .map(|(column_index, _)| column_index)
                .collect::<Vec<_>>()
        };
        if !parent_matches && matching_columns.is_empty() {
            continue;
        }
        rows.push(SidebarRow::Table { id: id.clone(), index });
        if expanded_ids.contains(&id) || (!query.is_empty() && !parent_matches) {
            let columns: Vec<_> = if query.is_empty() || parent_matches {
                (0..table.columns.len()).collect()
            } else {
                matching_columns
            };
            rows.extend(columns.into_iter().map(|column_index| SidebarRow::Column {
                table_id: id.clone(),
                table_index: index,
                column_index,
            }));
        }
    }
    rows
}

/// Groups table rows under one header per schema, in first-seen order, when the tables span
/// several schemas. A collapsed schema keeps its header; an active filter shows every match.
pub(super) fn group_by_schema(
    rows: Vec<SidebarRow>,
    tables: &[UiTableSummary],
    expanded_schemas: &HashSet<String>,
    filter_active: bool,
) -> Vec<SidebarRow> {
    let mut groups: Vec<(String, Vec<SidebarRow>, usize)> = Vec::new();
    for row in rows {
        let table_index = match &row {
            SidebarRow::Table { index, .. } => *index,
            SidebarRow::Column { table_index, .. } => *table_index,
            SidebarRow::Schema { .. } => continue,
        };
        let schema = &tables[table_index].schema;
        let group = match groups.iter().position(|(name, _, _)| name == schema) {
            Some(position) => position,
            None => {
                groups.push((schema.clone(), Vec::new(), 0));
                groups.len() - 1
            }
        };
        if matches!(row, SidebarRow::Table { .. }) {
            groups[group].2 += 1;
        }
        groups[group].1.push(row);
    }
    let schema_count = tables
        .iter()
        .map(|table| table.schema.as_str())
        .collect::<HashSet<_>>()
        .len();
    if schema_count <= 1 {
        return groups.into_iter().flat_map(|(_, rows, _)| rows).collect();
    }
    let mut grouped = Vec::new();
    for (name, rows, table_count) in groups {
        let open = filter_active || expanded_schemas.contains(&name);
        grouped.push(SidebarRow::Schema { name, table_count });
        if open {
            grouped.extend(rows);
        }
    }
    grouped
}

/// Explorer row a context menu was opened on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidebarMenuTarget {
    Table,
    Column,
    Object,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidebarMenuAction {
    ViewData,
    SelectRows,
    ErDiagram,
    ShowDdl,
    InsertName,
    OpenDefinition,
    CopyName,
    CopyFullName,
    ReloadSchema,
    AskAgent,
    DropTable,
}

impl SidebarMenuAction {
    /// Destructive entries sit last and use the danger style.
    pub(super) fn is_danger(self) -> bool {
        self == Self::DropTable
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidebarMenuEntry {
    Item {
        action: SidebarMenuAction,
        label: &'static str,
        icon: IconName,
    },
    Separator,
}

/// Menu for one explorer row: work actions, then copy, then schema maintenance.
pub(super) fn sidebar_menu_entries(target: SidebarMenuTarget) -> Vec<SidebarMenuEntry> {
    use SidebarMenuAction as A;
    let item = |action, label, icon| SidebarMenuEntry::Item { action, label, icon };
    match target {
        SidebarMenuTarget::Table => vec![
            item(A::ViewData, "View Data", IconName::Eye),
            item(A::SelectRows, "Select Rows", IconName::Play),
            item(A::ErDiagram, "ER Diagram", IconName::Network),
            item(A::ShowDdl, "Show DDL", IconName::FileCode),
            item(A::AskAgent, "Ask Agent", IconName::Sparkles),
            SidebarMenuEntry::Separator,
            item(A::CopyName, "Copy Name", IconName::Copy),
            item(A::CopyFullName, "Copy Full Name", IconName::Copy),
            SidebarMenuEntry::Separator,
            item(A::ReloadSchema, "Reload Schema", IconName::RefreshCw),
            SidebarMenuEntry::Separator,
            item(A::DropTable, "Drop Table…", IconName::Delete),
        ],
        SidebarMenuTarget::Column => vec![
            item(A::InsertName, "Insert Name", IconName::TextCursorInput),
            item(A::CopyName, "Copy Name", IconName::Copy),
        ],
        SidebarMenuTarget::Object => vec![
            item(A::OpenDefinition, "Definition", IconName::FileCode),
            SidebarMenuEntry::Separator,
            item(A::CopyName, "Copy Name", IconName::Copy),
        ],
    }
}

/// `SELECT *` of the first 100 rows, with identifiers quoted and the row limit written the
/// way the driver accepts it.
/// `DROP TABLE` for review in a new tab; it runs only through the editor's destructive-query
/// confirmation and the connection's safety policy.
pub(super) fn drop_table_sql(driver: &str, schema: &str, table: &str) -> String {
    format!("DROP TABLE {};", qualified_sql_name(driver, schema, table))
}

pub(super) fn ask_agent_table_prompt(schema: &str, table: &str) -> String {
    let name = if schema.is_empty() {
        table.to_owned()
    } else {
        format!("{schema}.{table}")
    };
    format!("Explain table {name}: its columns, keys, and how it relates to other tables.")
}

pub(super) fn select_rows_sql(driver: &str, schema: &str, table: &str) -> String {
    let target = qualified_sql_name(driver, schema, table);
    match DriverType::from_name(driver) {
        Some(DriverType::Oracle) => format!("SELECT * FROM {target} FETCH FIRST 100 ROWS ONLY;"),
        Some(DriverType::SqlServer) => format!("SELECT TOP 100 * FROM {target};"),
        _ => format!("SELECT * FROM {target} LIMIT 100;"),
    }
}

#[cfg(test)]
#[path = "tests/sidebar_model_tests.rs"]
mod tests;

/// The explorer row the keyboard cursor sits on, keyed by identity so it survives re-filtering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SidebarCursor {
    Schema(String),
    Table(String),
    Column { table_id: String, column_index: usize },
}

impl SidebarCursor {
    fn of(row: &SidebarRow) -> Self {
        match row {
            SidebarRow::Schema { name, .. } => Self::Schema(name.clone()),
            SidebarRow::Table { id, .. } => Self::Table(id.clone()),
            SidebarRow::Column {
                table_id, column_index, ..
            } => Self::Column {
                table_id: table_id.clone(),
                column_index: *column_index,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidebarKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
}

impl SidebarKey {
    pub(super) fn from_keystroke(key: &str) -> Option<Self> {
        match key {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "enter" => Some(Self::Enter),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SidebarKeyEffect {
    /// Put the cursor on this row; the index is its position in the visible rows.
    Move(SidebarCursor, usize),
    Expand(String),
    Collapse(String),
    ToggleSchema(String),
    Activate(SidebarCursor),
    None,
}

/// Tree navigation: Up/Down walk visible rows, Right expands then enters a table, Left collapses
/// or climbs to the parent table, Enter acts on the row.
pub(super) fn sidebar_key_effect(
    rows: &[SidebarRow],
    expanded: &HashSet<String>,
    cursor: Option<&SidebarCursor>,
    key: SidebarKey,
) -> SidebarKeyEffect {
    let position = cursor.and_then(|cursor| rows.iter().position(|row| SidebarCursor::of(row) == *cursor));
    let move_to = |index: usize| SidebarKeyEffect::Move(SidebarCursor::of(&rows[index]), index);
    let Some(position) = position else {
        return match key {
            SidebarKey::Up | SidebarKey::Down if !rows.is_empty() => move_to(0),
            _ => SidebarKeyEffect::None,
        };
    };
    match (key, &rows[position]) {
        (SidebarKey::Down, _) if position + 1 < rows.len() => move_to(position + 1),
        (SidebarKey::Up, _) if position > 0 => move_to(position - 1),
        (SidebarKey::Right, SidebarRow::Schema { name, .. }) => match rows.get(position + 1) {
            Some(SidebarRow::Table { .. }) => move_to(position + 1),
            _ => SidebarKeyEffect::ToggleSchema(name.clone()),
        },
        (SidebarKey::Left, SidebarRow::Schema { name, .. }) => match rows.get(position + 1) {
            Some(SidebarRow::Table { .. }) => SidebarKeyEffect::ToggleSchema(name.clone()),
            _ => SidebarKeyEffect::None,
        },
        (SidebarKey::Enter, SidebarRow::Schema { name, .. }) => SidebarKeyEffect::ToggleSchema(name.clone()),
        (SidebarKey::Right, SidebarRow::Table { id, .. }) => match rows.get(position + 1) {
            Some(SidebarRow::Column { table_id, .. }) if table_id == id => move_to(position + 1),
            _ if !expanded.contains(id) => SidebarKeyEffect::Expand(id.clone()),
            _ => SidebarKeyEffect::None,
        },
        (SidebarKey::Left, SidebarRow::Table { id, .. }) if expanded.contains(id) => {
            SidebarKeyEffect::Collapse(id.clone())
        }
        (SidebarKey::Left, SidebarRow::Table { .. }) => rows[..position]
            .iter()
            .rposition(|row| matches!(row, SidebarRow::Schema { .. }))
            .map_or(SidebarKeyEffect::None, move_to),
        (SidebarKey::Left, SidebarRow::Column { table_id, .. }) => rows
            .iter()
            .position(|row| matches!(row, SidebarRow::Table { id, .. } if id == table_id))
            .map_or(SidebarKeyEffect::None, move_to),
        (SidebarKey::Enter, row) => SidebarKeyEffect::Activate(SidebarCursor::of(row)),
        _ => SidebarKeyEffect::None,
    }
}
