use std::collections::BTreeMap;

use crate::domain::error::DbError;
use crate::domain::masking::{clone_pseudonym, detect_clone_mask, CloneMask};
use crate::domain::query::CellValue;
use crate::domain::subset_clone::SubsetRequest;

use super::CloneTable;

type Key = (String, String);

/// Propagate explicit rules across FK equivalence classes, including composite keys and cycles.
fn key_rules(
    tables: &BTreeMap<String, CloneTable>,
    request: &SubsetRequest,
) -> Result<BTreeMap<Key, CloneMask>, DbError> {
    let mut links: BTreeMap<Key, Vec<Key>> = BTreeMap::new();
    for table in tables.values() {
        for name in &table.primary_key {
            links.entry((table.name.clone(), name.clone())).or_default();
        }
        for fk in &table.foreign_keys {
            for (from, to) in fk.from_columns.iter().zip(&fk.to_columns) {
                let child = (table.name.clone(), from.clone());
                let parent = (fk.to_table.clone(), to.clone());
                links.entry(child.clone()).or_default().push(parent.clone());
                links.entry(parent).or_default().push(child);
            }
        }
    }
    let mut rules = BTreeMap::new();
    for (table, columns) in &request.recipe.masks {
        for (name, &rule) in columns {
            let mut stack = vec![(table.clone(), name.clone())];
            while let Some(key) = stack.pop() {
                if let Some(existing) = rules.insert(key.clone(), rule) {
                    if existing != rule {
                        return Err(DbError::Validation("conflicting masks for linked keys".into()));
                    }
                } else if rule != CloneMask::Null {
                    stack.extend(links.get(&key).into_iter().flatten().cloned());
                }
            }
        }
    }
    for key in links.into_keys() {
        rules.entry(key).or_insert(CloneMask::Keep);
    }
    Ok(rules)
}

pub(super) fn apply(tables: &mut BTreeMap<String, CloneTable>, request: &SubsetRequest) -> Result<(), DbError> {
    let rules = key_rules(tables, request)?;
    for table in tables.values_mut() {
        for (index, column) in table.columns.iter_mut().enumerate() {
            let rule = rules
                .get(&(table.name.clone(), column.name.clone()))
                .copied()
                .unwrap_or_else(|| {
                    let samples = table.rows.iter().filter_map(|row| match &row.0[index] {
                        CellValue::Text(s) => Some(s.as_str()),
                        _ => None,
                    });
                    detect_clone_mask(&column.name, &column.data_type, samples)
                });
            if rule == CloneMask::Keep {
                continue;
            }
            if rule == CloneMask::Null && (!column.nullable || table.primary_key.contains(&column.name)) {
                return Err(DbError::Validation("cannot null a required column".into()));
            }
            column.data_type = "TEXT".into();
            for row in &mut table.rows {
                let cell = &mut row.0[index];
                if matches!(cell, CellValue::Null) || rule == CloneMask::Null {
                    *cell = CellValue::Null;
                } else {
                    *cell = CellValue::Text(clone_pseudonym(&cell_text(cell), &request.project_salt, rule));
                }
            }
        }
    }
    Ok(())
}

pub fn cell_text(cell: &CellValue) -> String {
    match cell {
        CellValue::Null => String::new(),
        CellValue::Bool(v) => v.to_string(),
        CellValue::Int64(v) => v.to_string(),
        CellValue::Float64(v) => v.to_string(),
        CellValue::Bytes(v) => hex::encode(v),
        CellValue::Json(v) => v.to_string(),
        CellValue::Text(v)
        | CellValue::Decimal(v)
        | CellValue::Uuid(v)
        | CellValue::DateTime(v)
        | CellValue::Timestamp(v)
        | CellValue::TimestampTz(v)
        | CellValue::TimeTz(v)
        | CellValue::Date(v)
        | CellValue::Time(v)
        | CellValue::Interval(v)
        | CellValue::Inet(v) => v.clone(),
    }
}
