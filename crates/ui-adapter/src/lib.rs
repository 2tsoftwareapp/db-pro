//! Framework-neutral mapping between UI protocol messages and runtime commands/events.

use db_pro_core::application::sql_builder::{FilterOp, SortClause, SortDir, TableFilter};
use db_pro_core::domain::query::CellValue;
use db_pro_protocol::*;
use db_pro_runtime::{RuntimeCommand, RuntimeEvent, RuntimeRequestId};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use tokio::runtime::Handle;

#[path = "translate/mod.rs"]
mod translate;

pub use translate::draft_to_domain;
pub use translate::{translate_command, translate_event};

/// Forwards protocol commands to the runtime, ignoring commands handled by a
/// frontend adapter such as native file pickers.
pub fn dispatch_command(
    command: UiCommand,
    runtime_tx: &tokio::sync::mpsc::Sender<RuntimeCommand>,
    runtime_handle: &Handle,
) -> bool {
    let Some(command) = translate_command(command) else {
        return true;
    };
    runtime_handle.block_on(runtime_tx.send(command)).is_ok()
}

/// Runs the generic command forwarder on a dedicated thread so UI updates never
/// block while the runtime channel applies backpressure.
pub fn spawn_command_pump(
    command_rx: Receiver<UiCommand>,
    runtime_tx: tokio::sync::mpsc::Sender<RuntimeCommand>,
    runtime_handle: Handle,
) -> JoinHandle<()> {
    thread::spawn(move || {
        while let Ok(command) = command_rx.recv() {
            if !dispatch_command(command, &runtime_tx, &runtime_handle) {
                break;
            }
        }
    })
}

/// Translates runtime events into protocol events and preserves bounded-channel
/// backpressure until the UI consumes them or disconnects.
pub fn spawn_event_pump(
    mut runtime_rx: tokio::sync::mpsc::Receiver<RuntimeEvent>,
    event_tx: SyncSender<UiEvent>,
    runtime_handle: Handle,
) -> tokio::task::JoinHandle<()> {
    runtime_handle.spawn(async move {
        while let Some(event) = runtime_rx.recv().await {
            if let Some(event) = translate_event(event) {
                if !send_ui_event_with_backpressure(&event_tx, event).await {
                    break;
                }
            }
        }
    })
}

async fn send_ui_event_with_backpressure(event_tx: &SyncSender<UiEvent>, mut event: UiEvent) -> bool {
    loop {
        match event_tx.try_send(event) {
            Ok(()) => return true,
            Err(TrySendError::Disconnected(_)) => return false,
            Err(TrySendError::Full(next_event)) => {
                event = next_event;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    }
}
