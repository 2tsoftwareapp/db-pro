use std::future::Future;

use super::*;

use super::agent_lifecycle::{
    cancel_agent_connection_backend, connection_has_active_agent_cancellation, invalidate_agent_runs_for_connection,
    revoke_agent_target_generations_for_connection,
};

impl Worker {
    pub(super) async fn list_connections(&self, request_id: RuntimeRequestId) {
        let event = match self.runtime.connection_api().list().await {
            Ok(connections) => RuntimeEvent::ConnectionsLoaded {
                request_id,
                connections,
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn load_connection_draft(&self, request_id: RuntimeRequestId, connection_id: String) {
        let event = match self.runtime.connection_api().get(&connection_id).await {
            Ok(Some(connection)) => RuntimeEvent::ConnectionDraftLoaded {
                request_id,
                connection_id,
                config: connection.config,
            },
            Ok(None) => RuntimeEvent::Failed {
                request_id,
                message: "Connection no longer exists".to_owned(),
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn create_connection(
        &self,
        request_id: RuntimeRequestId,
        config: db_pro_core::domain::connection::ConnectionConfig,
        password: String,
    ) {
        let event = match self.runtime.connection_api().create(config, &password).await {
            Ok(_) => RuntimeEvent::OperationCompleted {
                request_id,
                operation: "connection.created",
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn update_connection(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        config: db_pro_core::domain::connection::ConnectionConfig,
        password: Option<String>,
    ) {
        let mutation_states =
            revoke_agent_target_generations_for_connection(&self.agent_target_generations, &connection_id);
        let backend_cancel_error =
            if connection_has_active_agent_cancellation(&self.agent_cancellations, &connection_id) {
                // Revoke first so no newly published backend can start executing, then
                // signal the backend before dropping the task future erases its pid.
                cancel_agent_connection_backend(&self.runtime, &connection_id).await
            } else {
                None
            };
        for event in invalidate_agent_runs_for_connection(
            &self.agent_runs,
            &self.agent_cancellations,
            &connection_id,
            backend_cancel_error.as_deref(),
            &mutation_states,
        ) {
            let _ = self
                .event_tx
                .send(RuntimeEvent::AgentWorkflow { request_id, event })
                .await;
        }
        let event = match self
            .runtime
            .connection_api()
            .update(&connection_id, config, password.as_deref())
            .await
        {
            Ok(()) => RuntimeEvent::OperationCompleted {
                request_id,
                operation: "connection.updated",
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn delete_connection(&self, request_id: RuntimeRequestId, connection_id: String) {
        let mutation_states =
            revoke_agent_target_generations_for_connection(&self.agent_target_generations, &connection_id);
        let backend_cancel_error =
            if connection_has_active_agent_cancellation(&self.agent_cancellations, &connection_id) {
                // Revoke first so no newly published backend can start executing, then
                // signal the backend before dropping the task future erases its pid.
                cancel_agent_connection_backend(&self.runtime, &connection_id).await
            } else {
                None
            };
        for event in invalidate_agent_runs_for_connection(
            &self.agent_runs,
            &self.agent_cancellations,
            &connection_id,
            backend_cancel_error.as_deref(),
            &mutation_states,
        ) {
            let _ = self
                .event_tx
                .send(RuntimeEvent::AgentWorkflow { request_id, event })
                .await;
        }
        let event = match self.runtime.connection_api().delete(&connection_id).await {
            Ok(()) => RuntimeEvent::OperationCompleted {
                request_id,
                operation: "connection.deleted",
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) fn test_connection(
        &self,
        request_id: RuntimeRequestId,
        connection_id: Option<String>,
        config: db_pro_core::domain::connection::ConnectionConfig,
        password: String,
    ) {
        let (cancel_tx, cancel_rx) = oneshot::channel();
        self.connection_test_cancellations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(request_id, cancel_tx);
        let connection_api = self.runtime.connection_api();
        let event_tx = self.event_tx.clone();
        let cancellations = Arc::clone(&self.connection_test_cancellations);
        tokio::spawn(async move {
            let test = async {
                match &connection_id {
                    Some(id) => connection_api.test_with_secret(id, &config, &password).await,
                    None => connection_api.test(&config, &password).await,
                }
            };
            let result = await_test_or_cancel(test, cancel_rx).await;
            cancellations
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&request_id);
            if let Some(result) = result {
                let event = match result {
                    Ok(()) => RuntimeEvent::OperationCompleted {
                        request_id,
                        operation: "connection.tested",
                    },
                    Err(error) => {
                        tracing::warn!(
                            request_id = request_id.0,
                            error = %error.message,
                            "test connection failed"
                        );
                        RuntimeEvent::Failed {
                            request_id,
                            message: error.message,
                        }
                    }
                };
                let _ = event_tx.send(event).await;
            }
        });
    }

    pub(super) fn cancel_test_connection(&self, request_id: RuntimeRequestId) {
        cancel_test_connection_by_id(&self.connection_test_cancellations, request_id);
    }

    pub(super) fn connect(&self, request_id: RuntimeRequestId, connection_id: String) {
        let connection_api = self.runtime.connection_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            tracing::info!(
                request_id = request_id.0,
                connection_id = %connection_id,
                "connection started"
            );
            let event = match connection_api.connect(&connection_id).await {
                Ok(()) => {
                    tracing::info!(
                        request_id = request_id.0,
                        connection_id = %connection_id,
                        "connection completed"
                    );
                    RuntimeEvent::Connected {
                        request_id,
                        connection_id,
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        request_id = request_id.0,
                        connection_id = %connection_id,
                        error = %error.message,
                        "connection failed"
                    );
                    RuntimeEvent::Failed {
                        request_id,
                        message: error.message,
                    }
                }
            };
            let _ = event_tx.send(event).await;
        });
    }

    /// Runs beside the command loop: an unreachable server can take seconds to
    /// answer, and the other tabs must stay usable meanwhile.
    pub(super) async fn reconnect(&self, request_id: RuntimeRequestId, connection_id: String) {
        let mutation_states =
            revoke_agent_target_generations_for_connection(&self.agent_target_generations, &connection_id);
        let backend_cancel_error =
            if connection_has_active_agent_cancellation(&self.agent_cancellations, &connection_id) {
                // Revoke first so no newly published backend can start executing, then
                // signal the backend before dropping the task future erases its pid.
                cancel_agent_connection_backend(&self.runtime, &connection_id).await
            } else {
                None
            };
        for event in invalidate_agent_runs_for_connection(
            &self.agent_runs,
            &self.agent_cancellations,
            &connection_id,
            backend_cancel_error.as_deref(),
            &mutation_states,
        ) {
            let _ = self
                .event_tx
                .send(RuntimeEvent::AgentWorkflow { request_id, event })
                .await;
        }
        let connection_api = self.runtime.connection_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match connection_api.reconnect(&connection_id).await {
                Ok(()) => RuntimeEvent::Reconnected {
                    request_id,
                    connection_id,
                },
                Err(error) => RuntimeEvent::ReconnectFailed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) async fn disconnect(&self, request_id: RuntimeRequestId, connection_id: String) {
        let mutation_states =
            revoke_agent_target_generations_for_connection(&self.agent_target_generations, &connection_id);
        let backend_cancel_error =
            if connection_has_active_agent_cancellation(&self.agent_cancellations, &connection_id) {
                // Revoke first so no newly published backend can start executing, then
                // signal the backend before dropping the task future erases its pid.
                cancel_agent_connection_backend(&self.runtime, &connection_id).await
            } else {
                None
            };
        for event in invalidate_agent_runs_for_connection(
            &self.agent_runs,
            &self.agent_cancellations,
            &connection_id,
            backend_cancel_error.as_deref(),
            &mutation_states,
        ) {
            let _ = self
                .event_tx
                .send(RuntimeEvent::AgentWorkflow { request_id, event })
                .await;
        }
        // Awaited so a following Connect cannot reuse the handle this call closes.
        let event = match self.runtime.connection_api().disconnect(&connection_id).await {
            Ok(()) => RuntimeEvent::OperationCompleted {
                request_id,
                operation: "connection.disconnected",
            },
            Err(error) if error.code == "NOT_FOUND" => RuntimeEvent::OperationCompleted {
                request_id,
                operation: "connection.disconnected",
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }
}

pub(super) fn cancel_test_connection_by_id(cancellations: &ConnectionTestCancelMap, request_id: RuntimeRequestId) {
    if let Some(cancel) = cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&request_id)
    {
        let _ = cancel.send(());
    }
}

pub(super) async fn await_test_or_cancel<F: Future>(test: F, cancel_rx: oneshot::Receiver<()>) -> Option<F::Output> {
    tokio::select! {
        result = test => Some(result),
        _ = cancel_rx => None,
    }
}
