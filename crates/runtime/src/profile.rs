//! Portable workspace profiles: connections, saved queries and preferences, without secrets.
//!
//! A profile may come from someone else, so importing one must not send a secret anywhere the
//! user did not choose: a connection that now points somewhere else loses its stored password,
//! and `env:` references are read only when the caller asks for it.

use db_pro_core::domain::connection::{Connection, ConnectionConfig};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::history::Settings;
use db_pro_core::ports::settings_repository::SettingsRepository;
use serde::{Deserialize, Serialize};

use crate::{DbErrorDto, DbProRuntime};

pub const PROFILE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
pub struct WorkspaceProfile {
    pub schema_version: u32,
    pub connections: Vec<ProfileConnection>,
    pub preferences: Settings,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProfileConnection {
    pub config: ConnectionConfig,
    /// Where the password is kept: `keyring:<id>` on the exporting machine, or `env:NAME`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_ref: Option<String>,
    #[serde(default)]
    pub saved_queries: Vec<ProfileQuery>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileQuery {
    pub name: String,
    pub sql: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

/// What to do with a connection whose name is already taken.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OnConflict {
    #[default]
    Skip,
    Overwrite,
    Rename,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ImportOptions {
    pub on_conflict: OnConflict,
    /// Read the passwords named by `env:` references.
    pub resolve_env: bool,
    pub preferences: bool,
    /// Report what would happen and change nothing.
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportAction {
    Create,
    CreateAs(String),
    Overwrite,
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedConnection {
    pub name: String,
    pub action: ImportAction,
    /// Where the connection points.
    pub target: String,
    /// The environment variable read for its password.
    pub reads_variable: Option<String>,
    /// The password still has to be entered; holds the reference from the profile.
    pub missing_secret: Option<String>,
    /// An overwrite that points somewhere else, so the stored password is removed.
    pub password_cleared: bool,
    pub queries_added: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("this profile uses schema version {0}; this DB Pro reads up to {PROFILE_SCHEMA_VERSION}")]
    UnsupportedVersion(u32),
    #[error("not a DB Pro profile: {0}")]
    Format(#[from] serde_json::Error),
    #[error("{}", .0.message)]
    Api(DbErrorDto),
    #[error("{0}")]
    Store(#[from] DbError),
}

impl From<DbErrorDto> for ProfileError {
    fn from(error: DbErrorDto) -> Self {
        Self::Api(error)
    }
}

pub fn parse_profile(text: &str) -> Result<WorkspaceProfile, ProfileError> {
    #[derive(Deserialize)]
    struct Version {
        schema_version: u32,
    }
    let Version { schema_version } = serde_json::from_str(text)?;
    if schema_version == 0 || schema_version > PROFILE_SCHEMA_VERSION {
        return Err(ProfileError::UnsupportedVersion(schema_version));
    }
    Ok(serde_json::from_str(text)?)
}

pub async fn export_profile(app: &DbProRuntime) -> Result<WorkspaceProfile, ProfileError> {
    let mut connections = Vec::new();
    for connection in app.connection_api().list_details().await? {
        let saved_queries = app
            .query_api()
            .list_saved_queries(&connection.id.to_string())
            .await?
            .into_iter()
            .map(|query| ProfileQuery {
                name: query.name,
                sql: query.sql,
                folder: query.folder,
            })
            .collect();
        connections.push(ProfileConnection {
            config: connection.config.without_secrets(),
            secret_ref: connection.secret_ref.map(|_| format!("keyring:{}", connection.id)),
            saved_queries,
        });
    }
    let mut preferences = app.meta_store().load().await?;
    // Both refer to connection ids, which mean nothing on another machine.
    preferences.default_connection_id = None;
    preferences.pinned_tables.clear();
    Ok(WorkspaceProfile {
        schema_version: PROFILE_SCHEMA_VERSION,
        connections,
        preferences,
    })
}

/// Whether the password of `old` would now be sent somewhere else, or less protected.
fn points_elsewhere(old: &ConnectionConfig, new: &ConnectionConfig) -> bool {
    let target = |config: &ConnectionConfig| {
        serde_json::json!([
            config.driver,
            config.host,
            config.port,
            config.username,
            config.ssl_mode,
            config.ssl_root_cert_path,
            config.ssh_tunnel,
            config.mongo,
        ])
    };
    target(old) != target(new)
}

fn free_name(taken: &[String], name: &str) -> String {
    (2..)
        .map(|number| format!("{name} ({number})"))
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_else(|| name.to_owned())
}

/// Imports `profile`, or with `dry_run` only says what importing it would do.
pub async fn import_profile(
    app: &DbProRuntime,
    profile: &WorkspaceProfile,
    options: ImportOptions,
) -> Result<Vec<ImportedConnection>, ProfileError> {
    let api = app.connection_api();
    let existing = api.list_details().await?;
    let mut taken: Vec<String> = existing
        .iter()
        .map(|connection| connection.config.name.clone())
        .collect();
    let mut report = Vec::new();

    for entry in &profile.connections {
        let mut config = entry.config.without_secrets();
        let same_name: Option<&Connection> = existing.iter().find(|connection| connection.config.name == config.name);
        let action = match (same_name, options.on_conflict) {
            (None, _) if !taken.contains(&config.name) => ImportAction::Create,
            (Some(_), OnConflict::Overwrite) => ImportAction::Overwrite,
            (_, OnConflict::Rename) => ImportAction::CreateAs(free_name(&taken, &config.name)),
            _ => ImportAction::Skip,
        };
        if let ImportAction::CreateAs(name) = &action {
            config.name = name.clone();
        }
        taken.push(config.name.clone());

        let reads_variable = entry
            .secret_ref
            .as_deref()
            .and_then(|reference| reference.strip_prefix("env:"))
            .filter(|_| options.resolve_env && action != ImportAction::Skip)
            .map(str::to_owned);
        let password = reads_variable
            .as_ref()
            .and_then(|variable| std::env::var(variable).ok());
        // Any overwrite that moves the connection drops its database and SSH passwords.
        let password_cleared =
            action == ImportAction::Overwrite && same_name.is_some_and(|old| points_elsewhere(&old.config, &config));
        let keeps_password = action == ImportAction::Overwrite
            && !password_cleared
            && same_name.is_some_and(|old| old.secret_ref.is_some());
        let missing_secret = match action {
            ImportAction::Skip => None,
            _ if password.is_some() || keeps_password => None,
            _ => entry.secret_ref.clone(),
        };

        let mut queries_added = 0;
        if action != ImportAction::Skip && !options.dry_run {
            let id = match (&action, same_name) {
                (ImportAction::Overwrite, Some(old)) => {
                    // Removed first, so that the new target never has the old password.
                    if password_cleared {
                        api.forget_passwords(&old.id.to_string()).await?;
                    }
                    api.update(&old.id.to_string(), config.clone(), password.as_deref())
                        .await?;
                    old.id.to_string()
                }
                _ => match password.as_deref() {
                    Some(password) => api.create_detail(config.clone(), password).await?,
                    None => api.create_awaiting_password(config.clone()).await?,
                }
                .id
                .to_string(),
            };
            let queries = app.query_api();
            let present = queries.list_saved_queries(&id).await?;
            for query in &entry.saved_queries {
                // An identical query is already there; a different one keeps its own entry.
                let duplicate = present
                    .iter()
                    .any(|saved| saved.name == query.name && saved.sql == query.sql && saved.folder == query.folder);
                if !duplicate {
                    queries
                        .save_query(&id, &query.name, &query.sql, query.folder.as_deref())
                        .await?;
                    queries_added += 1;
                }
            }
        }
        report.push(ImportedConnection {
            target: if config.host.is_empty() {
                config.database.clone()
            } else {
                format!("{}:{}/{}", config.host, config.port, config.database)
            },
            reads_variable,
            name: config.name,
            action,
            missing_secret,
            password_cleared,
            queries_added,
        });
    }

    if options.preferences && !options.dry_run {
        let store = app.meta_store();
        let current = store.load().await?;
        let mut preferences = profile.preferences.clone();
        preferences.default_connection_id = current.default_connection_id;
        preferences.pinned_tables = current.pinned_tables;
        store.save(&preferences).await?;
    }
    Ok(report)
}

#[cfg(test)]
#[path = "tests/profile_tests.rs"]
mod tests;
