use super::query_mapper::{extract_columns_with_declared, map_row_to_cells, to_rusqlite_params};
use crate::error::from_rusqlite;
use db_pro_core::application::subset_clone_service::{MaskedSubset, SubsetCloneService};
use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{CellValue, QueryParam, QueryResult, Row};
use db_pro_core::domain::subset_clone::SubsetRequest;
use rusqlite::Connection;

mod writer;
pub use writer::write_subset;

/// Keep catalog and all point lookups on the same read snapshot, including in-memory databases.
pub fn extract(source: &Connection, request: SubsetRequest) -> Result<MaskedSubset, DbError> {
    let tx = source.unchecked_transaction().map_err(from_rusqlite)?;
    let catalog = super::introspect::run_introspection(&tx)?;
    let mut service = SubsetCloneService::new(catalog, DriverType::SQLite, request)?;
    while let Some((sql, params)) = service.next_query()? {
        service.accept(read_rows(&tx, &sql, &params)?)?;
    }
    tx.commit().map_err(from_rusqlite)?;
    service.finish()
}

fn read_rows(source: &Connection, sql: &str, params: &[QueryParam]) -> Result<QueryResult, DbError> {
    let mut stmt = source.prepare_cached(sql).map_err(from_rusqlite)?;
    let (columns, _) = extract_columns_with_declared(&stmt);
    let bound = to_rusqlite_params(params);
    let mut cursor = stmt.query(rusqlite::params_from_iter(bound)).map_err(from_rusqlite)?;
    let mut rows = vec![];
    while let Some(row) = cursor.next().map_err(from_rusqlite)? {
        reject_invalid_text(row)?;
        let cells = map_row_to_cells(row)?;
        if cells
            .iter()
            .any(|c| matches!(c, CellValue::Float64(v) if !v.is_finite()))
        {
            return Err(DbError::Validation("non-finite numbers cannot be cloned".into()));
        }
        rows.push(Row(cells));
    }
    Ok(QueryResult {
        columns,
        row_count: rows.len() as u64,
        rows,
        duration_ms: 0,
    })
}

// The interactive mapper uses lossy UTF-8 for display. Cloning must never merge distinct keys that way.
fn reject_invalid_text(row: &rusqlite::Row<'_>) -> Result<(), DbError> {
    for index in 0..row.as_ref().column_count() {
        if let rusqlite::types::ValueRef::Text(bytes) = row.get_ref(index).map_err(from_rusqlite)? {
            std::str::from_utf8(bytes).map_err(|_| DbError::Validation("invalid UTF-8 in clone source".into()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/subset_clone_tests.rs"]
mod tests;
