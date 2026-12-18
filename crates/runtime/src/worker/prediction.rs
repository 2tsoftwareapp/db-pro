use crate::{CodexProviderError, SqlPredictionContext};

use super::*;

pub(super) struct RequestSqlPredictionArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) document_id: String,
    pub(super) document_version: u64,
    pub(super) anchor: usize,
    pub(super) replacement_range: (usize, usize),
    pub(super) context: SqlPredictionContext,
}

impl Worker {
    pub(super) async fn request_sql_prediction(&self, args: RequestSqlPredictionArgs) {
        let RequestSqlPredictionArgs {
            request_id,
            document_id,
            document_version,
            anchor,
            replacement_range,
            ..
        } = &args;
        if prediction_is_in_cooldown(&self.prediction_cooldown) {
            let _ = self
                .event_tx
                .send(RuntimeEvent::SqlPredictionFailed {
                    request_id: *request_id,
                    document_id: document_id.clone(),
                    document_version: *document_version,
                    anchor: *anchor,
                    replacement_range: *replacement_range,
                    message: "AI prediction temporarily unavailable; retry shortly".to_owned(),
                })
                .await;
            return;
        }
        let provider = self
            .codex_provider
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let Some(provider) = provider else {
            let _ = self
                .event_tx
                .send(RuntimeEvent::SqlPredictionFailed {
                    request_id: *request_id,
                    document_id: document_id.clone(),
                    document_version: *document_version,
                    anchor: *anchor,
                    replacement_range: *replacement_range,
                    message: "AI provider is not configured".to_owned(),
                })
                .await;
            return;
        };
        self.spawn_sql_prediction(provider, args);
    }

    fn spawn_sql_prediction(&self, provider: CodexProvider, args: RequestSqlPredictionArgs) {
        let RequestSqlPredictionArgs {
            request_id,
            document_id,
            document_version,
            anchor,
            replacement_range,
            context,
        } = args;
        let (cancel_tx, mut cancel_rx) = oneshot::channel();
        self.prediction_cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(request_id, cancel_tx);
        let event_tx = self.event_tx.clone();
        let cancellation_map = Arc::clone(&self.prediction_cancellations);
        let prediction_cooldown = Arc::clone(&self.prediction_cooldown);
        tokio::spawn(async move {
            let provider_started_at = std::time::Instant::now();
            tokio::select! {
                _ = &mut cancel_rx => {}
                prediction = provider.predict_sql(&context) => {
                    let provider_latency_ms = provider_started_at.elapsed().as_millis();
                    tracing::debug!(
                        request_id = request_id.0,
                        document_id = %document_id,
                        provider_latency_ms,
                        "SQL prediction provider completed"
                    );
                    let backoff = prediction.as_ref().err().and_then(prediction_backoff);
                    let event = match prediction {
                        Ok(prediction) => RuntimeEvent::SqlPredictionReady {
                            request_id,
                            document_id,
                            document_version,
                            anchor,
                            replacement_range,
                            prediction,
                        },
                        Err(error) => RuntimeEvent::SqlPredictionFailed {
                            request_id,
                            document_id,
                            document_version,
                            anchor,
                            replacement_range,
                            message: error.to_string(),
                        },
                    };
                    if let Some(duration) = backoff {
                        *prediction_cooldown
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                            Some(std::time::Instant::now() + duration);
                    }
                    let _ = event_tx.send(event).await;
                }
            }
            cancellation_map
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&request_id);
        });
    }

    pub(super) fn cancel_sql_prediction(&self, request_id: RuntimeRequestId) {
        if let Some(sender) = self
            .prediction_cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&request_id)
        {
            let _ = sender.send(());
        }
    }
}

fn prediction_is_in_cooldown(cooldown: &PredictionCooldown) -> bool {
    let mut guard = cooldown.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match *guard {
        Some(until) if until > std::time::Instant::now() => true,
        Some(_) => {
            *guard = None;
            false
        }
        None => false,
    }
}

pub(super) fn prediction_backoff(error: &CodexProviderError) -> Option<std::time::Duration> {
    match error {
        CodexProviderError::Http { status: 429, .. } => Some(std::time::Duration::from_secs(2)),
        CodexProviderError::Http { status, .. } if *status >= 500 => Some(std::time::Duration::from_secs(1)),
        CodexProviderError::Request(_) => Some(std::time::Duration::from_secs(1)),
        _ => None,
    }
}
