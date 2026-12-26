//! Reads the Table Properties screen from the PostgreSQL catalog.
//!
//! Every section is one query that returns its rows as a single JSON document. That keeps the
//! connection's row limit out of the way and lets serde map the columns by name.

use std::sync::Arc;

use async_trait::async_trait;
use db_pro_core::application::table_design::definition_parser::{parse_constraint, parse_index, parse_trigger};
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{CellValue, QueryParam};
use db_pro_core::domain::table_properties::{
    ConstraintKind, ConstraintProperties, ConstraintSpec, ForeignKeyProperties, ForeignKeySpec, IndexProperties,
    IndexSpec, TableAccess, TableOverview, TableProperties, TriggerMode, TriggerProperties, TriggerSpec,
};
use db_pro_core::ports::{DbConnector, TablePropertiesReader};
use serde::de::DeserializeOwned;
use serde::Deserialize;

#[path = "table_properties/queries.rs"]
mod queries;

pub struct PostgresTablePropertiesReader {
    connector: Arc<dyn DbConnector>,
}

#[derive(Deserialize)]
struct ConstraintRow {
    name: String,
    kind: ConstraintKind,
    definition: String,
    deferrable: bool,
    initially_deferred: bool,
    validated: bool,
    comment: Option<String>,
    index_method: Option<String>,
}

#[derive(Deserialize)]
struct ForeignKeyRow {
    #[serde(flatten)]
    spec: ForeignKeySpec,
    definition: String,
    indexed: bool,
    from_parent: bool,
}

#[derive(Deserialize)]
struct IndexRow {
    name: String,
    definition: String,
    method: String,
    comment: Option<String>,
    primary: bool,
    valid: bool,
    constraint: Option<String>,
    bytes: Option<u64>,
    scans: Option<u64>,
}

#[derive(Deserialize)]
struct TriggerRow {
    name: String,
    definition: String,
    mode: TriggerMode,
    comment: Option<String>,
    is_constraint: bool,
    from_parent: bool,
}

#[derive(Deserialize)]
struct RoleRow {
    role: String,
}

impl PostgresTablePropertiesReader {
    pub fn new(connector: Arc<dyn DbConnector>) -> Self {
        Self { connector }
    }

    async fn table_oid(&self, handle: &ConnectionHandle, schema: &str, table: &str) -> Result<String, DbError> {
        let params = [QueryParam::Text(schema.to_owned()), QueryParam::Text(table.to_owned())];
        let result = self.connector.query(handle, queries::TABLE_OID, &params).await?;
        first_text(&result.rows).ok_or_else(|| DbError::NotFound(format!("table {schema}.{table}")))
    }

    /// Rows of one section query, which takes the table's oid as `$1`.
    async fn section<T: DeserializeOwned>(
        &self,
        handle: &ConnectionHandle,
        oid: &str,
        sql: &str,
    ) -> Result<Vec<T>, DbError> {
        let sql = format!("SELECT coalesce(json_agg(section), '[]')::text FROM ({sql}) section");
        let result = self
            .connector
            .query(handle, &sql, &[QueryParam::Text(oid.to_owned())])
            .await?;
        let json = first_text(&result.rows).unwrap_or_else(|| "[]".to_owned());
        serde_json::from_str(&json)
            .map_err(|error| DbError::IntrospectionFailed(format!("unexpected catalog data: {error}")))
    }

    async fn access(&self, handle: &ConnectionHandle, oid: &str) -> Result<TableAccess, DbError> {
        let security = self.section(handle, oid, queries::ROW_SECURITY).await?;
        let mut grants = self.section(handle, oid, queries::GRANTS).await?;
        grants.extend(self.section(handle, oid, queries::INHERITED_GRANTS).await?);
        let roles: Vec<RoleRow> = self.section(handle, oid, queries::ROLES).await?;
        Ok(TableAccess {
            security: security.into_iter().next().unwrap_or_default(),
            grants,
            policies: self.section(handle, oid, queries::POLICIES).await?,
            roles: roles.into_iter().map(|row| row.role).collect(),
        })
    }
}

#[async_trait]
impl TablePropertiesReader for PostgresTablePropertiesReader {
    async fn read(&self, handle: &ConnectionHandle, schema: &str, table: &str) -> Result<TableProperties, DbError> {
        let oid = self.table_oid(handle, schema, table).await?;
        let overview: Vec<TableOverview> = self.section(handle, &oid, queries::OVERVIEW).await?;
        let constraints: Vec<ConstraintRow> = self.section(handle, &oid, queries::CONSTRAINTS).await?;
        let foreign_keys: Vec<ForeignKeyRow> = self.section(handle, &oid, queries::FOREIGN_KEYS).await?;
        let indexes: Vec<IndexRow> = self.section(handle, &oid, queries::INDEXES).await?;
        let triggers: Vec<TriggerRow> = self.section(handle, &oid, queries::TRIGGERS).await?;
        Ok(TableProperties {
            schema: schema.to_owned(),
            table: table.to_owned(),
            overview: overview.into_iter().next().unwrap_or_default(),
            columns: self.section(handle, &oid, queries::COLUMNS).await?,
            constraints: constraints.into_iter().map(constraint).collect(),
            foreign_keys: foreign_keys.into_iter().map(foreign_key).collect(),
            inbound: self.section(handle, &oid, queries::INBOUND).await?,
            indexes: indexes.into_iter().map(index).collect(),
            triggers: triggers.into_iter().map(trigger).collect(),
            statistics: self.section(handle, &oid, queries::STATISTICS).await?,
            access: Some(self.access(handle, &oid).await?),
        })
    }
}

fn first_text(rows: &[db_pro_core::domain::query::Row]) -> Option<String> {
    match rows.first()?.0.first()? {
        CellValue::Text(text) => Some(text.clone()),
        _ => None,
    }
}

fn constraint(row: ConstraintRow) -> ConstraintProperties {
    let parsed = parse_constraint(&row.name, row.kind, &row.definition);
    ConstraintProperties {
        spec: ConstraintSpec {
            deferrable: row.deferrable,
            initially_deferred: row.initially_deferred,
            validated: row.validated,
            comment: row.comment,
            ..parsed.unwrap_or(ConstraintSpec {
                name: row.name,
                kind: row.kind,
                expression: row.definition,
                ..ConstraintSpec::default()
            })
        },
        index_method: row.index_method,
    }
}

fn foreign_key(row: ForeignKeyRow) -> ForeignKeyProperties {
    let locked = if row.from_parent {
        Some("This key belongs to the partitioned parent table. Change it there.")
    } else if row.definition.contains("SET NULL (") || row.definition.contains("SET DEFAULT (") {
        Some("This key resets only some of its columns, which the form cannot express.")
    } else if row.definition.contains("PERIOD ") || row.definition.ends_with("NOT ENFORCED") {
        Some("This key uses options the form cannot express.")
    } else {
        None
    };
    ForeignKeyProperties {
        spec: row.spec,
        indexed: row.indexed,
        locked: locked.map(str::to_owned),
        from_parent: row.from_parent,
    }
}

fn index(row: IndexRow) -> IndexProperties {
    let parsed = parse_index(&row.name, &row.definition);
    IndexProperties {
        spec: IndexSpec {
            comment: row.comment,
            ..parsed.unwrap_or(IndexSpec {
                name: row.name,
                method: row.method,
                ..IndexSpec::default()
            })
        },
        definition: row.definition,
        primary: row.primary,
        valid: row.valid,
        constraint: row.constraint,
        bytes: row.bytes,
        scans: row.scans,
    }
}

fn trigger(row: TriggerRow) -> TriggerProperties {
    // A constraint trigger reads like any other once its extra keyword is gone. It stays locked,
    // because creating it again as a plain trigger would drop its deferral.
    let readable = row
        .definition
        .replacen("CREATE CONSTRAINT TRIGGER", "CREATE TRIGGER", 1);
    let parsed = parse_trigger(&row.name, &readable);
    let locked = if row.from_parent {
        Some("This trigger belongs to the partitioned parent table. Change it there.")
    } else if row.is_constraint {
        Some("Constraint triggers can be dropped here, but not edited.")
    } else if parsed.is_none() {
        Some("The definition of this trigger could not be read.")
    } else {
        None
    };
    TriggerProperties {
        spec: TriggerSpec {
            mode: row.mode,
            comment: row.comment,
            ..parsed.unwrap_or(TriggerSpec {
                name: row.name,
                ..TriggerSpec::default()
            })
        },
        definition: row.definition,
        locked: locked.map(str::to_owned),
        from_parent: row.from_parent,
    }
}

#[cfg(test)]
#[path = "tests/table_properties_tests.rs"]
mod tests;
