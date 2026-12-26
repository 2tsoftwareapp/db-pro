use async_trait::async_trait;

use crate::domain::connection::ConnectionHandle;
use crate::domain::error::DbError;
use crate::domain::table_properties::TableProperties;

/// Reads everything the Table Properties screen shows from one engine's catalog.
#[cfg_attr(test, mockall::automock)]
#[async_trait]
pub trait TablePropertiesReader: Send + Sync {
    async fn read(&self, handle: &ConnectionHandle, schema: &str, table: &str) -> Result<TableProperties, DbError>;
}
