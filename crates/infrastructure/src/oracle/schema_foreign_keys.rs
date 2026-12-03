use super::connector::OracleConnector;
use super::schema::value_text;
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::schema::ForeignKey;
use db_pro_core::ports::DbConnector;

const FOREIGN_KEYS_QUERY: &str = r#"
SELECT C.OWNER, C.TABLE_NAME, C.CONSTRAINT_NAME, CC.COLUMN_NAME,
       RC.OWNER, RC.TABLE_NAME, RCC.COLUMN_NAME,
       C.DELETE_RULE, C.DEFERRABLE, C.DEFERRED
FROM ALL_CONSTRAINTS C
JOIN ALL_CONS_COLUMNS CC
  ON CC.OWNER = C.OWNER
 AND CC.CONSTRAINT_NAME = C.CONSTRAINT_NAME
 AND CC.TABLE_NAME = C.TABLE_NAME
JOIN ALL_CONSTRAINTS RC
  ON RC.OWNER = C.R_OWNER
 AND RC.CONSTRAINT_NAME = C.R_CONSTRAINT_NAME
JOIN ALL_CONS_COLUMNS RCC
  ON RCC.OWNER = RC.OWNER
 AND RCC.CONSTRAINT_NAME = RC.CONSTRAINT_NAME
 AND RCC.TABLE_NAME = RC.TABLE_NAME
 AND RCC.POSITION = CC.POSITION
WHERE C.CONSTRAINT_TYPE = 'R'
ORDER BY C.OWNER, C.TABLE_NAME, C.CONSTRAINT_NAME, CC.POSITION
"#;

pub(super) async fn introspect(
    connector: &OracleConnector,
    handle: &ConnectionHandle,
) -> Result<Vec<ForeignKey>, DbError> {
    let rows = connector.query(handle, FOREIGN_KEYS_QUERY, &[]).await?.rows;
    let mut foreign_keys: Vec<ForeignKey> = Vec::new();

    for row in rows {
        let from_schema = value_text(&row.0[0]);
        let from_table = value_text(&row.0[1]);
        let name = value_text(&row.0[2]);
        let to_schema = value_text(&row.0[4]);
        let to_table = value_text(&row.0[5]);
        let current = foreign_keys.last_mut().filter(|foreign_key| {
            foreign_key.schema == from_schema
                && foreign_key.from_table == from_table
                && foreign_key.name == name
                && foreign_key.to_schema == to_schema
                && foreign_key.to_table == to_table
        });

        if let Some(foreign_key) = current {
            foreign_key.from_columns.push(value_text(&row.0[3]));
            foreign_key.to_columns.push(value_text(&row.0[6]));
            continue;
        }

        foreign_keys.push(ForeignKey {
            name,
            from_table,
            from_columns: vec![value_text(&row.0[3])],
            to_table,
            to_columns: vec![value_text(&row.0[6])],
            schema: from_schema,
            to_schema,
            on_update: "NO ACTION".to_owned(),
            on_delete: value_text(&row.0[7]),
            match_option: String::new(),
            deferrable: value_text(&row.0[8]) == "DEFERRABLE",
            initially_deferred: value_text(&row.0[9]) == "DEFERRED",
        });
    }

    Ok(foreign_keys)
}
