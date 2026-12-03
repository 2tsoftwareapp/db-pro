use async_trait::async_trait;

use crate::domain::connection::ConnectionId;
use crate::domain::error::DbError;
use crate::domain::history::{QueryHistory, QueryHistoryStatus};
use crate::domain::query::QueryResult;

pub struct NewQueryHistory<'a> {
    pub connection_id: &'a ConnectionId,
    pub sql: &'a str,
    pub result: Option<&'a QueryResult>,
    pub status: QueryHistoryStatus,
    pub database: Option<String>,
    pub schema: Option<String>,
    pub error_message: Option<String>,
}

#[cfg_attr(test, mockall::automock)]
#[async_trait]
pub trait QueryHistoryRepository: Send + Sync {
    /// Persist one entry, including failed and cancelled statements.
    async fn save<'a>(&self, entry: NewQueryHistory<'a>) -> Result<(), DbError>;

    async fn list(&self, connection_id: &ConnectionId, limit: u32) -> Result<Vec<QueryHistory>, DbError>;
}
