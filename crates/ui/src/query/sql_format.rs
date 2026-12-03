use crate::editor::SqlDialect;

/// Formats SQL using the default PostgreSQL string rules.
pub fn format_sql(sql: &str) -> String {
    db_pro_core::domain::query::sql_format::format_sql(sql, false)
}

/// Formats SQL with the active editor dialect's string-escape rules.
pub fn format_sql_for_dialect(sql: &str, dialect: SqlDialect) -> String {
    db_pro_core::domain::query::sql_format::format_sql(sql, matches!(dialect, SqlDialect::Generic))
}

#[cfg(test)]
#[path = "tests/sql_format_tests.rs"]
mod tests;
