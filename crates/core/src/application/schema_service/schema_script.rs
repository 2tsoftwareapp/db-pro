//! DDL scripts assembled from introspection: one relation, or every object of a schema.

use std::collections::HashSet;

use super::super::driver_dialect::DriverDialect;
use super::super::sql_builder::qualify;
use super::schema_ddl::{
    build_create_table_ddl, build_foreign_key_statements, format_trigger_ddl, qualify_name_for_driver,
};
use crate::domain::connection::DriverType;
use crate::domain::error::DbError;
use crate::domain::schema::{
    DdlSource, Function, IndexOrigin, IntrospectResult, RelationDdl, RelationKind, Table, TableInfo, Trigger, View,
};
use crate::ports::SqlDialect as _;

pub(super) fn build_relation_ddl(
    introspect: &IntrospectResult,
    driver: DriverType,
    schema: &str,
    name: &str,
) -> Result<RelationDdl, DbError> {
    // Views, materialized views and foreign tables carry their own
    // definition; only an ordinary table is rebuilt from metadata (#595).
    if let Some(view) = introspect.views.iter().find(|v| v.schema == schema && v.name == name) {
        let stored = view.kind == RelationKind::View && starts_with_create(view.definition.trim());
        return Ok(RelationDdl {
            sql: format_relation_ddl(view, driver),
            source: ddl_source(stored),
        });
    }
    let table = introspect
        .tables
        .iter()
        .find(|t| t.schema == schema && t.name == name)
        .ok_or_else(|| DbError::NotFound(format!("table or view {schema}.{name}")))?;
    let stored = stored_definition(introspect, table);
    let source = ddl_source(stored.is_some());
    let mut sql = stored.unwrap_or_else(|| {
        let info = table_info(introspect, table);
        build_create_table_ddl(&info, driver, &info.check_constraints)
    });
    for trigger in triggers_of(introspect, table) {
        sql.push_str(&format_trigger_ddl(trigger));
        sql.push('\n');
    }
    Ok(RelationDdl { sql, source })
}

fn ddl_source(stored: bool) -> DdlSource {
    if stored {
        DdlSource::Stored
    } else {
        DdlSource::Reconstructed
    }
}

/// Every object of `schema` in dependency order, so the script can be replayed as it stands:
/// sequences, tables, foreign keys, routines, views, then triggers.
pub(super) fn build_schema_ddl(introspect: &IntrospectResult, driver: DriverType, schema: &str) -> String {
    let mut script = vec![format!(
        "-- Schema {}\n-- Custom types, extensions, comments and grants are not included.\n",
        schema.replace(['\r', '\n'], " ")
    )];
    if driver == DriverType::Postgres {
        let quoted = DriverDialect::new(driver).quote_identifier(schema);
        script.push(format!("CREATE SCHEMA IF NOT EXISTS {quoted};\n"));
    }
    let sequences = introspect
        .sequences
        .iter()
        .filter(|sequence| sequence.schema == schema && !sequence.identity);
    script.extend(sequences.clone().map(|sequence| terminated(&sequence.definition)));
    script.extend(table_scripts(introspect, driver, schema));
    script.extend(sequences.filter_map(|sequence| {
        let owner = sequence.owned_by.as_ref()?;
        let name = qualify_name_for_driver(driver, &sequence.schema, &sequence.name);
        Some(format!("ALTER SEQUENCE {name} OWNED BY {owner};\n"))
    }));
    let functions = introspect.functions.iter().filter(|function| function.schema == schema);
    script.extend(functions.map(format_function_ddl));
    let views = introspect.views.iter().filter(|view| view.schema == schema);
    script.extend(views.map(|view| format_relation_ddl(view, driver)));
    let triggers = introspect.triggers.iter().filter(|trigger| trigger.schema == schema);
    script.extend(triggers.map(|trigger| {
        // The trigger function was scripted with the routines above.
        format_trigger_ddl(&Trigger {
            function_def: String::new(),
            ..trigger.clone()
        })
    }));
    script.retain(|part| !part.trim().is_empty());
    script.join("\n")
}

fn table_scripts(introspect: &IntrospectResult, driver: DriverType, schema: &str) -> Vec<String> {
    let mut scripts = Vec::new();
    let mut foreign_keys = Vec::new();
    for table in tables_in_dependency_order(introspect, schema) {
        if let Some(stored) = stored_definition(introspect, table) {
            scripts.push(stored);
            continue;
        }
        let mut info = table_info(introspect, table);
        if driver == DriverType::Postgres {
            // Added once every table exists, so mutually referencing tables replay too.
            foreign_keys.push(build_foreign_key_statements(&info));
            info.foreign_keys.clear();
        }
        scripts.push(build_create_table_ddl(&info, driver, &info.check_constraints));
    }
    scripts.extend(foreign_keys);
    scripts
}

/// Referenced tables first; tables on a foreign-key cycle keep their catalog order.
fn tables_in_dependency_order<'a>(introspect: &'a IntrospectResult, schema: &str) -> Vec<&'a Table> {
    let mut pending: Vec<&Table> = introspect
        .tables
        .iter()
        .filter(|table| table.schema == schema)
        .collect();
    let mut ordered: Vec<&Table> = Vec::with_capacity(pending.len());
    while !pending.is_empty() {
        let waiting: HashSet<&str> = pending.iter().map(|table| table.name.as_str()).collect();
        let is_blocked = |table: &Table| {
            introspect.foreign_keys.iter().any(|fk| {
                fk.schema == schema
                    && fk.from_table == table.name
                    && fk.to_schema == schema
                    && fk.to_table != table.name
                    && waiting.contains(fk.to_table.as_str())
            })
        };
        let (blocked, ready): (Vec<&Table>, Vec<&Table>) = pending.iter().partition(|table| is_blocked(table));
        if ready.is_empty() {
            ordered.extend(blocked);
            break;
        }
        ordered.extend(ready);
        pending = blocked;
    }
    ordered
}

/// SQLite keeps the original CREATE TABLE text, which is the only source
/// that survives `AUTOINCREMENT`, `COLLATE`, `WITHOUT ROWID`, `STRICT`,
/// `ON CONFLICT` and generated columns (#596). Rebuilding from metadata
/// is the fallback for providers that store nothing. The indexes a user added
/// are separate statements and follow the table.
fn stored_definition(introspect: &IntrospectResult, table: &Table) -> Option<String> {
    let stored = introspect.stored_table_definition(&table.schema, &table.name)?;
    let indexes = introspect.indexes.iter().filter(|index| {
        index.schema == table.schema && index.table_name == table.name && index.origin == IndexOrigin::User
    });
    Some(
        std::iter::once(stored)
            .chain(indexes.map(|index| index.definition.as_str()))
            .map(terminated)
            .collect(),
    )
}

fn table_info(introspect: &IntrospectResult, table: &Table) -> TableInfo {
    let owns = |schema: &str, name: &str| schema == table.schema && name == table.name;
    TableInfo {
        table: table.clone(),
        columns: matching(&introspect.columns, |c| owns(&c.schema, &c.table_name)),
        primary_key: introspect
            .primary_keys
            .iter()
            .find(|pk| owns(&pk.schema, &pk.table_name))
            .cloned(),
        indexes: matching(&introspect.indexes, |i| owns(&i.schema, &i.table_name)),
        foreign_keys: matching(&introspect.foreign_keys, |fk| owns(&fk.schema, &fk.from_table)),
        check_constraints: matching(&introspect.check_constraints, |c| owns(&c.schema, &c.table_name)),
        dependencies: Vec::new(),
    }
}

fn matching<T: Clone>(items: &[T], keep: impl Fn(&T) -> bool) -> Vec<T> {
    items.iter().filter(|item| keep(item)).cloned().collect()
}

fn triggers_of<'a>(introspect: &'a IntrospectResult, table: &'a Table) -> impl Iterator<Item = &'a Trigger> {
    introspect
        .triggers
        .iter()
        .filter(move |trigger| trigger.table_name == table.name && trigger.schema == table.schema)
}

fn terminated(statement: &str) -> String {
    let statement = statement.trim().trim_end_matches(';');
    if statement.is_empty() {
        String::new()
    } else {
        format!("{statement};\n")
    }
}

fn format_function_ddl(function: &Function) -> String {
    if function.definition.trim().is_empty() {
        return format!(
            "-- {} {}: the database returned no definition.\n",
            function.routine_type, function.name
        );
    }
    terminated(&function.definition)
}

/// The `CREATE` statement for a view-like relation, per its provider kind.
///
/// A materialized view needs `CREATE MATERIALIZED VIEW … AS <query>`; emitting
/// the plain `CREATE VIEW` spelling — or the bare query — would not reproduce the
/// object the user sees in the explorer (#595).
fn format_relation_ddl(view: &View, driver: DriverType) -> String {
    let query = view.definition.trim().trim_end_matches(';');
    match view.kind {
        RelationKind::View if starts_with_create(query) => format!("{query};\n"),
        RelationKind::View => {
            let name = qualify_name_for_driver(driver, &view.schema, &view.name);
            format!("CREATE VIEW {name} AS\n{query};\n")
        }
        RelationKind::MaterializedView => {
            let dialect = DriverDialect::new(DriverType::Postgres);
            let name = qualify(&dialect, &view.schema, &view.name);
            format!("CREATE MATERIALIZED VIEW {name} AS\n{query};\n")
        }
        RelationKind::ForeignTable => {
            // Introspection knows the relation and its FDW options, not the
            // column list or the server name, so the definition is reported as
            // what it is instead of a `CREATE VIEW` that would be wrong.
            format!(
                "-- foreign table {}.{}\n-- options: {}\n",
                view.schema, view.name, view.definition
            )
        }
    }
}

fn starts_with_create(sql: &str) -> bool {
    sql.get(..6)
        .is_some_and(|keyword| keyword.eq_ignore_ascii_case("create"))
}

#[cfg(test)]
#[path = "../tests/schema_script_tests.rs"]
mod tests;
