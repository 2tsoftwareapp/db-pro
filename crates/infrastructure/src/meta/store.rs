use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::QueryParam;

use super::migration;
use super::recovery;
use super::schema::SCHEMA;
use crate::sqlite::actor::{SqliteActor, SqliteHandle};

#[derive(Clone)]
pub struct SQLiteMetaStore {
    pub(crate) actor: SqliteHandle,
}

impl SQLiteMetaStore {
    /// Wrap an already-migrated handle (tests, and callers that own the actor).
    #[cfg(test)]
    pub(crate) fn from_handle(actor: SqliteHandle) -> Self {
        Self { actor }
    }

    pub async fn new(db_path: &str) -> Result<Self, DbError> {
        check_and_back_up(db_path).await?;
        let actor = SqliteActor::spawn(db_path)?;
        // Create baseline schema (all tables use IF NOT EXISTS).
        actor.execute_statement(SCHEMA.into()).await?;
        // Apply any pending migrations to bring schema up to date.
        migration::migrate(&actor).await?;
        Ok(Self { actor })
    }

    pub fn handle(&self) -> &SqliteHandle {
        &self.actor
    }

    pub async fn load_schema_diagram_layout(
        &self,
        connection_id: &str,
        schema: &str,
        focus_table: &str,
    ) -> Result<Option<String>, DbError> {
        let sql = concat!(
            "SELECT positions_json FROM schema_diagram_layouts ",
            "WHERE connection_id = ?1 AND schema_name = ?2 AND focus_table = ?3",
        );
        let rows = self
            .actor
            .raw_query(
                sql.into(),
                vec![connection_id.to_owned(), schema.to_owned(), focus_table.to_owned()],
            )
            .await?;
        Ok(rows.first().and_then(|row| row.first()).cloned())
    }

    pub async fn load_legacy_schema_diagram_layout(&self, connection_id: &str) -> Result<Option<String>, DbError> {
        let key = legacy_diagram_layout_key(connection_id);
        let rows = self
            .actor
            .raw_query("SELECT value FROM settings WHERE key = ?1".into(), vec![key])
            .await?;
        Ok(rows.first().and_then(|row| row.first()).cloned())
    }

    pub async fn save_legacy_schema_diagram_layout(
        &self,
        connection_id: &str,
        positions_json: &str,
    ) -> Result<(), DbError> {
        let key = legacy_diagram_layout_key(connection_id);
        self.actor
            .raw_query(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)".into(),
                vec![key, positions_json.to_owned()],
            )
            .await?;
        Ok(())
    }

    pub async fn save_schema_diagram_layout(
        &self,
        connection_id: &str,
        schema: &str,
        focus_table: &str,
        positions_json: &str,
    ) -> Result<(), DbError> {
        let sql = concat!(
            "INSERT INTO schema_diagram_layouts ",
            "(connection_id, schema_name, focus_table, positions_json) ",
            "VALUES (?1, ?2, ?3, ?4) ON CONFLICT (connection_id, schema_name, focus_table) ",
            "DO UPDATE SET positions_json = excluded.positions_json, updated_at = CURRENT_TIMESTAMP",
        );
        self.actor
            .execute_param(
                sql.into(),
                vec![
                    QueryParam::Text(connection_id.to_owned()),
                    QueryParam::Text(schema.to_owned()),
                    QueryParam::Text(focus_table.to_owned()),
                    QueryParam::Text(positions_json.to_owned()),
                ],
            )
            .await?;
        Ok(())
    }
}

/// Runs before anything writes to the file: refuses a damaged database, and keeps a copy of one
/// that is about to be migrated.
async fn check_and_back_up(db_path: &str) -> Result<(), DbError> {
    if db_path == ":memory:" {
        return Ok(());
    }
    let path = std::path::PathBuf::from(db_path);
    tokio::task::spawn_blocking(move || {
        if let Some(damage) = recovery::damage(&path)? {
            let hint = match recovery::latest_backup(&path)? {
                Some(backup) => format!("The latest backup is {}.", backup.display()),
                None => "There is no backup.".to_owned(),
            };
            return Err(DbError::Internal(format!(
                "{} is damaged: {damage}. {hint}",
                path.display()
            )));
        }
        recovery::backup_before_migration(&path, migration::LATEST_VERSION)?;
        Ok(())
    })
    .await
    .map_err(|error| DbError::Internal(format!("meta.db check failed: {error}")))?
}

fn legacy_diagram_layout_key(connection_id: &str) -> String {
    format!("dbpro.gpui.legacy-er-layout.{connection_id}")
}
