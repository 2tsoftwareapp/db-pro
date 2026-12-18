use crate::QueryApi;

use super::*;

pub(super) struct QueryCancellation {
    sender: oneshot::Sender<()>,
    query_api: QueryApi,
    connection_id: String,
}

pub(super) struct ExecuteQueryArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) sql: String,
    pub(super) params: Vec<db_pro_core::domain::query::QueryParam>,
    pub(super) max_rows: Option<u64>,
    pub(super) schema: Option<String>,
    pub(super) session_id: Option<String>,
}

pub(super) struct ExecuteQueryMultiArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) sql: String,
    pub(super) schema: Option<String>,
    pub(super) session_id: Option<String>,
}

pub(super) struct ExplainQueryArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) sql: String,
    pub(super) params: Vec<db_pro_core::domain::query::QueryParam>,
    pub(super) analyze: bool,
    pub(super) schema: Option<String>,
    pub(super) session_id: Option<String>,
}

impl Worker {
    pub(super) fn execute_query(&self, args: ExecuteQueryArgs) {
        let ExecuteQueryArgs {
            request_id,
            connection_id,
            sql,
            params,
            max_rows,
            schema,
            session_id,
        } = args;
        let (cancel_tx, cancel_rx) = oneshot::channel();
        let query_api = self.runtime.query_api();
        self.query_cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                request_id,
                QueryCancellation {
                    sender: cancel_tx,
                    query_api: query_api.clone(),
                    connection_id: connection_id.clone(),
                },
            );
        let event_tx = self.event_tx.clone();
        let query_cancellations = Arc::clone(&self.query_cancellations);
        tokio::spawn(async move {
            let result = tokio::select! {
                result = db_pro_core::application::with_query_session(
                    session_id.as_deref(),
                    query_api.execute_page_with_params(
                        &connection_id,
                        &sql,
                        &params,
                        None,
                        schema.as_deref(),
                        max_rows,
                    ),
                ) => result,
                _ = cancel_rx => Err(crate::DbErrorDto {
                    code: "QUERY_CANCELLED".to_owned(),
                    message: "Query cancelled".to_owned(),
                    message_id: "error.query.cancelled".to_owned(),
                    retryable: false,
                    position: None,
                }),
            };
            let event = match result {
                Ok(page) => RuntimeEvent::QueryCompleted {
                    request_id,
                    result: page.result,
                    truncated: page.truncated,
                    messages: page.messages,
                },
                Err(error) if error.code == "QUERY_CANCELLED" => RuntimeEvent::QueryCancelled { request_id },
                Err(error) => RuntimeEvent::QueryFailedDetailed { request_id, error },
            };
            query_cancellations
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&request_id);
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn execute_query_multi(&self, args: ExecuteQueryMultiArgs) {
        let ExecuteQueryMultiArgs {
            request_id,
            connection_id,
            sql,
            schema,
            session_id,
        } = args;
        let (cancel_tx, cancel_rx) = oneshot::channel();
        let query_api = self.runtime.query_api();
        self.query_cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                request_id,
                QueryCancellation {
                    sender: cancel_tx,
                    query_api: query_api.clone(),
                    connection_id: connection_id.clone(),
                },
            );
        let event_tx = self.event_tx.clone();
        let query_cancellations = Arc::clone(&self.query_cancellations);
        tokio::spawn(async move {
            let result = tokio::select! {
                result = db_pro_core::application::with_query_session(
                    session_id.as_deref(),
                    query_api.execute_multi(&connection_id, &sql, None, schema.as_deref()),
                ) => result,
                _ = cancel_rx => Err(crate::DbErrorDto {
                    code: "QUERY_CANCELLED".to_owned(),
                    message: "Query cancelled".to_owned(),
                    message_id: "error.query.cancelled".to_owned(),
                    retryable: false,
                    position: None,
                }),
            };
            let event = match result {
                Ok(output) => RuntimeEvent::QueryMultiCompleted { request_id, output },
                Err(error) if error.code == "QUERY_CANCELLED" => RuntimeEvent::QueryCancelled { request_id },
                Err(error) => RuntimeEvent::QueryFailedDetailed { request_id, error },
            };
            query_cancellations
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&request_id);
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn explain_query(&self, args: ExplainQueryArgs) {
        let ExplainQueryArgs {
            request_id,
            connection_id,
            sql,
            params,
            analyze,
            schema,
            session_id,
        } = args;
        let (cancel_tx, cancel_rx) = oneshot::channel();
        let query_api = self.runtime.query_api();
        self.query_cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                request_id,
                QueryCancellation {
                    sender: cancel_tx,
                    query_api: query_api.clone(),
                    connection_id: connection_id.clone(),
                },
            );
        let event_tx = self.event_tx.clone();
        let query_cancellations = Arc::clone(&self.query_cancellations);
        tokio::spawn(async move {
            let result = tokio::select! {
                result = db_pro_core::application::with_query_session(
                    session_id.as_deref(),
                    query_api.explain(&connection_id, &sql, &params, analyze, schema.as_deref()),
                ) => result,
                _ = cancel_rx => Err(crate::DbErrorDto {
                    code: "QUERY_CANCELLED".to_owned(),
                    message: "Query cancelled".to_owned(),
                    message_id: "error.query.cancelled".to_owned(),
                    retryable: false,
                    position: None,
                }),
            };
            let event = match result {
                Ok(plan) => match serde_json::to_string_pretty(&plan) {
                    Ok(plan) => RuntimeEvent::ExplainCompleted { request_id, plan },
                    Err(error) => RuntimeEvent::Failed {
                        request_id,
                        message: format!("failed to format query plan: {error}"),
                    },
                },
                Err(error) if error.code == "QUERY_CANCELLED" => RuntimeEvent::QueryCancelled { request_id },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            query_cancellations
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&request_id);
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) async fn cancel_query(&self, request_id: RuntimeRequestId) {
        let query_cancellation = self
            .query_cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&request_id);
        if let Some(query_cancellation) = query_cancellation {
            match query_cancellation
                .query_api
                .cancel(&query_cancellation.connection_id)
                .await
            {
                Ok(()) => {
                    let _ = query_cancellation.sender.send(());
                }
                Err(error) => {
                    tracing::warn!(
                        request_id = request_id.0,
                        code = %error.code,
                        "query cancellation was not applied"
                    );
                    let _ = self
                        .event_tx
                        .send(RuntimeEvent::Failed {
                            request_id,
                            message: format!("query cancellation failed: {}", error.message),
                        })
                        .await;
                }
            }
        }
    }
}
