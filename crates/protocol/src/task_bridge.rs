//! Bounded UI/runtime channel adapter.

use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc::{self, Receiver, Sender, SyncSender},
    Arc,
};

use super::{RequestId, UiCommand, UiEvent};

/// Protection metadata only. Credentials and key material never cross this boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UiSecretStorage {
    #[default]
    Unknown,
    OsKeyring,
    EncryptedFileWithKeyringKey,
    SessionOnly,
    DevFileFallback,
}

/// Small typed boundary between a native UI and asynchronous work. The receiver
/// is drained on the UI thread in bounded batches; an adapter forwards commands
/// to the async runtime worker.
pub struct TaskBridge {
    command_tx: Sender<UiCommand>,
    event_rx: Receiver<UiEvent>,
    secret_storage: Option<Box<dyn Fn() -> UiSecretStorage + Send + Sync>>,
    next_request_id: Arc<AtomicU64>,
}

/// Cloneable command/request handle for UI child components that share the
/// parent's runtime command stream without owning its event receiver.
#[derive(Clone)]
pub struct TaskBridgeSender {
    command_tx: Sender<UiCommand>,
    next_request_id: Arc<AtomicU64>,
}

impl TaskBridgeSender {
    pub fn next_request_id(&self) -> RequestId {
        next_id(&self.next_request_id)
    }

    pub fn send(&self, command: UiCommand) -> Result<(), Box<mpsc::SendError<UiCommand>>> {
        self.command_tx.send(command).map_err(Box::new)
    }
}

/// Maximum number of runtime events a UI surface applies in one update.
///
/// Keeping this bound at the UI boundary prevents a burst of backend results
/// from monopolising a render update. The caller schedules another update when
/// the batch reaches this limit.
pub const MAX_RUNTIME_EVENTS_PER_FRAME: usize = 64;

/// Capacity of the bounded adapter queue between the worker and UI.
pub(crate) const UI_EVENT_CHANNEL_CAPACITY: usize = 256;

impl Default for TaskBridge {
    fn default() -> Self {
        let (bridge, _command_rx, _event_tx) = Self::with_channels();
        bridge
    }
}

impl TaskBridge {
    /// The provider runs on the UI thread and must only sample in-memory state.
    pub fn set_secret_storage_provider(&mut self, provider: impl Fn() -> UiSecretStorage + Send + Sync + 'static) {
        self.secret_storage = Some(Box::new(provider));
    }

    pub fn secret_storage(&self) -> UiSecretStorage {
        self.secret_storage.as_ref().map(|status| status()).unwrap_or_default()
    }

    /// Build the UI-side bridge and expose its endpoints to a runtime adapter.
    /// The adapter is responsible for translating these messages to its async
    /// channel implementation.
    pub fn with_channels() -> (Self, Receiver<UiCommand>, SyncSender<UiEvent>) {
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::sync_channel(UI_EVENT_CHANNEL_CAPACITY);
        (Self::new(command_tx, event_rx), command_rx, event_tx)
    }

    pub fn new(command_tx: Sender<UiCommand>, event_rx: Receiver<UiEvent>) -> Self {
        Self {
            command_tx,
            event_rx,
            secret_storage: None,
            next_request_id: Arc::new(AtomicU64::new(1)),
        }
    }

    pub fn next_request_id(&self) -> RequestId {
        next_id(&self.next_request_id)
    }

    pub fn sender(&self) -> TaskBridgeSender {
        TaskBridgeSender {
            command_tx: self.command_tx.clone(),
            next_request_id: Arc::clone(&self.next_request_id),
        }
    }

    pub fn send(&self, command: UiCommand) -> Result<(), Box<mpsc::SendError<UiCommand>>> {
        self.command_tx.send(command).map_err(Box::new)
    }

    pub fn send_best_effort(&self, command: UiCommand) -> bool {
        if self.send(command).is_ok() {
            return true;
        }
        tracing::warn!("runtime command channel closed before command dispatch");
        false
    }

    pub fn drain_events(&self, limit: usize) -> impl Iterator<Item = UiEvent> + '_ {
        std::iter::from_fn(|| self.event_rx.try_recv().ok()).take(limit)
    }
}

fn next_id(counter: &AtomicU64) -> RequestId {
    let id = counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| Some(id.saturating_add(1)))
        .unwrap_or(u64::MAX);
    RequestId(id)
}
