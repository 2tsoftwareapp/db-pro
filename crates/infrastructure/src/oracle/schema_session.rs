use super::connector::OracleDialect;
use db_pro_core::domain::error::DbError;
use db_pro_core::ports::SqlDialect;
use oracle_rs::{Connection, Value};
use std::time::Duration;

pub(crate) struct OracleSessionConnection {
    pub(crate) connection: Connection,
    default_schema: String,
    current_schema: Option<String>,
}

impl OracleSessionConnection {
    pub(crate) async fn new(connection: Connection, timeout: Duration) -> Result<Self, DbError> {
        let result = tokio::time::timeout(
            timeout,
            connection.execute("SELECT SYS_CONTEXT('USERENV', 'CURRENT_SCHEMA') FROM DUAL", &[]),
        )
        .await
        .map_err(|_| DbError::ConnectionTimeout("Oracle current schema lookup timed out".into()))?
        .map_err(|error| DbError::ConnectionFailed(format!("Oracle current schema lookup failed: {error}")))?;
        let default_schema = result
            .rows
            .into_iter()
            .next()
            .and_then(|row| row.into_values().into_iter().next())
            .and_then(|value| match value {
                Value::String(schema) => Some(schema),
                _ => None,
            })
            .filter(|schema| !schema.is_empty())
            .ok_or_else(|| DbError::ConnectionFailed("Oracle returned no current schema".into()))?;

        Ok(Self {
            connection,
            current_schema: Some(default_schema.clone()),
            default_schema,
        })
    }

    pub(crate) async fn select_query_schema(
        &mut self,
        schema: Option<&str>,
        timeout: Duration,
    ) -> Result<bool, DbError> {
        let selected_schema = schema.map(str::to_owned).unwrap_or_else(|| self.default_schema.clone());
        if self.current_schema.as_deref() != Some(&selected_schema) {
            if let Err(error) = self.set_current_schema(&selected_schema, timeout).await {
                if let Err(reset_error) = self.restore_default_schema(timeout).await {
                    return Err(DbError::QueryFailed(format!(
                        "Oracle schema `{selected_schema}` failed: {error}; reset failed: {reset_error}"
                    )));
                }
                return Err(error);
            }
        }
        Ok(selected_schema != self.default_schema)
    }

    pub(crate) async fn restore_default_schema(&mut self, timeout: Duration) -> Result<(), DbError> {
        if self.current_schema.as_deref() == Some(&self.default_schema) {
            return Ok(());
        }
        self.set_current_schema(&self.default_schema.clone(), timeout).await
    }

    async fn set_current_schema(&mut self, schema: &str, timeout: Duration) -> Result<(), DbError> {
        let sql = format!(
            "ALTER SESSION SET CURRENT_SCHEMA = {}",
            OracleDialect.quote_identifier(schema)
        );
        let result = tokio::time::timeout(timeout, self.connection.execute(&sql, &[]))
            .await
            .map_err(|_| DbError::QueryTimeout {
                timeout_ms: timeout.as_millis() as u64,
            })?
            .map_err(|error| DbError::QueryFailed(format!("Oracle schema switch failed: {error}")));
        match result {
            Ok(_) => {
                self.current_schema = Some(schema.to_owned());
                Ok(())
            }
            Err(error) => {
                self.current_schema = None;
                Err(error)
            }
        }
    }
}
