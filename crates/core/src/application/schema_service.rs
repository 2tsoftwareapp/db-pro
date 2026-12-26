use std::sync::Arc;

use crate::domain::connection::{ConnectionConfig, ConnectionId, DriverType};
use crate::domain::error::DbError;
use crate::domain::routine_debug::{RoutineDebugProbe, DEBUG_CAPABILITY_PROBE_SQL};
use crate::domain::safety::{validate_against_policy_for_driver, ConnectionSafetyPolicy};
use crate::domain::schema::{IntrospectResult, RelationDdl, TableInfo};
use crate::ports::{ConnectionRepository, DbConnector, IntrospectionCache};

use super::registry::ConnectionRegistry;
use super::sql_policy::{placeholder_remains, reject_multi_statement, split_statements_for_driver};
use schema_script::{build_relation_ddl, build_schema_ddl};
use schema_table_info::build_table_info;

#[path = "schema_service/schema_ddl.rs"]
mod schema_ddl;
#[path = "schema_service/schema_script.rs"]
mod schema_script;
#[path = "schema_service/schema_table_info.rs"]
mod schema_table_info;

pub struct SchemaService {
    connector: Box<dyn DbConnector>,
    cache: Box<dyn IntrospectionCache>,
    registry: Arc<ConnectionRegistry>,
    connections: Box<dyn ConnectionRepository>,
}

impl SchemaService {
    pub fn new(
        connector: Box<dyn DbConnector>,
        cache: Box<dyn IntrospectionCache>,
        registry: Arc<ConnectionRegistry>,
        connections: Box<dyn ConnectionRepository>,
    ) -> Self {
        Self {
            connector,
            cache,
            registry,
            connections,
        }
    }

    async fn safety_policy_for(&self, connection_id: &ConnectionId) -> Result<ConnectionSafetyPolicy, DbError> {
        let config = self.connection_config(connection_id).await?;
        if config.readonly {
            Ok(ConnectionSafetyPolicy::read_only())
        } else {
            Ok(ConnectionSafetyPolicy::full_access())
        }
    }

    async fn connection_config(&self, connection_id: &ConnectionId) -> Result<ConnectionConfig, DbError> {
        self.connections
            .get_config(connection_id)
            .await?
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} not found")))
    }

    pub async fn introspect(
        &self,
        connection_id: &ConnectionId,
        force_refresh: bool,
    ) -> Result<IntrospectResult, DbError> {
        if !force_refresh {
            match self.cache.get(connection_id).await {
                Ok(Some(cached)) => {
                    if self.cached_schema_still_usable(connection_id, &cached).await {
                        return Ok(cached);
                    }
                    tracing::warn!(
                        connection_id = %connection_id,
                        "discarding stale introspection cache that no longer matches the database"
                    );
                    if let Err(invalidate_error) = self.cache.invalidate(connection_id).await {
                        tracing::warn!(
                            connection_id = %connection_id,
                            error = %invalidate_error,
                            "failed to discard stale introspection cache"
                        );
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(
                        connection_id = %connection_id,
                        error = %error,
                        "discarding invalid introspection cache"
                    );
                    if let Err(invalidate_error) = self.cache.invalidate(connection_id).await {
                        tracing::warn!(
                            connection_id = %connection_id,
                            error = %invalidate_error,
                            "failed to discard invalid introspection cache"
                        );
                    }
                }
            }
        }

        let handle = self
            .registry
            .get(connection_id)
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} is not active")))?;

        let result = self.connector.introspect(&handle).await?;

        if let Err(e) = self.cache.save(connection_id, &result).await {
            tracing::warn!("failed to cache introspection: {e}");
        }

        Ok(result)
    }

    /// Returns false when a cached SQLite schema would mislead the Explorer.
    ///
    /// Truncated or deleted `.sqlite` files previously kept serving a warm cache
    /// (`force_refresh=false` on connect), so the tree showed tables the query
    /// engine could no longer resolve.
    async fn cached_schema_still_usable(&self, connection_id: &ConnectionId, cached: &IntrospectResult) -> bool {
        let Ok(config) = self.connection_config(connection_id).await else {
            // Config lookup failed — keep the cache rather than blocking the UI.
            return true;
        };
        if config.driver != DriverType::SQLite {
            return true;
        }
        sqlite_file_matches_cached_schema(&config.database, cached)
    }

    /// Reads whether server-side PL/pgSQL debugging is possible on this connection (#252).
    ///
    /// Catalog reads only — the probe never installs an extension, never edits
    /// `shared_preload_libraries`, and never reloads server config, so it is safe against
    /// read-only and production connections. Drivers other than PostgreSQL have no
    /// PL/pgSQL debug provider to look for and are answered without a round trip.
    ///
    /// A failed probe is data, not an error: the caller always receives a
    /// [`RoutineDebugProbe`] whose state the workbench can explain.
    pub async fn routine_debug_probe(&self, connection_id: &ConnectionId) -> Result<RoutineDebugProbe, DbError> {
        let config = self.connection_config(connection_id).await?;
        if config.driver != DriverType::Postgres {
            return Ok(RoutineDebugProbe::unsupported_driver());
        }
        let Some(handle) = self.registry.get(connection_id) else {
            return Ok(RoutineDebugProbe::probe_failed(format!(
                "connection {connection_id} is not active"
            )));
        };
        let result = self.connector.query(&handle, DEBUG_CAPABILITY_PROBE_SQL, &[]).await;
        Ok(match result {
            Ok(result) => RoutineDebugProbe::from_probe_result(&result),
            Err(error) => RoutineDebugProbe::probe_failed(error.to_string()),
        })
    }

    pub async fn get_table_info(
        &self,
        connection_id: &ConnectionId,
        schema: &str,
        table: &str,
    ) -> Result<TableInfo, DbError> {
        let introspect = self.introspect(connection_id, false).await?;
        build_table_info(introspect, schema, table)
    }

    pub async fn get_table_ddl(
        &self,
        connection_id: &ConnectionId,
        schema: &str,
        table: &str,
    ) -> Result<RelationDdl, DbError> {
        let introspect = self.introspect(connection_id, false).await?;

        let driver = self.connection_config(connection_id).await?.driver;
        build_relation_ddl(&introspect, driver, schema, table)
    }

    /// One script that recreates `schema`: sequences, tables, routines, views and triggers.
    pub async fn get_schema_ddl(&self, connection_id: &ConnectionId, schema: &str) -> Result<String, DbError> {
        let introspect = self.introspect(connection_id, false).await?;
        let driver = self.connection_config(connection_id).await?.driver;
        Ok(build_schema_ddl(&introspect, driver, schema))
    }

    pub async fn execute_ddl(&self, connection_id: &ConnectionId, sql: &str) -> Result<u64, DbError> {
        reject_unexpanded_placeholder(sql)?;
        let driver = self.connection_config(connection_id).await?.driver;
        let statements = split_statements_for_driver(sql, driver);
        if statements.is_empty() {
            return Err(DbError::QueryFailed("empty SQL statement".into()));
        }
        self.execute_ddl_batch(connection_id, &statements).await
    }

    pub async fn execute_ddl_batch(&self, connection_id: &ConnectionId, statements: &[String]) -> Result<u64, DbError> {
        let driver = self.connection_config(connection_id).await?.driver;
        let policy = self.safety_policy_for(connection_id).await?;
        let mut flat = Vec::new();
        for sql in statements {
            reject_unexpanded_placeholder(sql)?;
            let parts = split_statements_for_driver(sql, driver);
            if parts.is_empty() {
                return Err(DbError::QueryFailed("empty SQL statement".into()));
            }
            for part in &parts {
                validate_against_policy_for_driver(part, &policy, driver).map_err(DbError::QueryFailed)?;
            }
            flat.extend(parts);
        }
        let statements = flat;

        let handle = self
            .registry
            .get(connection_id)
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} is not active")))?;

        let affected = self.connector.execute_batch(&handle, &statements).await?;

        if let Err(e) = self.cache.invalidate(connection_id).await {
            tracing::warn!("failed to invalidate cache after batch DDL: {e}");
        }

        Ok(affected)
    }

    /// Runs one statement outside a transaction, for DDL the server refuses inside one.
    pub async fn execute_standalone_ddl(&self, connection_id: &ConnectionId, sql: &str) -> Result<(), DbError> {
        reject_unexpanded_placeholder(sql)?;
        let driver = self.driver(connection_id).await?;
        reject_multi_statement(sql, driver)?;
        let policy = self.safety_policy_for(connection_id).await?;
        validate_against_policy_for_driver(sql, &policy, driver).map_err(DbError::QueryFailed)?;
        let handle = self
            .registry
            .get(connection_id)
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} is not active")))?;
        let result = self.connector.execute(&handle, sql, &[]).await;
        // Even a failed concurrent build can leave an index behind, so the cache goes either way.
        if let Err(e) = self.cache.invalidate(connection_id).await {
            tracing::warn!("failed to invalidate cache after standalone DDL: {e}");
        }
        result.map(|_| ())
    }

    pub async fn driver(&self, connection_id: &ConnectionId) -> Result<DriverType, DbError> {
        Ok(self.connection_config(connection_id).await?.driver)
    }

    pub async fn invalidate_cache(&self, connection_id: &ConnectionId) -> Result<(), DbError> {
        self.cache.invalidate(connection_id).await
    }
}

/// Whether a SQLite path is concrete enough to fingerprint against the cache.
///
/// Unit tests often use a bare name like `testdb`; those stay cache-eligible
/// without touching the filesystem.
fn is_concrete_sqlite_path(database: &str) -> bool {
    let path = std::path::Path::new(database);
    path.is_absolute()
        || path.extension().is_some_and(|ext| {
            matches!(
                ext.to_str().unwrap_or_default().to_ascii_lowercase().as_str(),
                "sqlite" | "sqlite3" | "db" | "db3"
            )
        })
}

fn reject_unexpanded_placeholder(sql: &str) -> Result<(), DbError> {
    if placeholder_remains(sql) {
        return Err(DbError::QueryFailed(
            "migration SQL still contains a placeholder; expand it from introspection before apply".into(),
        ));
    }
    Ok(())
}

/// Every relation kind a schema tree can be built from, so a database that only
/// holds materialized views or foreign tables is not mistaken for an empty one.
fn cached_schema_is_empty(cached: &IntrospectResult) -> bool {
    cached.tables.is_empty()
        && cached.views.is_empty()
        && cached.triggers.is_empty()
        && cached.functions.is_empty()
        && cached.indexes.is_empty()
}

fn sqlite_file_matches_cached_schema(database: &str, cached: &IntrospectResult) -> bool {
    if !is_concrete_sqlite_path(database) {
        return true;
    }
    match std::fs::metadata(database) {
        Ok(meta) => {
            // Empty / truncated file cannot honestly describe a non-empty tree.
            if meta.len() == 0 {
                return cached_schema_is_empty(cached);
            }
            true
        }
        Err(_) => cached_schema_is_empty(cached),
    }
}

#[cfg(test)]
#[path = "tests/schema_service_tests.rs"]
mod tests;
