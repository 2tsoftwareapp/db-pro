use super::*;

pub(super) struct MonitoringMaintenanceArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) schema: Option<String>,
    pub(super) table: Option<String>,
    pub(super) action: db_pro_core::domain::monitoring::MaintenanceAction,
    pub(super) confirmed: bool,
}

impl Worker {
    pub(super) fn monitoring_snapshot(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        sort: db_pro_core::domain::monitoring::StatStatementSort,
    ) {
        let monitoring_api = self.runtime.monitoring_api();
        let queries = self.runtime.query_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let result = match sort {
                db_pro_core::domain::monitoring::StatStatementSort::Advisor(target) => {
                    monitoring_api.advisor_snapshot(&connection_id, target, &queries).await
                }
                _ => monitoring_api.snapshot(&connection_id, sort).await,
            };
            let event = match result {
                Ok(snapshot) => RuntimeEvent::MonitoringSnapshotLoaded {
                    request_id,
                    connection_id,
                    snapshot: Box::new(snapshot),
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn monitoring_cancel_backend(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        backend_id: i64,
        expected_backend_start: String,
    ) {
        let monitoring_api = self.runtime.monitoring_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match monitoring_api
                .cancel_backend(&connection_id, backend_id, &expected_backend_start)
                .await
            {
                Ok(succeeded) => RuntimeEvent::MonitoringActionCompleted {
                    request_id,
                    action: "cancel",
                    backend_id,
                    succeeded,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn monitoring_terminate_backend(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        backend_id: i64,
        expected_backend_start: String,
    ) {
        let monitoring_api = self.runtime.monitoring_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match monitoring_api
                .terminate_backend(&connection_id, backend_id, &expected_backend_start)
                .await
            {
                Ok(succeeded) => RuntimeEvent::MonitoringActionCompleted {
                    request_id,
                    action: "terminate",
                    backend_id,
                    succeeded,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn monitoring_maintenance(&self, args: MonitoringMaintenanceArgs) {
        let MonitoringMaintenanceArgs {
            request_id,
            connection_id,
            schema,
            table,
            action,
            confirmed,
        } = args;
        let monitoring_api = self.runtime.monitoring_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match monitoring_api
                .run_maintenance(&connection_id, schema.as_deref(), table.as_deref(), action, confirmed)
                .await
            {
                Ok(()) => RuntimeEvent::MonitoringActionCompleted {
                    request_id,
                    action: "maintenance",
                    backend_id: 0,
                    succeeded: true,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn monitoring_stat_statements(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        sort: db_pro_core::domain::monitoring::StatStatementSort,
        limit: usize,
    ) {
        let monitoring_api = self.runtime.monitoring_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match monitoring_api.stat_statements(&connection_id, sort, limit).await {
                Ok(workload) => RuntimeEvent::MonitoringWorkloadLoaded {
                    request_id,
                    connection_id,
                    workload,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn monitoring_reset_stat_statements(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        confirmed: bool,
    ) {
        let monitoring_api = self.runtime.monitoring_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match monitoring_api.reset_stat_statements(&connection_id, confirmed).await {
                Ok(()) => RuntimeEvent::MonitoringActionCompleted {
                    request_id,
                    action: "reset_stat_statements",
                    backend_id: 0,
                    succeeded: true,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn audit_events_load(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        filter: db_pro_core::domain::audit::AuditFilter,
        limit: Option<usize>,
    ) {
        let audit_api = self.runtime.audit_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match audit_api.load_page(&connection_id, filter, limit).await {
                Ok(page) => RuntimeEvent::AuditPageLoaded {
                    request_id,
                    connection_id,
                    page,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn list_pg_settings(&self, request_id: RuntimeRequestId, connection_id: String) {
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api.list_pg_settings(&connection_id).await {
                Ok(snapshot) => RuntimeEvent::PgSettingsLoaded {
                    request_id,
                    connection_id,
                    snapshot,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn set_pg_setting_session(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        value: String,
    ) {
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api.set_pg_setting_session(&connection_id, &name, &value).await {
                Ok(()) => RuntimeEvent::PgSettingActionCompleted {
                    request_id,
                    action: "set",
                    name,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn reset_pg_setting_session(&self, request_id: RuntimeRequestId, connection_id: String, name: String) {
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api.reset_pg_setting_session(&connection_id, &name).await {
                Ok(()) => RuntimeEvent::PgSettingActionCompleted {
                    request_id,
                    action: "reset",
                    name,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }
}
