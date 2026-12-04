//! Table copy port backed by the open connections in the runtime registry.
//! Same adapter as `native-app/src/table_copy_port.rs`; remove that one with egui.

use std::sync::Arc;

use db_pro_core::application::TableCopyConnector;
use db_pro_core::domain::connection::{ConnectionHandle, ConnectionId};
use db_pro_core::domain::query::{QueryParam, QueryResult};
use db_pro_core::ports::{DbConnector, ParameterizedTransactionStatement};
use db_pro_runtime::DbProRuntime;

/// The app-wide copy connector.
pub(crate) struct CopyPort(pub(crate) Arc<dyn TableCopyConnector>);

impl gpui_kit::Global for CopyPort {}

pub(crate) fn live(runtime: Arc<DbProRuntime>, tokio: tokio::runtime::Handle) -> CopyPort {
    CopyPort(Arc::new(LiveCopy { runtime, tokio }))
}

struct LiveCopy {
    runtime: Arc<DbProRuntime>,
    tokio: tokio::runtime::Handle,
}

impl LiveCopy {
    fn handle(&self, connection_id: &str) -> Result<ConnectionHandle, String> {
        let id = ConnectionId::parse(connection_id).map_err(|_| format!("connection {connection_id} is not open"))?;
        self.runtime
            .registry()
            .get(&id)
            .ok_or_else(|| format!("connection {connection_id} is not open"))
    }

    fn dialect(&self, connection_id: &str) -> Result<Box<dyn db_pro_core::ports::SqlDialect>, String> {
        let handle = self.handle(connection_id)?;
        self.runtime
            .connector()
            .dialect(&handle)
            .map_err(|error| error.to_string())
    }
}

impl TableCopyConnector for LiveCopy {
    fn quote(&self, connection_id: &str, identifier: &str) -> Result<String, String> {
        Ok(self.dialect(connection_id)?.quote_identifier(identifier))
    }

    fn placeholder(&self, connection_id: &str, index: usize) -> Result<String, String> {
        Ok(self.dialect(connection_id)?.placeholder(index))
    }

    fn query(&self, connection_id: &str, sql: &str, params: &[QueryParam]) -> Result<QueryResult, String> {
        let handle = self.handle(connection_id)?;
        let connector = self.runtime.connector();
        let sql = sql.to_owned();
        let params = params.to_vec();
        self.tokio.block_on(async move {
            connector
                .query(&handle, &sql, &params)
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn validate_atomic_write_target(&self, connection_id: &str, table: &str) -> Result<(), String> {
        let handle = self.handle(connection_id)?;
        let connector = self.runtime.connector();
        let table = table.to_owned();
        self.tokio.block_on(async move {
            connector
                .validate_atomic_write_target(&handle, &table)
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn execute_transaction(
        &self,
        connection_id: &str,
        statements: Vec<ParameterizedTransactionStatement>,
    ) -> Result<(), String> {
        self.execute_transaction_with_atomic_targets(connection_id, Vec::new(), statements)
    }

    fn execute_transaction_with_atomic_targets(
        &self,
        connection_id: &str,
        targets: Vec<String>,
        statements: Vec<ParameterizedTransactionStatement>,
    ) -> Result<(), String> {
        let handle = self.handle(connection_id)?;
        let connector = self.runtime.connector();
        self.tokio.block_on(async move {
            connector
                .execute_parameterized_transaction_with_atomic_targets(&handle, &targets, &statements)
                .await
                .map(|_| ())
                .map_err(|failure| {
                    format!(
                        "copy transaction failed during {:?} at statement index {} ({:?}): {}",
                        failure.phase, failure.statement_index, failure.outcome, failure.error
                    )
                })
        })
    }
}
