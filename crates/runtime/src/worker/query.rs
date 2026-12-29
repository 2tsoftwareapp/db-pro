use crate::{DbErrorDto, QueryApi};
use db_pro_core::application::{with_query_progress, with_query_run, with_query_session, QueryRun};
use db_pro_core::domain::error::{DbError, CONNECTION_LOST_CODE, CONNECTION_LOST_IN_FLIGHT_CODE};
use db_pro_core::domain::history::QuerySource;
use db_pro_core::domain::transaction_control::SessionTransaction;

use super::*;

const TRANSACTION_STATE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// A query already classified as connection loss has no transaction left to probe
/// (the connection itself is gone), so paying the probe's timeout only adds latency.
fn is_connection_loss(code: &str) -> bool {
    code == CONNECTION_LOST_CODE || code == CONNECTION_LOST_IN_FLIGHT_CODE
}

/// Only a failed run can have changed the transaction state behind the editor's back.
fn run_needs_transaction_probe<T>(result: &Result<T, DbErrorDto>) -> bool {
    matches!(result, Err(error) if !is_connection_loss(&error.code))
}

/// A script can also fail part-way inside an otherwise successful result.
fn script_needs_transaction_probe(result: &Result<db_pro_core::application::MultiQueryResult, DbErrorDto>) -> bool {
    match result {
        Ok(output) => output
            .error
            .as_ref()
            .is_some_and(|(_, error)| !is_connection_loss(&error.code)),
        Err(_) => run_needs_transaction_probe(result),
    }
}

pub(super) struct QueryCancellation {
    sender: oneshot::Sender<()>,
    run: QueryRun,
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
    pub(super) source: QuerySource,
}

pub(super) struct ExecuteQueryMultiArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) sql: String,
    pub(super) schema: Option<String>,
    pub(super) session_id: Option<String>,
    pub(super) source: QuerySource,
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

/// Report each statement a script starts. Progress is advisory: when the event
/// queue is full the report is dropped, never the result.
fn statement_progress(
    request_id: RuntimeRequestId,
    event_tx: mpsc::Sender<RuntimeEvent>,
) -> db_pro_core::application::QueryProgress {
    Arc::new(move |statement_index| {
        if let Err(error) = event_tx.try_send(RuntimeEvent::QueryStatementStarted {
            request_id,
            statement_index,
        }) {
            tracing::debug!(request_id = request_id.0, %error, "statement progress was not delivered");
        }
    })
}

/// How long a cancelled statement may take to answer. Its real outcome is worth the wait: it
/// goes to history, and a statement that finished first is not reported as cancelled.
const CANCEL_SETTLE_TIME: std::time::Duration = std::time::Duration::from_secs(2);

/// Waits for `run`, or after a cancel request for at most [`CANCEL_SETTLE_TIME`]; `None` means
/// the database never answered.
async fn run_until_cancelled<T>(
    run: impl std::future::Future<Output = T>,
    cancelled: oneshot::Receiver<()>,
) -> Option<T> {
    tokio::pin!(run);
    tokio::select! {
        result = &mut run => return Some(result),
        signal = cancelled => {
            if signal.is_err() {
                // The sender was dropped without confirming a cancel: the statement is still
                // running normally, so keep waiting for it instead of entering the short
                // post-cancel grace period below.
                return Some(run.await);
            }
        }
    }
    tokio::time::timeout(CANCEL_SETTLE_TIME, run).await.ok()
}

/// Whether a cancelled script ended early. An unknown commit outcome is reported as it is,
/// because the user has to check it.
fn script_was_stopped(result: &Result<db_pro_core::application::MultiQueryResult, DbErrorDto>) -> bool {
    match result {
        Ok(output) => output
            .error
            .as_ref()
            .is_some_and(|(_, error)| !error.final_outcome_unknown()),
        Err(_) => true,
    }
}

/// Ask the server what is left of the tab's transaction after a run that did not
/// succeed, so the editor never shows a state it only guessed.
async fn report_session_transaction(
    request_id: RuntimeRequestId,
    query_api: &QueryApi,
    connection_id: &str,
    session_id: Option<&str>,
    event_tx: &mpsc::Sender<RuntimeEvent>,
) {
    if session_id.is_none() {
        return;
    }
    let state = db_pro_core::application::with_query_session(session_id, query_api.session_transaction(connection_id));
    let state = match tokio::time::timeout(TRANSACTION_STATE_TIMEOUT, state).await {
        Ok(Ok(state)) => state,
        Ok(Err(error)) => {
            tracing::debug!(request_id = request_id.0, code = %error.code, "transaction state is not known");
            SessionTransaction::Unknown
        }
        Err(_) => SessionTransaction::Unknown,
    };
    let _ = event_tx
        .send(RuntimeEvent::SessionTransaction { request_id, state })
        .await;
}

impl Worker {
    /// Makes the request cancellable; the receiver fires once the database accepted the cancel.
    fn register_query_cancellation(
        &self,
        request_id: RuntimeRequestId,
        connection_id: &str,
        run: &QueryRun,
    ) -> oneshot::Receiver<()> {
        let (sender, cancelled) = oneshot::channel();
        let cancellation = QueryCancellation {
            sender,
            run: run.clone(),
            query_api: self.runtime.query_api(),
            connection_id: connection_id.to_owned(),
        };
        self.query_cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(request_id, cancellation);
        cancelled
    }

    pub(super) fn execute_query(&self, args: ExecuteQueryArgs) {
        let ExecuteQueryArgs {
            request_id,
            connection_id,
            sql,
            params,
            max_rows,
            schema,
            session_id,
            source,
        } = args;
        let run = QueryRun::new(source);
        let query_api = self.runtime.query_api();
        let cancel_rx = self.register_query_cancellation(request_id, &connection_id, &run);
        let event_tx = self.event_tx.clone();
        let query_cancellations = Arc::clone(&self.query_cancellations);
        tokio::spawn(async move {
            let started = std::time::Instant::now();
            let execution = with_query_session(
                session_id.as_deref(),
                query_api.execute_page_with_params(&connection_id, &sql, &params, None, schema.as_deref(), max_rows),
            );
            let result = match run_until_cancelled(with_query_run(run.clone(), execution), cancel_rx).await {
                Some(Err(_)) if run.is_cancel_requested() => Err(DbError::QueryCancelled.into()),
                Some(result) => result,
                None => {
                    let abandoned =
                        query_api.record_abandoned(&connection_id, &sql, schema.as_deref(), started.elapsed());
                    with_query_run(run, abandoned).await;
                    Err(DbError::QueryCancelled.into())
                }
            };
            if run_needs_transaction_probe(&result) {
                report_session_transaction(request_id, &query_api, &connection_id, session_id.as_deref(), &event_tx)
                    .await;
            }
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
            source,
        } = args;
        let run = QueryRun::new(source);
        let query_api = self.runtime.query_api();
        let cancel_rx = self.register_query_cancellation(request_id, &connection_id, &run);
        let event_tx = self.event_tx.clone();
        let query_cancellations = Arc::clone(&self.query_cancellations);
        let progress = statement_progress(request_id, event_tx.clone());
        tokio::spawn(async move {
            let started = std::time::Instant::now();
            let execution = with_query_session(
                session_id.as_deref(),
                with_query_progress(
                    progress,
                    query_api.execute_multi(&connection_id, &sql, None, schema.as_deref()),
                ),
            );
            let result = match run_until_cancelled(with_query_run(run.clone(), execution), cancel_rx).await {
                Some(result) if run.is_cancel_requested() && script_was_stopped(&result) => {
                    Err(DbError::QueryCancelled.into())
                }
                Some(result) => result,
                None => {
                    let abandoned =
                        query_api.record_abandoned(&connection_id, &sql, schema.as_deref(), started.elapsed());
                    with_query_run(run, abandoned).await;
                    Err(DbError::QueryCancelled.into())
                }
            };
            if script_needs_transaction_probe(&result) {
                report_session_transaction(request_id, &query_api, &connection_id, session_id.as_deref(), &event_tx)
                    .await;
            }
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
        let query_api = self.runtime.query_api();
        let run = QueryRun::new(QuerySource::Editor);
        let cancel_rx = self.register_query_cancellation(request_id, &connection_id, &run);
        let event_tx = self.event_tx.clone();
        let query_cancellations = Arc::clone(&self.query_cancellations);
        tokio::spawn(async move {
            let explain = with_query_session(
                session_id.as_deref(),
                query_api.explain(&connection_id, &sql, &params, analyze, schema.as_deref()),
            );
            let result = match run_until_cancelled(explain, cancel_rx).await {
                Some(Err(_)) if run.is_cancel_requested() => Err(DbError::QueryCancelled.into()),
                Some(result) => result,
                None => Err(DbError::QueryCancelled.into()),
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

    /// The request stays registered until the database accepts the cancel, so a transient
    /// refusal can be retried.
    pub(super) async fn cancel_query(&self, request_id: RuntimeRequestId) {
        cancel_query_by_id(Arc::clone(&self.query_cancellations), self.event_tx.clone(), request_id).await;
    }
}

/// Restores `QueryRun`'s cancel flag if `cancel_query_by_id` is abandoned mid-await.
struct WithdrawCancelOnDrop {
    run: QueryRun,
    armed: bool,
}

impl Drop for WithdrawCancelOnDrop {
    fn drop(&mut self) {
        if self.armed {
            self.run.withdraw_cancel();
        }
    }
}

pub(super) async fn cancel_query_by_id(
    query_cancellations: QueryCancelMap,
    event_tx: mpsc::Sender<RuntimeEvent>,
    request_id: RuntimeRequestId,
) {
    let Some((run, query_api, connection_id)) = query_cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&request_id)
        .map(|entry| (entry.run.clone(), entry.query_api.clone(), entry.connection_id.clone()))
    else {
        return;
    };
    run.request_cancel();
    let mut withdraw_guard = WithdrawCancelOnDrop {
        run: run.clone(),
        armed: true,
    };
    match query_api.cancel(&connection_id).await {
        Ok(()) => {
            withdraw_guard.armed = false;
            let accepted = query_cancellations
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&request_id);
            if let Some(accepted) = accepted {
                let _ = accepted.sender.send(());
            }
        }
        Err(error) => {
            withdraw_guard.armed = false;
            run.withdraw_cancel();
            tracing::warn!(
                request_id = request_id.0,
                code = %error.code,
                "query cancellation was not applied"
            );
            if event_tx
                .send(RuntimeEvent::Failed {
                    request_id,
                    message: format!("query cancellation failed: {}", error.message),
                })
                .await
                .is_err()
            {
                tracing::debug!(
                    request_id = request_id.0,
                    "the UI closed before the query cancellation failure was delivered"
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/query_tests.rs"]
mod tests;
