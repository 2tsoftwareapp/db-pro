use std::sync::{Arc, OnceLock};

use keyring_core::api::CredentialStoreApi as _;
use keyring_core::{Entry, Error};
use linux_keyutils_keyring_store::Store as KeyutilsStore;
use zbus_secret_service_keyring_store::Store as SecretServiceStore;

pub(super) struct PersistentEntry {
    keyutils: Entry,
    persistent: Entry,
}

impl PersistentEntry {
    pub(super) fn new(service: &str, user: &str) -> Result<Self, Error> {
        Ok(Self {
            keyutils: keyutils_store()?.build(service, user, None)?,
            persistent: secret_service_store()?.build(service, user, None)?,
        })
    }

    pub(super) fn set_password(&self, password: &str) -> Result<(), Error> {
        let previous = self.keyutils.get_password();
        self.keyutils.set_password(password)?;
        if let Err(error) = self.persistent.set_password(password) {
            self.rollback_keyutils(previous)?;
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn get_password(&self) -> Result<String, Error> {
        if let Ok(password) = self.keyutils.get_password() {
            return Ok(password);
        }
        let password = self.persistent.get_password().map_err(map_ambiguous_to_missing)?;
        self.keyutils.set_password(&password)?;
        Ok(password)
    }

    pub(super) fn delete_credential(&self) -> Result<(), Error> {
        if let Err(error) = self.keyutils.delete_credential() {
            tracing::debug!("cannot delete keyutils cache entry: {error}");
        }
        self.persistent.delete_credential()
    }

    fn rollback_keyutils(&self, previous: Result<String, Error>) -> Result<(), Error> {
        match previous {
            Ok(password) => self.keyutils.set_password(&password),
            Err(Error::NoEntry) => self.keyutils.delete_credential(),
            Err(error) => Err(error),
        }
    }
}

fn keyutils_store() -> Result<&'static Arc<KeyutilsStore>, Error> {
    static STORE: OnceLock<Result<Arc<KeyutilsStore>, String>> = OnceLock::new();
    cached_store(STORE.get_or_init(|| KeyutilsStore::new().map_err(|error| error.to_string())))
}

fn secret_service_store() -> Result<&'static Arc<SecretServiceStore>, Error> {
    static STORE: OnceLock<Result<Arc<SecretServiceStore>, String>> = OnceLock::new();
    cached_store(STORE.get_or_init(|| SecretServiceStore::new().map_err(|error| error.to_string())))
}

fn cached_store<T>(store: &Result<Arc<T>, String>) -> Result<&Arc<T>, Error> {
    match store {
        Ok(store) => Ok(store),
        Err(message) => Err(Error::PlatformFailure(Box::new(std::io::Error::other(message.clone())))),
    }
}

fn map_ambiguous_to_missing(error: Error) -> Error {
    match error {
        Error::Ambiguous(_) => Error::NoEntry,
        error => error,
    }
}
