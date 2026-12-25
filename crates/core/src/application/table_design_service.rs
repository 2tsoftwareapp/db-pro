use std::sync::Arc;

use super::registry::ConnectionRegistry;
use super::schema_service::SchemaService;
use super::table_design::properties_from_introspection;
use crate::domain::connection::{ConnectionId, DriverType};
use crate::domain::error::DbError;
use crate::domain::table_design::{DesignFailure, DesignPlan};
use crate::domain::table_properties::TableProperties;
use crate::ports::TablePropertiesReader;

/// Loads table properties and applies reviewed table changes.
pub struct TableDesignService {
    schema: Arc<SchemaService>,
    registry: Arc<ConnectionRegistry>,
    postgres: Box<dyn TablePropertiesReader>,
    sqlite: Box<dyn TablePropertiesReader>,
}

impl TableDesignService {
    pub fn new(
        schema: Arc<SchemaService>,
        registry: Arc<ConnectionRegistry>,
        postgres: Box<dyn TablePropertiesReader>,
        sqlite: Box<dyn TablePropertiesReader>,
    ) -> Self {
        Self {
            schema,
            registry,
            postgres,
            sqlite,
        }
    }

    pub async fn load(
        &self,
        connection_id: &ConnectionId,
        schema: &str,
        table: &str,
    ) -> Result<TableProperties, DbError> {
        let handle = self
            .registry
            .get(connection_id)
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} is not active")))?;
        match self.schema.driver(connection_id).await? {
            DriverType::Postgres => self.postgres.read(&handle, schema, table).await,
            DriverType::SQLite => self.sqlite.read(&handle, schema, table).await,
            _ => {
                let introspect = self.schema.introspect(connection_id, false).await?;
                properties_from_introspection(&introspect, schema, table)
            }
        }
    }

    /// Runs the transactional part as a unit, then each standalone statement.
    ///
    /// A failure says whether anything before it was already committed.
    pub async fn apply(&self, connection_id: &ConnectionId, plan: &DesignPlan) -> Result<(), DesignFailure> {
        if plan.is_empty() {
            return Err(DesignFailure::nothing_applied("there is nothing to apply"));
        }
        if !plan.transactional.is_empty() {
            self.schema
                .execute_ddl_batch(connection_id, &plan.transactional)
                .await
                .map_err(|error| DesignFailure::nothing_applied(&error.to_string()))?;
        }
        for (done, statement) in plan.standalone.iter().enumerate() {
            self.schema
                .execute_standalone_ddl(connection_id, statement)
                .await
                .map_err(|error| DesignFailure {
                    message: error.to_string(),
                    applied: plan.transactional.len() + done,
                })?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/table_design_service_tests.rs"]
mod tests;
