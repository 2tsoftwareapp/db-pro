use crate::{DbProRuntime, RuntimeEvent, RuntimeRequestId};

pub(crate) async fn load(
    runtime: &DbProRuntime,
    request_id: RuntimeRequestId,
    connection_id: &str,
    schema: &str,
    focus_table: &str,
) -> RuntimeEvent {
    match runtime
        .schema_diagram_layout_api()
        .load(connection_id, schema, focus_table)
        .await
    {
        Ok(positions_json) => RuntimeEvent::SchemaDiagramLayoutLoaded {
            request_id,
            positions_json,
        },
        Err(error) => RuntimeEvent::Failed {
            request_id,
            message: error.message,
        },
    }
}

pub(crate) async fn save(
    runtime: &DbProRuntime,
    request_id: RuntimeRequestId,
    connection_id: &str,
    schema: &str,
    focus_table: &str,
    positions_json: &str,
) -> RuntimeEvent {
    match runtime
        .schema_diagram_layout_api()
        .save(connection_id, schema, focus_table, positions_json)
        .await
    {
        Ok(()) => RuntimeEvent::SchemaDiagramLayoutSaved { request_id },
        Err(error) => RuntimeEvent::Failed {
            request_id,
            message: error.message,
        },
    }
}
