use db_pro_core::domain::table_fill::TableFillRequest;

use super::*;

const NOT_CONFIGURED: &str = "AI provider is not configured. Open Agent settings and enter an API key.";

impl Worker {
    pub(super) async fn request_table_fill(&self, request_id: RuntimeRequestId, fill: TableFillRequest) {
        let provider = self
            .codex_provider
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let Some(provider) = provider else {
            let _ = self
                .event_tx
                .send(RuntimeEvent::TableFillFailed {
                    request_id,
                    message: NOT_CONFIGURED.to_owned(),
                })
                .await;
            return;
        };
        let (cancel_tx, mut cancel_rx) = oneshot::channel();
        self.prediction_cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(request_id, cancel_tx);
        let event_tx = self.event_tx.clone();
        let cancellations = Arc::clone(&self.prediction_cancellations);
        tokio::spawn(async move {
            let answer = tokio::select! {
                _ = &mut cancel_rx => None,
                answer = provider.fill_table_rows(&fill) => Some(answer),
            };
            cancellations
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&request_id);
            let event = match answer {
                Some(Ok(rows_json)) => RuntimeEvent::TableFillReady { request_id, rows_json },
                Some(Err(error)) => RuntimeEvent::TableFillFailed {
                    request_id,
                    message: error.to_string(),
                },
                None => return,
            };
            let _ = event_tx.send(event).await;
        });
    }
}
