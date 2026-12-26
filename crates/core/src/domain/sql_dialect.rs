use super::connection::DriverType;

/// Quote one identifier without interpreting dots or trimming whitespace.
/// MongoDB uses ANSI quoting for formatting purposes; it has no SQL dialect.
pub fn quote_sql_identifier(driver: DriverType, identifier: &str) -> String {
    match driver {
        DriverType::Mysql => format!("`{}`", identifier.replace('`', "``")),
        DriverType::SqlServer => format!("[{}]", identifier.replace(']', "]]")),
        DriverType::Postgres | DriverType::SQLite | DriverType::Oracle | DriverType::MongoDb | DriverType::DuckDb => {
            format!("\"{}\"", identifier.replace('"', "\"\""))
        }
    }
}

/// Quote each supplied part independently. Callers validate identifier names
/// and omit absent qualifiers before calling this function.
pub fn quote_qualified_sql_name(driver: DriverType, parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| quote_sql_identifier(driver, part))
        .collect::<Vec<_>>()
        .join(".")
}

/// Quote a table or object name with an optional schema.
pub fn qualified_sql_name(driver: DriverType, schema: &str, name: &str) -> String {
    if schema.is_empty() {
        quote_sql_identifier(driver, name)
    } else {
        quote_qualified_sql_name(driver, &[schema, name])
    }
}

#[cfg(test)]
#[path = "tests/sql_dialect_tests.rs"]
mod tests;
