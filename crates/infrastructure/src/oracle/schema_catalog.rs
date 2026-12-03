use super::connector::OracleConnector;
use db_pro_core::domain::connection::{ConnectionHandle, PRODUCT_MAX_ROWS};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::QueryResult;
use db_pro_core::ports::DbConnector;
use std::time::Instant;

const PAGE_SIZE: usize = 100;

pub(super) async fn query(
    connector: &OracleConnector,
    handle: &ConnectionHandle,
    ordered_sql: &str,
) -> Result<QueryResult, DbError> {
    let started = Instant::now();
    let mut columns = Vec::new();
    let mut rows = Vec::new();
    let mut offset = 0_u64;

    loop {
        // oracle-rs 0.1.7 returns its 100-row prefetch but cannot fetch more
        // rows from the returned cursor, so page catalog queries in SQL.
        let sql = format!("{ordered_sql}\nOFFSET {offset} ROWS FETCH NEXT {PAGE_SIZE} ROWS ONLY");
        let page = connector.query(handle, &sql, &[]).await?;
        if columns.is_empty() {
            columns = page.columns;
        }
        let page_len = page.rows.len();
        if rows.len().saturating_add(page_len) > PRODUCT_MAX_ROWS as usize {
            return Err(DbError::QueryFailed(format!(
                "Oracle catalog result exceeds the {PRODUCT_MAX_ROWS}-row limit"
            )));
        }
        rows.extend(page.rows);
        if page_len < PAGE_SIZE {
            break;
        }
        offset += page_len as u64;
    }

    Ok(QueryResult {
        row_count: rows.len() as u64,
        columns,
        rows,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}
