use super::connector::OracleConnector;
use super::schema::value_text;
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::schema::CheckConstraint;

const CHECK_CONSTRAINTS_QUERY: &str = r#"
SELECT OWNER, TABLE_NAME, CONSTRAINT_NAME, SEARCH_CONDITION_VC
FROM ALL_CONSTRAINTS
WHERE CONSTRAINT_TYPE = 'C'
  AND TABLE_NAME IS NOT NULL
ORDER BY OWNER, TABLE_NAME, CONSTRAINT_NAME
"#;

pub(super) async fn introspect(
    connector: &OracleConnector,
    handle: &ConnectionHandle,
) -> Result<Vec<CheckConstraint>, DbError> {
    Ok(super::schema_catalog::query(connector, handle, CHECK_CONSTRAINTS_QUERY)
        .await?
        .rows
        .into_iter()
        .map(|row| CheckConstraint {
            schema: value_text(&row.0[0]),
            table_name: value_text(&row.0[1]),
            name: value_text(&row.0[2]),
            definition: value_text(&row.0[3]).trim().to_owned(),
        })
        .collect())
}
