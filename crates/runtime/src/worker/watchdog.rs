//! Watches the command loop, which runs most commands one at a time: a handler that never
//! finishes would otherwise block every later command.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;

use super::{
    backup, connection, query, CancelMap, ConnectionTestCancelMap, QueryCancelMap, RuntimeCommand, RuntimeEvent,
    RuntimeRequestId,
};

pub(super) const STALLED_AFTER: Duration = Duration::from_secs(60);

/// Shared cancellation maps so `supervise` can forward cancel commands while another handler is stuck.
pub(super) struct CancelHandles {
    pub(super) cancellations: CancelMap,
    pub(super) query_cancellations: QueryCancelMap,
    pub(super) connection_test_cancellations: ConnectionTestCancelMap,
    pub(super) event_tx: mpsc::Sender<RuntimeEvent>,
}

impl CancelHandles {
    fn cancel_operation(&self, request_id: RuntimeRequestId) {
        backup::cancel_operation_by_id(&self.cancellations, request_id);
    }

    fn cancel_test_connection(&self, request_id: RuntimeRequestId) {
        connection::cancel_test_connection_by_id(&self.connection_test_cancellations, request_id);
    }

    fn spawn_cancel_query(&self, request_id: RuntimeRequestId) {
        let query_cancellations = Arc::clone(&self.query_cancellations);
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            query::cancel_query_by_id(query_cancellations, event_tx, request_id).await;
        });
    }
}

/// The variant name of `command`. Stops the formatting there, so that no field (a password
/// among them) is ever written anywhere.
pub(super) fn command_name(command: &RuntimeCommand) -> String {
    struct Name(String);
    impl std::fmt::Write for Name {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            match text.find(|c: char| !c.is_ascii_alphanumeric()) {
                Some(end) => {
                    self.0.push_str(&text[..end]);
                    Err(std::fmt::Error)
                }
                None => {
                    self.0.push_str(text);
                    Ok(())
                }
            }
        }
    }
    let mut name = Name(String::new());
    // The error is how formatting is stopped.
    write!(name, "{command:?}").ok();
    name.0
}

/// Runs `work`, the handler of one command. After `stalled_after` it says so, and from then on
/// `AbandonStalledCommand` drops the handler. Commands that arrive meanwhile wait in `queued`
/// up to `command_rx`'s capacity; excess request commands are rejected with `Failed` instead of
/// growing `queued` or disabling `recv`, so abandon and cancel commands are never starved.
///
/// Returns `None` when the handler was abandoned. Dropping it rolls back an open transaction,
/// but a statement already sent to a server may still take effect.
///
/// A handler that blocks its thread without yielding cannot be detected or dropped here.
pub(super) async fn supervise<T>(
    work: impl Future<Output = T>,
    operation: &str,
    command_rx: &mut mpsc::Receiver<RuntimeCommand>,
    queued: &mut VecDeque<RuntimeCommand>,
    event_tx: &mpsc::Sender<RuntimeEvent>,
    cancels: &CancelHandles,
    stalled_after: Duration,
) -> Option<T> {
    tokio::pin!(work);
    let deadline = tokio::time::sleep(stalled_after);
    tokio::pin!(deadline);
    let max_queued = command_rx.max_capacity().max(1);
    let mut stalled = false;
    let mut open = true;
    let (output, abandoned) = loop {
        tokio::select! {
            biased;
            output = &mut work => break (Some(output), false),
            command = command_rx.recv(), if open => match command {
                Some(RuntimeCommand::AbandonStalledCommand { .. }) if stalled => break (None, true),
                Some(RuntimeCommand::AbandonStalledCommand { .. }) => {}
                Some(RuntimeCommand::CancelOperation { request_id }) => cancels.cancel_operation(request_id),
                Some(RuntimeCommand::CancelTestConnection { request_id }) => cancels.cancel_test_connection(request_id),
                Some(RuntimeCommand::CancelQuery { request_id }) => cancels.spawn_cancel_query(request_id),
                Some(command) if queued.len() < max_queued || command.request_id().is_none() => {
                    queued.push_back(command);
                }
                Some(command) => {
                    if let Some(request_id) = command.request_id() {
                        let rejected = RuntimeEvent::Failed {
                            request_id,
                            message: format!(
                                "Worker queue is full while waiting on {operation}. Try again after it finishes."
                            ),
                        };
                        if event_tx.try_send(rejected).is_err() {
                            tracing::debug!(
                                request_id = request_id.0,
                                operation,
                                "could not deliver queue-full rejection event"
                            );
                        }
                    }
                }
                None => open = false,
            },
            () = &mut deadline, if !stalled => {
                let warning = RuntimeEvent::WorkerStalled { operation: operation.to_owned() };
                // Never wait here: a full event channel must not stop the handler being polled.
                match event_tx.try_send(warning) {
                    Ok(()) => stalled = true,
                    Err(_) => deadline.as_mut().reset(tokio::time::Instant::now() + Duration::from_secs(1)),
                }
                if stalled {
                    tracing::warn!(operation, "a command has not finished; later commands are waiting");
                }
            }
        }
    };
    if stalled {
        let recovered = RuntimeEvent::WorkerRecovered {
            operation: operation.to_owned(),
            abandoned,
        };
        if event_tx.send(recovered).await.is_err() {
            tracing::debug!("the UI closed before the worker recovered");
        }
    }
    output
}

#[cfg(test)]
#[path = "tests/watchdog_tests.rs"]
mod tests;
