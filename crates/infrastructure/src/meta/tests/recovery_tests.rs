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

    let aside = restore(&path, &backup).expect("restores").expect("a database to keep");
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

/// A database, its backup, and the journals a crash would leave behind.
fn database_with_journals() -> (PathBuf, PathBuf) {
    let path = meta_path();
    database_at(&path, 1);
    let backup = backup_before_migration(&path, 2).expect("backs up").expect("a backup");
    fs::write(sibling(&path, "-wal"), b"wal").expect("wal");
    fs::write(sibling(&path, "-journal"), b"journal").expect("journal");
    (path, backup)
}

fn left_behind(path: &Path) -> bool {
    path.with_extension("restoring").exists()
}

#[test]
fn the_damaged_copy_and_its_journals_are_kept_together() {
    let (path, backup) = database_with_journals();
    let original = fs::read(&path).expect("reads");

    let aside = restore(&path, &backup).expect("restores").expect("a database to keep");

    assert_eq!(fs::read(&aside).expect("copy"), original);
    assert_eq!(fs::read(sibling(&aside, "-wal")).expect("wal"), b"wal");
    assert_eq!(fs::read(sibling(&aside, "-journal")).expect("journal"), b"journal");
    assert!(!sibling(&path, "-wal").exists());
    assert!(!left_behind(&path));
}

#[test]
fn a_failed_replacement_puts_the_journals_back_and_drops_the_staged_copy() {
    let (path, backup) = database_with_journals();
    let original = fs::read(&path).expect("reads");

    let error =
        restore_with(&path, &backup, |_, _| Err(io::Error::other("disk gone"))).expect_err("the replacement fails");

    assert!(error.to_string().contains("disk gone"), "{error}");
    assert_eq!(fs::read(&path).expect("reads"), original);
    assert_eq!(fs::read(sibling(&path, "-wal")).expect("wal"), b"wal");
    assert_eq!(fs::read(sibling(&path, "-journal")).expect("journal"), b"journal");
    assert!(!left_behind(&path));
}

#[test]
fn a_missing_database_can_still_be_restored() {
    let path = meta_path();
    database_at(&path, 1);
    let backup = backup_before_migration(&path, 2).expect("backs up").expect("a backup");
    fs::remove_file(&path).expect("removes");

    assert_eq!(restore(&path, &backup).expect("restores"), None);
    assert_eq!(marker(&path), "kept");
    assert!(!left_behind(&path));
}

#[test]
fn a_journal_that_cannot_be_moved_back_is_named_in_the_error() {
    let path = meta_path();
    let moved = vec![(sibling(&path, "-wal"), path.with_file_name("no-such-file"))];

    let error = put_journals_back(&moved, DbError::Internal("failed".to_owned()));

    assert!(error.to_string().contains("no-such-file"), "{error}");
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

#[test]
fn a_database_without_recorded_versions_is_backed_up_when_it_has_tables() {
    let path = meta_path();
    let connection = Connection::open(&path).expect("open");
    // `user_version` only makes SQLite write the file. The schema version is read from the
    // `schema_version` table, so this database still counts as having no tables and no versions.
    connection
        .execute_batch("PRAGMA user_version = 1")
        .expect("create a database file with no tables");
    assert_eq!(
        backup_before_migration(&path, 2).expect("a database without tables is not backed up"),
        None
    );

    connection
        .execute_batch("CREATE TABLE connections (id TEXT)")
        .expect("legacy table");
    assert!(backup_before_migration(&path, 2).expect("backs up").is_some());
}

#[test]
fn an_empty_schema_version_table_next_to_data_is_backed_up() {
    let path = meta_path();
    Connection::open(&path)
        .expect("open")
        .execute_batch(
            "CREATE TABLE schema_version (version INTEGER, applied_at TEXT);
             CREATE TABLE connections (id TEXT);",
        )
        .expect("tables with no recorded version");

    assert!(backup_before_migration(&path, 2).expect("backs up").is_some());
}
