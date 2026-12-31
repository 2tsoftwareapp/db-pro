//! Pure row projection for the schema explorer: schema → object group → object → table members.

use std::collections::{HashMap, HashSet};

use db_pro_core::domain::history::SidebarTableNameFilter;
use db_pro_protocol::{UiSchemaColumn, UiSchemaSummary, UiTableSummary};
use gpui_kit::{assets::IconName, Modifiers};

use super::sidebar_filter::{passes_persistent_table_filter, SidebarQueryMatcher};
use super::sidebar_objects::ObjectKind;

pub(super) fn is_open_preview_click(click_count: usize, modifiers: Modifiers) -> bool {
    click_count >= 2 || modifiers.alt
}

pub(super) fn table_id(schema: &str, table: &str) -> String {
    format!("{schema}.{table}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ColumnBadge {
    Pk,
    Fk,
    Nullable,
}

/// Collapsible lists below the columns of an expanded table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum TableSectionKind {
    Indexes,
    ForeignKeys,
    Triggers,
}

impl TableSectionKind {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Indexes => "Indexes",
            Self::ForeignKeys => "Foreign Keys",
            Self::Triggers => "Triggers",
        }
    }

    pub(super) fn key_for(self, table_id: &str) -> String {
        let suffix = match self {
            Self::Indexes => "indexes",
            Self::ForeignKeys => "fkeys",
            Self::Triggers => "triggers",
        };
        format!("{table_id}::{suffix}")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SidebarRow {
    Schema {
        name: String,
    },
    ObjectGroup {
        schema: String,
        kind: ObjectKind,
        count: usize,
    },
    /// Item of every group except `Tables`; `index` points into the summary list of that kind.
    ObjectItem {
        kind: ObjectKind,
        index: usize,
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
    TableSection {
        table_id: String,
        section: TableSectionKind,
        count: usize,
    },
    Index {
        table_id: String,
        index_pos: usize,
    },
    ForeignKey {
        table_id: String,
        table_index: usize,
        fk_index: usize,
    },
    Trigger {
        table_id: String,
        trigger_index: usize,
    },
}

impl SidebarRow {
    /// Nesting level; the parent of a row is the closest row above it with a smaller depth.
    pub(super) fn depth(&self) -> usize {
        match self {
            Self::Schema { .. } => 0,
            Self::ObjectGroup { .. } => 1,
            Self::ObjectItem { .. } | Self::Table { .. } => 2,
            Self::Column { .. } | Self::TableSection { .. } => 3,
            Self::Index { .. } | Self::ForeignKey { .. } | Self::Trigger { .. } => 4,
        }
    }
}

/// Whether the row at `index` currently shows children below it.
pub(super) fn is_open_row(rows: &[SidebarRow], index: usize) -> bool {
    rows.get(index + 1)
        .is_some_and(|next| next.depth() > rows[index].depth())
}

pub(super) fn object_icon(kind: ObjectKind) -> IconName {
    match kind {
        ObjectKind::Tables => IconName::Table,
        ObjectKind::Views => IconName::Eye,
        ObjectKind::Functions => IconName::SquareFunction,
        ObjectKind::Triggers => IconName::Zap,
        ObjectKind::Sequences => IconName::ListOrdered,
        ObjectKind::Indexes => IconName::TextSearch,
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

/// Row count as shown next to a table: `940`, `48.2k`, `194k`, `2.4m`.
pub(super) fn compact_count(count: u64) -> String {
    const UNITS: [(u64, &str); 3] = [(1_000_000_000, "b"), (1_000_000, "m"), (1_000, "k")];
    let Some((unit, suffix)) = UNITS.into_iter().find(|(unit, _)| count >= *unit) else {
        return count.to_string();
    };
    let whole = count / unit;
    let tenth = (count % unit) * 10 / unit;
    if whole >= 100 || tenth == 0 {
        format!("{whole}{suffix}")
    } else {
        format!("{whole}.{tenth}{suffix}")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SidebarSortOrder {
    #[default]
    Default,
    Asc,
    Desc,
}

impl SidebarSortOrder {
    fn apply<'a>(self, indices: &mut [usize], name_of: impl Fn(usize) -> &'a str) {
        match self {
            Self::Default => {}
            Self::Asc => indices.sort_by_cached_key(|index| name_of(*index).to_ascii_lowercase()),
            Self::Desc => {
                indices.sort_by_cached_key(|index| std::cmp::Reverse(name_of(*index).to_ascii_lowercase()));
            }
        }
    }
}

/// Everything that decides which explorer rows are visible.
pub(super) struct ExplorerTreeQuery<'a> {
    pub(super) summary: &'a UiSchemaSummary,
    pub(super) open_schemas: &'a HashSet<String>,
    /// Groups the user flipped away from [`ObjectKind::open_by_default`].
    pub(super) toggled_groups: &'a HashSet<(String, ObjectKind)>,
    pub(super) expanded_tables: &'a HashSet<String>,
    pub(super) collapsed_column_matches: &'a HashSet<String>,
    /// `Indexes`, `Foreign Keys` and `Triggers` lists the user opened, by section key.
    pub(super) expanded_sections: &'a HashSet<String>,
    /// Empty shows every kind.
    pub(super) visible_kinds: &'a HashSet<ObjectKind>,
    pub(super) sort_order: SidebarSortOrder,
    pub(super) matcher: &'a SidebarQueryMatcher,
    pub(super) persistent: &'a SidebarTableNameFilter,
    pub(super) active_schema: Option<&'a str>,
    /// Tables already shown in a virtual group.
    pub(super) hidden_table_ids: &'a HashSet<String>,
}

impl ExplorerTreeQuery<'_> {
    fn filtering(&self) -> bool {
        !self.matcher.is_empty()
    }

    fn allows_kind(&self, kind: ObjectKind) -> bool {
        self.visible_kinds.is_empty() || self.visible_kinds.contains(&kind)
    }

    fn group_open(&self, schema: &str, kind: ObjectKind) -> bool {
        self.filtering() || is_group_open(self.toggled_groups, schema, kind)
    }
}

pub(super) fn is_group_open(toggled: &HashSet<(String, ObjectKind)>, schema: &str, kind: ObjectKind) -> bool {
    toggled.contains(&(schema.to_owned(), kind)) != kind.open_by_default()
}

/// Object positions of one schema, by kind.
#[derive(Default)]
struct SchemaObjects {
    by_kind: HashMap<ObjectKind, Vec<usize>>,
}

/// Table members that live in schema-wide lists, by `(schema, table)`.
struct TableMembers<'a> {
    indexes: HashMap<(&'a str, &'a str), Vec<usize>>,
    triggers: HashMap<(&'a str, &'a str), Vec<usize>>,
}

impl<'a> TableMembers<'a> {
    fn collect(summary: &'a UiSchemaSummary) -> Self {
        Self {
            indexes: positions_by_table(
                summary
                    .indexes
                    .iter()
                    .map(|index| (index.schema.as_str(), index.table_name.as_str())),
            ),
            triggers: positions_by_table(
                summary
                    .triggers
                    .iter()
                    .map(|trigger| (trigger.schema.as_str(), trigger.table_name.as_str())),
            ),
        }
    }
}

fn positions_by_table<'a>(keys: impl Iterator<Item = (&'a str, &'a str)>) -> HashMap<(&'a str, &'a str), Vec<usize>> {
    let mut positions: HashMap<_, Vec<usize>> = HashMap::new();
    for (position, key) in keys.enumerate() {
        positions.entry(key).or_default().push(position);
    }
    positions
}

pub(super) fn build_explorer_rows(q: &ExplorerTreeQuery<'_>) -> Vec<SidebarRow> {
    let (order, mut objects) = visible_objects_by_schema(q);
    let members = (!q.expanded_tables.is_empty()).then(|| TableMembers::collect(q.summary));
    let mut rows = Vec::new();
    for schema in order {
        let schema_objects = objects.remove(schema).unwrap_or_default();
        if q.filtering() && schema_objects.by_kind.is_empty() {
            continue;
        }
        rows.push(SidebarRow::Schema {
            name: schema.to_owned(),
        });
        if q.filtering() || q.open_schemas.contains(schema) {
            append_schema_groups(&mut rows, schema, schema_objects, members.as_ref(), q);
        }
    }
    rows
}

/// Schemas in display order, and the objects of each that pass every filter.
fn visible_objects_by_schema<'a>(q: &ExplorerTreeQuery<'a>) -> (Vec<&'a str>, HashMap<&'a str, SchemaObjects>) {
    let mut order: Vec<&'a str> = Vec::new();
    let mut objects: HashMap<&'a str, SchemaObjects> = HashMap::new();
    let in_scope = |schema: &str| q.active_schema.is_none_or(|active| active == schema);
    for schema in &q.summary.schemas {
        if in_scope(schema) && !objects.contains_key(schema.as_str()) {
            order.push(schema);
            objects.insert(schema, SchemaObjects::default());
        }
    }
    for kind in ObjectKind::ALL {
        for index in 0..kind.len(q.summary) {
            let Some(object) = kind.object_ref(q.summary, index) else {
                continue;
            };
            if !in_scope(object.schema) {
                continue;
            }
            let entry = objects.entry(object.schema).or_insert_with(|| {
                order.push(object.schema);
                SchemaObjects::default()
            });
            if q.allows_kind(kind) && object_passes_filters(kind, index, q) {
                entry.by_kind.entry(kind).or_default().push(index);
            }
        }
    }
    (order, objects)
}

fn object_passes_filters(kind: ObjectKind, index: usize, q: &ExplorerTreeQuery<'_>) -> bool {
    let Some(object) = kind.object_ref(q.summary, index) else {
        return false;
    };
    if object
        .table
        .is_some_and(|table| !passes_persistent_table_filter(q.persistent, object.schema, table))
    {
        return false;
    }
    if q.matcher.matches_table(object.schema, object.name) {
        return kind != ObjectKind::Tables
            || q.filtering()
            || q.hidden_table_ids.is_empty()
            || !q.hidden_table_ids.contains(&table_id(object.schema, object.name));
    }
    kind == ObjectKind::Tables
        && q.summary.table_details[index]
            .columns
            .iter()
            .any(|column| q.matcher.matches_column(&column.name))
}

fn append_schema_groups(
    rows: &mut Vec<SidebarRow>,
    schema: &str,
    mut objects: SchemaObjects,
    members: Option<&TableMembers<'_>>,
    q: &ExplorerTreeQuery<'_>,
) {
    for kind in ObjectKind::ALL {
        let mut indices = objects.by_kind.remove(&kind).unwrap_or_default();
        // An empty schema still shows `Tables 0`, so it never looks like it failed to load.
        let keep_empty = kind == ObjectKind::Tables && !q.filtering() && q.allows_kind(kind);
        if indices.is_empty() && !keep_empty {
            continue;
        }
        rows.push(SidebarRow::ObjectGroup {
            schema: schema.to_owned(),
            kind,
            count: indices.len(),
        });
        if !q.group_open(schema, kind) {
            continue;
        }
        q.sort_order.apply(&mut indices, |index| {
            kind.object_ref(q.summary, index).map_or("", |object| object.name)
        });
        if kind == ObjectKind::Tables {
            for index in indices {
                append_table_rows(rows, index, members, q);
            }
        } else {
            rows.extend(indices.into_iter().map(|index| SidebarRow::ObjectItem { kind, index }));
        }
    }
}

fn append_table_rows(
    rows: &mut Vec<SidebarRow>,
    table_index: usize,
    members: Option<&TableMembers<'_>>,
    q: &ExplorerTreeQuery<'_>,
) {
    let table = &q.summary.table_details[table_index];
    let id = table_id(&table.schema, &table.name);
    rows.push(SidebarRow::Table {
        id: id.clone(),
        index: table_index,
    });
    let table_matches = q.matcher.matches_table(&table.schema, &table.name);
    let expanded = q.expanded_tables.contains(&id);
    if (table_matches && !expanded) || (!table_matches && q.collapsed_column_matches.contains(&id)) {
        return;
    }
    rows.extend(
        table
            .columns
            .iter()
            .enumerate()
            .filter(|(_, column)| table_matches || q.matcher.matches_column(&column.name))
            .map(|(column_index, _)| SidebarRow::Column {
                table_id: id.clone(),
                table_index,
                column_index,
            }),
    );
    if let Some(members) = members.filter(|_| table_matches) {
        append_table_sections(rows, &id, table_index, members, q);
    }
}

fn append_table_sections(
    rows: &mut Vec<SidebarRow>,
    table_id: &str,
    table_index: usize,
    members: &TableMembers<'_>,
    q: &ExplorerTreeQuery<'_>,
) {
    let table = &q.summary.table_details[table_index];
    let key = (table.schema.as_str(), table.name.as_str());
    let table_id = table_id.to_owned();
    let mut push_section = |section: TableSectionKind, items: Vec<SidebarRow>| {
        if items.is_empty() {
            return;
        }
        rows.push(SidebarRow::TableSection {
            table_id: table_id.clone(),
            section,
            count: items.len(),
        });
        if q.expanded_sections.contains(&section.key_for(&table_id)) {
            rows.extend(items);
        }
    };
    let positions = |by_table: &HashMap<(&str, &str), Vec<usize>>| by_table.get(&key).cloned().unwrap_or_default();
    push_section(
        TableSectionKind::Indexes,
        positions(&members.indexes)
            .into_iter()
            .map(|index_pos| SidebarRow::Index {
                table_id: table_id.clone(),
                index_pos,
            })
            .collect(),
    );
    push_section(
        TableSectionKind::ForeignKeys,
        (0..table.foreign_keys.len())
            .map(|fk_index| SidebarRow::ForeignKey {
                table_id: table_id.clone(),
                table_index,
                fk_index,
            })
            .collect(),
    );
    push_section(
        TableSectionKind::Triggers,
        positions(&members.triggers)
            .into_iter()
            .map(|trigger_index| SidebarRow::Trigger {
                table_id: table_id.clone(),
                trigger_index,
            })
            .collect(),
    );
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

#[cfg(test)]
#[path = "tests/sidebar_model_tests.rs"]
mod tests;
