use db_pro_core::domain::error::DbError;
use db_pro_core::domain::subset_clone::{CloneReport, SubsetCloneCommand, SubsetCloneEvent};
use db_pro_core::ports::DbConnector;
use db_pro_infrastructure::sqlite::subset_clone::write_subset;

use crate::DbProRuntime;

impl DbProRuntime {
    /// Typed request/reply endpoint for native callers. Only masked rows leave the source provider.
    pub async fn handle_subset_clone(&self, command: SubsetCloneCommand) -> SubsetCloneEvent {
        SubsetCloneEvent {
            request_id: command.request_id,
            outcome: self.run_subset_clone(command).await,
        }
    }

    async fn run_subset_clone(&self, command: SubsetCloneCommand) -> Result<CloneReport, DbError> {
        let handle = self
            .registry
            .get(&command.connection_id)
            .ok_or_else(|| DbError::ConnectionFailed("subset source is not connected".into()))?;
        let subset = self.connector.extract_subset(&handle, command.request).await?;
        tokio::task::spawn_blocking(move || write_subset(subset, command.target))
            .await
            .map_err(|_| DbError::Internal("subset writer stopped".into()))?
    }
}

#[cfg(test)]
#[path = "tests/subset_clone_tests.rs"]
mod tests;
