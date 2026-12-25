use super::*;
use db_pro_core::domain::query::{CellValue, ColumnMeta};
use db_pro_core::ports::RowSink;
use std::sync::Mutex;

#[derive(Default)]
struct Collected {
    columns: Vec<String>,
    rows: Vec<Row>,
    revoke_after: Option<(usize, ExecutionRevocation)>,
}

impl RowSink for Collected {
    fn begin(&mut self, columns: &[ColumnMeta]) -> Result<(), DbError> {
        self.columns = columns.iter().map(|column| column.name.clone()).collect();
        Ok(())
    }

    fn row(&mut self, row: &Row) -> Result<(), DbError> {
        self.rows.push(row.clone());
        if let Some((limit, revocation)) = &self.revoke_after {
            if self.rows.len() == *limit {
                revocation.revoke();
            }
        }
        Ok(())
    }
}

const NUMBERS: &str = "WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n WHERE x < 5000) SELECT x FROM n";

async fn stream(sql: &str, sink: &Arc<Mutex<Collected>>, revocation: ExecutionRevocation) -> Result<(), DbError> {
    let handle = SqliteActor::spawn(":memory:").expect("actor");
    let result = handle
        .stream(sql.into(), vec![], SharedRowSink::new(sink.clone()), 5_000, revocation)
        .await;
    let after = handle.execute("SELECT 1".into(), vec![], 1, 5_000).await;
    assert_eq!(after.expect("the connection still works").row_count, 1);
    result
}

#[tokio::test]
async fn every_row_arrives_in_order() {
    let sink = Arc::new(Mutex::new(Collected::default()));
    stream(NUMBERS, &sink, ExecutionRevocation::default())
        .await
        .expect("stream");
    let collected = sink.lock().expect("sink");
    assert_eq!(collected.columns, ["x"]);
    assert_eq!(collected.rows.len(), 5_000);
    assert_eq!(collected.rows[4_999].0, [CellValue::Int64(5_000)]);
}

#[tokio::test]
async fn a_revoked_read_stops_early() {
    let revocation = ExecutionRevocation::default();
    let sink = Arc::new(Mutex::new(Collected {
        revoke_after: Some((10, revocation.clone())),
        ..Default::default()
    }));
    let result = stream(NUMBERS, &sink, revocation).await;
    assert!(matches!(result, Err(DbError::QueryCancelled)), "{result:?}");
    assert!(sink.lock().expect("sink").rows.len() < 5_000);
}

#[tokio::test]
async fn a_statement_that_writes_is_refused() {
    let sink = Arc::new(Mutex::new(Collected::default()));
    let result = stream(
        "CREATE TABLE t(x) /* not a read */",
        &sink,
        ExecutionRevocation::default(),
    )
    .await;
    assert!(matches!(result, Err(DbError::Validation(_))), "{result:?}");
}
