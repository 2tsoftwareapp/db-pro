//! Views, routines and triggers owned by application schemas.
//!
//! Only metadata the catalog returns as plain text is read. Routine and trigger source lives in
//! `ALL_SOURCE` lines and `LONG` columns, so their `definition` stays empty instead of being
//! rebuilt or truncated; consumers treat an empty definition as "not available".

use super::connector::OracleConnector;
use super::schema::value_text;
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::schema::{Function, RelationKind, Trigger, View};

/// `TEXT_VC` holds at most this many characters; a longer view text would be cut.
const VIEW_TEXT_VC_LIMIT: usize = 4000;

const VIEWS_QUERY: &str = r#"
SELECT V.OWNER, V.VIEW_NAME, V.TEXT_LENGTH, V.TEXT_VC
FROM ALL_VIEWS V
WHERE V.OWNER IN (SELECT U.USERNAME FROM ALL_USERS U WHERE U.ORACLE_MAINTAINED = 'N')
ORDER BY V.OWNER, V.VIEW_NAME
"#;

const ROUTINES_QUERY: &str = r#"
SELECT O.OWNER, O.OBJECT_NAME, O.OBJECT_TYPE
FROM ALL_OBJECTS O
WHERE O.OBJECT_TYPE IN ('FUNCTION', 'PROCEDURE', 'PACKAGE')
  AND O.OWNER IN (SELECT U.USERNAME FROM ALL_USERS U WHERE U.ORACLE_MAINTAINED = 'N')
ORDER BY O.OWNER, O.OBJECT_NAME, O.OBJECT_TYPE
"#;

const TRIGGERS_QUERY: &str = r#"
SELECT T.OWNER, T.TRIGGER_NAME, T.TABLE_NAME, T.TRIGGER_TYPE, T.TRIGGERING_EVENT, T.STATUS
FROM ALL_TRIGGERS T
WHERE T.OWNER IN (SELECT U.USERNAME FROM ALL_USERS U WHERE U.ORACLE_MAINTAINED = 'N')
ORDER BY T.OWNER, T.TRIGGER_NAME
"#;

pub(super) async fn read_views(connector: &OracleConnector, handle: &ConnectionHandle) -> Result<Vec<View>, DbError> {
    Ok(super::schema_catalog::query(connector, handle, VIEWS_QUERY)
        .await?
        .rows
        .into_iter()
        .map(|row| {
            let schema = value_text(&row.0[0]);
            let name = value_text(&row.0[1]);
            let text_length = value_text(&row.0[2]).parse::<usize>().ok();
            let definition = view_definition(&schema, &name, text_length, &value_text(&row.0[3]));
            View {
                name,
                schema,
                definition,
                kind: RelationKind::View,
            }
        })
        .collect())
}

pub(super) async fn read_routines(
    connector: &OracleConnector,
    handle: &ConnectionHandle,
) -> Result<Vec<Function>, DbError> {
    Ok(super::schema_catalog::query(connector, handle, ROUTINES_QUERY)
        .await?
        .rows
        .into_iter()
        .map(|row| Function {
            schema: value_text(&row.0[0]),
            name: value_text(&row.0[1]),
            routine_type: value_text(&row.0[2]),
            // Return types live in ALL_ARGUMENTS, which is too slow to scan on large catalogs.
            data_type: String::new(),
            definition: String::new(),
            identity_arguments: String::new(),
            language: "PL/SQL".to_owned(),
            volatility: String::new(),
            security_definer: false,
            parameters: Vec::new(),
        })
        .collect())
}

pub(super) async fn read_triggers(
    connector: &OracleConnector,
    handle: &ConnectionHandle,
) -> Result<Vec<Trigger>, DbError> {
    Ok(super::schema_catalog::query(connector, handle, TRIGGERS_QUERY)
        .await?
        .rows
        .into_iter()
        .map(|row| Trigger {
            schema: value_text(&row.0[0]),
            name: value_text(&row.0[1]),
            table_name: value_text(&row.0[2]),
            timing: value_text(&row.0[3]),
            event: value_text(&row.0[4]),
            enabled: value_text(&row.0[5]).eq_ignore_ascii_case("ENABLED"),
            definition: String::new(),
            function_def: String::new(),
        })
        .collect())
}

/// `CREATE OR REPLACE VIEW` text, or empty when `TEXT_VC` cannot hold the whole query.
pub(super) fn view_definition(schema: &str, name: &str, text_length: Option<usize>, text: &str) -> String {
    let complete = text_length.is_some_and(|length| length <= VIEW_TEXT_VC_LIMIT);
    if !complete || text.trim().is_empty() {
        return String::new();
    }
    format!(
        "CREATE OR REPLACE VIEW {}.{} AS\n{}",
        quote(schema),
        quote(name),
        text.trim_end()
    )
}

fn quote(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

#[cfg(test)]
#[path = "tests/schema_objects_tests.rs"]
mod tests;
