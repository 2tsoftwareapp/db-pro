use std::collections::{BTreeMap, BTreeSet};

use db_pro_core::application::MigrationPlanner;
use db_pro_core::domain::migration::MigrationPlan;
use db_pro_core::domain::schema::{Column, IntrospectResult, Table};
use db_pro_protocol::UiSchemaSummary;

use super::qualified;

pub(super) struct SchemaSnapshot {
    pub(super) captured_at: String,
    pub(super) schema: UiSchemaSummary,
}

pub(super) struct SchemaComparison {
    current: IntrospectResult,
    pub(super) removed: Vec<String>,
    pub(super) added: Vec<String>,
    pub(super) changed: Vec<String>,
    pub(super) migration_blocker: Option<String>,
}

impl SchemaSnapshot {
    pub(super) fn new(schema: &UiSchemaSummary) -> Self {
        Self {
            captured_at: chrono::Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string(),
            schema: schema.clone(),
        }
    }

    pub(super) fn compare(&self, current: &UiSchemaSummary) -> SchemaComparison {
        let snapshot_objects = objects(&self.schema);
        let current_objects = objects(current);
        SchemaComparison {
            current: to_introspection(current),
            removed: snapshot_objects
                .difference(&current_objects)
                .map(object_label)
                .collect(),
            added: current_objects
                .difference(&snapshot_objects)
                .map(object_label)
                .collect(),
            changed: column_changes(&self.schema, current),
            migration_blocker: snapshot_objects
                .symmetric_difference(&current_objects)
                .find_map(ambiguous_migration_target),
        }
    }

    pub(super) fn migration_to(&self, comparison: &SchemaComparison, driver: &str) -> MigrationPlan {
        MigrationPlanner::plan_from_introspection(&to_introspection(&self.schema), &comparison.current, driver)
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Object<'a> {
    Table(&'a str, &'a str),
    View(&'a str, &'a str),
    Routine(&'a str, &'a str, &'a str, &'a str),
}

fn objects(schema: &UiSchemaSummary) -> BTreeSet<Object<'_>> {
    let tables = schema.table_details.iter().map(|t| Object::Table(&t.schema, &t.name));
    let views = schema.views.iter().map(|v| Object::View(&v.schema, &v.name));
    let routines = schema
        .functions
        .iter()
        .map(|r| Object::Routine(&r.schema, &r.name, &r.routine_type, &r.identity_arguments));
    tables.chain(views).chain(routines).collect()
}

fn object_label(object: &Object<'_>) -> String {
    match object {
        Object::Table(schema, name) => format!("Table {}", qualified(schema, name)),
        Object::View(schema, name) => format!("View {}", qualified(schema, name)),
        Object::Routine(schema, name, kind, arguments) => {
            format!("{kind} {}({arguments})", qualified(schema, name))
        }
    }
}

fn ambiguous_migration_target(object: &Object<'_>) -> Option<String> {
    let Object::Table(schema, table) = object else {
        return None;
    };
    // CREATE/DROP targets go through the planner's first-dot split and edge trimming.
    let loses_edges = |name: &str| name.trim() != name || name.starts_with('"') || name.ends_with('"');
    (schema.contains('.') || loses_edges(schema) || loses_edges(table)).then(|| {
        format!(
            "The migration planner cannot preserve the exact identifier for {}.",
            object_label(object)
        )
    })
}

fn column_changes(snapshot: &UiSchemaSummary, current: &UiSchemaSummary) -> Vec<String> {
    let current_tables = current
        .table_details
        .iter()
        .map(|table| ((table.schema.as_str(), table.name.as_str()), table))
        .collect::<BTreeMap<_, _>>();
    let mut changes = Vec::new();
    for table in &snapshot.table_details {
        let Some(current_table) = current_tables.get(&(table.schema.as_str(), table.name.as_str())) else {
            continue;
        };
        let table_name = qualified(&table.schema, &table.name);
        let previous = table
            .columns
            .iter()
            .map(|c| (c.name.as_str(), c))
            .collect::<BTreeMap<_, _>>();
        let current = current_table
            .columns
            .iter()
            .map(|c| (c.name.as_str(), c))
            .collect::<BTreeMap<_, _>>();
        for (name, column) in &previous {
            let Some(other) = current.get(name) else {
                changes.push(format!("{table_name}.{name:?} removed"));
                continue;
            };
            if column.data_type != other.data_type {
                changes.push(format!(
                    "{table_name}.{name:?} type: {} → {}",
                    column.data_type, other.data_type
                ));
            }
            if column.nullable != other.nullable {
                changes.push(format!(
                    "{table_name}.{name:?} nullable: {} → {}",
                    column.nullable, other.nullable
                ));
            }
        }
        for name in current.keys().filter(|name| !previous.contains_key(*name)) {
            changes.push(format!("{table_name}.{name:?} added"));
        }
    }
    changes
}

fn to_introspection(summary: &UiSchemaSummary) -> IntrospectResult {
    let mut result = IntrospectResult::empty();
    for table in &summary.table_details {
        result.tables.push(Table {
            name: table.name.clone(),
            schema: table.schema.clone(),
            row_count: table.row_count,
        });
        result.columns.extend(table.columns.iter().map(|column| Column {
            name: column.name.clone(),
            data_type: column.data_type.clone(),
            nullable: column.nullable,
            is_primary_key: column.is_primary_key,
            table_name: table.name.clone(),
            schema: table.schema.clone(),
            ..Default::default()
        }));
    }
    result
}
