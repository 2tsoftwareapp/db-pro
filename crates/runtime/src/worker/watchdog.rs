//! Watches the command loop, which runs most commands one at a time: a handler that never
//! finishes would otherwise block every later command.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::future::Future;
use std::time::Duration;

use tokio::sync::mpsc;

use super::{RuntimeCommand, RuntimeEvent};

pub(super) const STALLED_AFTER: Duration = Duration::from_secs(60);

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
/// `AbandonStalledCommand` drops the handler. Commands that arrive meanwhile wait in `queued`.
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
    stalled_after: Duration,
) -> Option<T> {
    tokio::pin!(work);
    let deadline = tokio::time::sleep(stalled_after);
    tokio::pin!(deadline);
    let mut stalled = false;
    let mut open = true;
    let (output, abandoned) = loop {
        tokio::select! {
            biased;
            output = &mut work => break (Some(output), false),
            command = command_rx.recv(), if open => match command {
                Some(RuntimeCommand::AbandonStalledCommand { .. }) if stalled => break (None, true),
                Some(RuntimeCommand::AbandonStalledCommand { .. }) => {}
                Some(command) => queued.push_back(command),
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
