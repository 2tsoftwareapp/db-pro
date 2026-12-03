use super::connector::OracleConnector;
use super::schema::value_text;
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::schema::{Index, IndexOrigin};
use std::collections::BTreeMap;

const INDEXES_QUERY: &str = r#"
SELECT I.TABLE_OWNER, I.TABLE_NAME, I.INDEX_NAME, I.UNIQUENESS, I.INDEX_TYPE,
       C.COLUMN_NAME,
       CASE WHEN EXISTS (
           SELECT 1
           FROM ALL_CONSTRAINTS U
           WHERE U.OWNER = I.TABLE_OWNER
             AND U.TABLE_NAME = I.TABLE_NAME
             AND U.CONSTRAINT_TYPE = 'U'
             AND U.INDEX_NAME = I.INDEX_NAME
       ) THEN 'Y' ELSE 'N' END AS UNIQUE_CONSTRAINT_INDEX
FROM ALL_INDEXES I
LEFT JOIN ALL_IND_COLUMNS C
  ON C.INDEX_OWNER = I.OWNER
 AND C.INDEX_NAME = I.INDEX_NAME
 AND C.TABLE_OWNER = I.TABLE_OWNER
 AND C.TABLE_NAME = I.TABLE_NAME
WHERE NOT EXISTS (
    SELECT 1
    FROM ALL_CONSTRAINTS P
    WHERE P.OWNER = I.TABLE_OWNER
      AND P.TABLE_NAME = I.TABLE_NAME
      AND P.CONSTRAINT_TYPE = 'P'
      AND P.INDEX_NAME = I.INDEX_NAME
)
  AND I.INDEX_TYPE <> 'LOB'
ORDER BY I.TABLE_OWNER, I.TABLE_NAME, I.INDEX_NAME, C.COLUMN_POSITION
"#;

pub(super) async fn introspect(connector: &OracleConnector, handle: &ConnectionHandle) -> Result<Vec<Index>, DbError> {
    let mut indexes = BTreeMap::<(String, String, String), Index>::new();
    for row in super::schema_catalog::query(connector, handle, INDEXES_QUERY)
        .await?
        .rows
    {
        let schema = value_text(&row.0[0]);
        let table_name = value_text(&row.0[1]);
        let name = value_text(&row.0[2]);
        let key = (schema.clone(), table_name.clone(), name.clone());
        let index = indexes.entry(key).or_insert_with(|| Index {
            name,
            columns: Vec::new(),
            unique: value_text(&row.0[3]).eq_ignore_ascii_case("UNIQUE"),
            method: value_text(&row.0[4]),
            primary: false,
            include_columns: Vec::new(),
            predicate: None,
            definition: String::new(),
            origin: if value_text(&row.0[6]).eq_ignore_ascii_case("Y") {
                IndexOrigin::UniqueConstraint
            } else {
                IndexOrigin::User
            },
            table_name,
            schema,
        });
        let column = value_text(&row.0[5]);
        if !column.is_empty() {
            index.columns.push(column);
        }
    }
    Ok(indexes.into_values().collect())
}
