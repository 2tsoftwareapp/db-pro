mod connection_lookup;
mod connections;
mod exit_code;
mod mcp;
mod output;
mod profile;
mod query;
mod schema;

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use db_pro_runtime::{resolve_data_dir, DbProRuntime};

use connections::ConnectionsCommand;
use exit_code::CliExitCode;
use mcp::McpArgs;
use profile::ProfileCommand;
use query::QueryArgs;
use schema::SchemaCommand;

/// Official db-pro CLI workbench: test saved connections, run SQL, and dump schema DDL from
/// scripts and CI, sharing the same `meta.db`, secret store, and safety policies as the GUI.
#[derive(Parser)]
#[command(name = "db-pro", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Work with saved connection profiles.
    Connections {
        #[command(subcommand)]
        command: ConnectionsCommand,
    },
    /// Run a SQL statement against a saved connection.
    Query(QueryArgs),
    /// Work with a connection's schema.
    Schema {
        #[command(subcommand)]
        command: SchemaCommand,
    },
    /// Serve MCP tools over stdio for one saved connection (list_schemas, describe_table,
    /// explain_query, run_readonly_query).
    Mcp(McpArgs),
    /// Move connections and saved queries between machines, without passwords.
    Profile {
        #[command(subcommand)]
        command: ProfileCommand,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: failed to start the async runtime: {error}");
            return CliExitCode::Internal.into();
        }
    };
    runtime.block_on(run(cli))
}

async fn run(cli: Cli) -> ExitCode {
    let data_dir = resolve_data_dir();
    let app = match DbProRuntime::new(data_dir).await {
        Ok(app) => app,
        Err(error) => {
            eprintln!("error: failed to initialize db-pro: {error}");
            return CliExitCode::Internal.into();
        }
    };

    match cli.command {
        Command::Connections { command } => connections::run(&app, command).await,
        Command::Query(args) => query::run(&app, args).await,
        Command::Schema { command } => schema::run(&app, command).await,
        Command::Mcp(args) => mcp::run(&app, args).await,
        Command::Profile { command } => profile::run(&app, command).await,
    }
}
