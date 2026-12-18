//! Provider-neutral, breadth-first subset extraction. Providers own the read snapshot.
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use sha2::{Digest, Sha256};

use crate::domain::connection::DriverType;
use crate::domain::error::DbError;
use crate::domain::query::{CellValue, QueryParam, QueryResult, Row};
use crate::domain::schema::{Column, ForeignKey, IntrospectResult};
use crate::domain::subset_clone::{SubsetRequest, MAX_ROWS};

use super::driver_dialect::DriverDialect;
use super::sql_builder::{build_select, FilterOp, SortClause, TableFilter};

mod catalog;
mod masking;
pub use masking::cell_text;

pub struct CloneTable {
    pub name: String,
    pub columns: Vec<Column>,
    pub primary_key: Vec<String>,
    pub foreign_keys: Vec<ForeignKey>,
    pub rows: Vec<Row>,
}

impl CloneTable {
    fn index(&self, column: &str) -> Result<usize, DbError> {
        self.columns
            .iter()
            .position(|c| c.name == column)
            .ok_or_else(|| DbError::Validation("unknown clone column".into()))
    }
}

pub struct MaskedSubset {
    pub tables: Vec<CloneTable>,
    pub has_cycles: bool,
}

struct Selection {
    table: String,
    filters: Vec<TableFilter>,
    sorts: Vec<SortClause>,
    limit: u64,
    depth: u8,
}

pub struct SubsetCloneService {
    request: SubsetRequest,
    schema: String,
    dialect: DriverDialect,
    tables: BTreeMap<String, CloneTable>,
    pending: VecDeque<Selection>,
    scheduled: HashSet<(String, [u8; 32], u8)>,
    seen: HashMap<(String, [u8; 32], usize), u8>,
}

impl SubsetCloneService {
    pub fn new(catalog: IntrospectResult, driver: DriverType, request: SubsetRequest) -> Result<Self, DbError> {
        request.recipe.validate()?;
        if request.project_salt.trim().is_empty() {
            return Err(DbError::Validation("project salt is required".into()));
        }
        let default_schema = match driver {
            DriverType::SQLite => "main",
            DriverType::Postgres => "public",
            _ => return Err(DbError::Validation("unsupported subset clone provider".into())),
        };
        let recipe = &request.recipe;
        let schema = recipe.schema.clone().unwrap_or_else(|| default_schema.into());
        let tables = catalog::select_tables(&catalog, &schema, recipe)?;
        let root = Selection {
            table: recipe.root.clone(),
            filters: recipe.filters.clone(),
            sorts: recipe.order_by.clone(),
            limit: u64::from(recipe.limit),
            depth: recipe.child_depth,
        };
        Ok(Self {
            request,
            schema,
            dialect: DriverDialect::new(driver),
            tables,
            pending: VecDeque::from([root]),
            scheduled: HashSet::new(),
            seen: HashMap::new(),
        })
    }

    pub fn next_query(&self) -> Result<Option<(String, Vec<QueryParam>)>, DbError> {
        self.pending
            .front()
            .map(|selection| {
                build_select(
                    &self.dialect,
                    &self.schema,
                    &selection.table,
                    &selection.filters,
                    &selection.sorts,
                    selection.limit,
                    0,
                )
            })
            .transpose()
    }

    pub fn accept(&mut self, batch: QueryResult) -> Result<(), DbError> {
        batch.validate().map_err(DbError::Validation)?;
        let selection = self
            .pending
            .pop_front()
            .ok_or_else(|| DbError::Internal("no pending clone query".into()))?;
        let table = &self.tables[&selection.table];
        if batch
            .columns
            .iter()
            .map(|c| &c.name)
            .ne(table.columns.iter().map(|c| &c.name))
        {
            return Err(DbError::Validation("source columns changed during clone".into()));
        }
        if batch.rows.len() > MAX_ROWS {
            return Err(row_limit());
        }
        let mut occurrences = HashMap::new();
        for row in batch.rows {
            // Multiplicity distinguishes identical rows in tables without primary keys.
            let key = fingerprint(&row)?;
            let count = occurrences.entry(key).or_insert(0usize);
            *count += 1;
            let previous = self.seen.entry((selection.table.clone(), key, *count));
            let fresh = matches!(previous, std::collections::hash_map::Entry::Vacant(_));
            let depth = previous.or_default();
            if !fresh && *depth >= selection.depth {
                continue;
            }
            *depth = selection.depth;
            self.expand(&selection, &row, fresh)?;
            if fresh {
                if self.seen.len() > MAX_ROWS {
                    return Err(row_limit());
                }
                self.tables
                    .get_mut(&selection.table)
                    .ok_or_else(|| DbError::Internal("missing clone table".into()))?
                    .rows
                    .push(row);
            }
        }
        Ok(())
    }

    fn expand(&mut self, selection: &Selection, row: &Row, fresh: bool) -> Result<(), DbError> {
        let table = &self.tables[&selection.table];
        let mut follow = |from: &[String], target: &str, to: &[String], depth: u8| -> Result<(), DbError> {
            let mut filters = Vec::new();
            for (source, column) in from.iter().zip(to) {
                let value = &row.0[table.index(source)?];
                if matches!(value, CellValue::Null) {
                    return Ok(());
                }
                filters.push(TableFilter {
                    column: column.clone(),
                    op: FilterOp::Eq,
                    value: value.clone(),
                });
            }
            if self.scheduled.insert((target.into(), fingerprint(&filters)?, depth)) {
                self.pending.push_back(Selection {
                    table: target.into(),
                    filters,
                    sorts: vec![],
                    limit: MAX_ROWS as u64 + 1,
                    depth,
                });
            }
            Ok(())
        };
        if fresh {
            for fk in &table.foreign_keys {
                // Parent closure must never turn a shared parent into a new child root.
                follow(&fk.from_columns, &fk.to_table, &fk.to_columns, 0)?;
            }
        }
        if selection.depth > 0 {
            for fk in self
                .tables
                .values()
                .flat_map(|t| &t.foreign_keys)
                .filter(|fk| fk.to_table == table.name)
            {
                follow(&fk.to_columns, &fk.from_table, &fk.from_columns, selection.depth - 1)?;
            }
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<MaskedSubset, DbError> {
        if !self.pending.is_empty() {
            return Err(DbError::Internal("incomplete clone extraction".into()));
        }
        masking::apply(&mut self.tables, &self.request)?;
        let (tables, has_cycles) = catalog::ordered(self.tables);
        Ok(MaskedSubset { tables, has_cycles })
    }
}

fn row_limit() -> DbError {
    DbError::Validation(format!("subset exceeds {MAX_ROWS} rows"))
}

fn fingerprint(value: &impl serde::Serialize) -> Result<[u8; 32], DbError> {
    let bytes = serde_json::to_vec(value).map_err(|_| DbError::Validation("cannot identify subset row".into()))?;
    Ok(Sha256::digest(bytes).into())
}

#[cfg(test)]
#[path = "tests/subset_clone_service_tests.rs"]
mod tests;
