//! `db-pro profile export|import`: move connections and saved queries between machines.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Subcommand, ValueEnum};
use db_pro_runtime::{
    export_profile, import_profile, parse_profile, DbProRuntime, ImportAction, ImportOptions, ImportedConnection,
    OnConflict,
};

use crate::exit_code::CliExitCode;
use crate::output::write_stdout;

#[derive(Subcommand)]
pub enum ProfileCommand {
    /// Write connections, saved queries and preferences to a file. Passwords are never written,
    /// but saved query text is written as it is.
    Export {
        /// A file that does not exist yet.
        file: PathBuf,
    },
    /// Read a profile written by `export`.
    Import {
        file: PathBuf,
        /// What to do with a connection whose name is already taken.
        #[arg(long, value_enum, default_value = "skip")]
        on_conflict: Conflict,
        /// Read passwords from the variables named by `env:NAME` references. Only use this with a
        /// profile you trust: check the hosts with `--dry-run` first.
        #[arg(long)]
        resolve_env: bool,
        /// Also replace your preferences with those in the profile.
        #[arg(long)]
        preferences: bool,
        /// Show what would happen and change nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Conflict {
    Skip,
    Overwrite,
    Rename,
}

pub async fn run(app: &DbProRuntime, command: ProfileCommand) -> ExitCode {
    let outcome = match command {
        ProfileCommand::Export { file } => export(app, file).await,
        ProfileCommand::Import {
            file,
            on_conflict,
            resolve_env,
            preferences,
            dry_run,
        } => {
            let on_conflict = match on_conflict {
                Conflict::Skip => OnConflict::Skip,
                Conflict::Overwrite => OnConflict::Overwrite,
                Conflict::Rename => OnConflict::Rename,
            };
            let options = ImportOptions {
                on_conflict,
                resolve_env,
                preferences,
                dry_run,
            };
            import(app, file, options).await
        }
    };
    outcome.unwrap_or_else(|message| {
        eprintln!("error: {message}");
        CliExitCode::Usage.into()
    })
}

async fn export(app: &DbProRuntime, file: PathBuf) -> Result<ExitCode, String> {
    let profile = export_profile(app).await.map_err(|error| error.to_string())?;
    let text = serde_json::to_string_pretty(&profile).map_err(|error| error.to_string())?;
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
        .and_then(|mut out| out.write_all(text.as_bytes()));
    written.map_err(|error| format!("could not write {}: {error}", file.display()))?;
    Ok(write_stdout(|out| {
        writeln!(
            out,
            "Exported {} connection(s) to {}.",
            profile.connections.len(),
            file.display()
        )
    }))
}

async fn import(app: &DbProRuntime, file: PathBuf, options: ImportOptions) -> Result<ExitCode, String> {
    let text = fs::read_to_string(&file).map_err(|error| format!("could not read {}: {error}", file.display()))?;
    let profile = parse_profile(&text).map_err(|error| error.to_string())?;
    let report = import_profile(app, &profile, options)
        .await
        .map_err(|error| error.to_string())?;
    Ok(write_stdout(|out| {
        if options.dry_run {
            writeln!(out, "Dry run: nothing is changed.")?;
        }
        for connection in &report {
            write_connection(out, connection)?;
        }
        Ok(())
    }))
}

fn write_connection(out: &mut impl Write, connection: &ImportedConnection) -> std::io::Result<()> {
    let action = match &connection.action {
        ImportAction::Create => "create".to_owned(),
        ImportAction::CreateAs(name) => format!("create as \"{name}\""),
        ImportAction::Overwrite => "overwrite".to_owned(),
        ImportAction::Skip => "skip (name is taken)".to_owned(),
    };
    writeln!(out, "{}  [{}]: {action}", connection.name, connection.target)?;
    if let Some(variable) = &connection.reads_variable {
        writeln!(
            out,
            "  reads ${variable} and uses it as the password for {}",
            connection.target
        )?;
    }
    if connection.password_cleared {
        writeln!(
            out,
            "  the connection points somewhere else: its stored passwords are removed"
        )?;
    }
    if let Some(reference) = &connection.missing_secret {
        writeln!(out, "  password still to be entered ({reference})")?;
    }
    Ok(())
}
