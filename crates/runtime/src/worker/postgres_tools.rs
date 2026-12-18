use super::*;

pub(super) struct CreateFdwServerArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) name: String,
    pub(super) fdw: String,
    pub(super) host: String,
    pub(super) dbname: String,
    pub(super) port: String,
    pub(super) confirmed: bool,
}

pub(super) struct DropFdwServerArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) name: String,
    pub(super) cascade: bool,
    pub(super) confirmed: bool,
}

pub(super) struct CreateEventTriggerArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) name: String,
    pub(super) event: String,
    pub(super) function_ref: String,
    pub(super) tags_csv: String,
    pub(super) confirmed: bool,
}

pub(super) struct AlterEventTriggerArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) name: String,
    pub(super) mode: String,
    pub(super) confirmed: bool,
}

impl Worker {
    pub(super) fn list_fdw_inventory(&self, request_id: RuntimeRequestId, connection_id: String) {
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api.list_fdw_inventory(&connection_id).await {
                Ok(inventory) => RuntimeEvent::FdwInventoryLoaded {
                    request_id,
                    connection_id,
                    inventory,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn create_fdw_server(&self, args: CreateFdwServerArgs) {
        let CreateFdwServerArgs {
            request_id,
            connection_id,
            name,
            fdw,
            host,
            dbname,
            port,
            confirmed,
        } = args;
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api
                .create_fdw_server(&connection_id, &name, &fdw, &host, &dbname, &port, confirmed)
                .await
            {
                Ok(()) => RuntimeEvent::FdwActionCompleted {
                    request_id,
                    action: "create_server",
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

    pub(super) fn drop_fdw_server(&self, args: DropFdwServerArgs) {
        let DropFdwServerArgs {
            request_id,
            connection_id,
            name,
            cascade,
            confirmed,
        } = args;
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api
                .drop_fdw_server(&connection_id, &name, cascade, confirmed)
                .await
            {
                Ok(()) => RuntimeEvent::FdwActionCompleted {
                    request_id,
                    action: "drop_server",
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

    pub(super) fn list_replication_inventory(&self, request_id: RuntimeRequestId, connection_id: String) {
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api.list_replication_inventory(&connection_id).await {
                Ok(inventory) => RuntimeEvent::ReplicationInventoryLoaded {
                    request_id,
                    connection_id,
                    inventory,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn create_publication_all(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    ) {
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api
                .create_publication_all(&connection_id, &name, confirmed)
                .await
            {
                Ok(()) => RuntimeEvent::ReplicationActionCompleted {
                    request_id,
                    action: "create_publication",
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

    pub(super) fn drop_publication(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    ) {
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api.drop_publication(&connection_id, &name, confirmed).await {
                Ok(()) => RuntimeEvent::ReplicationActionCompleted {
                    request_id,
                    action: "drop_publication",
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

    pub(super) fn drop_subscription(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    ) {
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api.drop_subscription(&connection_id, &name, confirmed).await {
                Ok(()) => RuntimeEvent::ReplicationActionCompleted {
                    request_id,
                    action: "drop_subscription",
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

    pub(super) fn list_event_triggers(&self, request_id: RuntimeRequestId, connection_id: String) {
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api.list_event_triggers(&connection_id).await {
                Ok(inventory) => RuntimeEvent::EventTriggerInventoryLoaded {
                    request_id,
                    connection_id,
                    inventory,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn create_event_trigger(&self, args: CreateEventTriggerArgs) {
        let CreateEventTriggerArgs {
            request_id,
            connection_id,
            name,
            event,
            function_ref,
            tags_csv,
            confirmed,
        } = args;
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api
                .create_event_trigger(&connection_id, &name, &event, &function_ref, &tags_csv, confirmed)
                .await
            {
                Ok(()) => RuntimeEvent::EventTriggerActionCompleted {
                    request_id,
                    action: "create",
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

    pub(super) fn drop_event_trigger(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        confirmed: bool,
    ) {
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api.drop_event_trigger(&connection_id, &name, confirmed).await {
                Ok(()) => RuntimeEvent::EventTriggerActionCompleted {
                    request_id,
                    action: "drop",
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

    pub(super) fn alter_event_trigger(&self, args: AlterEventTriggerArgs) {
        let AlterEventTriggerArgs {
            request_id,
            connection_id,
            name,
            mode,
            confirmed,
        } = args;
        let postgres_api = self.runtime.postgres_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match postgres_api
                .alter_event_trigger(&connection_id, &name, &mode, confirmed)
                .await
            {
                Ok(()) => RuntimeEvent::EventTriggerActionCompleted {
                    request_id,
                    action: "alter",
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
