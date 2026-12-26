//! Reads a whole result row by row, without collecting it.

use super::*;

impl SqliteHandle {
    /// Runs one read and hands every row to `sink` on the actor thread.
    ///
    /// `timeout_ms` bounds the wait for the next row, not the whole read: a large export may take
    /// longer than any query the timeout was meant for.
    pub async fn stream(
        &self,
        sql: String,
        params: Vec<QueryParam>,
        sink: SharedRowSink,
        timeout_ms: u64,
        revocation: ExecutionRevocation,
    ) -> Result<(), DbError> {
        let (responder, mut rx) = oneshot::channel();
        let delivered = Arc::new(AtomicU64::new(0));
        let command = SqliteCommand::Stream {
            sql,
            params,
            sink,
            delivered: Arc::clone(&delivered),
            responder,
        };
        self.sender
            .send(self.work_item_with_revocation(command, Some(revocation.clone())))
            .map_err(|_| DbError::ConnectionFailed("SQLite actor stopped".into()))?;

        let mut seen = 0;
        loop {
            match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), &mut rx).await {
                Ok(Ok(result)) => return result,
                Ok(Err(error)) => return Err(DbError::Internal(format!("oneshot recv error: {error}"))),
                Err(_) => {
                    let now = delivered.load(Ordering::SeqCst);
                    if now == seen {
                        // The token stops this read only, also when it still waits in the queue.
                        revocation.revoke();
                        return Err(DbError::QueryTimeout { timeout_ms });
                    }
                    seen = now;
                }
            }
        }
    }
}

impl SqliteActor {
    pub(super) fn handle_stream(
        &self,
        sql: &str,
        params: &[QueryParam],
        sink: &SharedRowSink,
        delivered: &AtomicU64,
    ) -> Result<(), DbError> {
        let mut statement = self.conn.prepare(sql).map_err(crate::error::from_rusqlite)?;
        if !statement.readonly() {
            return Err(DbError::Validation(
                "Only a query that changes nothing can be read again for an export.".into(),
            ));
        }
        let (columns, _) = extract_columns_with_declared(&statement);
        sink.begin(&columns)?;
        let bound = to_rusqlite_params(params);
        let bound: Vec<&dyn rusqlite::types::ToSql> = bound.iter().map(|param| param.as_ref()).collect();
        let mut rows = statement.query(bound.as_slice()).map_err(crate::error::from_rusqlite)?;
        while let Some(row) = rows.next().map_err(crate::error::from_rusqlite)? {
            sink.row(&Row(map_row_to_cells(row)?))?;
            delivered.fetch_add(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/stream_tests.rs"]
mod tests;
