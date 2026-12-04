//! Per-connection session monitoring: snapshot, query cancel and backend terminate.

use db_pro_core::domain::monitoring::{MonitorSession, MonitoringSnapshot, StatStatementSort};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent};
use gpui_kit::Context;

mod view;

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";

#[derive(Clone, Copy, PartialEq, Eq)]
enum BackendAction {
    Cancel,
    Terminate,
}

pub(crate) struct MonitoringPanel {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    snapshot: Option<MonitoringSnapshot>,
    snapshot_request: Option<RequestId>,
    action_request: Option<RequestId>,
    confirmation: Option<(BackendAction, MonitorSession)>,
    active_only: bool,
    notice: Option<String>,
    error: Option<String>,
}

impl MonitoringPanel {
    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        Self {
            bridge,
            connection,
            snapshot: None,
            snapshot_request: None,
            action_request: None,
            confirmation: None,
            active_only: true,
            notice: None,
            error: None,
        }
    }

    /// Loads the first snapshot when the panel is shown; later reloads are explicit.
    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.snapshot.is_none() {
            self.refresh(cx);
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.snapshot_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::MonitoringSnapshot {
            request_id,
            connection_id: self.connection.id.clone(),
            sort: StatStatementSort::TotalTime,
        };
        self.error = None;
        match self.bridge.send(command) {
            Ok(()) => self.snapshot_request = Some(request_id),
            Err(_) => self.error = Some(CHANNEL_CLOSED.to_owned()),
        }
        cx.notify();
    }

    /// Cancel and terminate exist only for PostgreSQL backends.
    fn supports_backend_actions(&self) -> bool {
        self.connection.driver == "PostgreSQL"
    }

    fn request_confirmation(&mut self, action: BackendAction, session: MonitorSession, cx: &mut Context<Self>) {
        self.confirmation = Some((action, session));
        self.notice = None;
        cx.notify();
    }

    fn dismiss_confirmation(&mut self, cx: &mut Context<Self>) {
        self.confirmation = None;
        cx.notify();
    }

    fn confirm_action(&mut self, cx: &mut Context<Self>) {
        let Some((action, session)) = self.confirmation.take() else {
            return;
        };
        // The runtime compares backend_start to reject a reused PID.
        let Some(expected_backend_start) = session.backend_start else {
            self.error = Some("This session has no start time; refresh and try again.".to_owned());
            cx.notify();
            return;
        };
        let request_id = self.bridge.next_request_id();
        let connection_id = self.connection.id.clone();
        let backend_id = session.backend_id;
        let command = match action {
            BackendAction::Cancel => UiCommand::MonitoringCancelBackend {
                request_id,
                connection_id,
                backend_id,
                expected_backend_start,
            },
            BackendAction::Terminate => UiCommand::MonitoringTerminateBackend {
                request_id,
                connection_id,
                backend_id,
                expected_backend_start,
            },
        };
        self.error = None;
        match self.bridge.send(command) {
            Ok(()) => self.action_request = Some(request_id),
            Err(_) => self.error = Some(CHANNEL_CLOSED.to_owned()),
        }
        cx.notify();
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::MonitoringSnapshotLoaded {
                request_id, snapshot, ..
            } if self.snapshot_request == Some(*request_id) => {
                self.snapshot_request = None;
                self.snapshot = Some(snapshot.clone());
                true
            }
            UiEvent::MonitoringActionCompleted {
                request_id,
                action,
                backend_id,
                succeeded,
            } if self.action_request == Some(*request_id) => {
                self.action_request = None;
                self.notice = Some(if *succeeded {
                    format!("{action} sent to backend {backend_id}.")
                } else {
                    format!("Backend {backend_id} did not accept {action}; it may have already ended.")
                });
                self.refresh(cx);
                true
            }
            UiEvent::QueryFailed { request_id, message } => self.on_failure(*request_id, message),
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }

    fn on_failure(&mut self, request_id: RequestId, message: &str) -> bool {
        if self.snapshot_request == Some(request_id) {
            self.snapshot_request = None;
        } else if self.action_request == Some(request_id) {
            self.action_request = None;
        } else {
            return false;
        }
        self.error = Some(message.to_owned());
        true
    }
}
