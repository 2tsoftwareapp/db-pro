//! Secret storage policy shared by native startup and runtime construction.
use super::{
    file_secret_fallback_enabled_for, os_keyring_enabled, KeyringVault, PathBuf, ALLOW_FILE_SECRET_FALLBACK_ENV,
    KEYRING_SERVICE,
};

pub fn is_dev_secret_store_path(debug_build: bool, path: &str) -> bool {
    debug_build && (path.contains("/target/debug/") || path.contains("\\target\\debug\\"))
}

pub(super) struct SecretPolicy {
    debug: bool,
    keyring: bool,
    file: bool,
}

pub(super) fn configured_policy() -> SecretPolicy {
    SecretPolicy::new(
        cfg!(debug_assertions),
        os_keyring_enabled(),
        std::env::var(ALLOW_FILE_SECRET_FALLBACK_ENV).ok().as_deref(),
    )
}

impl SecretPolicy {
    fn new(debug: bool, keyring: bool, opt_in: Option<&str>) -> Self {
        Self {
            debug,
            keyring,
            file: (debug || keyring) && file_secret_fallback_enabled_for(debug, opt_in),
        }
    }

    pub(super) fn uses_file(&self) -> bool {
        self.file
    }

    pub(super) fn build(self, dir: PathBuf) -> KeyringVault {
        let service = if self.keyring { KEYRING_SERVICE } else { "" };
        let vault = KeyringVault::new(service, dir).with_session_fallback();
        if !self.keyring {
            tracing::warn!("OS keyring disabled. Secrets are not protected by the OS keyring");
        }
        if !self.file {
            return vault;
        }
        if self.debug {
            vault.with_fallback()
        } else {
            vault.with_keyring_file_fallback()
        }
    }
}

#[cfg(test)]
#[path = "tests/secret_status_tests.rs"]
mod tests;
