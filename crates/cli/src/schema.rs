use std::io::Write;
use std::process::ExitCode;

use clap::Subcommand;
use db_pro_runtime::DbProRuntime;

use crate::connection_lookup;
use crate::exit_code::{report, CliExitCode};
use crate::output::exit_code_for_write;

#[derive(Subcommand)]
pub enum SchemaCommand {
    /// Dump the DDL for every schema on a connection.
    Dump {
        /// Connection id (see `connections list`) or its exact saved name.
        connection: String,
    },
}

pub async fn run(app: &DbProRuntime, command: SchemaCommand) -> ExitCode {
    match command {
        SchemaCommand::Dump { connection } => dump(app, &connection).await,
    }
}

async fn dump(app: &DbProRuntime, connection: &str) -> ExitCode {
    let found = match connection_lookup::resolve(app, connection).await {
        Ok(found) => found,
        Err(error) => return error.report(),
    };
    let connection_id = found.id.to_string();
    if let Err(error) = app.connection_api().connect(&connection_id).await {
        return report(&error);
    }

    let summary = match app.schema_api().introspect_summary(&connection_id, false).await {
        Ok(summary) => summary,
        Err(error) => return report(&error),
    };

    for (index, schema) in summary.schemas.iter().enumerate() {
        let ddl = match app.schema_api().schema_ddl(&connection_id, schema).await {
            Ok(ddl) => ddl,
            Err(error) => return report(&error),
        };
        // Flushed per schema, so a failure on the last one is reported like any other.
        let mut out = std::io::stdout().lock();
        let separator = if index > 0 { "\n" } else { "" };
        if let Err(error) = writeln!(out, "{separator}-- schema: {schema}\n{ddl}").and_then(|()| out.flush()) {
            return exit_code_for_write(Err(error));
        }
    }
    CliExitCode::Success.into()
}
