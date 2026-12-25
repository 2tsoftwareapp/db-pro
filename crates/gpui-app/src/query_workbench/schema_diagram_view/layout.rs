use std::collections::{HashMap, HashSet};

use db_pro_protocol::{UiSchemaSummary, UiTableSummary};

pub(super) const NODE_WIDTH: f32 = 320.;
pub(super) const NODE_HEIGHT: f32 = 230.;
pub(super) const CANVAS_WIDTH: f32 = 1100.;
pub(super) const CANVAS_HEIGHT: f32 = 830.;

const MAX_COLLAPSED_COLUMNS: usize = 5;

pub(super) fn node_height_for_columns(column_count: usize) -> f32 {
    let visible = column_count.clamp(1, MAX_COLLAPSED_COLUMNS);
    let overflow_footer = if column_count > MAX_COLLAPSED_COLUMNS { 26. } else { 0. };
    (44. + visible as f32 * 26. + overflow_footer + 12.).clamp(112., NODE_HEIGHT)
}

type TableLookup<'a> = HashMap<(&'a str, &'a str), usize>;

#[derive(Clone, Copy)]
pub(super) struct TableNode {
    pub(super) table_index: usize,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) height: f32,
}

pub(super) struct RelationEdge {
    pub(super) source_index: usize,
    pub(super) target_index: usize,
    pub(super) name: String,
    pub(super) source_columns: Vec<String>,
    pub(super) target_schema: String,
    pub(super) target_table: String,
    pub(super) target_columns: Vec<String>,
    pub(super) on_update: String,
    pub(super) on_delete: String,
}

pub(super) struct DiagramLayout {
    pub(super) focus_index: usize,
    pub(super) nodes: Vec<TableNode>,
    pub(super) edges: Vec<RelationEdge>,
    pub(super) omitted_tables: usize,
    pub(super) omitted_edges: usize,
}

impl DiagramLayout {
    pub(super) fn build(summary: &UiSchemaSummary, schema: &str, table: &str) -> Option<Self> {
        let lookup = table_lookup(&summary.table_details);
        let focus_index = *lookup.get(&(schema, table))?;
        let mut neighbors = related_table_indices(&summary.table_details, &lookup, focus_index);
        let omitted_tables = neighbors.len().saturating_sub(4);
        neighbors.truncate(4);
        let included = std::iter::once(focus_index)
            .chain(neighbors.iter().copied())
            .collect::<Vec<_>>();
        let mut edges = relation_edges(&summary.table_details, &lookup, focus_index, &included);
        let omitted_edges = edges.len().saturating_sub(6);
        edges.truncate(6);
        Some(Self {
            focus_index,
            nodes: place_nodes(&summary.table_details, focus_index, &neighbors),
            edges,
            omitted_tables,
            omitted_edges,
        })
    }

    pub(super) fn node(&self, table_index: usize) -> Option<TableNode> {
        self.nodes.iter().find(|node| node.table_index == table_index).copied()
    }
}

fn table_lookup(tables: &[UiTableSummary]) -> TableLookup<'_> {
    tables
        .iter()
        .enumerate()
        .map(|(index, item)| ((item.schema.as_str(), item.name.as_str()), index))
        .collect()
}

fn related_table_indices(tables: &[UiTableSummary], lookup: &TableLookup<'_>, focus: usize) -> Vec<usize> {
    let mut neighbors = NeighborCollector::default();
    for (source, table) in tables.iter().enumerate() {
        for foreign_key in &table.foreign_keys {
            let Some(&target) = lookup.get(&(foreign_key.to_schema.as_str(), foreign_key.to_table.as_str())) else {
                continue;
            };
            neighbors.include_relation(source, target, focus);
        }
    }
    neighbors.finish()
}

#[derive(Default)]
struct NeighborCollector {
    neighbors: Vec<usize>,
    seen: HashSet<usize>,
}

impl NeighborCollector {
    fn include_relation(&mut self, source: usize, target: usize, focus: usize) {
        let neighbor = if source == focus {
            Some(target)
        } else if target == focus {
            Some(source)
        } else {
            None
        };
        if let Some(neighbor) = neighbor.filter(|neighbor| *neighbor != focus) {
            if self.seen.insert(neighbor) {
                self.neighbors.push(neighbor);
            }
        }
    }

    fn finish(self) -> Vec<usize> {
        self.neighbors
    }
}

fn place_nodes(tables: &[UiTableSummary], focus: usize, neighbors: &[usize]) -> Vec<TableNode> {
    let focus_height = tables
        .get(focus)
        .map_or(NODE_HEIGHT, |t| node_height_for_columns(t.columns.len()));
    let row_y = (24. + focus_height + 72.).max(250.);
    let neighbor_nodes: Vec<TableNode> = neighbors
        .iter()
        .enumerate()
        .map(|(index, table_index)| {
            let height = tables
                .get(*table_index)
                .map_or(NODE_HEIGHT, |t| node_height_for_columns(t.columns.len()));
            TableNode {
                table_index: *table_index,
                x: 40. + (index % 3) as f32 * 360.,
                y: row_y + (index / 3) as f32 * 260.,
                height,
            }
        })
        .collect();
    let focus_x = if neighbor_nodes.is_empty() {
        40.
    } else {
        let left = neighbor_nodes.iter().map(|node| node.x).fold(f32::INFINITY, f32::min);
        let right = neighbor_nodes
            .iter()
            .map(|node| node.x + NODE_WIDTH)
            .fold(f32::NEG_INFINITY, f32::max);
        ((left + right - NODE_WIDTH) / 2.).max(40.)
    };
    let focus_node = TableNode {
        table_index: focus,
        x: focus_x,
        y: 24.,
        height: focus_height,
    };
    std::iter::once(focus_node).chain(neighbor_nodes).collect()
}

fn relation_edges(
    tables: &[UiTableSummary],
    lookup: &TableLookup<'_>,
    focus: usize,
    included: &[usize],
) -> Vec<RelationEdge> {
    let mut edges = Vec::new();
    for (source, table) in tables.iter().enumerate() {
        if !included.contains(&source) {
            continue;
        }
        for foreign_key in &table.foreign_keys {
            let Some(&target) = lookup.get(&(foreign_key.to_schema.as_str(), foreign_key.to_table.as_str())) else {
                continue;
            };
            if included.contains(&target) && (source == focus || target == focus) {
                edges.push(RelationEdge {
                    source_index: source,
                    target_index: target,
                    name: foreign_key.name.clone(),
                    source_columns: foreign_key.from_columns.clone(),
                    target_schema: foreign_key.to_schema.clone(),
                    target_table: foreign_key.to_table.clone(),
                    target_columns: foreign_key.to_columns.clone(),
                    on_update: foreign_key.on_update.clone(),
                    on_delete: foreign_key.on_delete.clone(),
                });
            }
        }
    }
    edges
}

pub(super) fn focused_table<'a>(summary: &'a UiSchemaSummary, layout: &DiagramLayout) -> &'a UiTableSummary {
    &summary.table_details[layout.focus_index]
}

#[cfg(test)]
fn test_fixture_column(name: &str, is_primary_key: bool) -> db_pro_protocol::UiSchemaColumn {
    db_pro_protocol::UiSchemaColumn {
        name: name.to_owned(),
        data_type: "integer".to_owned(),
        nullable: false,
        is_primary_key,
    }
}

#[cfg(test)]
fn test_fixture_users_table() -> UiTableSummary {
    UiTableSummary {
        schema: "public".to_owned(),
        name: "users".to_owned(),
        row_count: Some(5),
        columns: vec![test_fixture_column("id", true)],
        foreign_keys: vec![],
    }
}

/// `orders` references `users` twice: one `ON DELETE CASCADE`, one with no
/// reported rule, so tests can exercise both the happy path and the fallback.
#[cfg(test)]
fn test_fixture_orders_table() -> UiTableSummary {
    use db_pro_protocol::UiSchemaForeignKey;

    UiTableSummary {
        schema: "public".to_owned(),
        name: "orders".to_owned(),
        row_count: Some(10),
        columns: vec![
            test_fixture_column("id", true),
            test_fixture_column("user_id", false),
            test_fixture_column("reviewer_id", false),
        ],
        foreign_keys: vec![
            UiSchemaForeignKey {
                name: "fk_orders_user".to_owned(),
                from_columns: vec!["user_id".to_owned()],
                to_schema: "public".to_owned(),
                to_table: "users".to_owned(),
                to_columns: vec!["id".to_owned()],
                on_update: "NO ACTION".to_owned(),
                on_delete: "CASCADE".to_owned(),
            },
            UiSchemaForeignKey {
                name: "fk_orders_reviewer".to_owned(),
                from_columns: vec!["reviewer_id".to_owned()],
                to_schema: "public".to_owned(),
                to_table: "users".to_owned(),
                to_columns: vec!["id".to_owned()],
                on_update: String::new(),
                on_delete: String::new(),
            },
        ],
    }
}

/// Self-referential `categories.parent_id -> categories.id`.
#[cfg(test)]
fn test_fixture_categories_table() -> UiTableSummary {
    use db_pro_protocol::UiSchemaForeignKey;

    UiTableSummary {
        schema: "public".to_owned(),
        name: "categories".to_owned(),
        row_count: Some(3),
        columns: vec![test_fixture_column("id", true), test_fixture_column("parent_id", false)],
        foreign_keys: vec![UiSchemaForeignKey {
            name: "fk_categories_parent".to_owned(),
            from_columns: vec!["parent_id".to_owned()],
            to_schema: "public".to_owned(),
            to_table: "categories".to_owned(),
            to_columns: vec!["id".to_owned()],
            on_update: String::new(),
            on_delete: "SET NULL".to_owned(),
        }],
    }
}

/// Shared fixture for diagram submodule tests: see the per-table builders above
/// for what each table and its foreign keys look like.
#[cfg(test)]
pub(super) fn test_fixture_schema() -> UiSchemaSummary {
    UiSchemaSummary {
        schemas: vec!["public".to_owned()],
        tables: vec!["users".to_owned(), "orders".to_owned(), "categories".to_owned()],
        columns: vec![],
        table_details: vec![
            test_fixture_users_table(),
            test_fixture_orders_table(),
            test_fixture_categories_table(),
        ],
        indexes: vec![],
        views: vec![],
        triggers: vec![],
        functions: vec![],
        sequences: vec![],
    }
}
