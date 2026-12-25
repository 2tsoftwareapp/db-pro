use std::future::Future;
use std::path::PathBuf;
use std::time::Duration;

use db_pro_core::application::result_writer::ExportSettings;
use db_pro_core::application::{ExportJob, ExportProgress, ExportSource, ExportSummary};
use db_pro_core::ports::ExecutionRevocation;

use super::*;
use crate::DbErrorDto;

/// How long a stopped export may take to tell the database before it is abandoned.
const STOP_GRACE: Duration = Duration::from_secs(10);

pub(super) struct ExportRowsArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) source: ExportSource,
    pub(super) settings: ExportSettings,
    pub(super) path: PathBuf,
    pub(super) replace: bool,
}

impl Worker {
    pub(super) fn export_rows(&self, args: ExportRowsArgs) {
        let request_id = args.request_id;
        let (cancel_tx, cancel_rx) = oneshot::channel();
        self.cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(request_id, cancel_tx);
        let export_api = self.runtime.export_api();
        let event_tx = self.event_tx.clone();
        let cancellations = Arc::clone(&self.cancellations);
        let revocation = ExecutionRevocation::default();
        let progress = export_progress(request_id, event_tx.clone());
        tokio::spawn(async move {
            let job = ExportJob {
                settings: args.settings,
                path: &args.path,
                replace: args.replace,
                revocation: revocation.clone(),
                progress,
            };
            let export = export_api.stream_to_file(&args.connection_id, args.source, job);
            let result = await_export(export, cancel_rx, &revocation).await;
            cancellations
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&request_id);
            let event = match result {
                Some(Ok(summary)) => RuntimeEvent::ExportCompleted {
                    request_id,
                    rows: summary.rows,
                    bytes: summary.bytes,
                },
                Some(Err(error)) if error.code != "QUERY_CANCELLED" => RuntimeEvent::ExportFailed {
                    request_id,
                    message: error.message,
                },
                Some(Err(_)) | None => RuntimeEvent::ExportCancelled { request_id },
            };
            let _ = event_tx.send(event).await;
        });
    }
}

/// After a cancel the export gets a moment to stop its own query; `None` when it did not.
async fn await_export(
    export: impl Future<Output = Result<ExportSummary, DbErrorDto>>,
    mut cancel_rx: oneshot::Receiver<()>,
    revocation: &ExecutionRevocation,
) -> Option<Result<ExportSummary, DbErrorDto>> {
    tokio::pin!(export);
    tokio::select! {
        result = &mut export => return Some(result),
        _ = &mut cancel_rx => revocation.revoke(),
    }
    tokio::time::timeout(STOP_GRACE, export).await.ok()
}

/// Progress is advisory: when the event queue is full the report is dropped, never the export.
fn export_progress(request_id: RuntimeRequestId, event_tx: mpsc::Sender<RuntimeEvent>) -> ExportProgress {
    Arc::new(move |rows| {
        if let Err(error) = event_tx.try_send(RuntimeEvent::ExportProgress { request_id, rows }) {
            tracing::debug!(request_id = request_id.0, %error, "export progress was not delivered");
        }
    })
}

#[cfg(test)]
#[path = "tests/export_tests.rs"]
mod tests;
