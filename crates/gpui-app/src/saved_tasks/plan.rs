//! What running a saved task means: the command to send, or why it cannot run.

use std::path::{Path, PathBuf};

use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::monitoring::MaintenanceAction;
use db_pro_core::domain::query::sql_parameters::discover_sql_parameters_for_driver;
use db_pro_core::domain::safety::{classify_script_safety_for_driver, StatementSafety};
use db_pro_core::domain::saved_task::{SavedTask, SavedTaskPayload};
use db_pro_protocol::{RequestId, UiCommand, UiConnectionSummary};

const EXPORT_ROWS: u32 = 1_000;

#[derive(Debug, PartialEq)]
pub(super) enum Action {
    Sql(String),
    Export {
        sql: String,
        format: &'static str,
    },
    Backup {
        output_path: String,
        custom_format: bool,
    },
    Maintenance {
        schema: Option<String>,
        table: Option<String>,
        action: MaintenanceAction,
    },
}

fn driver_of(label: &str) -> Result<DriverType, String> {
    match label.to_ascii_lowercase().as_str() {
        "postgres" | "postgresql" => Ok(DriverType::Postgres),
        "sqlite" => Ok(DriverType::SQLite),
        "mysql" => Ok(DriverType::Mysql),
        "sql server" | "sqlserver" | "mssql" => Ok(DriverType::SqlServer),
        "oracle" => Ok(DriverType::Oracle),
        _ => Err(format!("Unsupported database engine: {label}")),
    }
}

/// `schema.table` split into trimmed, non-empty parts.
fn name_parts(raw: &str) -> Result<Vec<&str>, String> {
    let parts: Vec<&str> = raw.split('.').map(str::trim).collect();
    if parts.len() > 2
        || parts
            .iter()
            .any(|part| part.is_empty() || part.chars().any(char::is_control))
    {
        return Err(format!("`{raw}` is not a table name."));
    }
    Ok(parts)
}

fn export_query(driver: DriverType, table: &str) -> Result<String, String> {
    let table = name_parts(table)?
        .into_iter()
        .map(|part| match driver {
            DriverType::Mysql => format!("`{}`", part.replace('`', "``")),
            DriverType::SqlServer => format!("[{}]", part.replace(']', "]]")),
            _ => format!("\"{}\"", part.replace('"', "\"\"")),
        })
        .collect::<Vec<_>>()
        .join(".");
    Ok(match driver {
        DriverType::SqlServer => format!("SELECT TOP {EXPORT_ROWS} * FROM {table}"),
        DriverType::Oracle => format!("SELECT * FROM {table} FETCH FIRST {EXPORT_ROWS} ROWS ONLY"),
        _ => format!("SELECT * FROM {table} LIMIT {EXPORT_ROWS}"),
    })
}

fn maintenance(driver: DriverType, operation: &str, target: Option<&str>) -> Result<Action, String> {
    let action = match operation.trim().to_ascii_lowercase().as_str() {
        "vacuum" => MaintenanceAction::Vacuum,
        "analyze" => MaintenanceAction::Analyze,
        other => return Err(format!("Unsupported maintenance operation: {other}")),
    };
    if !matches!(driver, DriverType::Postgres | DriverType::SQLite) {
        return Err("Maintenance tasks run on PostgreSQL and SQLite only.".to_owned());
    }
    let parts = match target.map(str::trim).filter(|value| !value.is_empty()) {
        Some(target) => name_parts(target)?,
        None => Vec::new(),
    };
    let (schema, table) = match parts.as_slice() {
        [schema, table] => (Some((*schema).to_owned()), Some((*table).to_owned())),
        [table] => (None, Some((*table).to_owned())),
        _ => (None, None),
    };
    if driver == DriverType::SQLite && action == MaintenanceAction::Vacuum && table.is_some() {
        return Err("SQLite VACUUM does not accept a table.".to_owned());
    }
    Ok(Action::Maintenance { schema, table, action })
}

pub(super) fn plan(task: &SavedTask, connection: &UiConnectionSummary) -> Result<Action, String> {
    let driver = driver_of(&connection.driver)?;
    match &task.payload {
        SavedTaskPayload::Sql { sql } => {
            if sql.trim().is_empty() {
                return Err("The task has no SQL.".to_owned());
            }
            match discover_sql_parameters_for_driver(sql, &connection.driver).first() {
                Some(parameter) => Err(format!("Tasks cannot use bind parameters ({}).", parameter.name)),
                None => Ok(Action::Sql(sql.clone())),
            }
        }
        SavedTaskPayload::Export { table, format } => {
            let format = match format.trim().to_ascii_lowercase().as_str() {
                "csv" => "csv",
                "tsv" => "tsv",
                "json" => "json",
                other => return Err(format!("Unsupported export format: {other}")),
            };
            let table = table.as_deref().ok_or("The export task names no table.")?;
            Ok(Action::Export {
                sql: export_query(driver, table)?,
                format,
            })
        }
        SavedTaskPayload::Backup {
            output_path,
            custom_format,
        } => {
            if output_path.trim().is_empty() {
                return Err("The backup task has no output path.".to_owned());
            }
            Ok(Action::Backup {
                output_path: output_path.clone(),
                custom_format: *custom_format,
            })
        }
        SavedTaskPayload::Maintenance { operation, target } => {
            if connection.readonly {
                return Err("The connection is read-only.".to_owned());
            }
            maintenance(driver, operation, target.as_deref())
        }
    }
}

/// The question to ask before running, when the run can destroy something.
pub(super) fn warning(task: &SavedTask, driver: &str) -> Option<&'static str> {
    match &task.payload {
        SavedTaskPayload::Sql { sql } => {
            let flagged = driver_of(driver)
                .is_ok_and(|d| classify_script_safety_for_driver(sql, d) == Some(StatementSafety::Destructive));
            (flagged || task.payload.is_destructive()).then_some("This task changes data.")
        }
        SavedTaskPayload::Export { .. } => None,
        SavedTaskPayload::Backup { output_path, .. } => Path::new(output_path)
            .exists()
            .then_some("This overwrites an existing file."),
        SavedTaskPayload::Maintenance { .. } => Some("Maintenance can lock tables."),
    }
}

impl Action {
    pub(super) fn command(&self, request_id: RequestId, connection_id: String) -> UiCommand {
        match self {
            Self::Sql(sql) | Self::Export { sql, .. } => UiCommand::RunQueryMulti {
                request_id,
                connection_id,
                sql: sql.clone(),
                schema: None,
                session_id: None,
            },
            Self::Backup {
                output_path,
                custom_format,
            } => UiCommand::Backup {
                request_id,
                connection_id,
                output_path: output_path.clone(),
                custom_format: *custom_format,
            },
            Self::Maintenance { schema, table, action } => UiCommand::MonitoringMaintenance {
                request_id,
                connection_id,
                schema: schema.clone(),
                table: table.clone(),
                action: *action,
                confirmed: true,
            },
        }
    }

    /// Exports land in the data directory, one file per task, replaced on each run.
    pub(super) fn export_target(&self, data_dir: &Path, task_id: uuid::Uuid) -> Option<(PathBuf, &'static str)> {
        let Self::Export { format, .. } = self else {
            return None;
        };
        Some((
            data_dir
                .join("task-exports")
                .join(format!("db-pro-export-{task_id}.{format}")),
            format,
        ))
    }
}
