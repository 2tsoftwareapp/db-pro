use super::*;
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionId, DriverType};
use db_pro_core::domain::subset_clone::{SubsetCloneRecipe, SubsetRequest, SubsetTarget};

#[tokio::test]
async fn subset_clone_uses_active_sqlite_actor_and_correlates_events() {
    let dir = std::env::temp_dir().join(format!("dbpro-clone-{}", uuid::Uuid::new_v4()));
    let runtime = DbProRuntime::new(&dir).await.unwrap();
    let path = dir.join("sample.sql");
    let id = ConnectionId::new();
    let command = || SubsetCloneCommand {
        request_id: 642,
        connection_id: id,
        request: SubsetRequest {
            recipe: SubsetCloneRecipe::new("customers", 1),
            project_salt: "test".into(),
        },
        target: SubsetTarget::SqlDump(path.clone()),
    };
    let event = runtime.handle_subset_clone(command()).await;
    assert_eq!(event.request_id, 642);
    assert!(matches!(event.outcome, Err(DbError::ConnectionFailed(_))));
    assert!(!path.exists());

    let config = ConnectionConfig {
        driver: DriverType::SQLite,
        database: ":memory:".into(),
        ..Default::default()
    };
    let handle = runtime.connector.connect(&config, "").await.unwrap();
    runtime.registry.register(id, handle);
    runtime
        .connector
        .execute(&handle, "CREATE TABLE customers (email TEXT)", &[])
        .await
        .unwrap();
    runtime
        .connector
        .execute(&handle, "INSERT INTO customers VALUES ('test@example.org')", &[])
        .await
        .unwrap();
    let event = runtime.handle_subset_clone(command()).await;
    assert_eq!(event.request_id, 642);
    assert_eq!(event.outcome.unwrap().rows, 1);
    let dump = std::fs::read_to_string(&path).unwrap();
    assert!(dump.contains("@example.invalid") && !dump.contains("test@example.org"));
    runtime.connector.disconnect(&handle).await.unwrap();
    drop(runtime);
    std::fs::remove_dir_all(dir).unwrap();
}
