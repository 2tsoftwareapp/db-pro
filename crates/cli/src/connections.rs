use std::io::Write;
use std::process::ExitCode;

use clap::Subcommand;
use db_pro_runtime::DbProRuntime;

use crate::connection_lookup;
use crate::exit_code::report;
use crate::output::write_stdout;

#[derive(Subcommand)]
pub enum ConnectionsCommand {
    /// List saved connection profiles (id, name, driver, host, database, environment).
    List,
    /// Test connectivity for a saved connection profile, using its stored secret.
    Test {
        /// Connection id (see `list`) or its exact saved name.
        connection: String,
    },
}

pub async fn run(app: &DbProRuntime, command: ConnectionsCommand) -> ExitCode {
    match command {
        ConnectionsCommand::List => list(app).await,
        ConnectionsCommand::Test { connection } => test(app, &connection).await,
    }
}

async fn list(app: &DbProRuntime) -> ExitCode {
    let connections = match app.connection_api().list().await {
        Ok(connections) => connections,
        Err(error) => return report(&error),
    };
    write_stdout(|out| {
        writeln!(
            out,
            "{:<36}  {:<24}  {:<8}  {:<10}  HOST/DATABASE",
            "ID", "NAME", "DRIVER", "ENV"
        )?;
        for connection in connections {
            let target = if connection.host.is_empty() {
                connection.database.clone()
            } else {
                format!("{}:{}/{}", connection.host, connection.port, connection.database)
            };
            writeln!(
                out,
                "{:<36}  {:<24}  {:<8}  {:<10}  {}",
                connection.id,
                connection.name,
                connection.driver,
                connection.environment.as_label(),
                target
            )?;
        }
        Ok(())
    })
}

async fn test(app: &DbProRuntime, connection: &str) -> ExitCode {
    let found = match connection_lookup::resolve(app, connection).await {
        Ok(found) => found,
        Err(error) => return error.report(),
    };
    match app
        .connection_api()
        .test_with_secret(&found.id.to_string(), &found.config, "")
        .await
    {
        Ok(()) => write_stdout(|out| writeln!(out, "ok: connected to \"{}\"", found.config.name)),
        Err(error) => report(&error),
    }
}
