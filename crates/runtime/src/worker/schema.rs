use super::*;

pub(super) struct SaveSchemaDiagramLayoutArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) schema: String,
    pub(super) focus_table: String,
    pub(super) positions_json: String,
}

impl Worker {
    pub(super) fn introspect_schema(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        force_refresh: bool,
        invalidate_cache: bool,
    ) {
        let schema_api = self.runtime.schema_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            tracing::info!(
                request_id = request_id.0,
                connection_id = %connection_id,
                force_refresh,
                invalidate_cache,
                "schema introspection started"
            );
            let result = async {
                if invalidate_cache {
                    schema_api.invalidate_cache(&connection_id).await?;
                }
                schema_api.introspect_summary(&connection_id, force_refresh).await
            }
            .await;
            let event = match result {
                Ok(schema) => {
                    tracing::info!(
                        request_id = request_id.0,
                        connection_id = %connection_id,
                        tables = schema.tables.len(),
                        "schema introspection completed"
                    );
                    RuntimeEvent::SchemaLoaded { request_id, schema }
                }
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) async fn load_table_info(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
    ) {
        let event = match self
            .runtime
            .schema_api()
            .table_info(&connection_id, &schema, &table)
            .await
        {
            Ok(table_info) => RuntimeEvent::TableInfoLoaded { request_id, table_info },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn load_table_ddl(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
    ) {
        let event = match self
            .runtime
            .schema_api()
            .table_ddl(&connection_id, &schema, &table)
            .await
        {
            Ok(ddl) => RuntimeEvent::TableDdlLoaded { request_id, ddl },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn load_schema_ddl(&self, request_id: RuntimeRequestId, connection_id: String, schema: String) {
        let event = match self.runtime.schema_api().schema_ddl(&connection_id, &schema).await {
            Ok(sql) => RuntimeEvent::SchemaDdlLoaded { request_id, sql },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) fn probe_routine_debug(&self, request_id: RuntimeRequestId, connection_id: String) {
        let schema_api = self.runtime.schema_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match schema_api.routine_debug_probe(&connection_id).await {
                Ok(probe) => RuntimeEvent::RoutineDebugProbeLoaded {
                    request_id,
                    connection_id,
                    probe,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) async fn execute_ddl(&self, request_id: RuntimeRequestId, connection_id: String, sql: String) {
        let event = match self.runtime.schema_api().execute_ddl(&connection_id, &sql).await {
            Ok(affected_rows) => RuntimeEvent::DdlCompleted {
                request_id,
                affected_rows,
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn load_schema_diagram_layout(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        focus_table: String,
    ) {
        let event =
            crate::schema_diagram_layout_worker::load(&self.runtime, request_id, &connection_id, &schema, &focus_table)
                .await;
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn save_schema_diagram_layout(&self, args: SaveSchemaDiagramLayoutArgs) {
        let SaveSchemaDiagramLayoutArgs {
            request_id,
            connection_id,
            schema,
            focus_table,
            positions_json,
        } = args;
        let event = crate::schema_diagram_layout_worker::save(
            &self.runtime,
            request_id,
            &connection_id,
            &schema,
            &focus_table,
            &positions_json,
        )
        .await;
        let _ = self.event_tx.send(event).await;
    }
}
