//! Pure row projection for the schema explorer.

use std::borrow::Cow;
use std::collections::HashSet;

use db_pro_core::application::result_export::qualified_sql_name;
use db_pro_core::application::table_sql_templates::table_mutation_capabilities;
use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::history::SidebarTableNameFilter;
use db_pro_protocol::{UiSchemaColumn, UiSchemaIndex, UiTableSummary, UiTriggerSummary};
use gpui_kit::assets::IconName;

#[cfg(test)]
use super::sidebar_filter::SidebarSearchMode;
use super::sidebar_filter::{passes_persistent_table_filter, SidebarQueryMatcher};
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
    Index {
        table_id: String,
        table_index: usize,
        index_pos: usize,
    },
    ForeignKey {
        table_id: String,
        table_index: usize,
        fk_index: usize,
    },
    Trigger {
        table_id: String,
        table_index: usize,
        trigger_index: usize,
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

pub(super) struct SidebarRowQuery<'a> {
    pub(super) tables: &'a [UiTableSummary],
    pub(super) indexes: &'a [UiSchemaIndex],
    pub(super) triggers: &'a [UiTriggerSummary],
    pub(super) expanded_ids: &'a HashSet<String>,
    pub(super) matcher: &'a SidebarQueryMatcher,
    pub(super) persistent: &'a SidebarTableNameFilter,
}

#[cfg(test)]
pub(super) fn build_rows(tables: &[UiTableSummary], expanded_ids: &HashSet<String>, filter: &str) -> Vec<SidebarRow> {
    let matcher = SidebarQueryMatcher::compile(filter, SidebarSearchMode::Contains);
    let persistent = SidebarTableNameFilter::default();
    build_rows_filtered(&SidebarRowQuery {
        tables,
        indexes: &[],
        triggers: &[],
        expanded_ids,
        matcher: &matcher,
        persistent: &persistent,
    })
}

pub(super) fn build_rows_filtered(q: &SidebarRowQuery<'_>) -> Vec<SidebarRow> {
    let mut rows = Vec::new();
    let filtering = !q.matcher.is_empty();
    for (index, table) in q.tables.iter().enumerate() {
        if !passes_persistent_table_filter(q.persistent, &table.schema, &table.name) {
            continue;
        }
        let id = format!("{}.{}", table.schema, table.name);
        let parent_matches = q.matcher.matches_table(&table.schema, &table.name);
        let matching_columns = if parent_matches {
            Vec::new()
        } else {
            table
                .columns
                .iter()
                .enumerate()
                .filter(|(_, column)| q.matcher.matches_column(&column.name))
                .map(|(column_index, _)| column_index)
                .collect::<Vec<_>>()
        };
        if !parent_matches && matching_columns.is_empty() {
            continue;
        }
        rows.push(SidebarRow::Table { id: id.clone(), index });
        let is_expanded = q.expanded_ids.contains(&id);
        if is_expanded || (filtering && !parent_matches) {
            let columns: Vec<_> = if !filtering || parent_matches {
                (0..table.columns.len()).collect()
            } else {
                matching_columns
            };
            rows.extend(columns.into_iter().map(|column_index| SidebarRow::Column {
                table_id: id.clone(),
                table_index: index,
                column_index,
            }));
            if is_expanded {
                append_table_relation_rows(&mut rows, &id, index, table, q.indexes, q.triggers);
            }
        }
    }
    rows
}

fn append_table_relation_rows(
    rows: &mut Vec<SidebarRow>,
    table_id: &str,
    table_index: usize,
    table: &UiTableSummary,
    indexes: &[UiSchemaIndex],
    triggers: &[UiTriggerSummary],
) {
    rows.extend(
        indexes
            .iter()
            .enumerate()
            .filter(|(_, idx)| idx.schema == table.schema && idx.table_name == table.name)
            .map(|(index_pos, _)| SidebarRow::Index {
                table_id: table_id.to_owned(),
                table_index,
                index_pos,
            }),
    );
    rows.extend((0..table.foreign_keys.len()).map(|fk_index| SidebarRow::ForeignKey {
        table_id: table_id.to_owned(),
        table_index,
        fk_index,
    }));
    rows.extend(
        triggers
            .iter()
            .enumerate()
            .filter(|(_, tr)| tr.schema == table.schema && tr.table_name == table.name)
            .map(|(trigger_index, _)| SidebarRow::Trigger {
                table_id: table_id.to_owned(),
                table_index,
                trigger_index,
            }),
    );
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
            SidebarRow::Column { table_index, .. }
            | SidebarRow::Index { table_index, .. }
            | SidebarRow::ForeignKey { table_index, .. }
            | SidebarRow::Trigger { table_index, .. } => *table_index,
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
    Index,
    ForeignKey,
    Object,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidebarMenuAction {
    ViewData,
    SelectRows,
    NewQuery,
    PeekStructure,
    ErDiagram,
    ShowDdl,
    GenerateSelect,
    GenerateInsert,
    GenerateUpdate,
    GenerateDelete,
    InsertName,
    JumpToTable,
    OpenDefinition,
    CopyName,
    CopyFullName,
    CopyStructureTsv,
    CopyStructureMarkdown,
    TogglePin,
    MoveToGroup,
    ReloadSchema,
    AskAgent,
    MaintVacuum,
    MaintVacuumAnalyze,
    MaintVacuumFull,
    MaintAnalyze,
    MaintCheck,
    MaintOptimize,
    MaintAutoIncrement,
    RenameTable,
    EmptyTable,
    TruncateTable,
    DropTable,
    DropIndex,
}

impl SidebarMenuAction {
    /// Destructive entries sit last and use the danger style.
    pub(super) fn is_danger(self) -> bool {
        matches!(
            self,
            Self::EmptyTable | Self::TruncateTable | Self::DropTable | Self::DropIndex
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SidebarMenuContext<'a> {
    pub(super) driver: &'a str,
    pub(super) readonly: bool,
    pub(super) pinned: bool,
    pub(super) selected_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SidebarMenuEntry {
    Item {
        action: SidebarMenuAction,
        label: Cow<'static, str>,
        icon: IconName,
    },
    Submenu {
        label: &'static str,
        icon: IconName,
        items: Vec<SidebarMenuEntry>,
    },
    Separator,
}

fn static_item(action: SidebarMenuAction, label: &'static str, icon: IconName) -> SidebarMenuEntry {
    SidebarMenuEntry::Item {
        action,
        label: Cow::Borrowed(label),
        icon,
    }
}

fn batch_item(action: SidebarMenuAction, label: String, icon: IconName) -> SidebarMenuEntry {
    SidebarMenuEntry::Item {
        action,
        label: Cow::Owned(label),
        icon,
    }
}

/// Menu for one explorer row: primary work actions, submenus for SQL/Copy, organize/tools,
/// then capability-gated danger actions (omitted for read-only connections).
pub(super) fn sidebar_menu_entries(target: SidebarMenuTarget, ctx: SidebarMenuContext<'_>) -> Vec<SidebarMenuEntry> {
    use SidebarMenuAction as A;
    match target {
        SidebarMenuTarget::Table if ctx.selected_count > 1 => batch_table_menu_entries(ctx),
        SidebarMenuTarget::Table => single_table_menu_entries(ctx),
        SidebarMenuTarget::Column => vec![
            static_item(A::InsertName, "Insert Name", IconName::TextCursorInput),
            static_item(A::CopyName, "Copy Name", IconName::Copy),
        ],
        SidebarMenuTarget::Index => {
            let mut entries = vec![static_item(A::CopyName, "Copy Name", IconName::Copy)];
            if !ctx.readonly {
                entries.push(SidebarMenuEntry::Separator);
                entries.push(static_item(A::DropIndex, "Drop Index…", IconName::Delete));
            }
            entries
        }
        SidebarMenuTarget::ForeignKey => vec![
            static_item(A::JumpToTable, "Jump to Table", IconName::Compass),
            SidebarMenuEntry::Separator,
            static_item(A::CopyName, "Copy Name", IconName::Copy),
        ],
        SidebarMenuTarget::Object => vec![
            static_item(A::OpenDefinition, "Definition", IconName::FileCode),
            SidebarMenuEntry::Separator,
            static_item(A::CopyName, "Copy Name", IconName::Copy),
        ],
    }
}

fn single_table_menu_entries(ctx: SidebarMenuContext<'_>) -> Vec<SidebarMenuEntry> {
    use SidebarMenuAction as A;
    let mut entries = vec![
        static_item(A::ViewData, "View Data", IconName::Eye),
        static_item(A::SelectRows, "Select Rows", IconName::Play),
        static_item(A::NewQuery, "New Query", IconName::Plus),
        static_item(A::PeekStructure, "Peek Structure", IconName::Columns3),
        static_item(A::ShowDdl, "Show DDL", IconName::FileCode),
        static_item(A::ErDiagram, "ER Diagram", IconName::Network),
        SidebarMenuEntry::Separator,
        SidebarMenuEntry::Submenu {
            label: "Generate SQL",
            icon: IconName::Code,
            items: vec![
                static_item(A::GenerateSelect, "SELECT …", IconName::Code),
                static_item(A::GenerateInsert, "INSERT …", IconName::Code),
                static_item(A::GenerateUpdate, "UPDATE …", IconName::Code),
                static_item(A::GenerateDelete, "DELETE …", IconName::Code),
            ],
        },
        SidebarMenuEntry::Submenu {
            label: "Copy",
            icon: IconName::Copy,
            items: vec![
                static_item(A::CopyName, "Copy Name", IconName::Copy),
                static_item(A::CopyFullName, "Copy Qualified Name", IconName::Copy),
                SidebarMenuEntry::Separator,
                static_item(A::CopyStructureTsv, "Copy Structure (TSV)", IconName::Copy),
                static_item(A::CopyStructureMarkdown, "Copy Structure (Markdown)", IconName::Copy),
            ],
        },
        SidebarMenuEntry::Separator,
        static_item(
            A::TogglePin,
            if ctx.pinned { "Unpin Table" } else { "Pin Table" },
            IconName::Pin,
        ),
        static_item(A::MoveToGroup, "Move to Group…", IconName::Folder),
        static_item(A::AskAgent, "Ask Agent", IconName::Sparkles),
        static_item(A::ReloadSchema, "Reload Schema", IconName::RefreshCw),
    ];
    if !ctx.readonly {
        let caps = table_mutation_capabilities(ctx.driver);
        if let Some(maint) = maintenance_submenu(ctx.driver, caps) {
            entries.push(SidebarMenuEntry::Separator);
            entries.push(maint);
        }
        entries.push(SidebarMenuEntry::Separator);
        entries.push(static_item(A::RenameTable, "Rename Table…", IconName::FileCode));
        entries.push(static_item(A::EmptyTable, "Empty Table…", IconName::Delete));
        if caps.truncate {
            entries.push(static_item(A::TruncateTable, "Truncate Table…", IconName::Delete));
        }
        entries.push(static_item(A::DropTable, "Drop Table…", IconName::Delete));
    }
    entries
}

fn maintenance_submenu(
    driver: &str,
    caps: db_pro_core::application::table_sql_templates::TableMutationCapabilities,
) -> Option<SidebarMenuEntry> {
    use SidebarMenuAction as A;
    let mut items = Vec::new();
    let is_pg = DriverType::from_name(driver) == Some(DriverType::Postgres);
    if caps.vacuum {
        items.push(static_item(A::MaintVacuum, "VACUUM…", IconName::Sparkles));
        if is_pg {
            items.push(static_item(
                A::MaintVacuumAnalyze,
                "VACUUM ANALYZE…",
                IconName::Sparkles,
            ));
            items.push(static_item(A::MaintVacuumFull, "VACUUM FULL…", IconName::Sparkles));
        }
    }
    if caps.analyze {
        items.push(static_item(A::MaintAnalyze, "ANALYZE…", IconName::Sparkles));
    }
    if caps.optimize {
        items.push(static_item(A::MaintCheck, "CHECK TABLE…", IconName::Sparkles));
        items.push(static_item(A::MaintOptimize, "OPTIMIZE TABLE…", IconName::Sparkles));
    }
    if caps.auto_increment {
        items.push(static_item(
            A::MaintAutoIncrement,
            "Set AUTO_INCREMENT…",
            IconName::FileCode,
        ));
    }
    (!items.is_empty()).then_some(SidebarMenuEntry::Submenu {
        label: "Maintenance",
        icon: IconName::Settings,
        items,
    })
}

fn batch_table_menu_entries(ctx: SidebarMenuContext<'_>) -> Vec<SidebarMenuEntry> {
    use SidebarMenuAction as A;
    let n = ctx.selected_count;
    let mut entries = vec![
        batch_item(A::CopyName, format!("Copy Names ({n})"), IconName::Copy),
        batch_item(A::CopyFullName, format!("Copy Qualified ({n})"), IconName::Copy),
        SidebarMenuEntry::Separator,
        batch_item(A::TogglePin, format!("Pin Selected ({n})"), IconName::Pin),
        batch_item(A::MoveToGroup, format!("Move to Group ({n})…"), IconName::Folder),
        batch_item(A::AskAgent, format!("Ask Agent ({n})"), IconName::Sparkles),
    ];
    if !ctx.readonly {
        let caps = table_mutation_capabilities(ctx.driver);
        entries.push(SidebarMenuEntry::Separator);
        entries.push(batch_item(
            A::EmptyTable,
            format!("Empty Tables ({n})…"),
            IconName::Delete,
        ));
        if caps.truncate {
            entries.push(batch_item(
                A::TruncateTable,
                format!("Truncate Tables ({n})…"),
                IconName::Delete,
            ));
        }
        entries.push(batch_item(
            A::DropTable,
            format!("Drop Tables ({n})…"),
            IconName::Delete,
        ));
    }
    entries
}

/// Toggles `table_id` (`schema.table`) in `pins`. Returns `true` if now pinned.
pub(super) fn toggle_pinned_table(pins: &mut Vec<String>, table_id: &str) -> bool {
    if let Some(pos) = pins.iter().position(|id| id == table_id) {
        pins.remove(pos);
        false
    } else {
        pins.push(table_id.to_owned());
        true
    }
}

/// Resolves a table id (`schema.table`) referenced at `cursor_offset` in `sql`, falling back
/// to the first known table name mentioned in `sql`.
pub(super) fn locate_table_in_sql(sql: &str, cursor_offset: usize, tables: &[UiTableSummary]) -> Option<String> {
    if tables.is_empty() || sql.trim().is_empty() {
        return None;
    }
    let clamped = cursor_offset.min(sql.len());
    let mut start = clamped;
    while start > 0 {
        let prev = sql[..start].chars().next_back()?;
        if is_ident_or_dot(prev) {
            start -= prev.len_utf8();
        } else {
            break;
        }
    }
    let mut end = clamped;
    while end < sql.len() {
        let next = sql[end..].chars().next()?;
        if is_ident_or_dot(next) {
            end += next.len_utf8();
        } else {
            break;
        }
    }
    let token = trim_identifier_quotes(&sql[start..end]);
    if let Some(id) = match_table_token(token, tables) {
        return Some(id);
    }
    for raw in sql.split(|ch: char| !is_ident_or_dot(ch)) {
        let candidate = trim_identifier_quotes(raw);
        if let Some(id) = match_table_token(candidate, tables) {
            return Some(id);
        }
    }
    None
}

fn is_ident_or_dot(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '.' | '"' | '`' | '[' | ']')
}

fn trim_identifier_quotes(raw: &str) -> &str {
    raw.trim_matches(|ch: char| matches!(ch, '"' | '`' | '[' | ']' | '.'))
}

fn match_table_token(token: &str, tables: &[UiTableSummary]) -> Option<String> {
    if token.is_empty() {
        return None;
    }
    let lower = token.to_ascii_lowercase();
    if let Some((schema, name)) = lower.split_once('.') {
        let schema = trim_identifier_quotes(schema);
        let name = trim_identifier_quotes(name);
        return tables
            .iter()
            .find(|t| t.schema.eq_ignore_ascii_case(schema) && t.name.eq_ignore_ascii_case(name))
            .map(|t| format!("{}.{}", t.schema, t.name));
    }
    tables
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(&lower))
        .map(|t| format!("{}.{}", t.schema, t.name))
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
    Index { table_id: String, index_pos: usize },
    ForeignKey { table_id: String, fk_index: usize },
    Trigger { table_id: String, trigger_index: usize },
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
            SidebarRow::Index {
                table_id, index_pos, ..
            } => Self::Index {
                table_id: table_id.clone(),
                index_pos: *index_pos,
            },
            SidebarRow::ForeignKey { table_id, fk_index, .. } => Self::ForeignKey {
                table_id: table_id.clone(),
                fk_index: *fk_index,
            },
            SidebarRow::Trigger {
                table_id,
                trigger_index,
                ..
            } => Self::Trigger {
                table_id: table_id.clone(),
                trigger_index: *trigger_index,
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
            Some(
                SidebarRow::Column { table_id, .. }
                | SidebarRow::Index { table_id, .. }
                | SidebarRow::ForeignKey { table_id, .. }
                | SidebarRow::Trigger { table_id, .. },
            ) if table_id == id => move_to(position + 1),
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
        (
            SidebarKey::Left,
            SidebarRow::Column { table_id, .. }
            | SidebarRow::Index { table_id, .. }
            | SidebarRow::ForeignKey { table_id, .. }
            | SidebarRow::Trigger { table_id, .. },
        ) => rows
            .iter()
            .position(|row| matches!(row, SidebarRow::Table { id, .. } if id == table_id))
            .map_or(SidebarKeyEffect::None, move_to),
        (SidebarKey::Enter, row) => SidebarKeyEffect::Activate(SidebarCursor::of(row)),
        _ => SidebarKeyEffect::None,
    }
}
