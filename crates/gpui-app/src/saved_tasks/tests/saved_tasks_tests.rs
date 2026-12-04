use super::*;

const LEGACY: &str = r#"{"dbpro.native.saved-tasks-v1":"{\"version\":1,\"tasks\":[{\"id\":\"00000000-0000-0000-0000-000000000001\",\"name\":\"old\",\"description\":\"\",\"connection_id\":\"c\",\"payload\":{\"type\":\"sql\",\"sql\":\"SELECT 1\"},\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\",\"last_run\":null}],\"runs\":[]}"}"#;

#[test]
fn legacy_tasks_are_imported_once_and_a_broken_file_is_not_overwritten() {
    let dir = std::env::temp_dir().join(format!("dbpro-tasks-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let legacy = dir.join("app.ron");
    std::fs::write(&legacy, LEGACY).unwrap();

    let imported = storage::load(&dir, Some(&legacy)).map(|(store, path)| (store.tasks.len(), path));
    // The second load must come from the new file, not from the legacy one.
    std::fs::remove_file(&legacy).unwrap();
    let reloaded = storage::load(&dir, Some(&legacy)).map(|(store, _)| store.tasks.len());
    std::fs::write(dir.join("saved-tasks.json"), "{broken").unwrap();
    let broken = storage::load(&dir, None).map(|_| ());
    std::fs::remove_dir_all(&dir).unwrap();

    let (count, _) = imported.unwrap();
    assert_eq!(count, 1);
    assert_eq!(reloaded, Ok(1));
    assert!(broken.is_err());
}

#[test]
fn only_plain_sql_tasks_can_run() {
    let now = Utc::now();
    let mut task = SavedTask {
        id: Uuid::new_v4(),
        name: "t".into(),
        description: String::new(),
        connection_id: "c".into(),
        payload: SavedTaskPayload::Sql { sql: "SELECT 1".into() },
        created_at: now,
        updated_at: now,
        last_run: None,
        schedule: None,
    };
    assert_eq!(run_blocker(&task, "SQLite"), None);
    task.payload = SavedTaskPayload::Sql {
        sql: "SELECT :id".into(),
    };
    assert!(run_blocker(&task, "SQLite").is_some());
    task.payload = SavedTaskPayload::Backup {
        output_path: "x".into(),
        custom_format: false,
    };
    assert!(run_blocker(&task, "SQLite").is_some());
}
