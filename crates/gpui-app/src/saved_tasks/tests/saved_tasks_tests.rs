use super::*;
use db_pro_protocol::UiConnectionSummary;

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

fn task(payload: SavedTaskPayload) -> SavedTask {
    let now = Utc::now();
    SavedTask {
        id: Uuid::new_v4(),
        name: "t".into(),
        description: String::new(),
        connection_id: "c".into(),
        payload,
        created_at: now,
        updated_at: now,
        last_run: None,
        schedule: None,
    }
}

fn connection(driver: &str, readonly: bool) -> UiConnectionSummary {
    UiConnectionSummary {
        id: "c".into(),
        name: "c".into(),
        host: String::new(),
        port: 0,
        database: String::new(),
        username: String::new(),
        driver: driver.into(),
        ssl_mode: db_pro_protocol::UiSslMode::Disable,
        readonly,
        create_if_missing: false,
        tags: Vec::new(),
        group: None,
        favorite: false,
        environment: Default::default(),
    }
}

#[test]
fn plans_quote_names_and_refuse_what_cannot_run() {
    let sqlite = connection("SQLite", false);
    let sql = |text: &str| task(SavedTaskPayload::Sql { sql: text.into() });
    assert!(plan::plan(&sql("SELECT 1"), &sqlite).is_ok());
    assert!(plan::plan(&sql("SELECT :id"), &sqlite).is_err());
    assert_eq!(plan::warning(&sql("SELECT 1"), "SQLite"), None);
    assert!(plan::warning(&sql("DELETE FROM t"), "SQLite").is_some());

    let export = task(SavedTaskPayload::Export {
        table: Some("main.a\"b".into()),
        format: "CSV".into(),
    });
    assert_eq!(
        plan::plan(&export, &sqlite),
        Ok(plan::Action::Export {
            sql: "SELECT * FROM \"main\".\"a\"\"b\" LIMIT 1000".into(),
            format: "csv",
        })
    );

    let vacuum = |target: Option<&str>| {
        task(SavedTaskPayload::Maintenance {
            operation: "vacuum".into(),
            target: target.map(str::to_owned),
        })
    };
    assert!(plan::plan(&vacuum(None), &sqlite).is_ok());
    assert!(plan::plan(&vacuum(Some("t")), &sqlite).is_err());
    assert!(plan::plan(&vacuum(None), &connection("SQLite", true)).is_err());
    assert!(plan::plan(&vacuum(None), &connection("MySQL", false)).is_err());
}
