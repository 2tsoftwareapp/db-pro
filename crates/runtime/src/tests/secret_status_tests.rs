use super::*;
use crate::{os_keyring_enabled_for, SecretStorageStatus};
use db_pro_core::ports::SecretStore;

#[test]
fn only_debug_builds_under_target_debug_use_the_path_override() {
    for path in ["/repo/target/debug/db-pro", r"C:\repo\target\debug\db-pro.exe"] {
        assert!(is_dev_secret_store_path(true, path));
        assert!(!is_dev_secret_store_path(false, path));
    }
    for path in [
        "/repo/target/release/db-pro",
        r"C:\repo\target\release\db-pro.exe",
        "/bin/db-pro",
    ] {
        assert!(!is_dev_secret_store_path(false, path));
        assert!(!is_dev_secret_store_path(true, path));
    }
}

#[tokio::test]
async fn disabled_release_keyring_is_session_only_even_with_file_opt_in() {
    let dir = std::env::temp_dir().join(format!("db-pro-disabled-{}", uuid::Uuid::new_v4()));
    for opt_in in [None, Some("1")] {
        let keyring = os_keyring_enabled_for(false, None, Some("1"));
        let vault = SecretPolicy::new(false, keyring, opt_in).build(dir.clone());
        assert_eq!(vault.storage_status(), SecretStorageStatus::SessionOnly);
        assert!(!vault.file_fallback_enabled());
        vault.store_secret("probe", "fixture").await.unwrap();
        assert_eq!(
            vault.retrieve_secret("probe").await.unwrap().as_deref(),
            Some("fixture")
        );
        drop(vault);
        let reopened = SecretPolicy::new(false, keyring, opt_in).build(dir.clone());
        assert!(reopened.retrieve_secret("probe").await.unwrap().is_none());
        assert!(!dir.exists());
    }
    assert!(!os_keyring_enabled_for(false, Some("1"), Some("1")));
}

#[test]
fn release_file_opt_in_requires_a_keyring_key() {
    let vault = SecretPolicy::new(false, true, Some("1")).build(PathBuf::new());
    assert_eq!(vault.storage_status(), SecretStorageStatus::EncryptedFileWithKeyringKey);
    let vault = SecretPolicy::new(false, true, None).build(PathBuf::new());
    assert_eq!(vault.storage_status(), SecretStorageStatus::OsKeyring);
}
