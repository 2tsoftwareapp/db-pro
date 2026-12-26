use super::*;
use crate::test_check::model::{Assertion, CheckParameter, ParamType, PassCondition, TestCheck};

struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dbpro-test-check-{label}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn load_missing_file_returns_empty_store() {
    let dir = TempDir::new("missing");
    let (store, path) = load(&dir.0).expect("load");
    assert!(store.checks.is_empty());
    assert_eq!(path, dir.0.join(FILE_NAME));
}

#[test]
fn save_then_load_round_trips() {
    let dir = TempDir::new("roundtrip");
    let (mut store, path) = load(&dir.0).expect("load");
    store.checks.push(TestCheck {
        id: "1".to_owned(),
        name: "orders_null_status_check".to_owned(),
        sql: "SELECT COUNT(*) AS invalid_count FROM orders WHERE batch_date = $1".to_owned(),
        parameters: vec![CheckParameter {
            token: "$1".to_owned(),
            name: "batch_date".to_owned(),
            param_type: ParamType::DateTime,
        }],
        assertion: Assertion {
            expected_column: "invalid_count".to_owned(),
            required_type: ParamType::Int64,
            condition: PassCondition::Equals,
            expected_value: "0".to_owned(),
        },
        created_at: "2026-12-21T00:00:00Z".to_owned(),
        updated_at: "2026-12-21T00:00:00Z".to_owned(),
    });
    save(&path, &store).expect("save");

    let (reloaded, _) = load(&dir.0).expect("reload");
    assert_eq!(reloaded.checks.len(), 1);
    assert_eq!(reloaded.checks[0].name, "orders_null_status_check");
    assert_eq!(reloaded.checks[0].parameters[0].param_type, ParamType::DateTime);
}

/// Restores the previous working directory on drop, so a panic inside the guarded block can't
/// leave the test process's cwd pointed at a temp directory that is about to be removed.
struct CwdGuard(std::path::PathBuf);

impl CwdGuard {
    fn enter(dir: &Path) -> Self {
        let previous = std::env::current_dir().expect("current dir");
        std::env::set_current_dir(dir).expect("set current dir");
        Self(previous)
    }
}

impl Drop for CwdGuard {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.0);
    }
}

#[test]
fn save_with_a_bare_relative_filename_does_not_fail_on_an_empty_parent() {
    // `Path::new(FILE_NAME).parent()` is `Some(Path::new(""))`, not `None`; `save` must not pass
    // that empty path to `create_dir_all`, which errors on it.
    static CWD_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _lock = CWD_LOCK.lock().expect("lock cwd");

    let dir = TempDir::new("bare-filename");
    let guard = CwdGuard::enter(&dir.0);
    let result = save(Path::new(FILE_NAME), &TestCheckStore::new());
    drop(guard);

    result.expect("save");
    let (reloaded, _) = load(&dir.0).expect("reload");
    assert!(reloaded.checks.is_empty());
}

#[test]
fn backup_corrupt_copies_the_file_to_a_sibling_corrupt_path() {
    let dir = TempDir::new("backup-corrupt");
    let path = dir.0.join(FILE_NAME);
    std::fs::write(&path, "not json").expect("write");

    backup_corrupt(&path);

    let backup = dir.0.join(format!("{FILE_NAME}.corrupt"));
    assert_eq!(std::fs::read_to_string(backup).expect("read backup"), "not json");
}

#[test]
fn backup_corrupt_is_a_no_op_when_the_source_file_is_missing() {
    let dir = TempDir::new("backup-corrupt-missing");
    let path = dir.0.join(FILE_NAME);

    backup_corrupt(&path);

    assert!(!dir.0.join(format!("{FILE_NAME}.corrupt")).exists());
}

#[test]
fn newer_version_is_rejected() {
    let dir = TempDir::new("newer-version");
    let path = dir.0.join(FILE_NAME);
    std::fs::write(&path, r#"{"version":999,"checks":[]}"#).expect("write");
    assert!(load(&dir.0).is_err());
}
