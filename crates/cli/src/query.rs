use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::Args;
use db_pro_core::domain::safety::{classify_statement_safety_for_driver, StatementSafety};
use db_pro_runtime::DbProRuntime;

use crate::connection_lookup;
use crate::exit_code::{report, CliExitCode};
use crate::output::{render_query_result, OutputFormat};

#[derive(Args)]
pub struct QueryArgs {
    /// Connection id (see `connections list`) or its exact saved name.
    connection: String,
    /// SQL text to run. Omit to read from `--file` or, failing that, stdin.
    #[arg(long)]
    sql: Option<String>,
    /// Read the SQL text from this file instead of `--sql`.
    #[arg(long)]
    file: Option<PathBuf>,
    /// Output format for the result set.
    #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
    format: OutputFormat,
    /// Fail the query if it has not completed within this many milliseconds.
    #[arg(long)]
    timeout_ms: Option<u64>,
    /// Allow a write, DDL, or destructive statement on a connection tagged Production.
    /// Connections that are not tagged Production, and read statements, never need this.
    #[arg(long)]
    allow_write: bool,
}

pub async fn run(app: &DbProRuntime, args: QueryArgs) -> ExitCode {
    let sql = match read_sql(&args) {
        Ok(sql) => sql,
        Err(message) => {
            eprintln!("error: {message}");
            return CliExitCode::Usage.into();
        }
    };
    if sql.trim().is_empty() {
        eprintln!("error: no SQL given (use --sql, --file, or pipe it on stdin)");
        return CliExitCode::Usage.into();
    }

    let found = match connection_lookup::resolve(app, &args.connection).await {
        Ok(found) => found,
        Err(message) => {
            eprintln!("error: {message}");
            return CliExitCode::Usage.into();
        }
    };

    if let Some(code) = production_write_block(&found, &sql, args.allow_write) {
        return code.into();
    }

    let connection_id = found.id.to_string();
    if let Err(error) = app.connection_api().connect(&connection_id).await {
        return report(&error);
    }

    let query_api = app.query_api();
    let execution = query_api.execute(&connection_id, &sql);
    let result = match run_with_optional_timeout(execution, args.timeout_ms).await {
        Ok(result) => result,
        Err(code) => return code.into(),
    };

    match result {
        Ok(result) => match render_query_result(&result, args.format) {
            Ok(()) => CliExitCode::Success.into(),
            Err(error) => {
                eprintln!("error: failed to write output: {error}");
                CliExitCode::Internal.into()
            }
        },
        Err(error) => report(&error),
    }
}

/// `Some(code)` when `sql` must not run against `found` without `--allow-write`: a Production
/// connection, and a statement that is not a plain read.
fn production_write_block(
    found: &db_pro_core::domain::connection::Connection,
    sql: &str,
    allow_write: bool,
) -> Option<CliExitCode> {
    if !found.config.is_production() || allow_write {
        return None;
    }
    let safety = classify_statement_safety_for_driver(sql, found.config.driver);
    if matches!(safety, Some(StatementSafety::Read)) {
        return None;
    }
    eprintln!(
        "error: \"{}\" is a Production connection; this statement is not a read, so pass \
         --allow-write to run it",
        found.config.name
    );
    Some(CliExitCode::PolicyBlocked)
}

/// Runs `execution` to completion, or fails it with [`CliExitCode::SqlError`] once
/// `timeout_ms` (when given) elapses first.
async fn run_with_optional_timeout<T>(
    execution: impl std::future::Future<Output = T>,
    timeout_ms: Option<u64>,
) -> Result<T, CliExitCode> {
    let Some(timeout_ms) = timeout_ms else {
        return Ok(execution.await);
    };
    match tokio::time::timeout(Duration::from_millis(timeout_ms), execution).await {
        Ok(result) => Ok(result),
        Err(_) => {
            eprintln!("error: query timed out after {timeout_ms}ms");
            Err(CliExitCode::SqlError)
        }
    }
}

fn read_sql(args: &QueryArgs) -> Result<String, String> {
    if let Some(sql) = &args.sql {
        return Ok(sql.clone());
    }
    if let Some(path) = &args.file {
        return std::fs::read_to_string(path).map_err(|error| format!("failed to read {}: {error}", path.display()));
    }
    let mut sql = String::new();
    std::io::stdin()
        .read_to_string(&mut sql)
        .map_err(|error| format!("failed to read SQL from stdin: {error}"))?;
    Ok(sql)
}

#[cfg(test)]
#[path = "tests/query_tests.rs"]
mod tests;
