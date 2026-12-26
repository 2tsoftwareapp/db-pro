use super::*;
use db_pro_core::domain::table_design::DesignPlan;

impl Worker {
    pub(super) fn load_table_properties(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
    ) {
        let api = self.runtime.table_design_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match api.load(&connection_id, &schema, &table).await {
                Ok(properties) => RuntimeEvent::TablePropertiesLoaded {
                    request_id,
                    connection_id,
                    properties: Box::new(properties),
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    /// Spawned, because building an index can take minutes and must not hold up other commands.
    pub(super) fn apply_table_design(&self, request_id: RuntimeRequestId, connection_id: String, plan: DesignPlan) {
        let api = self.runtime.table_design_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match api.apply(&connection_id, &plan).await {
                Ok(()) => RuntimeEvent::TableDesignApplied { request_id },
                Err(failure) => RuntimeEvent::TableDesignFailed { request_id, failure },
            };
            let _ = event_tx.send(event).await;
        });
    }
}
