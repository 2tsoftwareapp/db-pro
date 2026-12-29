use db_pro_core::domain::backup::{BackupOptions, RestoreOptions};

use super::*;

impl Worker {
    pub(super) async fn backup(&self, request_id: RuntimeRequestId, options: BackupOptions) {
        let _ = self
            .event_tx
            .send(RuntimeEvent::OperationProgress {
                request_id,
                operation: "backup",
                status: "started",
            })
            .await;
        let (cancel_tx, cancel_rx) = oneshot::channel();
        self.cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(request_id, cancel_tx);
        let backup_api = self.runtime.backup_api();
        let event_tx = self.event_tx.clone();
        let cancellations = Arc::clone(&self.cancellations);
        tokio::spawn(async move {
            let result = tokio::select! {
                result = backup_api.backup(&options) => Some(result),
                _ = cancel_rx => None,
            };
            cancellations
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&request_id);
            let status = match result {
                Some(Ok(result)) => {
                    let _ = event_tx
                        .send(RuntimeEvent::BackupCompleted {
                            request_id,
                            output_path: result.output_path,
                            size_bytes: result.size_bytes,
                        })
                        .await;
                    "completed"
                }
                Some(Err(error)) => {
                    let _ = event_tx
                        .send(RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        })
                        .await;
                    "failed"
                }
                None => "cancelled",
            };
            let _ = event_tx
                .send(RuntimeEvent::OperationProgress {
                    request_id,
                    operation: "backup",
                    status,
                })
                .await;
        });
    }

    pub(super) async fn restore(&self, request_id: RuntimeRequestId, options: RestoreOptions) {
        let _ = self
            .event_tx
            .send(RuntimeEvent::OperationProgress {
                request_id,
                operation: "restore",
                status: "started",
            })
            .await;
        let (cancel_tx, cancel_rx) = oneshot::channel();
        self.cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(request_id, cancel_tx);
        let backup_api = self.runtime.backup_api();
        let event_tx = self.event_tx.clone();
        let cancellations = Arc::clone(&self.cancellations);
        tokio::spawn(async move {
            let result = tokio::select! {
                result = backup_api.restore(&options) => Some(result),
                _ = cancel_rx => None,
            };
            cancellations
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&request_id);
            let status = match result {
                Some(Ok(())) => "completed",
                Some(Err(error)) => {
                    let _ = event_tx
                        .send(RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        })
                        .await;
                    "failed"
                }
                None => "cancelled",
            };
            let _ = event_tx
                .send(RuntimeEvent::OperationProgress {
                    request_id,
                    operation: "restore",
                    status,
                })
                .await;
        });
    }

    pub(super) fn cancel_operation(&self, request_id: RuntimeRequestId) {
        cancel_operation_by_id(&self.cancellations, request_id);
    }
}

pub(super) fn cancel_operation_by_id(cancellations: &CancelMap, request_id: RuntimeRequestId) {
    if let Some(sender) = cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&request_id)
    {
        let _ = sender.send(());
    }
}
