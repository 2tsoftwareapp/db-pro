use super::*;

#[test]
fn production_requires_unlock_and_separate_single_use_confirmation() {
    let mut guard = ProductionGuard::default();
    let driver = DriverType::SQLite;
    let delete = "DELETE FROM users";
    assert!(guard.check(driver, "SELECT 1").is_ok());
    assert!(guard.check(driver, "DELETE FROM users WHERE id=1").is_err());
    let expiry = guard.unlock_for_minutes(10);
    assert!(!guard.unlocked_at(expiry));
    assert!(guard.check(driver, "DELETE FROM users WHERE id=1").is_ok());
    for sql in [
        delete,
        "UPDATE users SET n=1 /*WHERE*/",
        "DROP TABLE users",
        "DELETE/*comment*/FROM users",
        "TRUNCATE users",
        "SELECT 1; DELETE FROM users",
    ] {
        assert!(guard.check(driver, sql).is_err());
    }
    let ChangeEvent::WritePreview { preview, .. } = guard.preview(delete.into(), "users".into(), 3, 2).unwrap() else {
        panic!()
    };
    assert!(guard.confirm(preview, "").is_err());
    let ChangeEvent::WritePreview { preview, .. } = guard.preview(delete.into(), "users".into(), 3, 2).unwrap() else {
        panic!()
    };
    assert_eq!(guard.confirm(preview, "users").unwrap(), (delete.into(), 3));
    assert!(guard.confirm(preview, "users").is_err());
    guard.lock();
    assert!(guard.check(driver, delete).is_err());
}
