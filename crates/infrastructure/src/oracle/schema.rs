use super::connector::OracleConnector;
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::CellValue;
use db_pro_core::domain::schema::{Column, IntrospectResult, PrimaryKey, Schema, Table};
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
ORDER BY OWNER, TABLE_NAME
"#;
const COLUMNS_QUERY: &str = r#"
SELECT C.OWNER, C.TABLE_NAME, C.COLUMN_NAME, C.DATA_TYPE, C.NULLABLE, C.COLUMN_ID,
       C.DATA_DEFAULT, M.IDENTITY_COLUMN, M.VIRTUAL_COLUMN
FROM ALL_TAB_COLUMNS C
JOIN ALL_TABLES T ON T.OWNER = C.OWNER AND T.TABLE_NAME = C.TABLE_NAME
JOIN ALL_TAB_COLS M ON M.OWNER = C.OWNER AND M.TABLE_NAME = C.TABLE_NAME AND M.COLUMN_NAME = C.COLUMN_NAME
ORDER BY C.OWNER, C.TABLE_NAME, C.COLUMN_ID
"#;
const PRIMARY_KEYS_QUERY: &str = r#"
SELECT C.OWNER, C.TABLE_NAME, C.CONSTRAINT_NAME, CC.COLUMN_NAME, CC.POSITION
FROM ALL_CONSTRAINTS C
JOIN ALL_CONS_COLUMNS CC
  ON CC.OWNER = C.OWNER
 AND CC.CONSTRAINT_NAME = C.CONSTRAINT_NAME
 AND CC.TABLE_NAME = C.TABLE_NAME
WHERE C.CONSTRAINT_TYPE = 'P'
ORDER BY C.OWNER, C.TABLE_NAME, CC.POSITION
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
    result.indexes = super::schema_indexes::introspect(connector, handle).await?;
    result.foreign_keys = super::schema_foreign_keys::introspect(connector, handle).await?;
    result.check_constraints = super::schema_check_constraints::introspect(connector, handle).await?;
    result.views = super::schema_objects::read_views(connector, handle).await?;
    result.functions = super::schema_objects::read_routines(connector, handle).await?;
    result.triggers = super::schema_objects::read_triggers(connector, handle).await?;
    mark_primary_key_columns(&mut result);
    Ok(result)
}

async fn read_schemas(connector: &OracleConnector, handle: &ConnectionHandle) -> Result<Vec<Schema>, DbError> {
    Ok(
        super::schema_catalog::query(connector, handle, ACCESSIBLE_SCHEMAS_QUERY)
            .await?
            .rows
            .into_iter()
            .map(|row| Schema {
                name: value_text(&row.0[0]),
            })
            .collect(),
    )
}

async fn read_tables(connector: &OracleConnector, handle: &ConnectionHandle) -> Result<Vec<Table>, DbError> {
    Ok(super::schema_catalog::query(connector, handle, TABLES_QUERY)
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
    super::schema_catalog::query(connector, handle, COLUMNS_QUERY)
        .await?
        .rows
        .into_iter()
        .map(|row| {
            let ordinal = value_text(&row.0[5])
                .parse::<usize>()
                .map_err(|error| DbError::QueryFailed(format!("Oracle returned an invalid column ordinal: {error}")))?;
            Ok(Column {
                name: value_text(&row.0[2]),
                data_type: value_text(&row.0[3]),
                nullable: value_text(&row.0[4]).eq_ignore_ascii_case("Y"),
                ordinal,
                default: match &row.0[6] {
                    CellValue::Text(value) if !value.trim().is_empty() => Some(value.clone()),
                    CellValue::Decimal(value) => Some(value.clone()),
                    CellValue::Int64(value) => Some(value.to_string()),
                    _ => None,
                },
                is_primary_key: false,
                is_unique: false,
                is_identity: value_text(&row.0[7]).eq_ignore_ascii_case("YES"),
                is_generated: value_text(&row.0[8]).eq_ignore_ascii_case("YES"),
                collation: None,
                enum_labels: Vec::new(),
                table_name: value_text(&row.0[1]),
                schema: value_text(&row.0[0]),
            })
        })
        .collect()
}

async fn read_primary_keys(connector: &OracleConnector, handle: &ConnectionHandle) -> Result<Vec<PrimaryKey>, DbError> {
    let mut grouped = BTreeMap::<(String, String, String), Vec<String>>::new();
    for row in super::schema_catalog::query(connector, handle, PRIMARY_KEYS_QUERY)
        .await?
        .rows
    {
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

pub(super) fn value_text(value: &CellValue) -> String {
    match value {
        CellValue::Text(value) | CellValue::Decimal(value) => value.clone(),
        CellValue::Int64(value) => value.to_string(),
        CellValue::Null => String::new(),
        other => format!("{other:?}"),
    }
}
