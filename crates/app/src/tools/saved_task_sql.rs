use db_pro_core::domain::connection::DriverType;

const MAX_QUALIFIED_IDENTIFIER_PARTS: usize = 3;

pub(super) fn build_export_query(driver_label: &str, table: &str) -> Result<String, String> {
    let driver = parse_driver(driver_label)?;
    if driver == DriverType::MongoDb { return Err("MongoDB document connections do not support SQL export".into()); }
    let table = quote_qualified_identifier(driver, table)?;

    Ok(match driver {
        DriverType::SqlServer => format!("SELECT TOP 1000 * FROM {table}"),
        DriverType::Oracle => format!("SELECT * FROM {table} FETCH FIRST 1000 ROWS ONLY"),
        DriverType::Postgres | DriverType::SQLite | DriverType::Mysql => {
            format!("SELECT * FROM {table} LIMIT 1000")
        }
        DriverType::MongoDb => unreachable!("MongoDB rejected before SQL export generation"),
    })
}

pub(super) fn build_maintenance_query(
    driver_label: &str,
    operation: &str,
    target: Option<&str>,
) -> Result<String, String> {
    let driver = parse_driver(driver_label)?;
    let operation = operation.trim().to_ascii_lowercase();
    let target = target
        .map(|value| quote_qualified_identifier(driver, value))
        .transpose()?;

    match (driver, operation.as_str(), target.as_deref()) {
        (DriverType::Postgres, "vacuum", target) => Ok(format_optional_target("VACUUM", target)),
        (DriverType::Postgres, "analyze", target) => Ok(format_optional_target("ANALYZE", target)),
        (DriverType::SQLite, "vacuum", None) => Ok("VACUUM".to_owned()),
        (DriverType::SQLite, "vacuum", Some(_)) => Err("SQLite VACUUM does not accept a table target".to_owned()),
        (DriverType::SQLite, "analyze", target) => Ok(format_optional_target("ANALYZE", target)),
        (DriverType::Mysql, "analyze", Some(target)) => Ok(format!("ANALYZE TABLE {target}")),
        (DriverType::Mysql, "analyze", None) => Err("MySQL ANALYZE requires a table target".to_owned()),
        (DriverType::Mysql, "vacuum", _) => Err("MySQL does not support VACUUM".to_owned()),
        (DriverType::SqlServer, _, _) => Err("SQL Server maintenance tasks are not supported".to_owned()),
        (_, _, _) => Err(format!("unsupported maintenance operation: {operation}")),
    }
}

pub(super) struct MaintenanceRequest {
    pub schema: Option<String>,
    pub table: Option<String>,
    pub action: db_pro_core::domain::monitoring::MaintenanceAction,
}

/// Validate the driver and operation, then name the table maintenance will run on.
pub(super) fn plan_maintenance(
    driver_label: &str,
    operation: &str,
    target: Option<&str>,
) -> Result<MaintenanceRequest, String> {
    let _validated = build_maintenance_query(driver_label, operation, target)?;
    let action = match operation.trim().to_ascii_lowercase().as_str() {
        "vacuum" => db_pro_core::domain::monitoring::MaintenanceAction::Vacuum,
        "analyze" => db_pro_core::domain::monitoring::MaintenanceAction::Analyze,
        _ => return Err(format!("unsupported maintenance operation: {}", operation.trim())),
    };
    let (schema, table) = split_maintenance_target(target)?;
    Ok(MaintenanceRequest { schema, table, action })
}

fn split_maintenance_target(target: Option<&str>) -> Result<(Option<String>, Option<String>), String> {
    let Some(value) = target.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok((None, None));
    };
    let parts: Vec<&str> = value.split('.').map(str::trim).collect();
    match *parts.as_slice() {
        [table] => Ok((None, Some(table.to_owned()))),
        [schema, table] => Ok((Some(schema.to_owned()), Some(table.to_owned()))),
        [catalog, schema, table] => Ok((Some(format!("{catalog}.{schema}")), Some(table.to_owned()))),
        _ => Err("identifier may contain at most three qualified parts".to_owned()),
    }
}

pub(super) fn validate_export_format(format: &str) -> Result<&'static str, String> {
    match format.trim().to_ascii_lowercase().as_str() {
        "csv" => Ok("csv"),
        "tsv" => Ok("tsv"),
        "json" => Ok("json"),
        _ => Err("export format must be csv, tsv, or json".to_owned()),
    }
}

fn parse_driver(label: &str) -> Result<DriverType, String> {
    match label.trim().to_ascii_lowercase().as_str() {
        "postgres" | "postgresql" => Ok(DriverType::Postgres),
        "sqlite" => Ok(DriverType::SQLite),
        "mysql" => Ok(DriverType::Mysql),
        "sql server" | "sqlserver" | "mssql" => Ok(DriverType::SqlServer),
        _ => Err(format!("unsupported database driver: {label}")),
    }
}

fn quote_qualified_identifier(driver: DriverType, raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err("identifier is required".to_owned());
    }

    let parts: Vec<_> = value.split('.').map(str::trim).collect();
    if parts.len() > MAX_QUALIFIED_IDENTIFIER_PARTS {
        return Err("identifier may contain at most three qualified parts".to_owned());
    }
    if parts.iter().any(|part| part.is_empty()) {
        return Err("identifier contains an empty qualified part".to_owned());
    }
    if parts.iter().any(|part| part.chars().any(char::is_control)) {
        return Err("identifier contains a control character".to_owned());
    }

    Ok(parts
        .into_iter()
        .map(|part| quote_identifier_part(driver, part))
        .collect::<Vec<_>>()
        .join("."))
}

fn quote_identifier_part(driver: DriverType, part: &str) -> String {
    match driver {
        DriverType::Mysql => format!("`{}`", part.replace('`', "``")),
        DriverType::SqlServer => format!("[{}]", part.replace(']', "]]")),
        DriverType::Oracle => format!("\"{}\"", part.replace('"', "\"\"")),
        DriverType::Postgres | DriverType::SQLite | DriverType::MongoDb => format!("\"{}\"", part.replace('"', "\"\"")),
    }
}

fn format_optional_target(operation: &str, target: Option<&str>) -> String {
    match target {
        Some(target) => format!("{operation} {target}"),
        None => operation.to_owned(),
    }
}

#[cfg(test)]
#[path = "tests/saved_task_sql_tests.rs"]
mod tests;

