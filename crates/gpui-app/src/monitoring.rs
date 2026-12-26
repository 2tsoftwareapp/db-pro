//! Per-connection monitoring: sessions, maintenance and statement workload.

use std::collections::HashSet;

use db_pro_core::domain::monitoring::{
    MaintenanceAction, MonitorSession, MonitoringSnapshot, StatStatementSort, StatStatementsSnapshot,
};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};

mod actions;
mod filters;
mod maintenance_view;
mod sections;
mod view;
mod workload_view;

use filters::SessionStateFilter;

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";

#[derive(Clone, Copy, PartialEq, Eq)]
enum BackendAction {
    Cancel,
    Terminate,
}

#[derive(Clone, PartialEq)]
enum MonitoringConfirmation {
    Backend {
        action: BackendAction,
        session: Box<MonitorSession>,
    },
    Maintenance {
        action: MaintenanceAction,
        schema: Option<String>,
        table: Option<String>,
    },
    ResetStatements,
}

pub(crate) struct MonitoringPanel {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    snapshot: Option<MonitoringSnapshot>,
    workload: Option<StatStatementsSnapshot>,
    workload_previous: Option<StatStatementsSnapshot>,
    snapshot_request: Option<RequestId>,
    workload_request: Option<RequestId>,
    action_request: Option<RequestId>,
    confirmation: Option<MonitoringConfirmation>,
    session_filter: SessionStateFilter,
    stat_sort: StatStatementSort,
    maintenance_schema: Option<Entity<InputState>>,
    maintenance_table: Option<Entity<InputState>>,
    workload_filter: Option<Entity<InputState>>,
    input_subscriptions: Vec<Subscription>,
    notice: Option<String>,
    error: Option<String>,
}

impl MonitoringPanel {
    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        Self {
            bridge,
            connection,
            snapshot: None,
            workload: None,
            workload_previous: None,
            snapshot_request: None,
            workload_request: None,
            action_request: None,
            confirmation: None,
            session_filter: SessionStateFilter::default(),
            stat_sort: StatStatementSort::TotalTime,
            maintenance_schema: None,
            maintenance_table: None,
            workload_filter: None,
            input_subscriptions: Vec::new(),
            notice: None,
            error: None,
        }
    }

    pub(crate) fn mutation_busy(&self) -> bool {
        self.action_request.is_some()
    }

    /// Loads the first snapshot when the panel is shown; later reloads are explicit.
    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.snapshot.is_none() {
            self.refresh(cx);
        }
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Self::ensure_input_slot(
            &mut self.maintenance_schema,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Schema (optional)"),
        );
        Self::ensure_input_slot(
            &mut self.maintenance_table,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Table (optional)"),
        );
        Self::ensure_input_slot(
            &mut self.workload_filter,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Filter query, database or user"),
        );
    }

    fn ensure_input_slot(
        slot: &mut Option<Entity<InputState>>,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Self>,
        build: impl FnOnce(&mut Window, &mut Context<InputState>) -> InputState,
    ) {
        if slot.is_none() {
            let state = cx.new(|cx| build(window, cx));
            let subscription = cx.subscribe(&state, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            *slot = Some(state);
            subscriptions.push(subscription);
        }
    }

    fn input_value(input: &Option<Entity<InputState>>, cx: &App) -> String {
        input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.snapshot_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::MonitoringSnapshot {
            request_id,
            connection_id: self.connection.id.clone(),
            sort: self.stat_sort,
        };
        if self.dispatch(command) {
            self.snapshot_request = Some(request_id);
        }
        cx.notify();
    }

    fn dispatch(&mut self, command: UiCommand) -> bool {
        self.error = None;
        match self.bridge.send(command) {
            Ok(()) => true,
            Err(_) => {
                self.error = Some(CHANNEL_CLOSED.to_owned());
                false
            }
        }
    }

    /// Cancel and terminate exist only for PostgreSQL backends.
    fn supports_backend_actions(&self) -> bool {
        self.connection.driver == "PostgreSQL"
    }

    /// Backend ids currently waiting on a lock in the latest snapshot.
    pub(super) fn waiting_backend_ids(&self) -> HashSet<i64> {
        self.snapshot
            .as_ref()
            .map(|snapshot| filters::waiting_backend_ids(&snapshot.locks))
            .unwrap_or_default()
    }

    fn supports_maintenance(&self) -> bool {
        matches!(self.connection.driver.as_str(), "PostgreSQL" | "SQLite")
    }

    fn supports_workload(&self) -> bool {
        self.connection.driver == "PostgreSQL"
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::MonitoringSnapshotLoaded {
                request_id,
                connection_id,
                snapshot,
            } if self.snapshot_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.snapshot_request = None;
                let sort_is_current = match snapshot.workload.as_ref() {
                    Some(workload) => workload.sort == self.stat_sort,
                    None => true,
                };
                if self.workload_request.is_none() && sort_is_current {
                    self.workload_previous = self.workload.clone();
                    self.workload = snapshot.workload.clone();
                }
                self.snapshot = Some(snapshot.clone());
                true
            }
            UiEvent::MonitoringWorkloadLoaded {
                request_id,
                connection_id,
                workload,
            } if self.workload_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.workload_request = None;
                self.stat_sort = workload.sort;
                self.workload_previous = self.workload.clone();
                self.workload = Some(workload.clone());
                true
            }
            UiEvent::MonitoringActionCompleted {
                request_id,
                action,
                backend_id,
                succeeded,
            } if self.action_request == Some(*request_id) => {
                self.action_request = None;
                self.notice = Some(action_notice(action, *backend_id, *succeeded));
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
        let mut handled = false;
        if self.snapshot_request == Some(request_id) {
            self.snapshot_request = None;
            handled = true;
        }
        if self.workload_request == Some(request_id) {
            self.workload_request = None;
            handled = true;
        }
        if self.action_request == Some(request_id) {
            self.action_request = None;
            handled = true;
        }
        if handled {
            self.error = Some(message.to_owned());
        }
        handled
    }
}

fn action_notice(action: &str, backend_id: i64, succeeded: bool) -> String {
    match (action, succeeded) {
        ("maintenance", true) => "Maintenance completed.".to_owned(),
        ("maintenance", false) => "Maintenance did not complete.".to_owned(),
        ("reset_stat_statements", true) => "pg_stat_statements statistics were reset.".to_owned(),
        ("reset_stat_statements", false) => "pg_stat_statements statistics were not reset.".to_owned(),
        (_, true) => format!("{action} sent to backend {backend_id}."),
        (_, false) => format!("Backend {backend_id} did not accept {action}; it may have already ended."),
    }
}

fn maintenance_target_label(schema: &Option<String>, table: &Option<String>) -> String {
    match (schema, table) {
        (Some(schema), Some(table)) => format!("`{schema}.{table}`"),
        _ => "the entire database".to_owned(),
    }
}
