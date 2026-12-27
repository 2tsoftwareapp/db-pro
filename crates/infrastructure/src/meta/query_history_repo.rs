use async_trait::async_trait;
use db_pro_core::domain::connection::ConnectionId;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::history::{QueryHistory, QueryHistoryStatus, QuerySource};
use db_pro_core::ports::{NewQueryHistory, QueryHistoryRepository};

use super::store::SQLiteMetaStore;

#[async_trait]
impl QueryHistoryRepository for SQLiteMetaStore {
    async fn save<'a>(&self, entry: NewQueryHistory<'a>) -> Result<(), DbError> {
        let id = uuid::Uuid::new_v4().to_string();
        let duration_ms = entry.result.map_or(0, |result| result.duration_ms);
        let executed_at = started_at(chrono::Utc::now(), duration_ms).to_rfc3339();
        self.actor
            .raw_query(
                // cc-scan:allow LINE_TOO_LONG — literal must not wrap
                "INSERT INTO query_history (id, connection_id, sql, executed_at, duration_ms, row_count, database, schema, success, error_message, status, sqlstate, source) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)".into(),
                vec![
                    id,
                    entry.connection_id.to_string(),
                    entry.sql.into(),
                    executed_at,
                    duration_ms.to_string(),
                    entry.result.map_or(0, |result| result.row_count).to_string(),
                    entry.database.unwrap_or_default(),
                    entry.schema.unwrap_or_default(),
                    // #600: a failure is a row carrying an error message; a failed
                    // statement still stores the synthetic zero-row result.
                    i64::from(entry.status == QueryHistoryStatus::Success).to_string(),
                    // #600: prefer the redacted server error over a generic placeholder.
                    entry.error_message.unwrap_or_default(),
                    entry.status.as_str().into(),
                    entry.sqlstate.unwrap_or_default(),
                    entry.source.map(QuerySource::as_str).unwrap_or_default().into(),
                ],
            )
            .await?;
        Ok(())
    }

    async fn list(&self, connection_id: &ConnectionId, limit: u32) -> Result<Vec<QueryHistory>, DbError> {
        let hidden: Vec<&str> = QuerySource::ALL
            .into_iter()
            .filter(|source| !source.is_user_run())
            .map(QuerySource::as_str)
            .collect();
        let mut params = vec![connection_id.to_string(), limit.to_string()];
        params.extend(hidden.iter().map(|source| (*source).to_owned()));
        // Placeholders start at ?3: ?1 is connection_id and ?2 is the limit. Built from `hidden`
        // itself so an added or removed QuerySource variant cannot desync the parameter count.
        let hidden_filter = if hidden.is_empty() {
            String::new()
        } else {
            let placeholders = (0..hidden.len())
                .map(|index| format!("?{}", index + 3))
                .collect::<Vec<_>>()
                .join(", ");
            format!(" AND COALESCE(source, '') NOT IN ({placeholders})")
        };
        let rows = self
            .actor
            .raw_query(
                format!(
                    // cc-scan:allow LINE_TOO_LONG — literal must not wrap
                    "SELECT id, connection_id, sql, executed_at, duration_ms, row_count, database, schema, success, error_message, status, sqlstate, source FROM query_history WHERE connection_id = ?1{hidden_filter} ORDER BY executed_at DESC LIMIT ?2"
                ),
                params,
            )
            .await?;
        let mut history = Vec::new();
        for row in rows {
            history.push(parse_history_row(&row)?);
        }
        Ok(history)
    }
}

fn parse_history_row(row: &[String]) -> Result<QueryHistory, DbError> {
    Ok(QueryHistory {
        id: uuid::Uuid::parse_str(&row[0]).map_err(|error| DbError::Internal(format!("invalid uuid: {error}")))?,
        connection_id: ConnectionId::parse(&row[1])
            .map_err(|error| DbError::Internal(format!("invalid connection id: {error}")))?,
        sql: row[2].clone(),
        executed_at: chrono::DateTime::parse_from_rfc3339(&row[3])
            .map_err(|error| DbError::Internal(format!("invalid datetime: {error}")))?
            .with_timezone(&chrono::Utc),
        duration_ms: parse_metric(&row[4], "duration_ms")?,
        row_count: parse_metric(&row[5], "row_count")?,
        database: if row[6].is_empty() { None } else { Some(row[6].clone()) },
        schema: if row[7].is_empty() { None } else { Some(row[7].clone()) },
        status: history_status(row)?,
        error_message: row.get(9).filter(|value| !value.is_empty()).cloned(),
        sqlstate: row.get(11).filter(|value| !value.is_empty()).cloned(),
        source: row.get(12).and_then(|value| QuerySource::parse(value)),
    })
}

/// Entries are saved when a statement ends, but listed by when it started.
fn started_at(ended_at: chrono::DateTime<chrono::Utc>, duration_ms: u64) -> chrono::DateTime<chrono::Utc> {
    i64::try_from(duration_ms)
        .ok()
        .and_then(chrono::Duration::try_milliseconds)
        .and_then(|duration| ended_at.checked_sub_signed(duration))
        .unwrap_or(ended_at)
}

fn history_status(row: &[String]) -> Result<QueryHistoryStatus, DbError> {
    let status = row.get(10).map(String::as_str).unwrap_or_else(|| {
        if row.get(8).is_some_and(|value| value == "0") {
            "failed"
        } else {
            "success"
        }
    });
    parse_status(status)
}

fn parse_status(value: &str) -> Result<QueryHistoryStatus, DbError> {
    match value {
        "success" => Ok(QueryHistoryStatus::Success),
        "failed" => Ok(QueryHistoryStatus::Failed),
        "cancelled" => Ok(QueryHistoryStatus::Cancelled),
        other => Err(DbError::Internal(format!("invalid query history status: {other}"))),
    }
}

fn parse_metric(value: &str, field: &str) -> Result<u64, DbError> {
    value
        .parse::<u64>()
        .map_err(|error| DbError::Internal(format!("invalid query history {field}: {error}")))
}

#[cfg(test)]
#[path = "tests/query_history_repo_tests.rs"]
mod tests;
