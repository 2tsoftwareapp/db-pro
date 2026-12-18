use async_trait::async_trait;
use db_pro_core::domain::error::DbError;
use db_pro_core::ports::SecretStore;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use super::encryption;
use super::fallback::{self, FallbackStore};
use super::keyring_entry::Entry as KeyringEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretStorageStatus {
    OsKeyring,
    EncryptedFileWithKeyringKey,
    SessionOnly,
    DevFileFallback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileMode {
    Disabled,
    #[cfg(debug_assertions)]
    Development,
    Keyring,
}

const PROTECTED_FILE: &str = "secrets-keyring.json";

/// OS credentials with optional session and encrypted-file fallbacks.
pub struct KeyringVault {
    service_name: String,
    fallback_dir: PathBuf,
    file_mode: FileMode,
    degraded: AtomicBool,
    fallback_store: Mutex<Option<FallbackStore>>,
    allow_session_fallback: bool,
    session_secrets: Mutex<HashMap<String, String>>,
}

impl std::fmt::Debug for KeyringVault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyringVault")
            .field("service_name", &"[REDACTED]")
            .field("fallback_dir", &self.fallback_dir)
            .field("file_mode", &self.file_mode)
            .finish()
    }
}

impl KeyringVault {
    pub fn new(service_name: impl Into<String>, fallback_dir: PathBuf) -> Self {
        Self {
            service_name: service_name.into(),
            fallback_dir,
            file_mode: FileMode::Disabled,
            degraded: AtomicBool::new(false),
            fallback_store: Mutex::new(None),
            allow_session_fallback: false,
            session_secrets: Mutex::new(HashMap::new()),
        }
    }

    /// Development files are never opened by a release build, even through this builder.
    pub fn with_fallback(self) -> Self {
        #[cfg(debug_assertions)]
        {
            let mut vault = self;
            vault.file_mode = FileMode::Development;
            tracing::warn!("development secret file enabled without OS keyring protection");
            vault
        }
        #[cfg(not(debug_assertions))]
        self.with_keyring_file_fallback()
    }

    pub fn with_keyring_file_fallback(mut self) -> Self {
        if !self.service_name.is_empty() {
            self.file_mode = FileMode::Keyring;
        }
        self
    }

    pub fn storage_status(&self) -> SecretStorageStatus {
        #[cfg(debug_assertions)]
        if self.file_mode == FileMode::Development {
            return SecretStorageStatus::DevFileFallback;
        }
        if self.service_name.is_empty() || self.degraded.load(Ordering::Relaxed) {
            return SecretStorageStatus::SessionOnly;
        }
        match self.file_mode {
            FileMode::Keyring => SecretStorageStatus::EncryptedFileWithKeyringKey,
            _ => SecretStorageStatus::OsKeyring,
        }
    }

    // Keep the warning visible for the session: a later successful write does not
    // make credentials from an earlier failed write durable.
    fn mark_degraded(&self) {
        if !self.degraded.swap(true, Ordering::Relaxed) {
            tracing::warn!("OS keyring unavailable. Secrets may only be available in this session");
        }
    }

    /// Keep credentials in memory when the OS keyring is unavailable.
    ///
    /// This preserves the current-session workflow without writing secrets to
    /// disk. The user must enter the password again after restarting the app.
    pub fn with_session_fallback(mut self) -> Self {
        self.allow_session_fallback = true;
        self
    }

    /// Whether the encrypted-file fallback is enabled for this vault.
    pub fn file_fallback_enabled(&self) -> bool {
        self.file_mode != FileMode::Disabled
    }

    /// Whether the in-memory session fallback is enabled for this vault.
    pub fn session_fallback_enabled(&self) -> bool {
        self.allow_session_fallback
    }

    // -- helpers -------------------------------------------------------------

    fn get_or_init_fallback(&self) -> Result<FallbackStore, DbError> {
        let mut guard = self
            .fallback_store
            .lock()
            .map_err(|e| DbError::Internal(format!("fallback mutex poisoned: {e}")))?;
        if let Some(store) = guard.as_ref() {
            return Ok(FallbackStore::clone_ref(store));
        }
        let path = self.fallback_dir.join(match self.file_mode {
            FileMode::Keyring => PROTECTED_FILE,
            #[cfg(debug_assertions)]
            FileMode::Development => "secrets.json",
            FileMode::Disabled => return Err(DbError::EncryptionFailed("file fallback disabled".into())),
        });
        let store = FallbackStore::new(path)?;
        *guard = Some(FallbackStore::clone_ref(&store));
        Ok(store)
    }

    fn require_fallback(&self) -> Result<(), DbError> {
        if self.file_fallback_enabled() || self.allow_session_fallback {
            Ok(())
        } else {
            Err(DbError::EncryptionFailed(
                "OS keyring unavailable and fallback is disabled; \
                 call KeyringVault::with_session_fallback() or \
                 KeyringVault::with_fallback() to enable a fallback"
                    .into(),
            ))
        }
    }

    fn file_password(&self) -> Result<Option<String>, DbError> {
        match self.file_mode {
            // Legacy development files are deliberately isolated from release builds.
            #[cfg(debug_assertions)]
            FileMode::Development => Ok(Some(self.service_name.clone())),
            FileMode::Keyring => self.keyring_file_password(),
            FileMode::Disabled => Ok(None),
        }
    }

    fn keyring_file_password(&self) -> Result<Option<String>, DbError> {
        // A separate service keeps caller-supplied credential names out of the master-key namespace.
        let Ok(entry) = KeyringEntry::new(&format!("{}.file-key", self.service_name), "v1") else {
            return self.file_key_unavailable();
        };
        // Serialize first use across worker threads. Never replace a missing key for an existing vault.
        let _guard = self
            .fallback_store
            .lock()
            .map_err(|_| DbError::Internal("fallback mutex poisoned".into()))?;
        let password = match entry.get_password() {
            Ok(value) => value,
            Err(keyring::Error::NoEntry) => {
                let exists = self
                    .fallback_dir
                    .join(PROTECTED_FILE)
                    .try_exists()
                    .map_err(|e| DbError::Io(e.to_string()))?;
                if exists {
                    return self.file_key_unavailable();
                }
                let generated = fallback::hex_encode(&encryption::random_bytes::<32>()?);
                if entry.set_password(&generated).is_err() {
                    return self.file_key_unavailable();
                }
                generated
            }
            Err(_) => return self.file_key_unavailable(),
        };
        if password.len() != 64 || !password.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(DbError::EncryptionFailed("invalid file master key".into()));
        }
        Ok(Some(password))
    }

    fn file_key_unavailable(&self) -> Result<Option<String>, DbError> {
        self.mark_degraded();
        if self.allow_session_fallback {
            Ok(None)
        } else {
            Err(DbError::EncryptionFailed("file master key unavailable".into()))
        }
    }

    fn keyring_entry(&self, key: &str) -> Result<KeyringEntry, keyring::Error> {
        if self.service_name.is_empty() {
            // An empty service name disables the keyring layer deterministically
            // across platforms (some `keyring` backends accept empty strings).
            return Err(keyring::Error::Invalid(
                "service name is empty".into(),
                "disallowed".into(),
            ));
        }
        KeyringEntry::new(&self.service_name, key)
    }

    fn store_in_keyring(&self, key: &str, value: &str) -> bool {
        if self.service_name.is_empty() {
            return false;
        }
        if self
            .keyring_entry(key)
            .and_then(|entry| entry.set_password(value))
            .is_ok()
        {
            return true;
        }
        if self.file_fallback_enabled() {
            tracing::warn!("OS keyring refused a credential. Using the encrypted file");
        } else {
            self.mark_degraded();
        }
        false
    }

    fn store_session_secret(&self, key: &str, value: &str) -> Result<(), DbError> {
        let mut secrets = self
            .session_secrets
            .lock()
            .map_err(|e| DbError::Internal(format!("session secret mutex poisoned: {e}")))?;
        secrets.insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn retrieve_session_secret(&self, key: &str) -> Result<Option<String>, DbError> {
        let secrets = self
            .session_secrets
            .lock()
            .map_err(|e| DbError::Internal(format!("session secret mutex poisoned: {e}")))?;
        Ok(secrets.get(key).cloned())
    }

    fn delete_session_secret(&self, key: &str) -> Result<(), DbError> {
        let mut secrets = self
            .session_secrets
            .lock()
            .map_err(|e| DbError::Internal(format!("session secret mutex poisoned: {e}")))?;
        secrets.remove(key);
        Ok(())
    }

    fn retrieve_unavailable_secret(&self) -> Result<Option<String>, DbError> {
        self.mark_degraded();
        self.require_fallback()?;
        Ok(None)
    }
}

fn is_keyring_unavailable(err: &keyring::Error) -> bool {
    matches!(
        err,
        keyring::Error::NoStorageAccess(_) | keyring::Error::PlatformFailure(_)
    )
}

/// Classify the result of `Entry::delete_credential` for the orphan check.
///
/// The goal state of a delete is "the key is gone". That is reached three ways: the
/// credential was deleted, there was no entry to delete, or the keyring layer is
/// *unavailable*. An unavailable keyring cannot have received the value through
/// `store_secret`'s best-effort write, so nothing can be orphaned there — the same
/// `is_keyring_unavailable` distinction `retrieve_secret` already makes (and the reverse
/// of `store_secret`, which only writes when the keyring accepts the value). Anything else
/// is an entry this vault could not delete, which must be reported (#243 K-2).
fn keyring_delete_failure(delete_result: Result<(), keyring::Error>) -> Option<String> {
    match delete_result {
        Ok(()) | Err(keyring::Error::NoEntry) => None,
        Err(error) if is_keyring_unavailable(&error) => None,
        Err(error) => Some(format!("OS keyring: {error}")),
    }
}

#[async_trait]
impl SecretStore for KeyringVault {
    async fn store_secret(&self, key: &str, value: &str) -> Result<(), DbError> {
        if self.file_fallback_enabled() {
            let Some(password) = self.file_password()? else {
                return self.store_session_secret(key, value);
            };
            self.store_fallback(key, value, &password)?;
        }
        if self.allow_session_fallback {
            self.store_session_secret(key, value)?;
        }
        if self.store_in_keyring(key, value) || self.file_fallback_enabled() || self.allow_session_fallback {
            Ok(())
        } else {
            Err(DbError::Internal(
                "the secret was not stored: the OS keyring did not accept it and no fallback store is enabled, so it \
                 would be lost at restart"
                    .to_owned(),
            ))
        }
    }

    async fn retrieve_secret(&self, key: &str) -> Result<Option<String>, DbError> {
        if self.allow_session_fallback {
            if let Some(value) = self.retrieve_session_secret(key)? {
                return Ok(Some(value));
            }
        }
        if self.file_fallback_enabled() {
            if let Some(value) = self.retrieve_fallback(key)? {
                return Ok(Some(value));
            }
        }
        if self.service_name.is_empty() {
            self.require_fallback()?;
            return Ok(None);
        }
        match self.keyring_entry(key).and_then(|entry| entry.get_password()) {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) if is_keyring_unavailable(&error) => self.retrieve_unavailable_secret(),
            Err(error) => Err(DbError::Internal(format!("keyring read failed: {error}"))),
        }
    }

    async fn delete_secret(&self, key: &str) -> Result<(), DbError> {
        let mut failures: Vec<String> = Vec::new();

        if self.file_fallback_enabled() {
            match self.get_or_init_fallback() {
                Ok(store) => {
                    if let Err(error) = store.delete(key) {
                        failures.push(format!("encrypted-file fallback: {error}"));
                    }
                }
                Err(error) => failures.push(format!("encrypted-file fallback unavailable: {error}")),
            }
        }
        if self.allow_session_fallback {
            if let Err(error) = self.delete_session_secret(key) {
                failures.push(format!("session store: {error}"));
            }
        }
        if let Ok(entry) = self.keyring_entry(key) {
            if let Some(failure) = keyring_delete_failure(entry.delete_credential()) {
                failures.push(failure);
            }
        }

        if failures.is_empty() {
            Ok(())
        } else {
            // #243 (K-2): a delete that did not take effect has to be reported, or the surviving
            // entry is an orphan nobody can see -- the `SecretStore` port has no enumeration, so the
            // caller is the only place this can surface.
            Err(DbError::Internal(format!(
                "the secret could not be deleted from every credential store ({}) -- an orphan entry may remain",
                failures.join("; ")
            )))
        }
    }
}

impl KeyringVault {
    fn store_fallback(&self, key: &str, value: &str, password: &str) -> Result<(), DbError> {
        let salt = encryption::random_bytes::<16>()?;
        let master_key = encryption::derive_key(password, &salt)?;
        let (ciphertext, nonce) = encryption::encrypt(value, &master_key)?;
        let blob = fallback::pack_encrypted(&salt, &nonce, &ciphertext);
        self.get_or_init_fallback()?.store(key, blob)
    }

    fn retrieve_fallback(&self, key: &str) -> Result<Option<String>, DbError> {
        let Some(blob) = self.get_or_init_fallback()?.retrieve(key)? else {
            return Ok(None);
        };
        let Some(password) = self.file_password()? else {
            return Ok(None);
        };
        let (salt, nonce, ciphertext) = fallback::unpack_encrypted(&blob)?;
        let master_key = encryption::derive_key(&password, &salt)?;
        encryption::decrypt(&ciphertext, &nonce, &master_key).map(Some)
    }
}

#[cfg(test)]
#[path = "tests/keyring_vault_tests.rs"]
mod tests;
