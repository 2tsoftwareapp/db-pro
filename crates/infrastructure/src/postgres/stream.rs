//! Reads a whole result row by row on a connection of its own.
//!
//! An export can run for minutes. It neither holds a pooled connection nor joins the editor's open
//! transaction, and stopping it cannot stop another query.

use std::time::{Duration, Instant};

use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::QueryParam;
use db_pro_core::ports::{ExecutionRevocation, SharedRowSink};
use futures_util::StreamExt;
use sqlx::postgres::{PgArguments, PgConnectOptions};
use sqlx::{Connection, PgConnection, SqlSafeStr};

const REVOCATION_POLL: Duration = Duration::from_millis(100);
const CANCEL_TIMEOUT: Duration = Duration::from_secs(5);

/// `idle_timeout` bounds connecting and the wait for the next row, not the whole read.
pub(super) async fn stream_rows(
    options: &PgConnectOptions,
    sql: &str,
    params: &[QueryParam],
    sink: &SharedRowSink,
    idle_timeout: Duration,
    revocation: &ExecutionRevocation,
) -> Result<(), DbError> {
    let (mut connection, backend_pid) = super::connector::with_query_timeout(idle_timeout, open(options)).await?;
    let result = read_rows(&mut connection, sql, params, sink, idle_timeout, revocation).await;
    if result.is_ok() {
        // The transaction only read; closing the session ends it.
        if let Err(error) = connection.close().await {
            tracing::debug!(%error, "export connection did not close cleanly");
        }
        return Ok(());
    }
    // Closing the socket alone leaves the server busy until it next writes a row.
    stop_backend(options, backend_pid).await;
    result
}

async fn open(options: &PgConnectOptions) -> Result<(PgConnection, i32), DbError> {
    let mut connection = PgConnection::connect_with(options)
        .await
        .map_err(crate::error::from_sqlx)?;
    // Running a query again must never write, whatever functions it calls.
    sqlx::query("BEGIN READ ONLY")
        .execute(&mut connection)
        .await
        .map_err(crate::error::from_sqlx)?;
    super::search_path::set_local_search_path(&mut connection).await?;
    let backend_pid = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut connection)
        .await
        .map_err(crate::error::from_sqlx)?;
    Ok((connection, backend_pid))
}

async fn read_rows(
    connection: &mut PgConnection,
    sql: &str,
    params: &[QueryParam],
    sink: &SharedRowSink,
    idle_timeout: Duration,
    revocation: &ExecutionRevocation,
) -> Result<(), DbError> {
    let mut arguments = PgArguments::default();
    let types = super::query_mapper::bind_params_with_types(params, &mut arguments)?;
    let columns = super::connector::with_query_timeout(
        idle_timeout,
        super::connector::describe_typed_query(connection, sql, &types),
    )
    .await?;
    sink.begin(&columns)?;

    let mut rows = sqlx::query_with(sqlx::AssertSqlSafe(sql.to_owned()).into_sql_str(), arguments).fetch(connection);
    let mut last_row = Instant::now();
    loop {
        revocation.validate()?;
        match tokio::time::timeout(REVOCATION_POLL, rows.next()).await {
            Ok(Some(row)) => {
                let row = row.map_err(crate::error::from_sqlx)?;
                sink.row(&super::query_mapper::map_row(&row, &columns)?)?;
                last_row = Instant::now();
            }
            Ok(None) => return Ok(()),
            Err(_) if last_row.elapsed() >= idle_timeout => {
                return Err(DbError::QueryTimeout {
                    timeout_ms: idle_timeout.as_millis() as u64,
                });
            }
            Err(_) => {}
        }
    }
}

/// `backend_pid` belongs to a session this module opened and still holds, so it cannot name
/// somebody else's query.
async fn stop_backend(options: &PgConnectOptions, backend_pid: i32) {
    let stopped = super::connector::with_query_timeout(CANCEL_TIMEOUT, async {
        let mut control = PgConnection::connect_with(options)
            .await
            .map_err(crate::error::from_sqlx)?;
        sqlx::query("SELECT pg_cancel_backend($1)")
            .bind(backend_pid)
            .execute(&mut control)
            .await
            .map_err(crate::error::from_sqlx)?;
        control.close().await.map_err(crate::error::from_sqlx)
    })
    .await;
    if let Err(error) = stopped {
        tracing::warn!(%error, "the server may keep running a stopped export until it notices");
    }
}
