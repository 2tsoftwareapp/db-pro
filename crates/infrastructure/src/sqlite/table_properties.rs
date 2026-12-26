//! Table properties of a SQLite table: introspection plus what `ANALYZE` stored.

use std::sync::Arc;

use async_trait::async_trait;
use db_pro_core::application::table_design::properties_from_introspection;
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{CellValue, QueryParam, Row};
use db_pro_core::domain::table_properties::TableProperties;
use db_pro_core::ports::{DbConnector, TablePropertiesReader};

pub struct SqliteTablePropertiesReader {
    connector: Arc<dyn DbConnector>,
}

impl SqliteTablePropertiesReader {
    pub fn new(connector: Arc<dyn DbConnector>) -> Self {
        Self { connector }
    }

    /// `(index, stat)` rows for the table. The statistics table only exists after `ANALYZE`.
    async fn analyzed(&self, handle: &ConnectionHandle, table: &str) -> Result<Vec<Row>, DbError> {
        let exists = "SELECT 1 FROM sqlite_master WHERE name = 'sqlite_stat1'";
        if self.connector.query(handle, exists, &[]).await?.rows.is_empty() {
            return Ok(Vec::new());
        }
        let sql = "SELECT idx, stat FROM sqlite_stat1 WHERE tbl = ?1";
        let result = self
            .connector
            .query(handle, sql, &[QueryParam::Text(table.to_owned())])
            .await?;
        Ok(result.rows)
    }
}

#[async_trait]
impl TablePropertiesReader for SqliteTablePropertiesReader {
    async fn read(&self, handle: &ConnectionHandle, schema: &str, table: &str) -> Result<TableProperties, DbError> {
        let introspect = self.connector.introspect(handle).await?;
        let mut properties = properties_from_introspection(&introspect, schema, table)?;
        let leading_column = |index: &str| {
            introspect
                .indexes
                .iter()
                .find(|candidate| candidate.table_name == table && candidate.name == index)
                .and_then(|index| index.columns.first())
        };
        for row in self.analyzed(handle, table).await? {
            let Some(CellValue::Text(stat)) = row.0.get(1) else {
                continue;
            };
            // `rows [rows per distinct prefix …]`, for example `1000 10 1`.
            let mut numbers = stat.split_whitespace().map_while(|word| word.parse::<u64>().ok());
            let Some(rows) = numbers.next() else { continue };
            // A partial index only counts the rows it holds.
            let known = properties.overview.estimated_rows.unwrap_or(0);
            properties.overview.estimated_rows = Some(rows.max(known));
            let (Some(CellValue::Text(index)), Some(per_value)) = (row.0.first(), numbers.next()) else {
                continue;
            };
            let Some(column) = leading_column(index) else { continue };
            for statistics in properties.statistics.iter_mut().filter(|s| s.column == *column) {
                // Counts stay far below 2^53, so the conversion is exact.
                statistics.distinct = Some((rows as f64 / per_value.max(1) as f64).round());
            }
        }
        Ok(properties)
    }
}
