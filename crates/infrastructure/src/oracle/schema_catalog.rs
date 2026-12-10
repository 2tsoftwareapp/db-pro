use super::connector::OracleConnector;
use db_pro_core::domain::connection::{ConnectionHandle, PRODUCT_MAX_ROWS};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::QueryResult;

pub(super) async fn query(
    connector: &OracleConnector,
    handle: &ConnectionHandle,
    ordered_sql: &str,
) -> Result<QueryResult, DbError> {
    let session = connector.connection(handle).await?;
    let mut connection = session.connection.lock().await;
    // Read one extra row so an oversized catalog is rejected instead of silently truncated.
    let result = super::query::execute(
        &mut connection,
        None,
        ordered_sql,
        &[],
        session.timeout,
        PRODUCT_MAX_ROWS + 1,
    )
    .await?;
    if result.rows.len() > PRODUCT_MAX_ROWS as usize {
        return Err(DbError::QueryFailed(format!(
            "Oracle catalog result exceeds the {PRODUCT_MAX_ROWS}-row limit"
        )));
    }
    Ok(result)
}
