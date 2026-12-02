use super::connector::OracleConnector;
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::CellValue;
use db_pro_core::domain::schema::{Column, IntrospectResult, PrimaryKey, Schema, Table};
use db_pro_core::ports::DbConnector;
use std::collections::BTreeMap;

const ACCESSIBLE_SCHEMAS_QUERY: &str = r#"
SELECT OWNER
FROM (
    SELECT SYS_CONTEXT('USERENV', 'CURRENT_SCHEMA') AS OWNER FROM DUAL
    UNION
    SELECT OWNER FROM ALL_TABLES
)
ORDER BY CASE WHEN OWNER = SYS_CONTEXT('USERENV', 'CURRENT_SCHEMA') THEN 0 ELSE 1 END, OWNER
"#;
const TABLES_QUERY: &str = r#"
SELECT OWNER, TABLE_NAME
FROM ALL_TABLES
WHERE OWNER = SYS_CONTEXT('USERENV', 'CURRENT_SCHEMA')
ORDER BY TABLE_NAME
"#;
const COLUMNS_QUERY: &str = r#"
SELECT OWNER, TABLE_NAME, COLUMN_NAME, DATA_TYPE, NULLABLE, COLUMN_ID
FROM ALL_TAB_COLUMNS
WHERE OWNER = SYS_CONTEXT('USERENV', 'CURRENT_SCHEMA')
ORDER BY TABLE_NAME, COLUMN_ID
"#;
const PRIMARY_KEYS_QUERY: &str = r#"
SELECT C.OWNER, C.TABLE_NAME, C.CONSTRAINT_NAME, CC.COLUMN_NAME, CC.POSITION
FROM ALL_CONSTRAINTS C
JOIN ALL_CONS_COLUMNS CC
  ON CC.OWNER = C.OWNER
 AND CC.CONSTRAINT_NAME = C.CONSTRAINT_NAME
 AND CC.TABLE_NAME = C.TABLE_NAME
WHERE C.CONSTRAINT_TYPE = 'P'
  AND C.OWNER = SYS_CONTEXT('USERENV', 'CURRENT_SCHEMA')
ORDER BY C.TABLE_NAME, CC.POSITION
"#;

pub(super) async fn introspect(
    connector: &OracleConnector,
    handle: &ConnectionHandle,
) -> Result<IntrospectResult, DbError> {
    let mut result = IntrospectResult::empty();
    result.schemas = read_schemas(connector, handle).await?;
    result.tables = read_tables(connector, handle).await?;
    result.columns = read_columns(connector, handle).await?;
    result.primary_keys = read_primary_keys(connector, handle).await?;
    mark_primary_key_columns(&mut result);
    Ok(result)
}

async fn read_schemas(connector: &OracleConnector, handle: &ConnectionHandle) -> Result<Vec<Schema>, DbError> {
    Ok(connector
        .query(handle, ACCESSIBLE_SCHEMAS_QUERY, &[])
        .await?
        .rows
        .into_iter()
        .map(|row| Schema {
            name: value_text(&row.0[0]),
        })
        .collect())
}

async fn read_tables(connector: &OracleConnector, handle: &ConnectionHandle) -> Result<Vec<Table>, DbError> {
    Ok(connector
        .query(handle, TABLES_QUERY, &[])
        .await?
        .rows
        .into_iter()
        .map(|row| Table {
            schema: value_text(&row.0[0]),
            name: value_text(&row.0[1]),
            row_count: None,
        })
        .collect())
}

async fn read_columns(connector: &OracleConnector, handle: &ConnectionHandle) -> Result<Vec<Column>, DbError> {
    Ok(connector
        .query(handle, COLUMNS_QUERY, &[])
        .await?
        .rows
        .into_iter()
        .map(|row| Column {
            name: value_text(&row.0[2]),
            data_type: value_text(&row.0[3]),
            nullable: value_text(&row.0[4]).eq_ignore_ascii_case("Y"),
            ordinal: value_text(&row.0[5]).parse().unwrap_or_default(),
            default: None,
            is_primary_key: false,
            is_unique: false,
            is_identity: false,
            is_generated: false,
            collation: None,
            enum_labels: Vec::new(),
            table_name: value_text(&row.0[1]),
            schema: value_text(&row.0[0]),
        })
        .collect())
}

async fn read_primary_keys(connector: &OracleConnector, handle: &ConnectionHandle) -> Result<Vec<PrimaryKey>, DbError> {
    let mut grouped = BTreeMap::<(String, String, String), Vec<String>>::new();
    for row in connector.query(handle, PRIMARY_KEYS_QUERY, &[]).await?.rows {
        grouped
            .entry((value_text(&row.0[0]), value_text(&row.0[1]), value_text(&row.0[2])))
            .or_default()
            .push(value_text(&row.0[3]));
    }
    Ok(grouped
        .into_iter()
        .map(|((schema, table_name, constraint_name), columns)| PrimaryKey {
            schema,
            table_name,
            constraint_name,
            columns,
        })
        .collect())
}

fn mark_primary_key_columns(result: &mut IntrospectResult) {
    for primary_key in &result.primary_keys {
        for column in &mut result.columns {
            if column.schema == primary_key.schema
                && column.table_name == primary_key.table_name
                && primary_key.columns.contains(&column.name)
            {
                column.is_primary_key = true;
            }
        }
    }
}

fn value_text(value: &CellValue) -> String {
    match value {
        CellValue::Text(value) | CellValue::Decimal(value) => value.clone(),
        CellValue::Int64(value) => value.to_string(),
        CellValue::Null => String::new(),
        other => format!("{other:?}"),
    }
}
