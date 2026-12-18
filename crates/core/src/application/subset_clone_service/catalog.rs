use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::domain::error::DbError;
use crate::domain::schema::{Column, ForeignKey, IntrospectResult};
use crate::domain::subset_clone::SubsetCloneRecipe;

use super::CloneTable;

pub(super) fn select_tables(
    catalog: &IntrospectResult,
    schema: &str,
    recipe: &SubsetCloneRecipe,
) -> Result<BTreeMap<String, CloneTable>, DbError> {
    let mut tables = BTreeMap::new();
    let mut queue = VecDeque::from([(recipe.root.clone(), recipe.child_depth)]);
    let mut descendants = BTreeSet::new();
    while let Some((name, depth)) = queue.pop_front() {
        if depth > 0 && descendants.insert(name.clone()) {
            for fk in catalog
                .foreign_keys
                .iter()
                .filter(|fk| fk.to_schema == schema && fk.to_table == name)
            {
                if fk.schema != schema {
                    return Err(DbError::Validation("cross-schema clone is unsupported".into()));
                }
                queue.push_back((fk.from_table.clone(), depth - 1));
            }
        }
        if tables.contains_key(&name) {
            continue;
        }
        let table = load_table(catalog, schema, &name)?;
        queue.extend(table.foreign_keys.iter().map(|fk| (fk.to_table.clone(), 0)));
        tables.insert(name, table);
    }
    validate_columns(&tables, recipe)?;
    Ok(tables)
}

fn load_table(catalog: &IntrospectResult, schema: &str, name: &str) -> Result<CloneTable, DbError> {
    if !catalog.tables.iter().any(|t| t.schema == schema && t.name == name) {
        return Err(DbError::Validation("clone table not found in source schema".into()));
    }
    let mut columns: Vec<Column> = catalog
        .columns
        .iter()
        .filter(|c| c.schema == schema && c.table_name == name)
        .cloned()
        .collect();
    columns.sort_by_key(|c| c.ordinal);
    if columns.is_empty() {
        return Err(DbError::Validation("missing clone column metadata".into()));
    }
    let primary_key = catalog
        .primary_keys
        .iter()
        .find(|pk| pk.schema == schema && pk.table_name == name)
        .map(|pk| pk.columns.clone())
        .unwrap_or_default();
    let foreign_keys: Vec<ForeignKey> = catalog
        .foreign_keys
        .iter()
        .filter(|fk| fk.schema == schema && fk.from_table == name)
        .cloned()
        .collect();
    for fk in &foreign_keys {
        if fk.to_schema != schema || fk.from_columns.is_empty() || fk.from_columns.len() != fk.to_columns.len() {
            return Err(DbError::Validation("incomplete or cross-schema foreign key".into()));
        }
    }
    Ok(CloneTable {
        name: name.into(),
        columns,
        primary_key,
        foreign_keys,
        rows: vec![],
    })
}

fn validate_columns(tables: &BTreeMap<String, CloneTable>, recipe: &SubsetCloneRecipe) -> Result<(), DbError> {
    let root = &tables[&recipe.root];
    for name in recipe
        .filters
        .iter()
        .map(|f| &f.column)
        .chain(recipe.order_by.iter().map(|s| &s.column))
    {
        root.index(name)?;
    }
    for (name, rules) in &recipe.masks {
        let table = tables
            .get(name)
            .ok_or_else(|| DbError::Validation("mask table outside clone".into()))?;
        for column in rules.keys() {
            table.index(column)?;
        }
    }
    for table in tables.values() {
        for fk in &table.foreign_keys {
            for (from, to) in fk.from_columns.iter().zip(&fk.to_columns) {
                table.index(from)?;
                tables[&fk.to_table].index(to)?;
            }
        }
    }
    Ok(())
}

/// Kahn's algorithm. Cycles and their dependents are inserted in stable order under deferred constraints.
pub(super) fn ordered(mut tables: BTreeMap<String, CloneTable>) -> (Vec<CloneTable>, bool) {
    let mut sorted = Vec::new();
    while let Some((name, _)) = tables
        .iter()
        .find(|(_, table)| table.foreign_keys.iter().all(|fk| !tables.contains_key(&fk.to_table)))
    {
        let name = name.clone();
        if let Some(table) = tables.remove(&name) {
            sorted.push(table);
        }
    }
    let has_cycles = !tables.is_empty();
    sorted.extend(tables.into_values());
    (sorted, has_cycles)
}
