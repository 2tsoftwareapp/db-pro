//! SQLite local monitoring — pragma/file state only (no fake sessions).

use async_trait::async_trait;
use std::sync::Arc;

use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::monitoring::{
    LocalMonitorState, MaintenanceAction, MonitorLock, MonitorSession, RelationSizeStat, ServerSummary,
    StatStatementSort, StatStatementsSnapshot,
};
use db_pro_core::domain::query::CellValue;
use db_pro_core::ports::{DbConnector, MonitoringPort};

pub struct SqliteMonitoringPort {
    connector: Arc<dyn DbConnector>,
}

impl SqliteMonitoringPort {
    pub fn new(connector: Arc<dyn DbConnector>) -> Self {
        Self { connector }
    }

    async fn pragma_cell(&self, handle: &ConnectionHandle, sql: &str) -> Result<Option<CellValue>, DbError> {
        let result = self.connector.query(handle, sql, &[]).await?;
        Ok(result.rows.first().and_then(|row| row.0.first()).cloned())
    }

    async fn pragma_text(&self, handle: &ConnectionHandle, sql: &str) -> Result<Option<String>, DbError> {
        Ok(match self.pragma_cell(handle, sql).await? {
            Some(CellValue::Text(s)) => Some(s),
            Some(CellValue::Int64(v)) => Some(v.to_string()),
            Some(CellValue::Float64(v)) => Some(v.to_string()),
            _ => None,
        })
    }

    async fn pragma_u64(&self, handle: &ConnectionHandle, sql: &str) -> Result<Option<u64>, DbError> {
        Ok(match self.pragma_cell(handle, sql).await? {
            Some(CellValue::Int64(v)) if v >= 0 => Some(v as u64),
            Some(CellValue::Text(s)) => s.parse().ok(),
            _ => None,
        })
    }
}

#[async_trait]
impl MonitoringPort for SqliteMonitoringPort {
    async fn list_sessions(&self, _handle: &ConnectionHandle) -> Result<Vec<MonitorSession>, DbError> {
        Ok(Vec::new())
    }

    async fn local_state(&self, handle: &ConnectionHandle) -> Result<Option<LocalMonitorState>, DbError> {
        let journal_mode = self.pragma_text(handle, "PRAGMA journal_mode").await?;
        let page_count = self.pragma_u64(handle, "PRAGMA page_count").await?;
        let page_size = self.pragma_u64(handle, "PRAGMA page_size").await?;
        let freelist_count = self.pragma_u64(handle, "PRAGMA freelist_count").await?;
        let file_size_bytes = match (page_count, page_size) {
            (Some(pages), Some(size)) => Some(pages.saturating_mul(size)),
            _ => None,
        };

        Ok(Some(LocalMonitorState {
            advisor: None,
            journal_mode,
            page_count,
            page_size,
            freelist_count,
            file_size_bytes,
            note: "SQLite exposes local file/pragma state only; there are no server sessions.".into(),
        }))
    }

    async fn cancel_backend(
        &self,
        _handle: &ConnectionHandle,
        _backend_id: i64,
        _expected_backend_start: &str,
    ) -> Result<bool, DbError> {
        Err(DbError::Unsupported(
            "SQLite has no backend sessions to cancel; use query interrupt on the active connection".into(),
        ))
    }

    async fn terminate_backend(
        &self,
        _handle: &ConnectionHandle,
        _backend_id: i64,
        _expected_backend_start: &str,
    ) -> Result<bool, DbError> {
        Err(DbError::Unsupported(
            "SQLite has no backend sessions to terminate".into(),
        ))
    }

    async fn list_locks(&self, _handle: &ConnectionHandle) -> Result<Vec<MonitorLock>, DbError> {
        Ok(Vec::new())
    }

    async fn relation_sizes(
        &self,
        _handle: &ConnectionHandle,
        _limit: usize,
    ) -> Result<Vec<RelationSizeStat>, DbError> {
        Ok(Vec::new())
    }

    async fn server_summary(&self, _handle: &ConnectionHandle) -> Result<Option<ServerSummary>, DbError> {
        Ok(None)
    }

    async fn run_maintenance(
        &self,
        handle: &ConnectionHandle,
        schema: Option<String>,
        table: Option<String>,
        action: MaintenanceAction,
    ) -> Result<(), DbError> {
        if table.is_some() && action != MaintenanceAction::Analyze {
            return Err(DbError::Unsupported(
                "SQLite VACUUM does not support a table target; select the database target explicitly".into(),
            ));
        }
        let target = match (schema.as_deref(), table.as_deref()) {
            (Some(schema), Some(table)) => format!("{}.{}", quote_ident(schema)?, quote_ident(table)?),
            (Some(schema), None) => quote_ident(schema)?,
            (None, Some(table)) => quote_ident(table)?,
            (None, None) => String::new(),
        };
        let sql = match action {
            MaintenanceAction::Vacuum | MaintenanceAction::VacuumAnalyze => format!("VACUUM {target}"),
            MaintenanceAction::Analyze => format!("ANALYZE {target}"),
        };
        self.connector.execute(handle, &sql, &[]).await?;
        if action == MaintenanceAction::VacuumAnalyze {
            // VACUUM cannot run in a transaction; ANALYZE is a separate, ordered operation.
            // Unqualified ANALYZE includes attached databases, unlike VACUUM's main default.
            let analyze_target = if target.is_empty() { "\"main\"" } else { &target };
            self.connector
                .execute(handle, &format!("ANALYZE {analyze_target}"), &[])
                .await?;
        }
        Ok(())
    }

    async fn index_advisor(
        &self,
        handle: &ConnectionHandle,
        _target: db_pro_core::domain::monitoring::AdvisorTarget,
        sql: &str,
    ) -> Result<db_pro_core::domain::index_advisor::AdvisorReport, DbError> {
        super::advisor::analyze(self.connector.as_ref(), handle, sql).await
    }

    async fn stat_statements(
        &self,
        _handle: &ConnectionHandle,
        sort: StatStatementSort,
        _limit: usize,
    ) -> Result<StatStatementsSnapshot, DbError> {
        Ok(StatStatementsSnapshot {
            extension_present: false,
            extension_version: None,
            message: "pg_stat_statements is PostgreSQL-only".into(),
            statements: Vec::new(),
            sort,
            fetched_at_ms: 0,
        })
    }

    async fn reset_stat_statements(&self, _handle: &ConnectionHandle) -> Result<(), DbError> {
        Err(DbError::Unsupported(
            "pg_stat_statements_reset is PostgreSQL-only".into(),
        ))
    }
}

fn quote_ident(value: &str) -> Result<String, DbError> {
    if value.trim().is_empty() || value.contains('\0') {
        return Err(DbError::Validation("invalid identifier for maintenance".into()));
    }
    Ok(format!("\"{}\"", value.replace('"', "\"\"")))
}
