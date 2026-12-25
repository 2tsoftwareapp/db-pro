//! Exports every row of a query or a table straight from the database into a file.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::application::export_file::ExportFile;
use crate::application::export_service::ExportService;
use crate::application::query_schema::with_query_schema;
use crate::application::result_export::{ExportCell, ExportColumn};
use crate::application::result_writer::{ExportSettings, ExportValue, ResultWriter};
use crate::application::sql_builder::{self, RowCondition, SortClause};
use crate::application::sql_policy::reject_multi_statement;
use crate::domain::connection::{ConnectionId, DriverType};
use crate::domain::error::DbError;
use crate::domain::query::{ColumnMeta, QueryParam, Row};
use crate::domain::safety::{classify_statement_safety_for_driver, StatementSafety};
use crate::ports::{ExecutionRevocation, RowSink, SharedRowSink};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

/// Rows to export, read again from the database.
#[derive(Debug, Clone, PartialEq)]
pub enum ExportSource {
    Query {
        sql: String,
        params: Vec<QueryParam>,
        schema: Option<String>,
    },
    Table {
        schema: String,
        table: String,
        condition: Option<RowCondition>,
        sorts: Vec<SortClause>,
    },
}

/// What a finished export wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportSummary {
    pub rows: u64,
    pub bytes: u64,
}

/// Receives the number of rows written so far.
pub type ExportProgress = Arc<dyn Fn(u64) + Send + Sync>;

/// How one streamed export writes its file and reports back.
pub struct ExportJob<'a> {
    pub settings: ExportSettings,
    pub path: &'a Path,
    /// Whether the user agreed to replace an existing file.
    pub replace: bool,
    pub revocation: ExecutionRevocation,
    pub progress: ExportProgress,
}

impl ExportService {
    /// Reads `source` without a row cap. The file appears only when every row is in it.
    pub async fn stream_to_file(
        &self,
        connection_id: &ConnectionId,
        source: ExportSource,
        job: ExportJob<'_>,
    ) -> Result<ExportSummary, DbError> {
        let driver = self.driver_for(connection_id).await?;
        let handle = self.active_handle(connection_id)?;
        let (sql, params, schema) = match source {
            ExportSource::Query { sql, params, schema } => {
                ensure_single_read(&sql, driver)?;
                (sql, params, schema)
            }
            ExportSource::Table {
                schema,
                table,
                condition,
                sorts,
            } => {
                let dialect = self.connector().dialect(&handle)?;
                let (sql, params) =
                    sql_builder::build_select_all(dialect.as_ref(), &schema, &table, condition.as_ref(), &sorts)?;
                (sql, params, None)
            }
        };

        let sink = Arc::new(Mutex::new(FileSink {
            state: SinkState::Waiting(ExportFile::create(job.path, job.replace)?),
            settings: job.settings,
            progress: job.progress,
            reported: Instant::now(),
        }));
        let shared = SharedRowSink::new(sink.clone());
        let read = with_query_schema(
            schema.as_deref(),
            self.connector()
                .stream_query(&handle, &sql, &params, shared, job.revocation.clone()),
        )
        .await
        .and_then(|()| job.revocation.validate());
        // The connector may hold the sink a little longer. Taking the file out here removes an
        // unfinished one before the export is reported as stopped or failed.
        let state = std::mem::replace(
            &mut sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).state,
            SinkState::Closed,
        );
        read?;
        let SinkState::Writing(writer) = state else {
            return Err(DbError::QueryFailed(
                "The database returned no result to export.".into(),
            ));
        };
        let rows = writer.rows();
        let bytes = writer.finish()?.publish()?;
        Ok(ExportSummary { rows, bytes })
    }
}

/// The query runs a second time, so anything but one plain read could repeat a change.
fn ensure_single_read(sql: &str, driver: DriverType) -> Result<(), DbError> {
    reject_multi_statement(sql, driver)?;
    match classify_statement_safety_for_driver(sql, driver) {
        Some(StatementSafety::Read) => Ok(()),
        _ => Err(DbError::Validation(
            "Only a query that changes nothing can be run again for an export.".into(),
        )),
    }
}

enum SinkState {
    Waiting(ExportFile),
    Writing(Box<ResultWriter<ExportFile>>),
    Closed,
}

struct FileSink {
    state: SinkState,
    settings: ExportSettings,
    progress: ExportProgress,
    reported: Instant,
}

impl RowSink for FileSink {
    fn begin(&mut self, columns: &[ColumnMeta]) -> Result<(), DbError> {
        let SinkState::Waiting(file) = std::mem::replace(&mut self.state, SinkState::Closed) else {
            return Err(DbError::Internal("the export was started twice".into()));
        };
        let columns: Vec<ExportColumn<'_>> = columns
            .iter()
            .map(|column| ExportColumn {
                name: &column.name,
                data_type: &column.data_type,
                nullable: column.nullable,
            })
            .collect();
        self.state = SinkState::Writing(Box::new(ResultWriter::begin(file, &columns, self.settings.clone())?));
        Ok(())
    }

    fn row(&mut self, row: &Row) -> Result<(), DbError> {
        let SinkState::Writing(writer) = &mut self.state else {
            return Err(DbError::Internal("a row arrived before its columns".into()));
        };
        let values: Vec<ExportValue<'_>> = row.0.iter().map(ExportValue::from).collect();
        let cells: Vec<ExportCell<'_>> = values.iter().map(ExportValue::as_cell).collect();
        writer.row(&cells)?;
        if self.reported.elapsed() >= PROGRESS_INTERVAL {
            (self.progress)(writer.rows());
            self.reported = Instant::now();
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/export_stream_tests.rs"]
mod tests;
