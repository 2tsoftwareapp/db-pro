use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::domain::connection::{Connection, ConnectionConfig, ConnectionHandle, ConnectionId, DriverType};
use crate::domain::error::DbError;
use crate::ports::{ConnectionRepository, DbConnector, IntrospectionCache, SecretStore};

use super::registry::{ConnectionRegistry, RegisterResult};

#[path = "connection_update.rs"]
mod connection_update;

const CLOSE_LOST_SESSION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
const DATABASE_PASSWORD_REQUIRED: &str =
    "Database password is required. Choose \"No password\" if the server does not ask for one.";

tokio::task_local! {
    static CONNECTING_ID: ConnectionId;
}

/// The saved profile identity is separate from the reusable connection config.
pub fn connecting_id() -> Option<ConnectionId> {
    CONNECTING_ID.try_with(|id| *id).ok()
}

pub struct ConnectionService {
    connector: Box<dyn DbConnector>,
    repo: Box<dyn ConnectionRepository>,
    secrets: Box<dyn SecretStore>,
    registry: Arc<ConnectionRegistry>,
    introspection_cache: Option<Box<dyn IntrospectionCache>>,
    pending_disconnects: Mutex<HashMap<ConnectionId, Vec<ConnectionHandle>>>,
    /// Serializes every mutation that spans the secret store and the connection
    /// repository. Without it, two concurrent updates (or an update racing a
    /// delete) could interleave secret writes with `repo.save` and leave the
    /// stored secret belonging to a different saved config (#632).
    /// The same lock protects session passwords so readers see the matching profile.
    write_ops: tokio::sync::Mutex<HashMap<ConnectionId, String>>,
}

impl ConnectionService {
    pub fn new(
        connector: Box<dyn DbConnector>,
        repo: Box<dyn ConnectionRepository>,
        secrets: Box<dyn SecretStore>,
        registry: Arc<ConnectionRegistry>,
    ) -> Self {
        Self {
            connector,
            repo,
            secrets,
            registry,
            introspection_cache: None,
            pending_disconnects: Mutex::new(HashMap::new()),
            write_ops: tokio::sync::Mutex::new(HashMap::new()),
        }
    }

    pub fn with_introspection_cache(mut self, cache: Box<dyn IntrospectionCache>) -> Self {
        self.introspection_cache = Some(cache);
        self
    }

    fn secret_key(id: &ConnectionId) -> String {
        format!("connection/{}/password", id)
    }

    fn ssh_secret_key(id: &ConnectionId) -> String {
        format!("connection/{}/ssh_password", id)
    }

    fn session_only(config: &ConnectionConfig) -> bool {
        config
            .tags
            .iter()
            .any(|tag| tag.eq_ignore_ascii_case("auth:session-password"))
    }

    fn requires_database_secret(config: &ConnectionConfig) -> bool {
        if uses_no_password(config) {
            return false;
        }
        if config.driver == DriverType::MongoDb {
            return !config.username.is_empty();
        }
        if config
            .tags
            .iter()
            .any(|t| t.eq_ignore_ascii_case("auth:ephemeral-token"))
        {
            return false;
        }
        matches!(
            config.driver,
            DriverType::Postgres | DriverType::Mysql | DriverType::SqlServer | DriverType::Oracle
        )
    }

    async fn hydrate_ssh_password(&self, id: &ConnectionId, config: &mut ConnectionConfig) -> Result<(), DbError> {
        let Some(ssh_tunnel) = config.ssh_tunnel.as_mut() else {
            return Ok(());
        };
        if ssh_tunnel.password.is_none() {
            ssh_tunnel.password = self.secrets.retrieve_secret(&Self::ssh_secret_key(id)).await?;
        }
        Ok(())
    }

    // cc-scan:allow COMPLEXITY,LONG_FUNCTION — classifier/dispatch ladder — one case per branch
    pub async fn create(&self, config: ConnectionConfig, password: &str) -> Result<Connection, DbError> {
        let mut session_passwords = self.write_ops.lock().await;
        validate_config(&config)?;
        let password = password_for_driver(&config, password);

        let needs_password = Self::requires_database_secret(&config);
        if needs_password && password.is_empty() {
            return Err(DbError::AuthFailed(DATABASE_PASSWORD_REQUIRED.into()));
        }

        let ssh_password = config
            .ssh_tunnel
            .as_ref()
            .and_then(|ssh_tunnel| ssh_tunnel.password.clone());
        let mut connection = Connection::new(config);
        let key = Self::secret_key(&connection.id);
        let session_only = needs_password && Self::session_only(&connection.config);
        let database_secret_stored = if needs_password && !session_only {
            self.secrets.store_secret(&key, password).await?;
            connection = connection.with_secret_ref(key.clone());
            true
        } else {
            false
        };

        let ssh_key = Self::ssh_secret_key(&connection.id);
        if let Some(ssh_password) = ssh_password.as_deref() {
            if let Err(error) = self.secrets.store_secret(&ssh_key, ssh_password).await {
                self.remove_created_secret(&key, database_secret_stored).await;
                return Err(error);
            }
        }
        if let Some(ssh_tunnel) = connection.config.ssh_tunnel.as_mut() {
            ssh_tunnel.password = None;
        }

        if let Err(e) = self.repo.save(&connection).await {
            self.remove_created_secret(&key, database_secret_stored).await;
            self.remove_created_secret(&ssh_key, ssh_password.is_some()).await;
            return Err(e);
        }

        if session_only {
            session_passwords.insert(connection.id, password.to_owned());
        }
        Ok(connection)
    }

    async fn remove_created_secret(&self, key: &str, stored: bool) {
        if stored {
            if let Err(error) = self.secrets.delete_secret(key).await {
                tracing::error!(
                    secret_key = %key,
                    %error,
                    "failed to clean up secret after connection creation failed"
                );
            }
        }
    }

    /// Saves a connection whose password the user has yet to enter, as a profile import does.
    pub async fn create_awaiting_password(&self, mut config: ConnectionConfig) -> Result<Connection, DbError> {
        let _write_guard = self.write_ops.lock().await;
        validate_config(&config)?;
        if let Some(ssh_tunnel) = config.ssh_tunnel.as_mut() {
            ssh_tunnel.password = None;
        }
        let connection = Connection::new(config);
        self.repo.save(&connection).await?;
        Ok(connection)
    }

    /// Removes the stored database and SSH passwords of a connection.
    pub async fn forget_passwords(&self, id: &ConnectionId) -> Result<(), DbError> {
        let mut session_passwords = self.write_ops.lock().await;
        let mut connection = self
            .repo
            .get(id)
            .await?
            .ok_or_else(|| DbError::NotFound(format!("connection {id}")))?;
        session_passwords.remove(id);
        if !Self::session_only(&connection.config) || connection.secret_ref.is_some() {
            let key = connection.secret_ref.take().unwrap_or_else(|| Self::secret_key(id));
            self.secrets.delete_secret(&key).await?;
        }
        self.secrets.delete_secret(&Self::ssh_secret_key(id)).await?;
        self.repo.save(&connection).await
    }

    pub async fn list(&self) -> Result<Vec<Connection>, DbError> {
        self.repo.list().await
    }

    pub async fn get(&self, id: &ConnectionId) -> Result<Option<Connection>, DbError> {
        self.repo.get(id).await
    }

    pub async fn update(
        &self,
        id: &ConnectionId,
        config: ConnectionConfig,
        password: Option<&str>,
    ) -> Result<(), DbError> {
        connection_update::execute(self, id, config, password).await
    }

    async fn restore_secret(&self, key: &str, previous_password: Option<&str>) {
        let result = match previous_password {
            Some(password) => self.secrets.store_secret(key, password).await,
            None => self.secrets.delete_secret(key).await,
        };
        if let Err(error) = result {
            tracing::error!("failed to restore connection secret after update failure: {error}");
        }
    }

    async fn invalidate_introspection_cache(&self, id: &ConnectionId) {
        if let Some(cache) = self.introspection_cache.as_ref() {
            if let Err(error) = cache.invalidate(id).await {
                tracing::warn!(connection_id = %id, %error, "failed to invalidate introspection cache");
            }
        }
    }

    pub async fn delete(&self, id: &ConnectionId) -> Result<(), DbError> {
        let mut session_passwords = self.write_ops.lock().await;
        if self.registry.is_active(id) || self.has_pending_disconnects(id).await {
            self.disconnect(id).await?;
        }

        let connection = self.repo.get(id).await?;

        // Collect secret keys. Retrieve is best-effort so a broken OS keyring
        // cannot block deleting the connection row itself.
        let mut secrets_to_clean: Vec<(String, Option<String>)> = Vec::new();
        if let Some(conn) = connection.as_ref() {
            if (Self::requires_database_secret(&conn.config) && !Self::session_only(&conn.config))
                || conn.secret_ref.is_some()
            {
                let key = conn.secret_ref.clone().unwrap_or_else(|| Self::secret_key(id));
                let previous = match self.secrets.retrieve_secret(&key).await {
                    Ok(value) => value,
                    Err(error) => {
                        tracing::warn!(
                            connection_id = %id,
                            secret_key = %key,
                            %error,
                            "could not retrieve database secret before delete; continuing"
                        );
                        None
                    }
                };
                secrets_to_clean.push((key, previous));
            }
            if conn.config.ssh_tunnel.is_some() {
                let key = Self::ssh_secret_key(id);
                let previous = match self.secrets.retrieve_secret(&key).await {
                    Ok(value) => value,
                    Err(error) => {
                        tracing::warn!(
                            connection_id = %id,
                            secret_key = %key,
                            %error,
                            "could not retrieve SSH secret before delete; continuing"
                        );
                        None
                    }
                };
                secrets_to_clean.push((key, previous));
            }
        }

        // Best-effort secret deletes. Failures are logged; orphaned credentials
        // must not leave the connection stuck in the navigator.
        let mut deleted_secrets: Vec<(String, Option<String>)> = Vec::new();
        for (key, previous) in secrets_to_clean {
            match self.secrets.delete_secret(&key).await {
                Ok(()) => deleted_secrets.push((key, previous)),
                Err(error) => {
                    tracing::warn!(
                        connection_id = %id,
                        secret_key = %key,
                        %error,
                        "could not delete secret; continuing with connection delete"
                    );
                }
            }
        }

        if let Err(error) = self.repo.delete(id).await {
            for (key, previous_password) in deleted_secrets {
                self.restore_secret(&key, previous_password.as_deref()).await;
            }
            return Err(error);
        }

        session_passwords.remove(id);
        self.invalidate_introspection_cache(id).await;

        Ok(())
    }

    async fn saved_password(
        &self,
        id: &ConnectionId,
        connection: Option<&Connection>,
        session_passwords: &HashMap<ConnectionId, String>,
    ) -> Result<String, DbError> {
        if connection.is_some_and(|profile| Self::session_only(&profile.config)) {
            return session_passwords.get(id).cloned().ok_or_else(|| {
                DbError::AuthFailed("Password was not saved. Edit the connection and enter the password again.".into())
            });
        }
        let key = connection
            .and_then(|profile| profile.secret_ref.clone())
            .unwrap_or_else(|| Self::secret_key(id));
        self.secrets
            .retrieve_secret(&key)
            .await?
            .ok_or_else(|| DbError::AuthFailed("password not found in secret store".into()))
    }

    /// Open a new session with the saved profile, without registering it.
    async fn open_session(&self, id: &ConnectionId) -> Result<ConnectionHandle, DbError> {
        let session_passwords = self.write_ops.lock().await;
        let connection = self
            .repo
            .get(id)
            .await?
            .ok_or_else(|| DbError::NotFound(format!("connection {id}")))?;

        let password = if Self::requires_database_secret(&connection.config) {
            self.saved_password(id, Some(&connection), &session_passwords).await?
        } else {
            String::new()
        };

        let mut config = connection.config.clone();
        self.hydrate_ssh_password(id, &mut config).await?;
        drop(session_passwords);
        CONNECTING_ID
            .scope(
                *id,
                self.connector.connect(&config, password_for_driver(&config, &password)),
            )
            .await
    }

    /// Replace a session the server ended. The new one opens first, so a failed
    /// attempt changes nothing. Closing the old one ends whatever transactions it
    /// still held, and nothing that ran on it is sent again.
    pub async fn reconnect(&self, id: &ConnectionId) -> Result<ConnectionHandle, DbError> {
        let handle = self.open_session(id).await?;
        let Some(previous) = self.registry.replace(*id, handle) else {
            return Ok(handle);
        };
        // A dead socket can keep the old pool from closing cleanly.
        match tokio::time::timeout(CLOSE_LOST_SESSION_TIMEOUT, self.connector.disconnect(&previous)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(connection_id = %id, %error, "the lost session did not close cleanly"),
            Err(_) => tracing::warn!(connection_id = %id, "closing the lost session timed out"),
        }
        Ok(handle)
    }

    pub async fn connect(&self, id: &ConnectionId) -> Result<ConnectionHandle, DbError> {
        if let Some(handle) = self.registry.get(id) {
            return Ok(handle);
        }
        let handle = self.open_session(id).await?;

        match self.registry.register_or_get(*id, handle) {
            RegisterResult::Inserted => Ok(handle),
            RegisterResult::Existing(existing) => {
                if let Err(error) = self.connector.disconnect(&handle).await {
                    self.pending_disconnects
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .entry(*id)
                        .or_default()
                        .push(handle);
                    return Err(error);
                }
                Ok(existing)
            }
        }
    }

    pub async fn disconnect(&self, id: &ConnectionId) -> Result<(), DbError> {
        let handle = self.registry.get(id);
        let has_pending = self.has_pending_disconnects(id).await;
        if handle.is_none() && !has_pending {
            return Err(DbError::NotFound(format!("connection {id} is not active")));
        }

        if let Some(handle) = handle {
            self.connector.disconnect(&handle).await?;
            self.registry.unregister(id);
        }

        self.disconnect_pending_handles(id).await
    }

    async fn has_pending_disconnects(&self, id: &ConnectionId) -> bool {
        self.pending_disconnects
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .contains_key(id)
    }

    async fn disconnect_pending_handles(&self, id: &ConnectionId) -> Result<(), DbError> {
        let handles = self
            .pending_disconnects
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(id)
            .unwrap_or_default();
        let mut remaining = Vec::new();
        let mut first_error = None;

        for handle in handles {
            if let Err(error) = self.connector.disconnect(&handle).await {
                first_error.get_or_insert(error);
                remaining.push(handle);
            }
        }

        if !remaining.is_empty() {
            self.pending_disconnects
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .entry(*id)
                .or_default()
                .extend(remaining);
        }

        first_error.map_or(Ok(()), Err)
    }

    pub async fn test_connectivity(&self, config: &ConnectionConfig, password: &str) -> Result<(), DbError> {
        validate_config(config)?;
        let password = password_for_driver(config, password);
        if Self::requires_database_secret(config) && password.is_empty() {
            return Err(DbError::AuthFailed(DATABASE_PASSWORD_REQUIRED.into()));
        }
        self.connector.test_connection(config, password).await
    }

    pub async fn test_connectivity_with_secret(
        &self,
        id: &ConnectionId,
        config: &ConnectionConfig,
        password: &str,
    ) -> Result<(), DbError> {
        let mut config = config.clone();
        validate_config(&config)?;
        self.hydrate_ssh_password(id, &mut config).await?;
        let password = password_for_driver(&config, password);
        let resolved = if !Self::requires_database_secret(&config) {
            String::new()
        } else if password.is_empty() {
            let session_passwords = self.write_ops.lock().await;
            let saved = self.repo.get(id).await?;
            self.saved_password(id, saved.as_ref(), &session_passwords).await?
        } else {
            password.to_string()
        };
        self.connector
            .test_connection(&config, password_for_driver(&config, &resolved))
            .await
    }
}

/// Pasted passwords often carry a stray space or newline that the server then rejects
/// (Oracle answers ORA-01017), so surrounding whitespace is never part of a database password.
/// Secrets saved before this rule are trimmed when they are read back.
pub(super) fn normalize_password(password: &str) -> &str {
    password.trim()
}

pub(super) fn password_for_driver<'a>(config: &ConnectionConfig, password: &'a str) -> &'a str {
    if uses_no_password(config) {
        ""
    } else if config.driver == DriverType::MongoDb {
        password
    } else {
        normalize_password(password)
    }
}

fn uses_no_password(config: &ConnectionConfig) -> bool {
    config.tags.iter().any(|tag| tag.eq_ignore_ascii_case("auth:none"))
}

fn validate_config(config: &ConnectionConfig) -> Result<(), DbError> {
    config.validate().map_err(|errors| {
        let message = errors
            .iter()
            .map(|error| format!("{}: {}", error.field, error.message))
            .collect::<Vec<_>>()
            .join("; ");
        DbError::Validation(message)
    })
}

#[cfg(test)]
#[path = "tests/connection_service_tests.rs"]
mod tests;
