use db_pro_core::domain::error::DbError;
use db_pro_infrastructure::meta::store::SQLiteMetaStore;
use serde::Deserialize;
use std::collections::HashMap;

use crate::DbErrorDto;

#[derive(Clone)]
pub struct SchemaDiagramLayoutApi {
    meta_store: SQLiteMetaStore,
}

#[derive(Deserialize)]
struct DiagramPosition {
    schema: String,
    table: String,
    x: f32,
    y: f32,
}

impl SchemaDiagramLayoutApi {
    pub(crate) fn new(meta_store: SQLiteMetaStore) -> Self {
        Self { meta_store }
    }

    pub async fn load(
        &self,
        connection_id: &str,
        schema: &str,
        focus_table: &str,
    ) -> Result<Option<String>, DbErrorDto> {
        validate_connection_id(connection_id)?;
        let positions = self
            .meta_store
            .load_schema_diagram_layout(connection_id, schema, focus_table)
            .await
            .map_err(DbErrorDto::from)?;
        match positions {
            Some(json) => validate_positions(&json).map(|()| Some(json)),
            None => {
                let legacy = self
                    .meta_store
                    .load_legacy_schema_diagram_layout(connection_id)
                    .await
                    .map_err(DbErrorDto::from)?;
                legacy
                    .map(|json| validate_legacy_positions(&json).map(|()| json))
                    .transpose()
            }
        }
    }

    pub async fn save(
        &self,
        connection_id: &str,
        schema: &str,
        focus_table: &str,
        positions_json: &str,
    ) -> Result<(), DbErrorDto> {
        validate_connection_id(connection_id)?;
        validate_positions(positions_json)?;
        self.meta_store
            .save_schema_diagram_layout(connection_id, schema, focus_table, positions_json)
            .await
            .map_err(DbErrorDto::from)
    }

    pub async fn import_legacy_positions(&self, connection_id: &str, positions_json: &str) -> Result<(), DbErrorDto> {
        validate_connection_id(connection_id)?;
        validate_legacy_positions(positions_json)?;
        self.meta_store
            .save_legacy_schema_diagram_layout(connection_id, positions_json)
            .await
            .map_err(DbErrorDto::from)
    }
}

fn validate_connection_id(connection_id: &str) -> Result<(), DbErrorDto> {
    uuid::Uuid::parse_str(connection_id)
        .map(|_| ())
        .map_err(|error| DbErrorDto::from(DbError::Validation(format!("invalid connection id: {error}"))))
}

fn validate_positions(json: &str) -> Result<(), DbErrorDto> {
    let positions: Vec<DiagramPosition> = serde_json::from_str(json)
        .map_err(|error| DbErrorDto::from(DbError::Validation(format!("invalid diagram layout: {error}"))))?;
    if positions.iter().any(|position| {
        position.schema.is_empty() || position.table.is_empty() || !position.x.is_finite() || !position.y.is_finite()
    }) {
        return Err(DbErrorDto::from(DbError::Validation(
            "diagram positions must have table names and finite coordinates".into(),
        )));
    }
    Ok(())
}

fn validate_legacy_positions(json: &str) -> Result<(), DbErrorDto> {
    let positions: HashMap<String, [f32; 2]> = serde_json::from_str(json)
        .map_err(|error| DbErrorDto::from(DbError::Validation(format!("invalid legacy diagram layout: {error}"))))?;
    if positions
        .iter()
        .any(|(table_key, [x, y])| table_key.is_empty() || !x.is_finite() || !y.is_finite())
    {
        return Err(DbErrorDto::from(DbError::Validation(
            "legacy diagram positions must have table keys and finite coordinates".into(),
        )));
    }
    Ok(())
}
