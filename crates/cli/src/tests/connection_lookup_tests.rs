use super::*;

use db_pro_core::domain::connection::{ConnectionConfig, DriverType};

async fn test_runtime() -> std::sync::Arc<DbProRuntime> {
    let data_dir = std::env::temp_dir().join(format!("db-pro-cli-test-{}", uuid::Uuid::new_v4()));
    DbProRuntime::new(data_dir).await.expect("runtime initializes")
}

fn sqlite_config(name: &str) -> ConnectionConfig {
    ConnectionConfig {
        name: name.to_owned(),
        driver: DriverType::SQLite,
        database: std::env::temp_dir()
            .join(format!("db-pro-cli-test-{}.sqlite", uuid::Uuid::new_v4()))
            .to_string_lossy()
            .into_owned(),
        ..Default::default()
    }
}

#[tokio::test]
async fn resolves_by_saved_id() {
    let app = test_runtime().await;
    let created = app
        .connection_api()
        .create_detail(sqlite_config("alpha"), "")
        .await
        .expect("connection is created");

    let found = resolve(&app, &created.id.to_string()).await.expect("resolves by id");
    assert_eq!(found.id, created.id);
}

#[tokio::test]
async fn resolves_by_exact_name() {
    let app = test_runtime().await;
    let created = app
        .connection_api()
        .create_detail(sqlite_config("beta"), "")
        .await
        .expect("connection is created");

    let found = resolve(&app, "beta").await.expect("resolves by name");
    assert_eq!(found.id, created.id);
}

#[tokio::test]
async fn reports_no_match_for_an_unknown_name_or_id() {
    let app = test_runtime().await;
    let error = resolve(&app, "does-not-exist").await.unwrap_err();
    assert!(error.message.contains("no saved connection matches"), "{error:?}");
    assert_eq!(error.code, CliExitCode::Usage);
}

#[tokio::test]
async fn reports_ambiguity_instead_of_silently_picking_one() {
    let app = test_runtime().await;
    app.connection_api()
        .create_detail(sqlite_config("dup"), "")
        .await
        .expect("first connection is created");
    app.connection_api()
        .create_detail(sqlite_config("dup"), "")
        .await
        .expect("second connection is created");

    let error = resolve(&app, "dup").await.unwrap_err();
    assert!(error.message.contains("multiple saved connections"), "{error:?}");
}
