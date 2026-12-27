use super::*;

use crate::meta::store::SQLiteMetaStore;

fn meta_path() -> PathBuf {
    let directory = std::env::temp_dir().join(format!("db-pro-recovery-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&directory).expect("directory");
    directory.join("meta.db")
}

/// A database at schema version `version` holding one setting.
fn database_at(path: &Path, version: u32) {
    let connection = Connection::open(path).expect("opens");
    connection
        .execute_batch(&format!(
            "{} CREATE TABLE marker (value TEXT); INSERT INTO marker VALUES ('kept');
             INSERT INTO schema_version (version, applied_at) VALUES ({version}, 'then');",
            crate::meta::schema::SCHEMA
        ))
        .expect("seeds");
}

fn marker(path: &Path) -> String {
    Connection::open(path)
        .expect("opens")
        .query_row("SELECT value FROM marker", [], |row| row.get(0))
        .expect("marker")
}

#[test]
fn a_backup_is_taken_only_before_a_migration() {
    let path = meta_path();
    assert_eq!(backup_before_migration(&path, 2).expect("no file"), None);

    database_at(&path, 1);
    assert_eq!(backup_before_migration(&path, 1).expect("up to date"), None);

    let backup = backup_before_migration(&path, 2).expect("backs up").expect("a backup");
    assert_eq!(marker(&backup), "kept");
    assert_eq!(latest_backup(&path).expect("lists"), Some(backup));
}

#[test]
fn only_the_newest_backups_are_kept() {
    let path = meta_path();
    database_at(&path, 1);
    let mut made = Vec::new();
    for _ in 0..BACKUPS_KEPT + 2 {
        made.push(backup_before_migration(&path, 2).expect("backs up").expect("a backup"));
        std::thread::sleep(std::time::Duration::from_millis(2));
    }

    assert_eq!(backups(&path).expect("lists"), made[2..]);
}

#[test]
fn damage_is_found_and_a_backup_brings_the_data_back() {
    let path = meta_path();
    database_at(&path, 1);
    let backup = backup_before_migration(&path, 2).expect("backs up").expect("a backup");
    assert_eq!(damage(&path).expect("checks"), None);

    fs::write(&path, b"this is not a database, and is longer than a page header").expect("damage");
    assert!(damage(&path).expect("checks").is_some());

    let aside = restore(&path, &backup).expect("restores");
    assert_eq!(damage(&path).expect("checks"), None);
    assert_eq!(marker(&path), "kept");
    assert!(fs::read(aside).expect("kept").starts_with(b"this is not"));
}

#[test]
fn a_restore_that_cannot_read_its_backup_leaves_the_database_in_place() {
    let path = meta_path();
    database_at(&path, 1);

    restore(&path, &path.with_file_name("no-such-backup.db")).expect_err("nothing to restore");

    assert_eq!(marker(&path), "kept");
}

#[test]
fn an_emptied_database_with_a_backup_is_reported() {
    let path = meta_path();
    database_at(&path, 1);
    backup_before_migration(&path, 2).expect("backs up");
    fs::write(&path, b"").expect("truncate");

    assert!(damage(&path).expect("checks").is_some());
}

#[tokio::test]
async fn opening_the_store_backs_up_an_old_schema_and_refuses_a_damaged_file() {
    let path = meta_path();
    database_at(&path, 6);
    let text = path.to_string_lossy().into_owned();

    drop(SQLiteMetaStore::new(&text).await.expect("migrates"));
    assert!(latest_backup(&path).expect("lists").is_some());

    fs::write(&path, b"this is not a database, and is longer than a page header").expect("damage");
    let error = match SQLiteMetaStore::new(&text).await {
        Ok(_) => panic!("a damaged database must not open"),
        Err(error) => error.to_string(),
    };
    assert!(error.contains("is damaged"), "{error}");
}
