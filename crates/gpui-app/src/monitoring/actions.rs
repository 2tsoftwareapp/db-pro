use db_pro_core::domain::monitoring::{MaintenanceAction, MonitorSession, StatStatementSort};
use db_pro_protocol::UiCommand;
use gpui_kit::Context;

use super::{BackendAction, MonitoringConfirmation, MonitoringPanel};

impl MonitoringPanel {
    pub(super) fn request_confirmation(
        &mut self,
        action: BackendAction,
        session: MonitorSession,
        cx: &mut Context<Self>,
    ) {
        self.confirmation = Some(MonitoringConfirmation::Backend {
            action,
            session: Box::new(session),
        });
        self.notice = None;
        cx.notify();
    }

    pub(super) fn dismiss_confirmation(&mut self, cx: &mut Context<Self>) {
        self.confirmation = None;
        cx.notify();
    }

    pub(super) fn confirm_action(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.confirmation.clone() else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        let connection_id = self.connection.id.clone();
        let command = match pending {
            MonitoringConfirmation::Backend { action, session } => {
                // The runtime compares backend_start to reject a reused PID.
                let Some(expected_backend_start) = session.backend_start else {
                    self.error = Some("This session has no start time; refresh and try again.".to_owned());
                    cx.notify();
                    return;
                };
                let backend_id = session.backend_id;
                match action {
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
                }
            }
            MonitoringConfirmation::Maintenance { action, schema, table } => UiCommand::MonitoringMaintenance {
                request_id,
                connection_id,
                schema,
                table,
                action,
                confirmed: true,
            },
            MonitoringConfirmation::ResetStatements => UiCommand::MonitoringResetStatStatements {
                request_id,
                connection_id,
                confirmed: true,
            },
        };
        if self.send_action_request(request_id, command, cx) {
            self.confirmation = None;
            cx.notify();
        }
    }

    fn send_action_request(
        &mut self,
        request_id: db_pro_protocol::RequestId,
        command: UiCommand,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.action_request.is_some() {
            self.error = Some("Another monitoring action is already running.".to_owned());
            cx.notify();
            return false;
        }
        if !self.dispatch(command) {
            cx.notify();
            return false;
        }
        self.action_request = Some(request_id);
        self.notice = None;
        cx.notify();
        true
    }

    pub(super) fn request_maintenance(&mut self, action: MaintenanceAction, cx: &mut Context<Self>) {
        if !self.supports_maintenance() {
            self.error = Some(format!(
                "VACUUM/ANALYZE maintenance is supported for PostgreSQL and SQLite. {} connections are not supported.",
                self.connection.driver,
            ));
            cx.notify();
            return;
        }
        let schema = non_empty(Self::input_value(&self.maintenance_schema, cx));
        let table = non_empty(Self::input_value(&self.maintenance_table, cx));
        if schema.is_some() != table.is_some() {
            self.error = Some("Maintenance needs both schema and table, or neither for the whole database.".to_owned());
            cx.notify();
            return;
        }
        if self.connection.driver == "SQLite" && table.is_some() && action != MaintenanceAction::Analyze {
            self.error = Some(
                "SQLite VACUUM does not support a table target; clear schema and table or use ANALYZE.".to_owned(),
            );
            cx.notify();
            return;
        }
        self.confirmation = Some(MonitoringConfirmation::Maintenance { action, schema, table });
        self.notice = None;
        self.error = None;
        cx.notify();
    }

    pub(super) fn change_workload_sort(&mut self, sort: StatStatementSort, cx: &mut Context<Self>) {
        if !self.supports_workload() {
            self.error = Some(format!(
                "pg_stat_statements is PostgreSQL-only. {} connections are not supported.",
                self.connection.driver,
            ));
            cx.notify();
            return;
        }
        if self.workload_request.is_some() || (sort == self.stat_sort && self.workload.is_some()) {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::MonitoringStatStatements {
            request_id,
            connection_id: self.connection.id.clone(),
            sort,
            limit: 100,
        };
        if self.dispatch(command) {
            self.workload_request = Some(request_id);
            self.notice = None;
        }
        cx.notify();
    }

    pub(super) fn request_reset_statistics(&mut self, cx: &mut Context<Self>) {
        if !self.supports_workload() {
            self.error = Some(format!(
                "Resetting pg_stat_statements is PostgreSQL-only. {} connections are not supported.",
                self.connection.driver,
            ));
            cx.notify();
            return;
        }
        self.confirmation = Some(MonitoringConfirmation::ResetStatements);
        self.notice = None;
        cx.notify();
    }
}

fn non_empty(value: String) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}
