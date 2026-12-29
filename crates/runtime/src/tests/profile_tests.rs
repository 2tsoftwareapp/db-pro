use super::*;

use db_pro_core::domain::connection::{DriverType, SshTunnelConfig};

async fn runtime() -> std::sync::Arc<DbProRuntime> {
    let id = uuid::Uuid::new_v4();
    DbProRuntime::new(std::env::temp_dir().join(format!("db-pro-profile-{id}")))
        .await
        .expect("runtime")
}

fn server(name: &str, host: &str) -> ConnectionConfig {
    ConnectionConfig {
        name: name.to_owned(),
        driver: DriverType::Postgres,
        host: host.to_owned(),
        database: "app".to_owned(),
        username: "app".to_owned(),
        ssh_tunnel: Some(SshTunnelConfig {
            host: "bastion".to_owned(),
            port: 22,
            user: "ops".to_owned(),
            private_key_path: "~/.ssh/id".to_owned(),
            password: Some("tunnel-s3cret".to_owned()),
        }),
        ..Default::default()
    }
}

async fn exported(app: &DbProRuntime) -> String {
    serde_json::to_string(&export_profile(app).await.expect("exports")).expect("serializes")
}

#[tokio::test]
async fn an_export_holds_no_password_and_imports_elsewhere() {
    let source = runtime().await;
    let created = source
        .connection_api()
        .create_detail(server("prod", "db.internal"), "database-s3cret")
        .await
        .expect("created");
    source
        .query_api()
        .save_query(&created.id.to_string(), "all", "SELECT 1", None)
        .await
        .expect("saved");

    let text = exported(&source).await;
    assert!(!text.contains("s3cret"), "{text}");
    let profile = parse_profile(&text).expect("parses");

    let target = runtime().await;
    let report = import_profile(&target, &profile, ImportOptions::default())
        .await
        .expect("imports");
    assert_eq!(report[0].action, ImportAction::Create);
    assert_eq!(report[0].queries_added, 1);
    assert_eq!(report[0].missing_secret, Some(format!("keyring:{}", created.id)));
}

#[tokio::test]
async fn a_taken_name_is_skipped_renamed_or_overwritten() {
    let app = runtime().await;
    app.connection_api()
        .create_detail(server("prod", "db.internal"), "database-s3cret")
        .await
        .expect("created");
    let mut profile = export_profile(&app).await.expect("exports");
    profile.connections[0].config.host = "elsewhere.example".to_owned();
    let options = |on_conflict, dry_run| ImportOptions {
        on_conflict,
        dry_run,
        ..Default::default()
    };

    let report = import_profile(&app, &profile, options(OnConflict::Skip, false))
        .await
        .expect("imports");
    assert_eq!(report[0].action, ImportAction::Skip);

    let preview = import_profile(&app, &profile, options(OnConflict::Overwrite, true))
        .await
        .expect("previews");
    assert!(preview[0].password_cleared);
    let hosts = |connections: Vec<Connection>| connections.into_iter().map(|c| c.config.host).collect::<Vec<_>>();
    assert_eq!(
        hosts(app.connection_api().list_details().await.expect("lists")),
        ["db.internal"]
    );

    import_profile(&app, &profile, options(OnConflict::Overwrite, false))
        .await
        .expect("overwrites");
    let connections = app.connection_api().list_details().await.expect("lists");
    assert_eq!(
        connections[0].secret_ref, None,
        "the password must not follow the new host"
    );

    let report = import_profile(&app, &profile, options(OnConflict::Rename, false))
        .await
        .expect("renames");
    assert_eq!(report[0].action, ImportAction::CreateAs("prod (2)".to_owned()));
}

#[test]
fn a_newer_or_foreign_file_is_refused() {
    let newer = parse_profile(r#"{"schema_version": 2}"#);
    assert!(matches!(newer, Err(ProfileError::UnsupportedVersion(2))));
    assert!(matches!(parse_profile("{}"), Err(ProfileError::Format(_))));
}

#[tokio::test]
async fn a_dry_run_counts_the_queries_it_would_add() {
    let app = runtime().await;
    let created = app
        .connection_api()
        .create_detail(server("prod", "db.internal"), "database-s3cret")
        .await
        .expect("created");
    app.query_api()
        .save_query(&created.id.to_string(), "all", "SELECT 1", None)
        .await
        .expect("saved");
    let mut profile = export_profile(&app).await.expect("exports");
    profile.connections[0].saved_queries.push(ProfileQuery {
        name: "two".to_owned(),
        sql: "SELECT 2".to_owned(),
        folder: None,
    });
    let dry = |on_conflict| ImportOptions {
        on_conflict,
        dry_run: true,
        ..Default::default()
    };

    let overwrite = import_profile(&app, &profile, dry(OnConflict::Overwrite))
        .await
        .expect("previews");
    assert_eq!(overwrite[0].queries_added, 1);
    let renamed = import_profile(&app, &profile, dry(OnConflict::Rename))
        .await
        .expect("previews");
    assert_eq!(renamed[0].queries_added, 2);
}

#[tokio::test]
async fn a_written_profile_is_private_and_replaced_only_when_asked() {
    let profile = export_profile(&*runtime().await).await.expect("exports");
    let file = std::env::temp_dir().join(format!("dbpro-profile-{}.json", uuid::Uuid::new_v4()));

    write_profile(&file, &profile, false).expect("written");
    assert!(write_profile(&file, &profile, false).is_err());
    write_profile(&file, &profile, true).expect("replaced");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&file).expect("metadata").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    std::fs::remove_file(&file).expect("removed");
}

#[test]
fn write_profile_preserves_extension_and_tolerates_stale_pid_partial() {
    let dir = std::env::temp_dir().join(format!("db-pro-profile-stale-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("workspace.json");
    let stale_old_format = file.with_extension(format!("partial-{}", std::process::id()));
    std::fs::write(&stale_old_format, "stale").expect("stale");

    let profile = WorkspaceProfile {
        schema_version: PROFILE_SCHEMA_VERSION,
        connections: Vec::new(),
        preferences: Settings::default(),
    };
    write_profile(&file, &profile, false).expect("writes despite stale partial");
    assert!(file.exists());
    assert!(
        partial_profile_path(&file)
            .to_string_lossy()
            .starts_with(&format!("{}.partial-", file.display())),
        "partial path must append a suffix instead of replacing the extension"
    );

    // Second write with replace=false must fail atomically and leave no new partial behind.
    let err = write_profile(&file, &profile, false).expect_err("must not overwrite");
    assert!(matches!(err, ProfileError::File(io) if io.kind() == std::io::ErrorKind::AlreadyExists));
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .expect("read_dir")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains("workspace.json.partial-"))
        .collect();
    assert!(leftovers.is_empty(), "partial file must be cleaned up on error");
    let _ = std::fs::remove_dir_all(&dir);
}
